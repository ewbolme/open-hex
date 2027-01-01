//! Derivation of `data/map.json` from a parsed map source.

use scenario_schema::HexCoord;

use crate::map_source::MapSource;

/// A sound map source describes a map that cannot be derived.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MapDerivationError {
    /// A waypoint of a line lies on a sea hex.
    #[error("line {line_name}: waypoint ({}, {}) lies on a sea hex", waypoint.x, waypoint.y)]
    WaypointOnSea {
        /// Name of the rail or road line.
        line_name: String,
        /// Hex of the waypoint.
        waypoint: HexCoord,
    },
    /// No land path joins two consecutive waypoints of a line.
    #[error("line {line_name}: no land path from ({}, {}) to ({}, {})", from.x, from.y, to.x, to.y)]
    NoLandPath {
        /// Name of the rail or road line.
        line_name: String,
        /// First of the two waypoints.
        from: HexCoord,
        /// Second of the two waypoints.
        to: HexCoord,
    },
    /// A named place other than the four ports of the American coast block projects outside the Europe window.
    #[error("{place} projects outside the Europe window")]
    PlaceOutsideWindow {
        /// Name of the place.
        place: String,
    },
}

/// Derives the bytes of `data/map.json`, in the format of `scenario_schema::RawMapSpec`.
///
/// The same source always gives the same bytes. Which terrain and zones become the file's
/// defaults is the derivation's choice.
///
/// # Errors
///
/// Returns [`MapDerivationError`] when a line cannot be drawn on land or a named place projects
/// outside the Europe window (columns `40..=191`, rows `0..=107`, whatever the source's size).
pub fn derive_map_json(_source: &MapSource) -> Result<Vec<u8>, MapDerivationError> {
    Ok(Vec::new())
}
