//! Derivation of `data/map.json` from a small map source: layers, sites, lines, rivers, sea-zone
//! adjacency, and the sources that cannot be derived (design §2.4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::BTreeSet;

use common::named_places::american_places;
use common::small_source::{parsed, small_source_text};
use common::{major, minor, slug};
use europe_atlantic_harness::{MapDerivationError, MapSourceText, derive_map_json};
use scenario_schema::{HexCoord, HexDir, HexOverride, NationId, RawMapSpec, TerrainType};

/// Derives the map of a source that the test expects to be derivable.
fn derived_map(text: &MapSourceText) -> RawMapSpec {
    let map_json = derive_map_json(&parsed(text)).expect("the small map can be derived");
    serde_json::from_slice(&map_json).expect("the derived bytes are a map specification")
}

/// Derives the map of a source that the test expects to fail.
fn derivation_error(text: &MapSourceText, fault: &str) -> MapDerivationError {
    derive_map_json(&parsed(text)).expect_err(fault)
}

/// Returns the record of one hex, which the test expects to differ from the defaults.
fn record(map: &RawMapSpec, coord: HexCoord) -> &HexOverride {
    map.hex_overrides
        .iter()
        .find(|hex| hex.coord == coord)
        .expect("the hex has a record")
}

/// Collects the hexes whose record satisfies a condition.
fn hexes_where(map: &RawMapSpec, condition: fn(&HexOverride) -> bool) -> BTreeSet<HexCoord> {
    map.hex_overrides
        .iter()
        .filter(|hex| condition(hex))
        .map(|hex| hex.coord)
        .collect()
}

/// Resolves terrain, sea zone, weather zone and owner of a hex against the map's defaults.
fn layers_at(
    map: &RawMapSpec,
    coord: HexCoord,
) -> (TerrainType, Option<String>, String, Option<NationId>) {
    let hex = map.hex_overrides.iter().find(|hex| hex.coord == coord);
    let terrain = hex
        .and_then(|hex| hex.terrain)
        .unwrap_or(map.default_terrain);
    let sea_zone = hex
        .and_then(|hex| hex.sea_zone_id.clone())
        .or_else(|| map.default_sea_zone_id.clone())
        .filter(|_| terrain.is_sea());
    let weather_zone = hex
        .and_then(|hex| hex.weather_zone_id.clone())
        .unwrap_or_else(|| map.default_weather_zone.clone());
    (
        terrain,
        sea_zone.map(|zone| zone.to_string()),
        weather_zone.to_string(),
        hex.and_then(|hex| hex.initial_owner.clone()),
    )
}

/// Checks that the map has the size that the source states.
#[test]
fn derived_map_has_the_size_of_the_source() {
    let map = derived_map(&small_source_text());
    assert_eq!((map.width, map.height), (6, 6));
}

/// Checks terrain, sea zone, weather zone and owner at hexes that differ in each of them.
#[test]
fn derived_hex_takes_its_layers_from_the_grids() {
    let map = derived_map(&small_source_text());
    let sea = |zone: &str| Some(zone.to_owned());
    let expected_layers = [
        (0, 0, TerrainType::Ocean, sea("west_sea"), "temperate", None),
        (
            4,
            3,
            TerrainType::Ocean,
            sea("east_channel"),
            "temperate",
            None,
        ),
        (5, 5, TerrainType::Ocean, sea("closed_lake"), "cold", None),
        (
            3,
            2,
            TerrainType::Mountain,
            None,
            "temperate",
            Some(major("uk")),
        ),
        (
            5,
            3,
            TerrainType::Plains,
            None,
            "cold",
            Some(minor("norway")),
        ),
    ];
    for (x, y, terrain, sea_zone, weather_zone, owner) in expected_layers {
        assert_eq!(
            layers_at(&map, HexCoord::new(x, y)),
            (terrain, sea_zone, weather_zone.to_owned(), owner),
            "hex ({x}, {y})"
        );
    }
}

/// Checks that a named site gives its hex the city name and every facility of its row.
#[test]
fn named_site_becomes_a_city_with_its_facilities() {
    let map = derived_map(&small_source_text());
    let london = record(&map, HexCoord::new(2, 2));
    assert_eq!(london.city_name.as_deref(), Some("London"));
    assert_eq!(
        (
            london.victory_points,
            london.civilian_factories,
            london.military_factories,
            london.port_level,
            london.airfield_level,
            london.depot_level,
            london.fort_level,
        ),
        (10, 3, 2, 4, 5, 0, 1)
    );
}

/// Checks that an unnamed site adds its facilities without making its hex a city.
#[test]
fn unnamed_site_adds_facilities_without_a_city_name() {
    let map = derived_map(&small_source_text());
    let airfield = record(&map, HexCoord::new(5, 4));
    assert_eq!(airfield.city_name, None);
    assert_eq!(
        (
            airfield.victory_points,
            airfield.airfield_level,
            airfield.depot_level
        ),
        (0, 2, 1)
    );
}

/// Checks that rail goes round the bay, over the mountain, by the one shortest land path.
#[test]
fn rail_line_marks_the_shortest_land_path_between_waypoints() {
    let map = derived_map(&small_source_text());
    let expected_path = [(2, 2), (3, 2), (3, 3), (2, 4)].map(|(x, y)| HexCoord::new(x, y));
    assert_eq!(hexes_where(&map, |hex| hex.rail), expected_path.into());
}

/// Checks that a road line marks road only.
#[test]
fn road_line_marks_the_path_as_road() {
    let map = derived_map(&small_source_text());
    let expected_path = [(5, 1), (5, 2), (5, 3)].map(|(x, y)| HexCoord::new(x, y));
    assert_eq!(hexes_where(&map, |hex| hex.road), expected_path.into());
}

/// Checks that depots are counted along the whole line and not anew from each waypoint.
#[test]
fn rail_line_with_a_depot_spacing_places_depots_from_its_first_hex() {
    let mut text = small_source_text();
    text.lines = "rail | island_line | 2 | 3 | 5,1 ; 5,2 ; 5,4\n".to_owned();
    let map = derived_map(&text);
    let expected_depots = [(5, 1), (5, 3)].map(|(x, y)| HexCoord::new(x, y));
    assert_eq!(
        hexes_where(&map, |hex| hex.depot_level == 3),
        expected_depots.into()
    );
}

/// Checks that a rail line without a depot spacing places no depot.
#[test]
fn rail_line_without_a_depot_spacing_places_no_depot() {
    let map = derived_map(&small_source_text());
    let only_site_depot = [HexCoord::new(5, 4)];
    assert_eq!(
        hexes_where(&map, |hex| hex.depot_level > 0),
        only_site_depot.into()
    );
}

/// Derives a rail line of the given depot level that starts on a site with a depot of its own, and
/// returns the depot level of that hex.
fn depot_level_at_shared_hex(site_level: u8, line_level: u8) -> u8 {
    let mut text = small_source_text();
    text.sites = format!("- | 5 | 4 | 0 | 0 | 0 | 0 | 0 | {site_level} | 0\n");
    text.lines = format!("rail | island_line | 2 | {line_level} | 5,4 ; 5,1\n");
    record(&derived_map(&text), HexCoord::new(5, 4)).depot_level
}

/// Checks that a line does not lower the depot of a site.
#[test]
fn site_keeps_its_depot_level_when_the_line_has_a_lower_one() {
    assert_eq!(depot_level_at_shared_hex(4, 2), 4);
}

/// Checks that a line raises the depot of a site.
#[test]
fn site_takes_the_depot_level_of_the_line_when_it_is_higher() {
    assert_eq!(depot_level_at_shared_hex(2, 4), 4);
}

/// Checks that one row of the river table marks the edge on both hexes.
#[test]
fn river_edge_is_marked_on_both_of_its_hexes() {
    let map = derived_map(&small_source_text());
    let rivers: Vec<(HexCoord, HexDir)> = map
        .hex_overrides
        .iter()
        .flat_map(|hex| hex.river_edges.iter().map(|edge| (hex.coord, *edge)))
        .collect();
    assert_eq!(rivers.len(), 2);
    assert!(rivers.contains(&(HexCoord::new(2, 1), HexDir::SE)));
    assert!(rivers.contains(&(HexCoord::new(3, 1), HexDir::NW)));
}

/// Checks that only zones whose hexes touch are adjacent: the lake touches the channel alone.
#[test]
fn sea_zones_are_adjacent_when_their_hexes_touch() {
    let map = derived_map(&small_source_text());
    let expected_adjacency = [
        ("closed_lake", vec!["east_channel"]),
        ("east_channel", vec!["closed_lake", "west_sea"]),
        ("west_sea", vec!["east_channel"]),
    ];
    for (zone, neighbours) in expected_adjacency {
        assert_eq!(
            map.sea_zones[zone].adjacent_sea_zones,
            neighbours.into_iter().map(slug).collect(),
            "{zone}"
        );
    }
}

/// Checks that the derived map carries the legend's sea-zone names.
#[test]
fn sea_zone_takes_its_name_from_the_legend() {
    let map = derived_map(&small_source_text());
    assert_eq!(map.sea_zones["west_sea"].name, "West Sea");
}

/// Checks that deriving twice gives the same bytes.
#[test]
fn same_source_gives_the_same_bytes() {
    let source = parsed(&small_source_text());
    assert_eq!(derive_map_json(&source), derive_map_json(&source));
}

/// Checks that a line cannot pass through a waypoint in the bay.
#[test]
fn waypoint_on_a_sea_hex_fails_the_derivation() {
    let mut text = small_source_text();
    text.lines = "rail | bay_line | - | - | London ; 2,3\n".to_owned();
    assert_eq!(
        derivation_error(&text, "a waypoint lies on the sea"),
        MapDerivationError::WaypointOnSea {
            line_name: "bay_line".to_owned(),
            waypoint: HexCoord::new(2, 3),
        }
    );
}

/// Checks that a line cannot cross the channel to the island.
#[test]
fn waypoints_without_a_land_path_fail_the_derivation() {
    let mut text = small_source_text();
    text.lines = "road | channel_road | - | - | London ; 2,1 ; 5,1\n".to_owned();
    assert_eq!(
        derivation_error(&text, "the island has no land path"),
        MapDerivationError::NoLandPath {
            line_name: "channel_road".to_owned(),
            from: HexCoord::new(2, 1),
            to: HexCoord::new(5, 1),
        }
    );
}

/// Adds a named place with the given real position to the small source.
fn source_with_place(name: &str, latitude: f64, longitude: f64) -> MapSourceText {
    let mut text = small_source_text();
    text.sites
        .push_str(&format!("{name} | 3 | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 0\n"));
    text.reference_places
        .push_str(&format!("{name} | {latitude} | {longitude} | uk | -\n"));
    text
}

/// Checks that a named place beyond any edge of the Europe window is refused, also where it would
/// still lie on the map, as Ponta Delgada in the American coast block would.
#[test]
fn place_outside_the_europe_window_fails_the_derivation() {
    let outside_places = [
        ("Longyearbyen", 78.22, 15.65),
        ("Tashkent", 41.30, 69.24),
        ("Khartoum", 15.60, 32.53),
        ("Boston", 42.36, -71.06),
        ("Ponta Delgada", 37.74, -25.67),
        ("Column 39", 41.05, -22.69),
        ("Column 192", 41.55, 52.04),
        ("Row 108", 29.07, 16.36),
    ];
    for (place, latitude, longitude) in outside_places {
        assert_eq!(
            derivation_error(&source_with_place(place, latitude, longitude), place),
            MapDerivationError::PlaceOutsideWindow {
                place: place.to_owned()
            }
        );
    }
}

/// Checks that the outermost columns and the last row still belong to the Europe window.
#[test]
fn place_at_the_edge_of_the_europe_window_is_accepted() {
    let edge_places = [
        ("Column 40", 41.39, -22.41),
        ("Column 191", 41.54, 51.49),
        ("Row 107", 29.46, 16.36),
    ];
    for (place, latitude, longitude) in edge_places {
        let map = derived_map(&source_with_place(place, latitude, longitude));
        let hex = record(&map, HexCoord::new(3, 1));
        assert_eq!(hex.city_name.as_deref(), Some(place));
    }
}

/// Checks that the four ports of the American coast block, which project off the map, are accepted.
#[test]
fn american_ports_are_exempt_from_the_europe_window() {
    for (port, _, _, latitude, longitude) in american_places() {
        let map = derived_map(&source_with_place(port, latitude, longitude));
        let hex = record(&map, HexCoord::new(3, 1));
        assert_eq!(hex.city_name.as_deref(), Some(port));
    }
}
