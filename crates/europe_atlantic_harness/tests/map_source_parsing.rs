//! Parsing of the map source: what the parsed source holds, and the line that a malformed source
//! is reported with (design §2.4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::small_source::{parsed, small_source_text};
use common::{major, slug};
use europe_atlantic_harness::{MapSource, MapSourceText, ReferencePlace, SourceTable};

/// One fault: what it is, the edit that makes it, and the table and line it is reported at.
type SourceFault = (&'static str, fn(&mut MapSourceText), SourceTable, usize);

/// Faults in the legend and the grids.
const GRID_FAULTS: [SourceFault; 9] = [
    (
        "unknown terrain type in the legend",
        |text| text.legend = text.legend.replace("ocean", "lava"),
        SourceTable::Legend,
        2,
    ),
    (
        "sea zone neither open nor closed",
        |text| text.legend = text.legend.replace("| closed\n", "| shut\n"),
        SourceTable::Legend,
        11,
    ),
    (
        "terrain row one character short",
        |text| text.terrain = text.terrain.replacen("~~..~.", "~~..~", 1),
        SourceTable::Terrain,
        2,
    ),
    (
        "terrain character missing from the legend",
        |text| text.terrain = text.terrain.replace('^', "?"),
        SourceTable::Terrain,
        3,
    ),
    (
        "one terrain row too few",
        |text| {
            text.terrain = text
                .terrain
                .lines()
                .take(5)
                .map(|row| format!("{row}\n"))
                .collect()
        },
        SourceTable::Terrain,
        6,
    ),
    (
        "one terrain row too many",
        |text| text.terrain.push_str("~~~~~~\n"),
        SourceTable::Terrain,
        7,
    ),
    (
        "owner character missing from the legend",
        |text| text.owners = text.owners.replace("---B-N", "---Z-N"),
        SourceTable::Owners,
        4,
    ),
    (
        "sea zone row one character long",
        |text| text.sea_zones = text.sea_zones.replace("wwweec", "wwweecc"),
        SourceTable::SeaZones,
        6,
    ),
    (
        "weather zone character missing from the legend",
        |text| text.weather_zones = text.weather_zones.replacen('t', "?", 1),
        SourceTable::WeatherZones,
        1,
    ),
];

/// Faults in the tables that place things on the grid.
const TABLE_FAULTS: [SourceFault; 11] = [
    (
        "site row with a missing field",
        |text| {
            text.sites
                .push_str("Oslo | 5 | 2 | 0 | 0 | 0 | 0 | 0 | 0\n")
        },
        SourceTable::Sites,
        3,
    ),
    (
        "site off the map",
        |text| text.sites = text.sites.replace("- | 5 | 4", "- | 6 | 4"),
        SourceTable::Sites,
        2,
    ),
    (
        "unnamed site with victory points",
        |text| text.sites = text.sites.replace("- | 5 | 4 | 0", "- | 5 | 4 | 1"),
        SourceTable::Sites,
        2,
    ),
    (
        "fault below a comment and an empty line",
        |text| {
            text.sites = format!(
                "# name | x | y\n\n{}",
                text.sites.replace("London | 2", "London | two")
            );
        },
        SourceTable::Sites,
        3,
    ),
    (
        "line of an unknown kind",
        |text| text.lines = text.lines.replace("road |", "canal |"),
        SourceTable::Lines,
        2,
    ),
    (
        "waypoint that names no site",
        |text| text.lines = text.lines.replace("London", "Atlantis"),
        SourceTable::Lines,
        1,
    ),
    (
        "waypoint off the map",
        |text| text.lines = text.lines.replace("5,1", "6,1"),
        SourceTable::Lines,
        2,
    ),
    (
        "river off the map",
        |text| text.rivers = text.rivers.replace("2 | 1", "6 | 1"),
        SourceTable::Rivers,
        1,
    ),
    (
        "depot spacing that is no number",
        |text| text.lines = text.lines.replace("bay_line | - | -", "bay_line | few | 3"),
        SourceTable::Lines,
        1,
    ),
    (
        "river in an unknown direction",
        |text| text.rivers = text.rivers.replace("se", "east"),
        SourceTable::Rivers,
        1,
    ),
    (
        "latitude that is no number",
        |text| text.reference_places = text.reference_places.replace("51.51", "north"),
        SourceTable::ReferencePlaces,
        1,
    ),
];

/// Asserts that each fault is reported at its table and line.
fn assert_faults_are_located(faults: &[SourceFault]) {
    for (fault, break_source, table, line) in faults {
        let mut text = small_source_text();
        break_source(&mut text);
        let malformed = MapSource::parse(&text).expect_err(fault);
        assert_eq!(
            (malformed.table, malformed.line),
            (*table, *line),
            "{fault}"
        );
    }
}

/// Checks the location of faults in the legend and the grids.
#[test]
fn parse_reports_the_line_of_a_fault_in_the_legend_or_a_grid() {
    assert_faults_are_located(&GRID_FAULTS);
}

/// Checks the location of faults in the other tables.
#[test]
fn parse_reports_the_line_of_a_fault_in_a_table() {
    assert_faults_are_located(&TABLE_FAULTS);
}

/// Checks that the source carries its own size.
#[test]
fn parse_reads_the_size_of_the_source() {
    let source = parsed(&small_source_text());
    assert_eq!((source.width, source.height), (6, 6));
}

/// Checks that only the waters marked as closed are closed.
#[test]
fn parse_reads_the_closed_waters() {
    let source = parsed(&small_source_text());
    assert_eq!(source.closed_waters, [slug("closed_lake")].into());
}

/// Checks the weather-zone names, which the Text check compares with the pack.
#[test]
fn parse_reads_the_weather_zone_names() {
    let source = parsed(&small_source_text());
    let expected_names = [
        (slug("cold"), "Cold Island".to_owned()),
        (slug("temperate"), "Temperate Coast".to_owned()),
    ];
    assert_eq!(source.weather_zone_names, expected_names.into());
}

/// Checks that a reference row keeps its position, owner and capital flag.
#[test]
fn parse_reads_the_reference_table() {
    let source = parsed(&small_source_text());
    let london = ReferencePlace {
        name: "London".to_owned(),
        latitude: 51.51,
        longitude: -0.13,
        owner: major("uk"),
        capital: true,
    };
    assert_eq!(source.reference_places, [london]);
}

/// Checks that comments and empty lines in a table change nothing but the line count.
#[test]
fn parse_skips_comments_and_empty_lines() {
    let mut commented_text = small_source_text();
    commented_text.reference_places = format!(
        "# name | latitude | longitude\n\n{}",
        commented_text.reference_places
    );
    assert_eq!(parsed(&commented_text), parsed(&small_source_text()));
}
