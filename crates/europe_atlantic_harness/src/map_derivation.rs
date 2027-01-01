//! Derivation of `data/map.json` from a parsed map source.

mod europe_window;
mod hex_records;
mod land_path;
mod map_defaults;
mod map_json;
mod sea_zone_graph;

use scenario_schema::{HexCoord, RawMapSpec};

use self::hex_records::HexRecords;
use self::map_defaults::MapDefaults;
use crate::hex_label::hex_label;
use crate::map_source::MapSource;

/// A sound map source describes a map that cannot be derived.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MapDerivationError {
    /// A waypoint of a line lies on a sea hex.
    #[error("line {line_name}: waypoint {} lies on a sea hex; move the waypoint onto land or correct the terrain grid", hex_label(*waypoint))]
    WaypointOnSea {
        /// Name of the rail or road line.
        line_name: String,
        /// Hex of the waypoint.
        waypoint: HexCoord,
    },
    /// No land path joins two consecutive waypoints of a line.
    #[error("line {line_name}: no land path from {} to {}; add a waypoint on land between them or correct the terrain grid", hex_label(*from), hex_label(*to))]
    NoLandPath {
        /// Name of the rail or road line.
        line_name: String,
        /// First of the two waypoints.
        from: HexCoord,
        /// Second of the two waypoints.
        to: HexCoord,
    },
    /// A named place other than the four ports of the American coast block projects outside the Europe window.
    #[error(
        "{place} projects outside the Europe window; correct its latitude and longitude in the reference places table"
    )]
    PlaceOutsideWindow {
        /// Name of the place.
        place: String,
    },
    /// The source has no hex, so there is no map to derive.
    ///
    /// This is a defensive branch: [`MapSource::parse`] already refuses a map without a column or
    /// a row, so a caller never receives it.
    #[error(
        "the map source has no hex; state a width and height of at least 1 in the legend's size row"
    )]
    EmptyMap,
    /// The derived map could not be turned into JSON.
    #[error("cannot write the derived map as JSON: {reason}")]
    NotSerializable {
        /// What the JSON library reported.
        reason: String,
    },
}

/// Derives the bytes of `data/map.json`, in the format of `scenario_schema::RawMapSpec`.
///
/// The same source always gives the same bytes. The most frequent terrain, sea zone and weather
/// zone become the file's defaults.
///
/// # Errors
///
/// Returns [`MapDerivationError`] when a line cannot be drawn on land or a named place projects
/// outside the Europe window (columns `40..=191`, rows `0..=107`, whatever the source's size).
pub fn derive_map_json(source: &MapSource) -> Result<Vec<u8>, MapDerivationError> {
    europe_window::check_reference_places(&source.reference_places)?;
    let defaults = MapDefaults::most_frequent(source)?;
    let mut records = HexRecords::from_layers(source, &defaults);
    records.add_sites(&source.sites);
    for line in &source.lines {
        records.add_line(line.kind, &land_path::line_hexes(source, line)?);
    }
    records.add_rivers(&source.river_edges);
    map_json::write_map(&RawMapSpec {
        width: source.width,
        height: source.height,
        default_terrain: defaults.terrain,
        default_weather_zone: defaults.weather_zone,
        default_sea_zone_id: defaults.sea_zone,
        sea_zones: sea_zone_graph::sea_zone_definitions(source),
        hex_overrides: records.into_overrides(),
    })
}
