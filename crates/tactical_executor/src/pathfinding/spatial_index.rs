//! Deterministic `BTreeMap`/`BTreeSet` spatial lookup index built from `FowView` and
//! `StaticScenario` and invalidated strictly on `view.state_revision` (`design.md` §2.3.2 #1).

use std::collections::{BTreeMap, BTreeSet};

use fog_of_war::{FowView, GroundUnitLocationView};
use sim_core::{
    HexId, StaticScenario, UnitId, can_attack_or_raid, can_share_friendly_access, odd_q_neighbors,
};

/// Read-only deterministic spatial index over visible units, task forces, and spotted hostile ZOC.
#[derive(Debug, Clone)]
pub(crate) struct FowSpatialIndex {
    /// Land hexes occupied by friendly ground units granting friendly transit access to `active_power`.
    pub(crate) friendly_access_ground_hexes: BTreeSet<HexId>,
    /// Land hexes occupied by friendly-side units lacking friendly access (e.g., pre-war non-belligerents).
    pub(crate) blocked_ground_hexes: BTreeSet<HexId>,
    /// Land hexes occupied by spotted non-friendly ground units.
    pub(crate) spotted_ground_hexes: BTreeSet<HexId>,
    /// Lookup from occupied spotted land hex to spotted non-friendly ground `UnitId`.
    pub(crate) spotted_ground_by_hex: BTreeMap<HexId, UnitId>,
    /// Land hexes lying inside a spotted belligerent enemy Zone of Control for `active_power`.
    pub(crate) spotted_hostile_zoc_hexes: BTreeSet<HexId>,
    /// Sea hexes occupied by spotted non-friendly naval task forces.
    pub(crate) spotted_task_force_hexes: BTreeSet<HexId>,
}

impl FowSpatialIndex {
    /// Builds a fresh deterministic spatial index strictly from `view` and `scenario`.
    pub(crate) fn build(view: &FowView, scenario: &StaticScenario) -> Self {
        let mut friendly_access_ground_hexes = BTreeSet::new();
        let mut blocked_ground_hexes = BTreeSet::new();
        let active_power = &view.active_power;

        for unit in view.friendly_ground_units.values() {
            let GroundUnitLocationView::LandHex { coord } = unit.location else {
                continue;
            };
            let Ok(hex_id) = scenario.hex_id(coord) else {
                continue;
            };
            let shares_access =
                can_share_friendly_access(view, active_power, &unit.owner_nation).unwrap_or(false);
            if shares_access {
                friendly_access_ground_hexes.insert(hex_id);
            } else {
                blocked_ground_hexes.insert(hex_id);
            }
        }

        let mut spotted_ground_hexes = BTreeSet::new();
        let mut spotted_ground_by_hex = BTreeMap::new();
        let mut spotted_hostile_zoc_hexes = BTreeSet::new();
        let map_width = scenario.map_width();
        let map_height = scenario.map_height();

        for (unit_id, spotted_unit) in &view.spotted_ground_units {
            let Ok(enemy_hex_id) = scenario.hex_id(spotted_unit.hex) else {
                continue;
            };
            spotted_ground_hexes.insert(enemy_hex_id);
            spotted_ground_by_hex.insert(enemy_hex_id, unit_id.clone());

            let is_hostile =
                can_attack_or_raid(view, active_power, &spotted_unit.owner_nation).unwrap_or(false);
            if !is_hostile {
                continue;
            }
            let Ok(enemy_static) = scenario.static_hex(enemy_hex_id) else {
                continue;
            };
            if !enemy_static.terrain.is_land() {
                continue;
            }
            for (direction, neighbor_coord) in
                odd_q_neighbors(spotted_unit.hex, map_width, map_height)
            {
                if enemy_static.has_strait(direction) {
                    continue;
                }
                let Ok(neighbor_hex_id) = scenario.hex_id(neighbor_coord) else {
                    continue;
                };
                let Ok(neighbor_static) = scenario.static_hex(neighbor_hex_id) else {
                    continue;
                };
                if neighbor_static.terrain.is_land()
                    && !neighbor_static.has_strait(direction.opposite())
                {
                    spotted_hostile_zoc_hexes.insert(neighbor_hex_id);
                }
            }
        }

        let mut spotted_task_force_hexes = BTreeSet::new();
        for spotted_task_force in view.spotted_task_forces.values() {
            if let Ok(sea_hex_id) = scenario.hex_id(spotted_task_force.sea_hex) {
                spotted_task_force_hexes.insert(sea_hex_id);
            }
        }

        Self {
            friendly_access_ground_hexes,
            blocked_ground_hexes,
            spotted_ground_hexes,
            spotted_ground_by_hex,
            spotted_hostile_zoc_hexes,
            spotted_task_force_hexes,
        }
    }
}
