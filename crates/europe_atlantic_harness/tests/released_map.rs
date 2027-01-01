//! The map of the released pack: its source, its named places, its zones and its borders
//! (goals G-2, G-3 and G-4, invariant INV-4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::BTreeSet;

use common::named_places::{AMERICAN_PORTS, NAMED_PLACES, american_places, nation};
use common::{
    FIRST_EUROPEAN_COLUMN, LAST_AMERICAN_COLUMN, city, hex_coord_of, hexes, hexes_near, major,
    minor, neighbours, released_pack, released_source,
};
use europe_atlantic_harness::{
    GridPosition, LoadedPack, ReferencePlace, american_block_position, derive_map_json,
    pack_directory, project,
};
use scenario_schema::{HexCoord, NationId, SeaZoneId};
use sim_core::hex_distance;

/// Returns the capital of a nation as the pack's factions module states it.
fn capital_hex(pack: &LoadedPack, owner: &NationId) -> HexCoord {
    let factions = &pack.bundle.factions;
    match owner {
        NationId::Major { id } => factions.major_powers[id].capital_hex,
        NationId::Minor { id } => factions.minor_nations[id].capital_hex,
    }
}

/// G-4 and INV-4: an edit of the committed file by hand makes it differ from its source.
#[test]
fn committed_map_equals_the_map_derived_from_the_source() {
    let derived = derive_map_json(&released_source()).expect("the map can be derived");
    let committed =
        std::fs::read(pack_directory().join("data/map.json")).expect("the pack has a map file");
    assert!(
        committed == derived,
        "data/map.json differs from its source; run regenerate-map"
    );
}

/// G-2: checks the map's extent.
#[test]
fn map_is_192_columns_wide_and_108_rows_high() {
    let map = released_pack().bundle.map;
    assert_eq!((map.width, map.height), (192, 108));
}

/// G-3: checks that every required place is a city on land with the stated owner.
#[test]
fn named_places_lie_on_land_of_the_stated_owner() {
    let pack = released_pack();
    for (place, owner, ..) in NAMED_PLACES {
        let (_, hex) = city(&pack, place);
        assert!(hex.terrain.is_land(), "{place} lies on {:?}", hex.terrain);
        assert_eq!(hex.initial_owner, Some(nation(owner)), "{place}");
    }
}

/// Checks that each nation's capital hex is the city that the design names.
#[test]
fn capitals_are_the_named_capital_cities() {
    let pack = released_pack();
    for (place, owner, is_capital, ..) in NAMED_PLACES {
        if is_capital {
            let (coord, _) = city(&pack, place);
            assert_eq!(capital_hex(&pack, &nation(owner)), coord, "{place}");
        }
    }
}

/// G-3: checks that the harness's reference table holds each required place at its real position.
#[test]
fn reference_table_gives_the_real_position_of_every_named_place() {
    let source = released_source();
    for (place, owner, is_capital, latitude, longitude) in NAMED_PLACES {
        let reference = source
            .reference_places
            .iter()
            .find(|reference| reference.name == place)
            .unwrap_or_else(|| panic!("{place} is in the reference table"));
        assert_eq!(reference.owner, nation(owner), "{place}");
        assert_eq!(reference.capital, is_capital, "{place}");
        let largest_difference = (reference.latitude - latitude)
            .abs()
            .max((reference.longitude - longitude).abs());
        assert!(largest_difference <= 0.3, "{place}: {reference:?}");
    }
}

/// Checks that no city of the map escapes the comparison with its real position.
#[test]
fn every_city_has_a_row_in_the_reference_table() {
    let source = released_source();
    let reference_names: BTreeSet<String> = source
        .reference_places
        .into_iter()
        .map(|reference| reference.name)
        .collect();
    let city_names: BTreeSet<String> = hexes(&released_pack())
        .into_iter()
        .filter_map(|(_, hex)| hex.city_name)
        .collect();
    assert_eq!(city_names, reference_names);
}

/// G-3: checks every place of the Europe window against the projection.
#[test]
fn places_in_the_europe_window_lie_within_one_hex_of_their_projected_position() {
    let pack = released_pack();
    let source = released_source();
    let in_window =
        |reference: &&ReferencePlace| !AMERICAN_PORTS.contains(&reference.name.as_str());
    for reference in source.reference_places.iter().filter(in_window) {
        let (coord, _) = city(&pack, &reference.name);
        let projected = hex_coord_of(project(reference.latitude, reference.longitude));
        assert!(
            hex_distance(coord, projected) <= 1,
            "{} lies at {coord:?} and projects to {projected:?}",
            reference.name
        );
    }
}

/// G-3: checks the American ports against the coast block's own rule.
#[test]
fn american_ports_lie_within_one_hex_of_their_position_in_the_coast_block() {
    let pack = released_pack();
    for (place, _, _, latitude, longitude) in american_places() {
        let (coord, _) = city(&pack, place);
        let block_position = hex_coord_of(american_block_position(latitude, longitude));
        assert!(
            coord.x <= LAST_AMERICAN_COLUMN,
            "{place} lies in column {}",
            coord.x
        );
        assert!(
            hex_distance(coord, block_position) <= 1,
            "{place} lies at {coord:?} and belongs at {block_position:?}"
        );
    }
}

/// Checks that nothing but sea lies between the American coast block and the Europe window.
#[test]
fn columns_between_the_coast_block_and_europe_are_open_ocean() {
    for (coord, hex) in hexes(&released_pack()) {
        if coord.x > LAST_AMERICAN_COLUMN && coord.x < FIRST_EUROPEAN_COLUMN {
            assert!(hex.terrain.is_sea(), "{coord:?}");
        }
    }
}

/// G-2: checks the number of sea zones and weather zones.
#[test]
fn map_has_the_required_number_of_sea_and_weather_zones() {
    let bundle = released_pack().bundle;
    let sea_zones = bundle.map.sea_zones.len();
    let weather_zones = bundle.weather.zones.len();
    assert!((30..=60).contains(&sea_zones), "{sea_zones} sea zones");
    assert!(
        (6..=12).contains(&weather_zones),
        "{weather_zones} weather zones"
    );
}

/// Checks that the Arctic, the Atlantic coast, the continental east and the Mediterranean differ.
#[test]
fn places_of_the_four_required_climates_lie_in_different_weather_zones() {
    let pack = released_pack();
    let weather_zones: BTreeSet<_> = ["Murmansk", "Brest", "Moscow", "Naples"]
        .map(|place| city(&pack, place).1.weather_zone_id)
        .into();
    assert_eq!(weather_zones.len(), 4, "{weather_zones:?}");
}

/// Asserts that land within one hex of a position has the given owner.
fn assert_land_owner(
    pack: &LoadedPack,
    region: &str,
    position: GridPosition,
    owner: &Option<NationId>,
) {
    let nearby = hexes_near(pack, position, 1);
    assert!(
        nearby
            .iter()
            .any(|(_, hex)| hex.terrain.is_land() && hex.initial_owner == *owner),
        "{region} must belong to {owner:?}"
    );
}

/// Checks land away from the named places against the borders of 1 September 1939.
#[test]
fn land_belongs_to_its_owner_of_september_1939() {
    let pack = released_pack();
    let expected_owners = [
        ("French Morocco", 34.03, -5.00, Some(major("france"))),
        ("Algeria", 36.36, 6.61, Some(major("france"))),
        ("the Levant mandate", 36.20, 37.16, Some(major("france"))),
        ("Libya", 31.76, 14.00, Some(major("italy"))),
        (
            "the coast south of the Gulf of Sirte",
            30.10,
            19.20,
            Some(major("italy")),
        ),
        ("Spanish Morocco", 35.20, -4.50, Some(minor("spain"))),
        ("Cape Juby", 27.95, -12.92, Some(minor("spain"))),
        ("the Spanish Sahara", 26.74, -11.67, Some(minor("spain"))),
        ("Fuerteventura", 28.40, -14.00, Some(minor("spain"))),
        ("Lanzarote", 29.00, -13.60, Some(minor("spain"))),
        ("Madeira", 32.75, -17.00, Some(minor("portugal"))),
        ("Palestine", 31.77, 35.21, Some(major("uk"))),
        ("Transjordan", 31.95, 35.93, Some(major("uk"))),
        ("Cyprus", 35.17, 33.36, Some(major("uk"))),
        ("Luxembourg", 49.61, 6.13, Some(minor("belgium"))),
        ("Austria", 48.30, 14.30, Some(major("germany"))),
        ("the Czech lands", 49.20, 16.60, Some(major("germany"))),
        ("eastern Poland", 49.84, 24.03, Some(minor("poland"))),
        ("Lithuania", 54.90, 23.90, Some(minor("baltic_states"))),
        ("Estonia", 58.38, 26.72, Some(minor("baltic_states"))),
        ("Iraq", 33.31, 44.37, None),
        ("Iran", 38.08, 46.29, None),
        ("Arabia", 30.97, 41.00, None),
    ];
    for (region, latitude, longitude, owner) in expected_owners {
        assert_land_owner(&pack, region, project(latitude, longitude), &owner);
    }
}

/// Checks land inside the American coast block on both sides of the border.
#[test]
fn land_in_the_american_coast_block_belongs_to_the_uk_or_the_usa() {
    let pack = released_pack();
    let expected_owners = [
        ("Newfoundland", 48.50, -56.00, Some(major("uk"))),
        ("New Brunswick", 46.50, -66.30, Some(major("uk"))),
        ("New England", 43.50, -71.80, Some(major("usa"))),
    ];
    for (region, latitude, longitude, owner) in expected_owners {
        let position = american_block_position(latitude, longitude);
        assert_land_owner(&pack, region, position, &owner);
    }
}

/// Checks that Greenland and the Faroes, where drawn, do not belong to Denmark.
#[test]
fn denmark_owns_no_land_far_from_copenhagen() {
    let pack = released_pack();
    let (copenhagen, _) = city(&pack, "Copenhagen");
    for (coord, hex) in hexes(&pack) {
        if hex.initial_owner == Some(minor("denmark")) {
            assert!(hex_distance(coord, copenhagen) <= 10, "{coord:?}");
        }
    }
}

/// Checks that land beside the American ports belongs to a nation with land in the coast block.
#[test]
fn land_at_the_american_ports_belongs_to_the_uk_or_the_usa() {
    let pack = released_pack();
    for port in AMERICAN_PORTS {
        let (coord, _) = city(&pack, port);
        for (neighbour, hex) in neighbours(&pack, coord) {
            let expected_owner = hex.terrain.is_sea()
                || [major("uk"), major("usa")]
                    .map(Some)
                    .contains(&hex.initial_owner);
            assert!(expected_owner, "{neighbour:?} beside {port}");
        }
    }
}

/// Checks that a convoy finds sea north of the North Cape.
#[test]
fn sea_lies_north_of_the_north_cape() {
    let pack = released_pack();
    let cape_column = hex_coord_of(project(71.17, 25.78)).x;
    let northern_edge = pack.bundle.map.hex_at(HexCoord::new(cape_column, 0));
    assert!(
        northern_edge
            .expect("the hex is on the map")
            .terrain
            .is_sea()
    );
}

/// Checks that neither the Caspian Sea nor the Gulf of Suez is joined to another sea.
#[test]
fn closed_waters_touch_no_open_water() {
    let pack = released_pack();
    let closed_waters = released_source().closed_waters;
    for (coord, hex) in hexes(&pack) {
        let Some(zone) = hex.sea_zone_id.filter(|zone| closed_waters.contains(zone)) else {
            continue;
        };
        for (_, neighbour) in neighbours(&pack, coord) {
            let joins_open_water = neighbour
                .sea_zone_id
                .is_some_and(|neighbour_zone| !closed_waters.contains(&neighbour_zone));
            assert!(!joins_open_water, "{zone} is open at {coord:?}");
        }
    }
}

/// Checks that the sea beside Baku and the gulf south of Suez are closed, and no other water is.
#[test]
fn only_the_caspian_sea_and_the_gulf_of_suez_are_closed_waters() {
    let pack = released_pack();
    let named_waters: Vec<SeaZoneId> = [("Caspian Sea", 40.3, 50.5), ("Gulf of Suez", 29.5, 32.6)]
        .into_iter()
        .map(|(water, latitude, longitude)| {
            hexes_near(&pack, project(latitude, longitude), 1)
                .into_iter()
                .find_map(|(_, hex)| hex.sea_zone_id)
                .unwrap_or_else(|| panic!("the {water} is on the map"))
        })
        .collect();
    assert_eq!(
        released_source().closed_waters,
        named_waters.into_iter().collect()
    );
}
