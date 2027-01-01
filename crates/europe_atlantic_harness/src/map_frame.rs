//! The frame of the released map: its size and the columns where its parts begin and end.

use std::ops::RangeInclusive;

/// Number of columns of the map.
pub(crate) const MAP_WIDTH: u16 = 192;
/// Number of rows of the map.
pub(crate) const MAP_HEIGHT: u16 = 108;
/// Last column of the American coast block, which begins at column 0.
pub(crate) const LAST_AMERICAN_COLUMN: u16 = 35;
/// First column of the Europe window, which reaches to the east edge of the map.
pub(crate) const FIRST_EUROPE_COLUMN: u16 = 40;
/// Ocean columns between the American coast block and the Europe window.
pub(crate) const OCEAN_COLUMNS: RangeInclusive<u16> =
    LAST_AMERICAN_COLUMN + 1..=FIRST_EUROPE_COLUMN - 1;
