//! Movement-range-bounded clockwise 6-neighbor land and sea A* pathfinding, deterministic
//! `FowView` spatial indexing, and per-`state_revision` cached backward Dijkstra guidance
//! (`design.md` §2.3.2).

mod land;
mod sea;
mod spatial_index;

use std::collections::BTreeMap;

use fog_of_war::FowView;
use sim_core::{HexCoord, HexId, SeaZoneId, StaticScenario, TaskForceId, UnitId};

use self::land::{LandBackwardCacheKey, find_bounded_land_path_indexed};
use self::sea::{
    SeaBackwardCacheKey, find_bounded_sea_path_indexed, find_convoy_approach_path_indexed,
};
pub(crate) use self::spatial_index::FowSpatialIndex;

/// Goal termination semantics for bounded naval pathfinding (`design.md` §2.2.3, §2.3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeaGoalMode {
    /// Terminate strictly on `goal` (used by `PatrolOrMove` and on-route `ConvoyMission`).
    ExactHex,
    /// Terminate on any legal sea hex adjacent to `goal` (`hex_distance(hex, goal) == 1`).
    AdjacentSeaHex,
}

/// Session-scoped deterministic pathfinding cache owned by `DeterministicTacticalExecutor` and
/// invalidated strictly whenever `view.state_revision` changes (`design.md` §2.3.2 #1, #4).
#[derive(Debug, Default)]
pub(crate) struct PathfindingCache {
    /// Revision stamp of `spatial_index` and both backward Dijkstra caches.
    state_revision: Option<u32>,
    /// Cached deterministic spatial lookup index over `FowView`.
    spatial_index: Option<FowSpatialIndex>,
    /// Cached land backward Dijkstra tables keyed by `(goal, unit_type_id, refit_tier)`.
    land_backward_cache: BTreeMap<LandBackwardCacheKey, BTreeMap<HexId, u32>>,
    /// Cached sea backward Dijkstra tables keyed by `(goal, is_adjacent_mode)`.
    sea_backward_cache: BTreeMap<SeaBackwardCacheKey, BTreeMap<HexId, u32>>,
}

impl PathfindingCache {
    /// Ensures the cached spatial index and backward Dijkstra tables match `view.state_revision`,
    /// rebuilding the spatial index and clearing backward tables on any revision change.
    pub(crate) fn ensure_fresh(&mut self, view: &FowView, scenario: &StaticScenario) {
        if self.state_revision != Some(view.state_revision) || self.spatial_index.is_none() {
            self.spatial_index = Some(FowSpatialIndex::build(view, scenario));
            self.land_backward_cache.clear();
            self.sea_backward_cache.clear();
            self.state_revision = Some(view.state_revision);
        }
    }

    /// Borrows the current revision-synced [`FowSpatialIndex`], rebuilding it first if stale.
    pub(crate) fn spatial_index(
        &mut self,
        view: &FowView,
        scenario: &StaticScenario,
    ) -> &FowSpatialIndex {
        self.ensure_fresh(view, scenario);
        self.spatial_index
            .get_or_insert_with(|| FowSpatialIndex::build(view, scenario))
    }

    /// Computes a movement-range-bounded land path reusing the per-`state_revision` cache.
    pub(crate) fn find_bounded_land_path(
        &mut self,
        view: &FowView,
        scenario: &StaticScenario,
        unit_id: &UnitId,
        goal: HexCoord,
    ) -> Option<Vec<HexCoord>> {
        self.ensure_fresh(view, scenario);
        let spatial_index = self.spatial_index.as_ref()?;
        find_bounded_land_path_indexed(
            view,
            scenario,
            spatial_index,
            &mut self.land_backward_cache,
            unit_id,
            goal,
        )
    }

    /// Computes a movement-range-bounded sea path reusing the per-`state_revision` cache.
    pub(crate) fn find_bounded_sea_path(
        &mut self,
        view: &FowView,
        scenario: &StaticScenario,
        task_force_id: &TaskForceId,
        goal: HexCoord,
        mode: SeaGoalMode,
    ) -> Option<Vec<HexCoord>> {
        self.ensure_fresh(view, scenario);
        let spatial_index = self.spatial_index.as_ref()?;
        find_bounded_sea_path_indexed(
            view,
            scenario,
            spatial_index,
            &mut self.sea_backward_cache,
            task_force_id,
            goal,
            mode,
        )
    }

    /// Computes a Phase B `ConvoyMission` (`Raid`/`Escort`) frontier-first approach path.
    pub(crate) fn find_convoy_approach_path(
        &mut self,
        view: &FowView,
        scenario: &StaticScenario,
        task_force_id: &TaskForceId,
        route_zones: &[SeaZoneId],
    ) -> Option<Vec<HexCoord>> {
        self.ensure_fresh(view, scenario);
        let spatial_index = self.spatial_index.as_ref()?;
        find_convoy_approach_path_indexed(
            view,
            scenario,
            spatial_index,
            &mut self.sea_backward_cache,
            task_force_id,
            route_zones,
        )
    }
}

/// Reconstructs a forward movement step path `[next_hex, ..., terminal_hex]` excluding `start_hex`.
pub(super) fn reconstruct_hex_path(
    start_hex: HexId,
    terminal_hex: HexId,
    parent_map: &BTreeMap<HexId, HexId>,
    scenario: &StaticScenario,
) -> Option<Vec<HexCoord>> {
    if start_hex == terminal_hex {
        return None;
    }
    let mut reversed_coords = Vec::new();
    let mut cursor = terminal_hex;
    let max_steps = parent_map.len().saturating_add(1);
    let mut step_count = 0_usize;

    while cursor != start_hex {
        if step_count >= max_steps {
            return None;
        }
        reversed_coords.push(scenario.hex_coord(cursor).ok()?);
        cursor = *parent_map.get(&cursor)?;
        step_count += 1;
    }

    reversed_coords.reverse();
    if reversed_coords.is_empty() {
        None
    } else {
        Some(reversed_coords)
    }
}

/// Computes a deterministic movement-range-bounded land path excluding `start_hex`, or `None`
/// when `unit_id` is already at `goal` or cannot make strict progress under `view`.
pub fn find_bounded_land_path(
    view: &FowView,
    scenario: &StaticScenario,
    unit_id: &UnitId,
    goal: HexCoord,
) -> Option<Vec<HexCoord>> {
    let spatial_index = FowSpatialIndex::build(view, scenario);
    let mut backward_cache = BTreeMap::new();
    find_bounded_land_path_indexed(
        view,
        scenario,
        &spatial_index,
        &mut backward_cache,
        unit_id,
        goal,
    )
}

/// Computes a deterministic movement-range-bounded sea path excluding `start_hex`, or `None`
/// when `task_force_id` already satisfies `(goal, mode)` or cannot make strict progress under `view`.
pub fn find_bounded_sea_path(
    view: &FowView,
    scenario: &StaticScenario,
    task_force_id: &TaskForceId,
    goal: HexCoord,
    mode: SeaGoalMode,
) -> Option<Vec<HexCoord>> {
    let spatial_index = FowSpatialIndex::build(view, scenario);
    let mut backward_cache = BTreeMap::new();
    find_bounded_sea_path_indexed(
        view,
        scenario,
        &spatial_index,
        &mut backward_cache,
        task_force_id,
        goal,
        mode,
    )
}
