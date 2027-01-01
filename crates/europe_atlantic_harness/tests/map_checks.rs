//! The Sea zones, Coast and Rail checks on packs broken in one respect (goal G-5, design §2.5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::named_places::MAJOR_POWERS;
use common::{
    PackFault, assert_faults_are_found, assert_names_item, edit_hex, fill_with_land, hex_label,
    hexes, hexes_near, neighbours, released_pack, run_release_check, slug,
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

/// Moves a far hex of another zone into the first sea zone.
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
    zone.to_string()
}

/// Returns the sea zone whose identifier sorts first.
fn first_sea_zone(pack: &LoadedPack) -> SeaZoneId {
    let mut zones = pack.bundle.map.sea_zones.keys();
    zones.next().expect("the map has a sea zone").clone()
}

/// Declares a sea zone without giving it a hex.
fn declare_empty_sea_zone(pack: &mut LoadedPack) -> String {
    add_sea_zone(pack, "forgotten_water").to_string()
}

/// Drops one real adjacency of a sea zone.
fn forget_sea_zone_adjacency(pack: &mut LoadedPack) -> String {
    let (zone, definition) = pack
        .bundle
        .map
        .sea_zones
        .iter_mut()
        .find(|(_, definition)| !definition.adjacent_sea_zones.is_empty())
        .expect("some sea zone has a neighbour");
    definition.adjacent_sea_zones.pop_first();
    zone.to_string()
}

/// Declares two sea zones adjacent that do not touch.
fn invent_sea_zone_adjacency(pack: &mut LoadedPack) -> String {
    let zone = first_sea_zone(pack);
    let sea_zones = &mut pack.bundle.map.sea_zones;
    let stranger = sea_zones
        .keys()
        .find(|other| **other != zone && !sea_zones[&zone].adjacent_sea_zones.contains(*other))
        .expect("some zone is not adjacent to the first")
        .clone();
    let definition = sea_zones.get_mut(&zone).expect("the first zone exists");
    definition.adjacent_sea_zones.insert(stranger);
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

/// Floods one inland hex, giving it a sea zone of its own.
fn dig_lake_without_port(pack: &mut LoadedPack) -> String {
    let lake = inland_hex(pack, |hex| hex.port_level == 0);
    let zone = add_sea_zone(pack, "hidden_lake");
    edit_hex(pack, lake, |hex| {
        *hex = Default::default();
        hex.terrain = Some(TerrainType::Ocean);
        hex.sea_zone_id = Some(zone.clone());
    });
    zone.to_string()
}

/// Checks a port without a way to the open sea and a sea that no port reaches.
#[test]
fn coast_check_names_the_port_or_zone_that_is_cut_off() {
    let faults: [PackFault; 2] = [
        ("a port cut off from the sea", cut_port_off),
        ("a lake without a port", dig_lake_without_port),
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
