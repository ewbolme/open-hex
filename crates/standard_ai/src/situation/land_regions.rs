//! Connected stretches of land, which tell whether any land route joins two hexes.

use std::collections::VecDeque;

use sim_core::HexId;

use super::hex_grid::HexGrid;
use super::hex_map::HexMap;

/// Region of every hex that land routes lead over.
#[derive(Debug)]
pub(crate) struct LandRegions {
    /// Dimensions of the map.
    grid: HexGrid,
    /// First hex of the region of each hex, by hex index; `None` off the land routes.
    region_of_hex: Vec<Option<HexId>>,
}

impl LandRegions {
    /// Divides the land of `map` that the power may enter and the hostile land into regions.
    pub(crate) fn divide(map: &HexMap<'_>) -> Self {
        let grid = map.grid();
        let mut regions = Self {
            grid,
            region_of_hex: vec![None; grid.hex_count()],
        };
        for hex in grid.hexes() {
            if map.is_on_land_routes(hex) && regions.region(hex).is_none() {
                regions.fill(map, hex);
            }
        }
        regions
    }

    /// Gives every hex that is connected with `first_hex` the region named after it.
    fn fill(&mut self, map: &HexMap<'_>, first_hex: HexId) {
        let mut frontier = VecDeque::from([first_hex]);
        self.assign(first_hex, first_hex);
        while let Some(hex) = frontier.pop_front() {
            for neighbor in self.grid.neighbors(hex) {
                if map.is_on_land_routes(neighbor) && self.region(neighbor).is_none() {
                    self.assign(neighbor, first_hex);
                    frontier.push_back(neighbor);
                }
            }
        }
    }

    /// Records the region of `hex`.
    fn assign(&mut self, hex: HexId, region: HexId) {
        if let Some(entry) = self.region_of_hex.get_mut(HexGrid::index(hex)) {
            *entry = Some(region);
        }
    }

    /// Looks up the region of `hex`.
    fn region(&self, hex: HexId) -> Option<HexId> {
        self.region_of_hex
            .get(HexGrid::index(hex))
            .copied()
            .flatten()
    }

    /// Tells whether a land route of any length leads from `start` to `goal`. A unit may leave a hex
    /// that it could not enter, so for such a start the regions around it count.
    pub(crate) fn has_land_route(&self, start: HexId, goal: HexId) -> bool {
        let Some(goal_region) = self.region(goal) else {
            return false;
        };
        match self.region(start) {
            Some(start_region) => start_region == goal_region,
            None => self
                .grid
                .neighbors(start)
                .any(|neighbor| self.region(neighbor) == Some(goal_region)),
        }
    }
}
