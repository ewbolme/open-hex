//! The `(x, y)` label under which every message names a hex.

use std::fmt::Display;

use scenario_schema::{HexCoord, HexId};

/// Writes a coordinate as `(x, y)`, the order in which the pack states it.
pub(crate) fn hex_label(coord: HexCoord) -> String {
    label(coord.x, coord.y)
}

/// Writes the coordinate of a row-major hex number on a map of `map_width` columns.
///
/// A map without columns has no coordinates; the label then gives the number itself.
pub(crate) fn hex_id_label(hex_id: HexId, map_width: u16) -> String {
    let width = u32::from(map_width);
    match (hex_id.0.checked_rem(width), hex_id.0.checked_div(width)) {
        (Some(x), Some(y)) => label(x, y),
        _ => format!("number {hex_id}"),
    }
}

/// Joins a column and a row.
fn label(x: impl Display, y: impl Display) -> String {
    format!("({x}, {y})")
}
