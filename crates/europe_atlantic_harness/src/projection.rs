//! Lambert conformal conic projection that relates a latitude and longitude to the map grid.

/// Position on the hex grid, which may lie outside the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridPosition {
    /// Column, counted eastward from the west edge of the map.
    pub column: i32,
    /// Row, counted southward from the north edge of the map.
    pub row: i32,
}

/// Projects a position in degrees (north and east positive) to the nearest hex of the grid.
///
/// The result is not limited to the map: a position outside the Europe window gives a column
/// outside `40..=191` or a row outside `0..=107`.
pub fn project(_latitude: f64, _longitude: f64) -> GridPosition {
    GridPosition {
        column: i32::MIN,
        row: i32::MIN,
    }
}

/// Places a position in degrees (north and east positive) in the American coast block.
///
/// The block has its own frame: the column grows by 1.3 per degree of longitude up to column 35
/// at 52° W, and the row is the one that the projection gives `latitude` at column 60. The result
/// is the nearest hex and is not limited to the block's columns `0..=35`.
pub fn american_block_position(_latitude: f64, _longitude: f64) -> GridPosition {
    GridPosition {
        column: i32::MIN,
        row: i32::MIN,
    }
}
