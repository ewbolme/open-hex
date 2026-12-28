//! Movement-range-bounded clockwise 6-neighbor land A* and goal-centered diplomatic
//! terrain-weighted backward Dijkstra (`design.md` §2.3.2).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use fog_of_war::{FowView, GroundUnitLocationView, ValidationView};
use ground_and_supply::{move_fuel_cost, step_movement_cost_visible};
use sim_core::{
    EffectiveGroundStats, HexCoord, HexId, StaticScenario, UnitId, UnitTypeId, can_attack_or_raid,
    can_share_friendly_access, hex_distance, odd_q_neighbors,
};

use crate::{
    MAX_FORWARD_ASTAR_NODES, MAX_STRATEGIC_RADIUS_HEXES, MAX_STRATEGIC_SEARCH_NODES,
    MIN_LAND_STEP_COST,
};

use super::reconstruct_hex_path;
use super::spatial_index::FowSpatialIndex;

/// Cache key for land backward Dijkstra distance tables (`design.md` §2.3.2 #4).
pub(super) type LandBackwardCacheKey = (HexCoord, UnitTypeId, u8);

/// Bundled forward land A* context keeping helper signatures concise.
struct LandForwardSearchContext<'a> {
    /// Active side's read-only Fog-of-War view.
    view: &'a FowView,
    /// Borrowed validation view passed into `step_movement_cost_visible`.
    validation_view: &'a ValidationView<'a>,
    /// Shared immutable static scenario.
    scenario: &'a StaticScenario,
    /// Precomputed deterministic spatial lookup index.
    spatial_index: &'a FowSpatialIndex,
    /// Unit's effective ground stats at its refit tier.
    effective_stats: EffectiveGroundStats,
    /// Remaining movement points this turn.
    max_movement_points: u32,
    /// Active major power's available fuel stockpile.
    available_fuel: i64,
    /// Origin land hex identifier.
    start_hex: HexId,
    /// Origin land coordinate.
    start_coord: HexCoord,
    /// Target goal coordinate.
    goal: HexCoord,
    /// Target goal hex identifier.
    goal_hex: HexId,
}

/// Output of forward movement-range-bounded land A*.
struct LandForwardOutcome {
    /// Exact direct shortest path when `goal_hex` was settled as a legal terminal hex.
    direct_path: Option<Vec<HexCoord>>,
    /// Best settled `g_score` for each reachable hex inside the movement frontier.
    best_g: BTreeMap<HexId, u32>,
    /// Predecessor pointers for path reconstruction.
    parent: BTreeMap<HexId, HexId>,
}

/// Returns `true` iff `hex_id` satisfies the `GroundActionValidator::MoveUnit` diplomatic
/// territory access predicate for `view.active_power`.
fn is_land_territory_accessible(view: &FowView, hex_id: HexId) -> bool {
    let Some(owner_nation) = view.hex_owner(hex_id) else {
        return true;
    };
    let active_power = &view.active_power;
    can_share_friendly_access(view, active_power, owner_nation).unwrap_or(false)
        || can_attack_or_raid(view, active_power, owner_nation).unwrap_or(false)
}

/// Returns `true` iff `neighbor_hex` is a non-start, diplomatically accessible, unblocked land hex.
fn is_passable_land_neighbor(context: &LandForwardSearchContext<'_>, neighbor_hex: HexId) -> bool {
    if neighbor_hex == context.start_hex {
        return false;
    }
    let Ok(neighbor_static) = context.scenario.static_hex(neighbor_hex) else {
        return false;
    };
    neighbor_static.terrain.is_land()
        && is_land_territory_accessible(context.view, neighbor_hex)
        && !context
            .spatial_index
            .spotted_ground_hexes
            .contains(&neighbor_hex)
        && !context
            .spatial_index
            .blocked_ground_hexes
            .contains(&neighbor_hex)
}

/// Relaxes clockwise 6-neighbors around `(current_hex, current_coord)` for forward land A*.
fn expand_forward_land_neighbors(
    context: &LandForwardSearchContext<'_>,
    current_hex: HexId,
    current_coord: HexCoord,
    current_g: u32,
    best_g: &mut BTreeMap<HexId, u32>,
    parent: &mut BTreeMap<HexId, HexId>,
    open_heap: &mut BinaryHeap<Reverse<(u32, u32, HexId, u32)>>,
) {
    let map_width = context.scenario.map_width();
    let map_height = context.scenario.map_height();
    for (_, neighbor_coord) in odd_q_neighbors(current_coord, map_width, map_height) {
        let Ok(neighbor_hex) = context.scenario.hex_id(neighbor_coord) else {
            continue;
        };
        if !is_passable_land_neighbor(context, neighbor_hex) {
            continue;
        }
        let Ok(step_cost) = step_movement_cost_visible(
            context.validation_view,
            context.scenario,
            current_hex,
            neighbor_hex,
        ) else {
            continue;
        };
        let tentative_g = current_g.saturating_add(u32::from(step_cost));
        if tentative_g > context.max_movement_points {
            continue;
        }
        let tentative_movement_points = u8::try_from(tentative_g).unwrap_or(u8::MAX);
        let required_fuel = move_fuel_cost(
            context.effective_stats.fuel_use,
            tentative_movement_points,
            context.effective_stats.movement_points,
        );
        if required_fuel > context.available_fuel {
            continue;
        }
        if best_g
            .get(&neighbor_hex)
            .is_none_or(|&existing_g| tentative_g < existing_g)
        {
            best_g.insert(neighbor_hex, tentative_g);
            parent.insert(neighbor_hex, current_hex);
            let h_score = hex_distance(neighbor_coord, context.goal)
                .saturating_mul(u32::from(MIN_LAND_STEP_COST));
            let f_score = tentative_g.saturating_add(h_score);
            open_heap.push(Reverse((f_score, h_score, neighbor_hex, tentative_g)));
        }
    }
}

/// Runs movement-range-bounded clockwise 6-neighbor forward land A* up to `MAX_FORWARD_ASTAR_NODES`.
fn run_forward_land_astar(context: &LandForwardSearchContext<'_>) -> LandForwardOutcome {
    let mut best_g = BTreeMap::from([(context.start_hex, 0_u32)]);
    let mut parent = BTreeMap::new();
    let mut open_heap: BinaryHeap<Reverse<(u32, u32, HexId, u32)>> = BinaryHeap::new();

    let start_h_score = hex_distance(context.start_coord, context.goal)
        .saturating_mul(u32::from(MIN_LAND_STEP_COST));
    open_heap.push(Reverse((
        start_h_score,
        start_h_score,
        context.start_hex,
        0_u32,
    )));

    let mut expanded_nodes: usize = 0;
    while let Some(Reverse((_, _, current_hex, current_g))) = open_heap.pop() {
        if best_g.get(&current_hex).copied() != Some(current_g) {
            continue;
        }
        if current_hex == context.goal_hex
            && current_hex != context.start_hex
            && !context
                .spatial_index
                .friendly_access_ground_hexes
                .contains(&current_hex)
        {
            let direct_path =
                reconstruct_hex_path(context.start_hex, current_hex, &parent, context.scenario);
            return LandForwardOutcome {
                direct_path,
                best_g,
                parent,
            };
        }
        if expanded_nodes >= MAX_FORWARD_ASTAR_NODES {
            break;
        }
        expanded_nodes += 1;

        if current_hex != context.start_hex
            && context
                .spatial_index
                .spotted_hostile_zoc_hexes
                .contains(&current_hex)
        {
            continue;
        }
        let Ok(current_coord) = context.scenario.hex_coord(current_hex) else {
            continue;
        };
        expand_forward_land_neighbors(
            context,
            current_hex,
            current_coord,
            current_g,
            &mut best_g,
            &mut parent,
            &mut open_heap,
        );
    }

    LandForwardOutcome {
        direct_path: None,
        best_g,
        parent,
    }
}

/// Computes goal-centered diplomatic land backward Dijkstra bounded by
/// `MAX_STRATEGIC_RADIUS_HEXES` and `MAX_STRATEGIC_SEARCH_NODES` (`design.md` §2.3.2 #4).
fn compute_land_backward_dijkstra(
    view: &FowView,
    validation_view: &ValidationView<'_>,
    scenario: &StaticScenario,
    goal: HexCoord,
    goal_hex: HexId,
) -> BTreeMap<HexId, u32> {
    let mut distances = BTreeMap::from([(goal_hex, 0_u32)]);
    let mut heap: BinaryHeap<Reverse<(u32, HexId)>> =
        BinaryHeap::from([Reverse((0_u32, goal_hex))]);
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    let max_radius = u32::from(MAX_STRATEGIC_RADIUS_HEXES);
    let mut expanded_nodes: usize = 0;

    while let Some(Reverse((current_distance, current_hex))) = heap.pop() {
        if distances.get(&current_hex).copied() != Some(current_distance) {
            continue;
        }
        if expanded_nodes >= MAX_STRATEGIC_SEARCH_NODES {
            break;
        }
        expanded_nodes += 1;

        let Ok(current_coord) = scenario.hex_coord(current_hex) else {
            continue;
        };
        for (_, predecessor_coord) in odd_q_neighbors(current_coord, map_width, map_height) {
            if hex_distance(goal, predecessor_coord) > max_radius {
                continue;
            }
            let Ok(predecessor_hex) = scenario.hex_id(predecessor_coord) else {
                continue;
            };
            let Ok(predecessor_static) = scenario.static_hex(predecessor_hex) else {
                continue;
            };
            if !predecessor_static.terrain.is_land()
                || !is_land_territory_accessible(view, predecessor_hex)
            {
                continue;
            }
            let Ok(forward_cost) =
                step_movement_cost_visible(validation_view, scenario, predecessor_hex, current_hex)
            else {
                continue;
            };
            let candidate_distance = current_distance.saturating_add(u32::from(forward_cost));
            if distances
                .get(&predecessor_hex)
                .is_none_or(|&existing_distance| candidate_distance < existing_distance)
            {
                distances.insert(predecessor_hex, candidate_distance);
                heap.push(Reverse((candidate_distance, predecessor_hex)));
            }
        }
    }

    distances
}

/// Selects the best strictly progressing legal land hex inside the movement frontier using `backward_distances`.
fn select_best_land_frontier_terminal(
    scenario: &StaticScenario,
    spatial_index: &FowSpatialIndex,
    start_hex: HexId,
    start_coord: HexCoord,
    goal: HexCoord,
    best_g: &BTreeMap<HexId, u32>,
    backward_distances: &BTreeMap<HexId, u32>,
) -> Option<HexId> {
    let start_strategic = backward_distances
        .get(&start_hex)
        .copied()
        .unwrap_or(u32::MAX);
    let start_hex_distance = hex_distance(start_coord, goal);
    let start_progress = (start_strategic, start_hex_distance);

    let mut best_terminal: Option<((u32, u32, u32, HexId), HexId)> = None;
    for (&candidate_hex, &candidate_g) in best_g {
        if candidate_hex == start_hex
            || spatial_index
                .friendly_access_ground_hexes
                .contains(&candidate_hex)
        {
            continue;
        }
        let Ok(candidate_coord) = scenario.hex_coord(candidate_hex) else {
            continue;
        };
        let candidate_strategic = backward_distances
            .get(&candidate_hex)
            .copied()
            .unwrap_or(u32::MAX);
        let candidate_hex_distance = hex_distance(candidate_coord, goal);
        if (candidate_strategic, candidate_hex_distance) >= start_progress {
            continue;
        }
        let rank = (
            candidate_strategic,
            candidate_hex_distance,
            candidate_g,
            candidate_hex,
        );
        if best_terminal.is_none_or(|(best_rank, _)| rank < best_rank) {
            best_terminal = Some((rank, candidate_hex));
        }
    }

    best_terminal.map(|(_, terminal_hex)| terminal_hex)
}

/// Computes a movement-range-bounded land path using prebuilt `spatial_index` and optional cached
/// backward Dijkstra table.
pub(super) fn find_bounded_land_path_indexed(
    view: &FowView,
    scenario: &StaticScenario,
    spatial_index: &FowSpatialIndex,
    backward_cache: &mut BTreeMap<LandBackwardCacheKey, BTreeMap<HexId, u32>>,
    unit_id: &UnitId,
    goal: HexCoord,
) -> Option<Vec<HexCoord>> {
    let unit = view.friendly_ground_units.get(unit_id)?;
    let GroundUnitLocationView::LandHex { coord: start_coord } = unit.location else {
        return None;
    };
    if start_coord == goal || unit.movement_points_remaining == 0 {
        return None;
    }

    let start_hex = scenario.hex_id(start_coord).ok()?;
    let goal_hex = scenario.hex_id(goal).ok()?;
    if !scenario.static_hex(goal_hex).ok()?.terrain.is_land() {
        return None;
    }
    let effective_stats = scenario
        .effective_ground_stats(&unit.unit_type_id, unit.refit_tier)
        .ok()?;
    let available_fuel = view
        .economy
        .stockpiles
        .get(&view.active_power)
        .map(|stockpile| stockpile.fuel.get())?;

    let validation_view = ValidationView::from_fow_view(view);
    let forward_context = LandForwardSearchContext {
        view,
        validation_view: &validation_view,
        scenario,
        spatial_index,
        effective_stats,
        max_movement_points: u32::from(unit.movement_points_remaining),
        available_fuel,
        start_hex,
        start_coord,
        goal,
        goal_hex,
    };

    let outcome = run_forward_land_astar(&forward_context);
    if let Some(direct_path) = outcome.direct_path {
        return Some(direct_path);
    }

    let cache_key = (goal, unit.unit_type_id.clone(), unit.refit_tier);
    let backward_distances = backward_cache.entry(cache_key).or_insert_with(|| {
        compute_land_backward_dijkstra(view, &validation_view, scenario, goal, goal_hex)
    });

    let terminal_hex = select_best_land_frontier_terminal(
        scenario,
        spatial_index,
        start_hex,
        start_coord,
        goal,
        &outcome.best_g,
        backward_distances,
    )?;
    reconstruct_hex_path(start_hex, terminal_hex, &outcome.parent, scenario)
}
