//! Spotted hostile ground units and the distance of every hex to the enemy.

use fog_of_war::{FowView, SpottedGroundUnitView};
use sim_core::HexId;

use super::hex_map::HexMap;
use super::routes::{ANY_LENGTH, RouteField};
use super::war_status::WarStatus;

/// Where the enemy is.
#[derive(Debug)]
pub(crate) struct EnemyPresence<'a> {
    /// Spotted hostile ground units in identifier order.
    spotted_units: Vec<&'a SpottedGroundUnitView>,
    /// Distances to the nearest hostile hex or spotted hostile ground unit.
    distances: RouteField,
}

impl<'a> EnemyPresence<'a> {
    /// Collects the hostile units of `view` and measures the distances to them and to hostile land.
    pub(crate) fn read(view: &'a FowView, war: &WarStatus, map: &HexMap<'_>) -> Self {
        let spotted_units: Vec<&'a SpottedGroundUnitView> = view
            .spotted_ground_units
            .values()
            .filter(|unit| war.may_attack(&unit.owner_nation))
            .collect();
        let unit_hexes = spotted_units
            .iter()
            .filter_map(|unit| map.grid().id(unit.hex));
        let enemy_hexes: Vec<HexId> = map
            .hostile_hexes()
            .iter()
            .copied()
            .chain(unit_hexes)
            .collect();
        Self {
            // Every hex may be entered, so the routes are as long as the plain hex distance.
            distances: RouteField::search(map.grid(), enemy_hexes, ANY_LENGTH, |_| true),
            spotted_units,
        }
    }

    /// Spotted hostile ground units in identifier order.
    pub(crate) fn spotted_units(&self) -> &[&'a SpottedGroundUnitView] {
        &self.spotted_units
    }

    /// Hex distance from `hex` to the nearest hostile hex or spotted hostile ground unit, across
    /// water too; `None` when there is neither on the map.
    pub(crate) fn distance_from(&self, hex: HexId) -> Option<u32> {
        self.distances.steps_from(hex)
    }
}
