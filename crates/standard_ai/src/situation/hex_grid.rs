//! Conversion between coordinates and dense hex identifiers, and the neighbours of a hex.

use sim_core::{HexCoord, HexId, StaticScenario, odd_q_neighbors};

/// Dimensions of the map. Every hex of it has an identifier below [`HexGrid::hex_count`], so facts
/// about all hexes fit in a plain vector indexed by [`HexGrid::index`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct HexGrid {
    /// Columns of the map.
    width: u16,
    /// Rows of the map.
    height: u16,
}

impl HexGrid {
    /// Reads the dimensions of the map of `scenario`.
    pub(crate) fn new(scenario: &StaticScenario) -> Self {
        Self {
            width: scenario.map_width(),
            height: scenario.map_height(),
        }
    }

    /// Number of hexes of the map.
    pub(crate) fn hex_count(self) -> usize {
        usize::from(self.width) * usize::from(self.height)
    }

    /// All hexes of the map in ascending order.
    pub(crate) fn hexes(self) -> impl Iterator<Item = HexId> {
        (0..u32::from(self.width) * u32::from(self.height)).map(HexId)
    }

    /// Position of `hex` in a vector with one entry per hex.
    pub(crate) fn index(hex: HexId) -> usize {
        hex.0 as usize
    }

    /// Identifier of the hex at `coord`, or `None` outside the map.
    pub(crate) fn id(self, coord: HexCoord) -> Option<HexId> {
        coord.checked_to_hex_id(self.width, self.height)
    }

    /// Coordinate of `hex`, which must be a hex of the map.
    pub(crate) fn coord(self, hex: HexId) -> HexCoord {
        let width = u32::from(self.width).max(1);
        // Both parts fit for a hex of the map, whose dimensions are 16-bit numbers.
        HexCoord::new((hex.0 % width) as u16, (hex.0 / width) as u16)
    }

    /// Neighbours of `hex` on the map, clockwise from the north.
    pub(crate) fn neighbors(self, hex: HexId) -> impl Iterator<Item = HexId> {
        odd_q_neighbors(self.coord(hex), self.width, self.height)
            .filter_map(move |(_, coord)| self.id(coord))
    }
}
