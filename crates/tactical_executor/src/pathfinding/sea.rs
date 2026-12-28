//! Movement-range-bounded clockwise 6-neighbor sea A*, goal-centered sea backward Dijkstra
//! (`ExactHex` and `AdjacentSeaHex`), and convoy route frontier-first approach
//! (`design.md` §2.3.2, §2.3.3 Phase B).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use fog_of_war::FowView;
use sim_core::{
    HexCoord, HexId, SeaZoneId, StaticScenario, TaskForceId, hex_distance, odd_q_neighbors,
};

use crate::{MAX_FORWARD_ASTAR_NODES, MAX_STRATEGIC_RADIUS_HEXES, MAX_STRATEGIC_SEARCH_NODES};

use super::spatial_index::FowSpatialIndex;
use super::{SeaGoalMode, reconstruct_hex_path};

/// Cache key for sea backward Dijkstra distance tables (`(goal, is_adjacent_mode)`).
pub(super) type SeaBackwardCacheKey = (HexCoord, bool);

/// Min-heap frontier storing `(distance, hex_id)` pairs for sea Dijkstra searches.
type SeaDistanceHeap = BinaryHeap<Reverse<(u32, HexId)>>;

/// Bundled forward sea A* search inputs keeping helper signatures concise.
struct SeaForwardSearchContext<'a> {
    /// Shared immutable static scenario.
    scenario: &'a StaticScenario,
    /// Precomputed deterministic spatial lookup index.
    spatial_index: &'a FowSpatialIndex,
    /// Remaining naval movement points this turn.
    max_movement_points: u32,
    /// Origin sea hex identifier.
    start_hex: HexId,
    /// Origin sea coordinate.
    start_coord: HexCoord,
    /// Target goal coordinate (sea hex in `ExactHex`, or land/sea hex in `AdjacentSeaHex`).
    goal: HexCoord,
    /// Target goal hex identifier.
    goal_hex: HexId,
    /// Exact or adjacent-sea termination mode.
    mode: SeaGoalMode,
}

/// Output of forward movement-range-bounded sea A*.
struct SeaForwardOutcome {
    /// Exact shortest path when a legal terminal hex satisfying `(goal, mode)` was reached.
    direct_path: Option<Vec<HexCoord>>,
    /// Best settled `g_score` for each reachable sea hex inside the movement frontier.
    best_g: BTreeMap<HexId, u32>,
    /// Predecessor pointers for path reconstruction.
    parent: BTreeMap<HexId, HexId>,
}

/// Returns the admissible sea A* heuristic for `(coord, goal, mode)`.
fn sea_heuristic(coord: HexCoord, goal: HexCoord, mode: SeaGoalMode) -> u32 {
    match mode {
        SeaGoalMode::ExactHex => hex_distance(coord, goal),
        SeaGoalMode::AdjacentSeaHex => hex_distance(coord, goal).saturating_sub(1),
    }
}

/// Returns `true` iff non-start reachable sea hex `(hex_id, coord)` satisfies `(goal, mode)`.
fn is_sea_goal_satisfied(
    hex_id: HexId,
    coord: HexCoord,
    goal: HexCoord,
    goal_hex: HexId,
    mode: SeaGoalMode,
) -> bool {
    match mode {
        SeaGoalMode::ExactHex => hex_id == goal_hex,
        SeaGoalMode::AdjacentSeaHex => hex_distance(coord, goal) == 1,
    }
}

/// Returns `true` iff `hex_id` is an in-bounds sea hex without a spotted non-friendly task force.
fn is_traversable_sea_hex(
    scenario: &StaticScenario,
    spatial_index: &FowSpatialIndex,
    hex_id: HexId,
) -> bool {
    scenario
        .static_hex(hex_id)
        .is_ok_and(|static_hex| static_hex.terrain.is_sea())
        && !spatial_index.spotted_task_force_hexes.contains(&hex_id)
}

/// Relaxes clockwise 6-neighbors around `(current_hex, current_coord)` for forward sea A*.
fn expand_forward_sea_neighbors(
    context: &SeaForwardSearchContext<'_>,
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
        if neighbor_hex == context.start_hex
            || !is_traversable_sea_hex(context.scenario, context.spatial_index, neighbor_hex)
        {
            continue;
        }
        let tentative_g = current_g.saturating_add(1);
        if tentative_g > context.max_movement_points {
            continue;
        }
        if best_g
            .get(&neighbor_hex)
            .is_none_or(|&existing_g| tentative_g < existing_g)
        {
            best_g.insert(neighbor_hex, tentative_g);
            parent.insert(neighbor_hex, current_hex);
            let h_score = sea_heuristic(neighbor_coord, context.goal, context.mode);
            let f_score = tentative_g.saturating_add(h_score);
            open_heap.push(Reverse((f_score, h_score, neighbor_hex, tentative_g)));
        }
    }
}

/// Runs movement-range-bounded clockwise 6-neighbor forward sea A* excluding spotted non-friendly
/// task forces on every step.
fn run_forward_sea_astar(context: &SeaForwardSearchContext<'_>) -> SeaForwardOutcome {
    let mut best_g = BTreeMap::from([(context.start_hex, 0_u32)]);
    let mut parent = BTreeMap::new();
    let mut open_heap: BinaryHeap<Reverse<(u32, u32, HexId, u32)>> = BinaryHeap::new();

    let start_h_score = sea_heuristic(context.start_coord, context.goal, context.mode);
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
        let Ok(current_coord) = context.scenario.hex_coord(current_hex) else {
            continue;
        };
        if current_hex != context.start_hex
            && is_sea_goal_satisfied(
                current_hex,
                current_coord,
                context.goal,
                context.goal_hex,
                context.mode,
            )
        {
            let direct_path =
                reconstruct_hex_path(context.start_hex, current_hex, &parent, context.scenario);
            return SeaForwardOutcome {
                direct_path,
                best_g,
                parent,
            };
        }
        if expanded_nodes >= MAX_FORWARD_ASTAR_NODES {
            break;
        }
        expanded_nodes += 1;

        expand_forward_sea_neighbors(
            context,
            current_hex,
            current_coord,
            current_g,
            &mut best_g,
            &mut parent,
            &mut open_heap,
        );
    }

    SeaForwardOutcome {
        direct_path: None,
        best_g,
        parent,
    }
}

/// Seeds initial goal vertices for goal-centered sea backward Dijkstra in ascending `HexId` order.
fn seed_sea_backward_frontier(
    scenario: &StaticScenario,
    spatial_index: &FowSpatialIndex,
    goal: HexCoord,
    goal_hex: HexId,
    mode: SeaGoalMode,
) -> (BTreeMap<HexId, u32>, SeaDistanceHeap) {
    let mut distances = BTreeMap::new();
    let mut heap = SeaDistanceHeap::new();

    match mode {
        SeaGoalMode::ExactHex => {
            if scenario
                .static_hex(goal_hex)
                .is_ok_and(|static_hex| static_hex.terrain.is_sea())
            {
                distances.insert(goal_hex, 0_u32);
                heap.push(Reverse((0_u32, goal_hex)));
            }
        }
        SeaGoalMode::AdjacentSeaHex => {
            let mut seed_hexes: Vec<HexId> =
                odd_q_neighbors(goal, scenario.map_width(), scenario.map_height())
                    .filter_map(|(_, neighbor_coord)| {
                        let neighbor_hex = scenario.hex_id(neighbor_coord).ok()?;
                        is_traversable_sea_hex(scenario, spatial_index, neighbor_hex)
                            .then_some(neighbor_hex)
                    })
                    .collect();
            seed_hexes.sort();
            for seed_hex in seed_hexes {
                distances.insert(seed_hex, 0_u32);
                heap.push(Reverse((0_u32, seed_hex)));
            }
        }
    }

    (distances, heap)
}

/// Computes goal-centered sea backward Dijkstra bounded by `MAX_STRATEGIC_RADIUS_HEXES` and
/// `MAX_STRATEGIC_SEARCH_NODES`, excluding spotted non-friendly task forces on every step.
fn compute_sea_backward_dijkstra(
    scenario: &StaticScenario,
    spatial_index: &FowSpatialIndex,
    goal: HexCoord,
    goal_hex: HexId,
    mode: SeaGoalMode,
) -> BTreeMap<HexId, u32> {
    let (mut distances, mut heap) =
        seed_sea_backward_frontier(scenario, spatial_index, goal, goal_hex, mode);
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
            if !is_traversable_sea_hex(scenario, spatial_index, predecessor_hex) {
                continue;
            }
            let candidate_distance = current_distance.saturating_add(1);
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

/// Selects the best strictly progressing sea hex inside the movement frontier using `backward_distances`.
fn select_best_sea_frontier_terminal(
    scenario: &StaticScenario,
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
        if candidate_hex == start_hex {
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

/// Computes a movement-range-bounded sea path using prebuilt `spatial_index` and optional cached
/// backward Dijkstra table.
pub(super) fn find_bounded_sea_path_indexed(
    view: &FowView,
    scenario: &StaticScenario,
    spatial_index: &FowSpatialIndex,
    backward_cache: &mut BTreeMap<SeaBackwardCacheKey, BTreeMap<HexId, u32>>,
    task_force_id: &TaskForceId,
    goal: HexCoord,
    mode: SeaGoalMode,
) -> Option<Vec<HexCoord>> {
    let task_force = view.friendly_task_forces.get(task_force_id)?;
    let start_coord = task_force.sea_hex;
    let start_hex = scenario.hex_id(start_coord).ok()?;
    let goal_hex = scenario.hex_id(goal).ok()?;

    if !scenario.static_hex(start_hex).ok()?.terrain.is_sea() {
        return None;
    }
    match mode {
        SeaGoalMode::ExactHex => {
            if !scenario.static_hex(goal_hex).ok()?.terrain.is_sea() || start_coord == goal {
                return None;
            }
        }
        SeaGoalMode::AdjacentSeaHex => {
            if hex_distance(start_coord, goal) == 1 {
                return None;
            }
        }
    }
    if task_force.movement_points_remaining == 0 {
        return None;
    }

    let forward_context = SeaForwardSearchContext {
        scenario,
        spatial_index,
        max_movement_points: u32::from(task_force.movement_points_remaining),
        start_hex,
        start_coord,
        goal,
        goal_hex,
        mode,
    };
    let outcome = run_forward_sea_astar(&forward_context);
    if let Some(direct_path) = outcome.direct_path {
        return Some(direct_path);
    }

    let cache_key = (goal, matches!(mode, SeaGoalMode::AdjacentSeaHex));
    let backward_distances = backward_cache.entry(cache_key).or_insert_with(|| {
        compute_sea_backward_dijkstra(scenario, spatial_index, goal, goal_hex, mode)
    });

    let terminal_hex = select_best_sea_frontier_terminal(
        scenario,
        start_hex,
        start_coord,
        goal,
        &outcome.best_g,
        backward_distances,
    )?;
    reconstruct_hex_path(start_hex, terminal_hex, &outcome.parent, scenario)
}

/// Returns `true` iff `hex_id` is a sea hex belonging to one of `route_zones`.
fn is_hex_in_convoy_zones(
    scenario: &StaticScenario,
    hex_id: HexId,
    route_zones: &[SeaZoneId],
) -> bool {
    scenario.static_hex(hex_id).is_ok_and(|static_hex| {
        static_hex.terrain.is_sea()
            && static_hex
                .sea_zone
                .and_then(|slot| scenario.sea_zone_for_slot(slot).ok())
                .is_some_and(|zone_id| route_zones.contains(zone_id))
    })
}

/// Runs bounded sea frontier Dijkstra from `start_hex` up to `max_movement_points` and
/// `MAX_FORWARD_ASTAR_NODES` excluding spotted non-friendly task forces.
fn run_convoy_frontier_dijkstra(
    scenario: &StaticScenario,
    spatial_index: &FowSpatialIndex,
    start_hex: HexId,
    max_movement_points: u32,
) -> (BTreeMap<HexId, u32>, BTreeMap<HexId, HexId>) {
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    let mut best_g = BTreeMap::from([(start_hex, 0_u32)]);
    let mut parent = BTreeMap::new();
    let mut heap = SeaDistanceHeap::new();
    heap.push(Reverse((0_u32, start_hex)));
    let mut expanded_nodes: usize = 0;

    while let Some(Reverse((current_g, current_hex))) = heap.pop() {
        if best_g.get(&current_hex).copied() != Some(current_g) {
            continue;
        }
        if expanded_nodes >= MAX_FORWARD_ASTAR_NODES {
            break;
        }
        expanded_nodes += 1;

        let Ok(current_coord) = scenario.hex_coord(current_hex) else {
            continue;
        };
        for (_, neighbor_coord) in odd_q_neighbors(current_coord, map_width, map_height) {
            let Ok(neighbor_hex) = scenario.hex_id(neighbor_coord) else {
                continue;
            };
            if neighbor_hex == start_hex
                || !is_traversable_sea_hex(scenario, spatial_index, neighbor_hex)
            {
                continue;
            }
            let tentative_g = current_g.saturating_add(1);
            if tentative_g > max_movement_points {
                continue;
            }
            if best_g
                .get(&neighbor_hex)
                .is_none_or(|&existing_g| tentative_g < existing_g)
            {
                best_g.insert(neighbor_hex, tentative_g);
                parent.insert(neighbor_hex, current_hex);
                heap.push(Reverse((tentative_g, neighbor_hex)));
            }
        }
    }

    (best_g, parent)
}

/// Step 1 of convoy approach: finds the shortest directly reachable unblocked on-route hex
/// minimizing `(g_score, hex_id)` within the bounded sea frontier.
fn find_reachable_convoy_route_path(
    scenario: &StaticScenario,
    spatial_index: &FowSpatialIndex,
    start_hex: HexId,
    max_movement_points: u32,
    route_zones: &[SeaZoneId],
) -> Option<Vec<HexCoord>> {
    let (best_g, parent) =
        run_convoy_frontier_dijkstra(scenario, spatial_index, start_hex, max_movement_points);
    let mut best_reachable_on_route: Option<((u32, HexId), HexId)> = None;
    for (&candidate_hex, &candidate_g) in &best_g {
        if candidate_hex == start_hex
            || !is_hex_in_convoy_zones(scenario, candidate_hex, route_zones)
        {
            continue;
        }
        let rank = (candidate_g, candidate_hex);
        if best_reachable_on_route.is_none_or(|(best_rank, _)| rank < best_rank) {
            best_reachable_on_route = Some((rank, candidate_hex));
        }
    }
    let (_, terminal_hex) = best_reachable_on_route?;
    reconstruct_hex_path(start_hex, terminal_hex, &parent, scenario)
}

/// Step 2 of convoy approach: scans `scenario` for the nearest unblocked sea hex inside
/// `route_zones`, minimizing `(hex_distance(start_coord, candidate), hex_id)`.
fn find_nearest_unblocked_convoy_route_hex(
    scenario: &StaticScenario,
    spatial_index: &FowSpatialIndex,
    start_coord: HexCoord,
    route_zones: &[SeaZoneId],
) -> Option<HexCoord> {
    let mut nearest_route_hex: Option<((u32, HexId), HexCoord)> = None;
    for (raw_index, static_hex) in scenario.static_hexes().iter().enumerate() {
        if !static_hex.terrain.is_sea() {
            continue;
        }
        let Ok(hex_id_u32) = u32::try_from(raw_index) else {
            continue;
        };
        let candidate_hex = HexId(hex_id_u32);
        if spatial_index
            .spotted_task_force_hexes
            .contains(&candidate_hex)
        {
            continue;
        }
        let in_route = static_hex
            .sea_zone
            .and_then(|slot| scenario.sea_zone_for_slot(slot).ok())
            .is_some_and(|zone_id| route_zones.contains(zone_id));
        if !in_route {
            continue;
        }
        let Ok(candidate_coord) = scenario.hex_coord(candidate_hex) else {
            continue;
        };
        let rank = (hex_distance(start_coord, candidate_coord), candidate_hex);
        if nearest_route_hex.is_none_or(|(best_rank, _)| rank < best_rank) {
            nearest_route_hex = Some((rank, candidate_coord));
        }
    }
    nearest_route_hex.map(|(_, coord)| coord)
}

/// Computes the Phase B `ConvoyMission` (`Raid`/`Escort`) approach path: frontier-first reachable
/// unblocked on-route hex minimizing `(g_score, hex_id)`, else nearest unblocked route-zone hex
/// minimizing `(hex_distance, hex_id)` via bounded sea A* (`design.md` §2.3.3 Phase B).
pub(super) fn find_convoy_approach_path_indexed(
    view: &FowView,
    scenario: &StaticScenario,
    spatial_index: &FowSpatialIndex,
    backward_cache: &mut BTreeMap<SeaBackwardCacheKey, BTreeMap<HexId, u32>>,
    task_force_id: &TaskForceId,
    route_zones: &[SeaZoneId],
) -> Option<Vec<HexCoord>> {
    let task_force = view.friendly_task_forces.get(task_force_id)?;
    if task_force.movement_points_remaining == 0 {
        return None;
    }
    let start_coord = task_force.sea_hex;
    let start_hex = scenario.hex_id(start_coord).ok()?;
    let max_movement_points = u32::from(task_force.movement_points_remaining);

    if let Some(direct_route_path) = find_reachable_convoy_route_path(
        scenario,
        spatial_index,
        start_hex,
        max_movement_points,
        route_zones,
    ) {
        return Some(direct_route_path);
    }

    let target_coord =
        find_nearest_unblocked_convoy_route_hex(scenario, spatial_index, start_coord, route_zones)?;
    find_bounded_sea_path_indexed(
        view,
        scenario,
        spatial_index,
        backward_cache,
        task_force_id,
        target_coord,
        SeaGoalMode::ExactHex,
    )
}
