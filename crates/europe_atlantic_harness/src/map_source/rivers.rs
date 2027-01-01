//! The river table: edges between two hexes that a river runs along.

use scenario_schema::{HexCoord, HexDir};

use super::grids::HexGrid;
use super::table_rows::{TableRow, table_rows};
use super::{MalformedSource, SourceTable};

/// One river edge, seen from both of its hexes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RiverEdge {
    /// Hex that the source row names.
    pub(crate) hex: HexCoord,
    /// Direction of the edge from `hex`.
    pub(crate) direction: HexDir,
    /// Hex on the other side of the edge.
    pub(crate) opposite_hex: HexCoord,
}

/// Parses the river table and refuses an edge that does not lie between two land hexes.
pub(super) fn parse_rivers(
    text: &str,
    grid: HexGrid<'_>,
) -> Result<Vec<RiverEdge>, MalformedSource> {
    table_rows(SourceTable::Rivers, text)
        .map(|row| parse_river_edge(&row, grid))
        .collect()
}

/// Parses one row of the river table.
fn parse_river_edge(row: &TableRow<'_>, grid: HexGrid<'_>) -> Result<RiverEdge, MalformedSource> {
    let [x, y, direction_name] = row.exact_fields("x | y | direction")?;
    let hex = row.coordinate(grid.size, x, y)?;
    // The schema states the spelling of a direction only through its deserialization.
    let direction: HexDir = serde_json::from_value(direction_name.into()).map_err(|_| {
        row.malformed(format!(
            "unknown direction {direction_name:?}; use n, ne, se, s, sw or nw"
        ))
    })?;
    let opposite_hex = direction
        .neighbor(hex, grid.size.width, grid.size.height)
        .ok_or_else(|| row.malformed("the river edge lies on the border of the map"))?;
    for bank in [hex, opposite_hex] {
        row.require_land(grid, bank, "each side of a river edge")?;
    }
    Ok(RiverEdge {
        hex,
        direction,
        opposite_hex,
    })
}
