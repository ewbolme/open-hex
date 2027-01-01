//! The pack's map with every hex resolved once, and the searches that several checks run on it.

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{HexCoord, HexDef, MapBundle, SeaZoneId, odd_q_neighbors};

/// Every hex of a map, resolved once so that a check can visit the whole map quickly.
pub(super) struct MapGrid {
    /// Map width in columns.
    width: u16,
    /// Map height in rows.
    height: u16,
    /// Hexes in row-major order.
    hexes: Vec<HexDef>,
}

impl MapGrid {
    /// Resolves every hex of `map`.
    pub(super) fn new(map: &MapBundle) -> Self {
        Self {
            width: map.width,
            height: map.height,
            hexes: coordinates(map.width, map.height)
                .filter_map(|coord| map.hex_at(coord))
                .collect(),
        }
    }

    /// Lists every hex in row-major order.
    pub(super) fn hexes(&self) -> impl Iterator<Item = (HexCoord, &HexDef)> {
        coordinates(self.width, self.height).zip(&self.hexes)
    }

    /// Returns the hex at `coord`, or `None` off the map.
    pub(super) fn hex(&self, coord: HexCoord) -> Option<&HexDef> {
        let hex_id = coord.checked_to_hex_id(self.width, self.height)?;
        self.hexes.get(usize::try_from(hex_id.0).ok()?)
    }

    /// Lists the neighbours of `coord` that are on the map.
    pub(super) fn neighbours(&self, coord: HexCoord) -> impl Iterator<Item = (HexCoord, &HexDef)> {
        odd_q_neighbors(coord, self.width, self.height)
            .filter_map(|(_, neighbour)| Some((neighbour, self.hex(neighbour)?)))
    }

    /// Finds the first hex whose city is called `name`.
    pub(super) fn city(&self, name: &str) -> Option<(HexCoord, &HexDef)> {
        self.hexes()
            .find(|(_, hex)| hex.city_name.as_deref() == Some(name))
    }

    /// Returns every hex joined to one of `starts` by a path of passable hexes, the passable
    /// starts included.
    pub(super) fn connected_from(
        &self,
        starts: impl IntoIterator<Item = HexCoord>,
        is_passable: impl Fn(HexCoord, &HexDef) -> bool,
    ) -> BTreeSet<HexCoord> {
        let mut frontier: Vec<HexCoord> = starts
            .into_iter()
            .filter(|&start| self.hex(start).is_some_and(|hex| is_passable(start, hex)))
            .collect();
        let mut reached = BTreeSet::new();
        while let Some(coord) = frontier.pop() {
            if reached.insert(coord) {
                let next_hexes = self.neighbours(coord).filter(|(neighbour, hex)| {
                    !reached.contains(neighbour) && is_passable(*neighbour, hex)
                });
                frontier.extend(next_hexes.map(|(neighbour, _)| neighbour));
            }
        }
        reached
    }

    /// Returns the sea zones that each sea zone really touches, whatever the pack declares.
    pub(super) fn touching_sea_zones(&self) -> BTreeMap<&SeaZoneId, BTreeSet<&SeaZoneId>> {
        let mut touching_zones: BTreeMap<&SeaZoneId, BTreeSet<&SeaZoneId>> = BTreeMap::new();
        for (coord, hex) in self.hexes() {
            let Some(zone) = &hex.sea_zone_id else {
                continue;
            };
            for (_, neighbour) in self.neighbours(coord) {
                if let Some(other_zone) = &neighbour.sea_zone_id
                    && other_zone != zone
                {
                    touching_zones.entry(zone).or_default().insert(other_zone);
                }
            }
        }
        touching_zones
    }
}

/// Lists the coordinates of a map in row-major order.
fn coordinates(width: u16, height: u16) -> impl Iterator<Item = HexCoord> {
    (0..height).flat_map(move |y| (0..width).map(move |x| HexCoord::new(x, y)))
}

/// Writes a coordinate as the item of a fault.
pub(super) fn hex_label(coord: HexCoord) -> String {
    format!("({}, {})", coord.x, coord.y)
}

/// Writes " at" and the city of a hex for a reason, or nothing when the hex has no city.
pub(super) fn city_suffix(hex: &HexDef) -> String {
    hex.city_name
        .as_ref()
        .map_or_else(String::new, |name| format!(" at {name}"))
}
