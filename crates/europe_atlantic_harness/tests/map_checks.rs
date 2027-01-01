//! The Sea zones, Coast and Rail checks on packs broken in one respect (goal G-5, design §2.5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::named_places::MAJOR_POWERS;
use common::{
    PackFault, assert_faults_are_found, assert_names_item, declare_false_neighbour, edit_hex,
    fill_with_land, first_sea_zone, hex_label, hexes, hexes_near, neighbours, released_pack,
    released_source, run_release_check, slug,
};
use europe_atlantic_harness::{AuthoringCheck, LoadedPack, project};
use scenario_schema::{HexCoord, HexDef, SeaZoneDef, SeaZoneId, TerrainType};

/// Adds a sea zone that no hex belongs to yet.
fn add_sea_zone(pack: &mut LoadedPack, zone: &str) -> SeaZoneId {
    let zone_id: SeaZoneId = slug(zone);
    let definition = SeaZoneDef {
        name: "Forgotten Water".to_owned(),
        adjacent_sea_zones: [].into(),
    };
    pack.bundle
        .map
        .sea_zones
        .insert(zone_id.clone(), definition);
    zone_id
}

/// Finds a land hex that satisfies a condition together with all of its neighbours.
fn inland_hex(pack: &LoadedPack, condition: fn(&HexDef) -> bool) -> HexCoord {
    hexes(pack)
        .into_iter()
        .find(|(coord, hex)| {
            hex.terrain.is_land()
                && condition(hex)
                && neighbours(pack, *coord)
                    .iter()
                    .all(|(_, neighbour)| neighbour.terrain.is_land() && condition(neighbour))
        })
        .expect("the map has such an inland hex")
        .0
}

/// Moves a far hex of another zone into the first sea zone, with the adjacency declared to match.
fn split_sea_zone(pack: &mut LoadedPack) -> String {
    let zone = first_sea_zone(pack);
    let (far_hex, _) = hexes(pack)
        .into_iter()
        .find(|(coord, hex)| {
            hex.terrain.is_sea()
                && hex.sea_zone_id.as_ref() != Some(&zone)
                && neighbours(pack, *coord)
                    .iter()
                    .all(|(_, neighbour)| neighbour.sea_zone_id.as_ref() != Some(&zone))
        })
        .expect("another zone has a hex away from the first");
    edit_hex(pack, far_hex, |hex| hex.sea_zone_id = Some(zone.clone()));
    declare_real_adjacency(pack);
    zone.to_string()
}

/// Declares every sea zone's neighbours anew from the hexes, as the grid has them.
fn declare_real_adjacency(pack: &mut LoadedPack) {
    for definition in pack.bundle.map.sea_zones.values_mut() {
        definition.adjacent_sea_zones.clear();
    }
    for (coord, hex) in hexes(pack) {
        let Some(zone) = hex.sea_zone_id else {
            continue;
        };
        let touching_zones = neighbours(pack, coord)
            .into_iter()
            .filter_map(|(_, neighbour)| neighbour.sea_zone_id)
            .filter(|neighbour_zone| *neighbour_zone != zone);
        let definition = pack.bundle.map.sea_zones.get_mut(&zone);
        let definition = definition.expect("the hex's zone is declared");
        definition.adjacent_sea_zones.extend(touching_zones);
    }
}

/// Declares a sea zone without giving it a hex.
fn declare_empty_sea_zone(pack: &mut LoadedPack) -> String {
    add_sea_zone(pack, "forgotten_water").to_string()
}

/// Drops one real adjacency from both of its sea zones.
fn forget_sea_zone_adjacency(pack: &mut LoadedPack) -> String {
    let sea_zones = &mut pack.bundle.map.sea_zones;
    let (zone, neighbour) = sea_zones
        .iter()
        .find_map(|(zone, definition)| {
            Some((zone.clone(), definition.adjacent_sea_zones.first()?.clone()))
        })
        .expect("some sea zone has a neighbour");
    for (side, forgotten) in [(&zone, &neighbour), (&neighbour, &zone)] {
        let definition = sea_zones.get_mut(side).expect("the zone exists");
        definition.adjacent_sea_zones.remove(forgotten);
    }
    zone.to_string()
}

/// Declares two sea zones adjacent that do not touch.
fn invent_sea_zone_adjacency(pack: &mut LoadedPack) -> String {
    let zone = first_sea_zone(pack);
    declare_false_neighbour(pack, &zone);
    zone.to_string()
}

/// Checks zones in two pieces, empty zones and adjacency that the grid contradicts.
#[test]
fn sea_zones_check_names_the_zone_at_fault() {
    let faults: [PackFault; 4] = [
        ("a zone in two pieces", split_sea_zone),
        ("a zone without hexes", declare_empty_sea_zone),
        ("a missing adjacency", forget_sea_zone_adjacency),
        ("an invented adjacency", invent_sea_zone_adjacency),
    ];
    assert_faults_are_found(AuthoringCheck::SeaZones, &faults);
}

/// Checks that closing any of the six straits is noticed. The radius covers every channel of the
/// strait and leaves the long way round open, which must not count as a passage.
#[test]
fn sea_zones_check_names_a_strait_that_is_closed() {
    let straits = [
        ("Gibraltar", 35.95, -5.60, 3),
        ("Dover", 51.00, 1.45, 3),
        ("Danish straits", 55.50, 11.50, 5),
        ("Messina", 38.20, 15.60, 2),
        ("Dardanelles", 40.20, 26.40, 2),
        ("Bosporus", 41.10, 29.05, 2),
    ];
    for (strait, latitude, longitude, radius) in straits {
        let mut pack = released_pack();
        for (coord, hex) in hexes_near(&pack, project(latitude, longitude), radius) {
            if hex.terrain.is_sea() {
                fill_with_land(&mut pack, coord);
            }
        }
        let failures = run_release_check(AuthoringCheck::SeaZones, &pack);
        assert_names_item(
            &failures,
            AuthoringCheck::SeaZones,
            strait,
            "a closed strait",
        );
    }
}

/// Fills the water beside the origin port of a convoy route.
fn cut_port_off(pack: &mut LoadedPack) -> String {
    let routes = &pack.bundle.economy.convoy_routes;
    let port = routes
        .values()
        .next()
        .expect("the pack has a convoy route")
        .origin_port;
    for (coord, hex) in neighbours(pack, port) {
        if hex.terrain.is_sea() {
            fill_with_land(pack, coord);
        }
    }
    hex_label(port)
}

/// Turns a land hex into open water of a new sea zone.
fn flood(pack: &mut LoadedPack, coord: HexCoord, zone: &str) -> String {
    let zone_id = add_sea_zone(pack, zone);
    edit_hex(pack, coord, |hex| {
        *hex = Default::default();
        hex.terrain = Some(TerrainType::Ocean);
        hex.sea_zone_id = Some(zone_id);
    });
    zone.to_owned()
}

/// Floods one inland hex away from every port.
fn dig_lake_without_port(pack: &mut LoadedPack) -> String {
    let lake = inland_hex(pack, |hex| hex.port_level == 0);
    flood(pack, lake, "hidden_lake")
}

/// Floods one inland hex and builds a port beside it, which has water but no way out to sea.
fn dig_lake_with_port(pack: &mut LoadedPack) -> String {
    let lake = inland_hex(pack, |hex| hex.port_level == 0);
    flood(pack, lake, "hidden_lake");
    let (shore, _) = neighbours(pack, lake)[0];
    edit_hex(pack, shore, |hex| hex.port_level = 1);
    hex_label(shore)
}

/// Floods a hex of a closed water's shore. The new bay is not a closed water itself, and only the
/// ports of the closed water reach it, which do not count as open-sea ports.
fn dig_bay_of_a_closed_water(pack: &mut LoadedPack) -> String {
    let closed_waters = released_source().closed_waters;
    let (shore, _) = hexes(pack)
        .into_iter()
        .filter(|(_, hex)| hex.terrain.is_land() && hex.port_level == 0)
        .find(|(coord, _)| {
            let beside = neighbours(pack, *coord).into_iter();
            let mut seas = beside.filter_map(|(_, hex)| hex.sea_zone_id).peekable();
            seas.peek().is_some() && seas.all(|zone| closed_waters.contains(&zone))
        })
        .expect("a closed water has a shore away from the open sea");
    flood(pack, shore, "hidden_bay")
}

/// Checks ports without a way to the open sea and waters that no open-sea port reaches.
#[test]
fn coast_check_names_the_port_or_zone_that_is_cut_off() {
    let faults: [PackFault; 4] = [
        ("a port cut off from the sea", cut_port_off),
        ("a port on a lake", dig_lake_with_port),
        ("a lake without a port", dig_lake_without_port),
        (
            "a bay that only ports of a closed water reach",
            dig_bay_of_a_closed_water,
        ),
    ];
    assert_faults_are_found(AuthoringCheck::Coast, &faults);
}

/// Checks a single rail hex far from every line.
#[test]
fn rail_check_names_an_isolated_rail_hex() {
    let faults: [PackFault; 1] = [("a rail hex without a rail neighbour", |pack| {
        let lonely_hex = inland_hex(pack, |hex| !hex.rail);
        edit_hex(pack, lonely_hex, |hex| hex.rail = true);
        hex_label(lonely_hex)
    })];
    assert_faults_are_found(AuthoringCheck::Rail, &faults);
}

/// Checks each major power's capital without its rail.
#[test]
fn rail_check_names_a_major_power_capital_off_the_rail() {
    for power in MAJOR_POWERS {
        let mut pack = released_pack();
        let capital = pack.bundle.factions.major_powers[power].capital_hex;
        edit_hex(&mut pack, capital, |hex| hex.rail = false);
        let failures = run_release_check(AuthoringCheck::Rail, &pack);
        assert_names_item(&failures, AuthoringCheck::Rail, &hex_label(capital), power);
    }
}
