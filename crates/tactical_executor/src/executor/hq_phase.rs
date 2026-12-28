//! Phase D Field HQ positioning: at-most-once relocation per subtree `FieldHq`, per-HQ live FoW
//! refresh, explicit stay precedence, `Embarked` exclusion from integer centroid calculation, and
//! `(distance_to_target, distance_to_current, hex_id)` safe-candidate tie-breaking
//! (`design.md` §2.3.3 Phase D).

use std::collections::{BTreeMap, BTreeSet};

use fog_of_war::{FowView, GroundUnitLocationView, SimulationEngine};
use ground_and_supply::{FIELD_HQ_COMMAND_RANGE_HEXES, FIELD_HQ_MOVE_RANGE_HEXES};
use sim_core::{
    CommandNodeId, CommandNodeKind, GroundAction, HexCoord, HexId, MajorPowerId, StaticScenario,
    TurnAction, hex_distance,
};

use crate::dto::{DegradedObjectiveReason, GroundObjective, OperationalPlan};
use crate::pathfinding::FowSpatialIndex;
use crate::validation::{ObjectiveOrigin, has_friendly_access_hex, is_nation_controlled_by_power};

use super::{ActionAttemptResult, ExecutionContext, StepControl};

/// Computes the integer centroid of all non-embarked active land units commanded by `field_hq_id`.
fn commanded_land_centroid(
    view: &FowView,
    active_power: &MajorPowerId,
    field_hq_id: &CommandNodeId,
) -> Option<HexCoord> {
    let mut sum_x: u64 = 0;
    let mut sum_y: u64 = 0;
    let mut land_unit_count: u64 = 0;

    for unit in view.friendly_ground_units.values() {
        if &unit.command_node_id != field_hq_id {
            continue;
        }
        if !is_nation_controlled_by_power(view, &unit.owner_nation, active_power) {
            continue;
        }
        if let GroundUnitLocationView::LandHex { coord } = unit.location {
            sum_x = sum_x.saturating_add(u64::from(coord.x));
            sum_y = sum_y.saturating_add(u64::from(coord.y));
            land_unit_count = land_unit_count.saturating_add(1);
        }
    }

    if land_unit_count == 0 {
        return None;
    }
    let centroid_x = u16::try_from(sum_x / land_unit_count).ok()?;
    let centroid_y = u16::try_from(sum_y / land_unit_count).ok()?;
    Some(HexCoord::new(centroid_x, centroid_y))
}

/// Returns `true` iff `candidate_hex` is a safe, unoccupied, friendly-access land hex outside hostile ZOC.
fn is_safe_field_hq_hex(
    view: &FowView,
    scenario: &StaticScenario,
    spatial_index: &FowSpatialIndex,
    active_power: &MajorPowerId,
    candidate_hex: HexId,
) -> bool {
    let Ok(candidate_static) = scenario.static_hex(candidate_hex) else {
        return false;
    };
    candidate_static.terrain.is_land()
        && has_friendly_access_hex(view, active_power, candidate_hex)
        && !spatial_index
            .spotted_hostile_zoc_hexes
            .contains(&candidate_hex)
        && !spatial_index.spotted_ground_hexes.contains(&candidate_hex)
        && !spatial_index.blocked_ground_hexes.contains(&candidate_hex)
}

/// Computes the clamped bounding rectangle around `current_coord` within `FIELD_HQ_MOVE_RANGE_HEXES`.
fn field_hq_search_bounds(
    scenario: &StaticScenario,
    current_coord: HexCoord,
) -> Option<(u16, u16, u16, u16)> {
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    if map_width == 0 || map_height == 0 {
        return None;
    }
    let move_range = u16::from(FIELD_HQ_MOVE_RANGE_HEXES);
    let min_x = current_coord.x.saturating_sub(move_range);
    let max_x = current_coord
        .x
        .saturating_add(move_range)
        .min(map_width.saturating_sub(1));
    let min_y = current_coord.y.saturating_sub(move_range);
    let max_y = current_coord
        .y
        .saturating_add(move_range)
        .min(map_height.saturating_sub(1));
    Some((min_x, max_x, min_y, max_y))
}

/// Searches safe legal `MoveFieldHq` candidates within `FIELD_HQ_MOVE_RANGE_HEXES` making strict
/// progress toward `target_coord`, minimizing `(distance_to_target, distance_to_current, hex_id)`.
fn select_best_field_hq_candidate<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &E,
    view: &FowView,
    active_power: &MajorPowerId,
    field_hq_id: &CommandNodeId,
    current_coord: HexCoord,
    target_coord: HexCoord,
) -> Option<HexCoord> {
    let scenario = engine.static_scenario();
    let (min_x, max_x, min_y, max_y) = field_hq_search_bounds(scenario, current_coord)?;
    let current_distance_to_target = hex_distance(current_coord, target_coord);
    let spatial_index = context.pathfinding_cache.spatial_index(view, scenario);
    let mut best_candidate: Option<((u32, u32, HexId), HexCoord)> = None;

    for row in min_y..=max_y {
        for column in min_x..=max_x {
            let candidate_coord = HexCoord::new(column, row);
            if candidate_coord == current_coord {
                continue;
            }
            let distance_to_current = hex_distance(current_coord, candidate_coord);
            if distance_to_current > u32::from(FIELD_HQ_MOVE_RANGE_HEXES) {
                continue;
            }
            let distance_to_target = hex_distance(candidate_coord, target_coord);
            if distance_to_target >= current_distance_to_target {
                continue;
            }
            let Ok(candidate_hex) = scenario.hex_id(candidate_coord) else {
                continue;
            };
            if !is_safe_field_hq_hex(view, scenario, spatial_index, active_power, candidate_hex) {
                continue;
            }
            let rank = (distance_to_target, distance_to_current, candidate_hex);
            if best_candidate.is_some_and(|(best_rank, _)| rank >= best_rank) {
                continue;
            }
            let probe_action = TurnAction::Ground {
                action: GroundAction::MoveFieldHq {
                    command_node_id: field_hq_id.clone(),
                    target_hex: candidate_coord,
                },
            };
            if engine.validate_action(&probe_action).is_ok() {
                best_candidate = Some((rank, candidate_coord));
            }
        }
    }

    best_candidate.map(|(_, coord)| coord)
}

/// Resolves the desired relocation target and optional explicit provenance for `field_hq_id`.
fn resolve_field_hq_desired_target(
    view: &FowView,
    active_power: &MajorPowerId,
    field_hq_id: &CommandNodeId,
    current_coord: HexCoord,
    explicit_target_and_origin: Option<(HexCoord, ObjectiveOrigin)>,
) -> Option<(HexCoord, Option<ObjectiveOrigin>)> {
    if let Some((explicit_target, origin)) = explicit_target_and_origin {
        return (explicit_target != current_coord).then_some((explicit_target, Some(origin)));
    }
    let centroid = commanded_land_centroid(view, active_power, field_hq_id)?;
    (hex_distance(current_coord, centroid) > u32::from(FIELD_HQ_COMMAND_RANGE_HEXES))
        .then_some((centroid, None))
}

/// Evaluates explicit or automatic centroid relocation for one `FieldHq` and applies the move if legal.
fn execute_single_field_hq_move<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    active_power: &MajorPowerId,
    field_hq_id: &CommandNodeId,
    explicit_target_and_origin: Option<(HexCoord, ObjectiveOrigin)>,
) -> StepControl {
    let chosen_move = {
        let Some(view) = context.read_active_view(engine) else {
            return StepControl::StopRun;
        };
        let Some(CommandNodeKind::FieldHq { hex: current_coord }) = view
            .friendly_command_nodes
            .get(field_hq_id)
            .map(|node| node.kind)
        else {
            return StepControl::Continue;
        };
        let Some((desired_target, explicit_origin)) = resolve_field_hq_desired_target(
            view,
            active_power,
            field_hq_id,
            current_coord,
            explicit_target_and_origin,
        ) else {
            return StepControl::Continue;
        };
        let best = select_best_field_hq_candidate(
            context,
            engine,
            view,
            active_power,
            field_hq_id,
            current_coord,
            desired_target,
        );
        (best, explicit_origin)
    };

    match chosen_move {
        (Some(target_hex), explicit_origin) => {
            let move_action = TurnAction::Ground {
                action: GroundAction::MoveFieldHq {
                    command_node_id: field_hq_id.clone(),
                    target_hex,
                },
            };
            if matches!(
                context.try_validate_and_apply(engine, move_action, explicit_origin),
                ActionAttemptResult::StopRun
            ) {
                return StepControl::StopRun;
            }
        }
        (None, Some(origin)) => {
            context.record_degraded_note(origin, DegradedObjectiveReason::UnreachableTarget);
        }
        (None, None) => {}
    }

    StepControl::Continue
}

/// Executes Phase D Field HQ positioning across all active subtree `FieldHq` nodes in ascending
/// `CommandNodeId` order.
pub(super) fn execute_field_hq_phase<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    active_power: &MajorPowerId,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    operational: Option<&OperationalPlan>,
    ground_origins: &[ObjectiveOrigin],
) -> StepControl {
    let mut explicit_field_hq_targets: BTreeMap<CommandNodeId, (HexCoord, ObjectiveOrigin)> =
        BTreeMap::new();
    if let Some(plan) = operational {
        for (objective, &origin) in plan.objectives.iter().zip(ground_origins.iter()) {
            if let GroundObjective::RelocateFieldHq {
                command_node_id,
                target_hex,
            } = objective
            {
                explicit_field_hq_targets.insert(command_node_id.clone(), (*target_hex, origin));
            }
        }
    }

    let Some(subtree_field_hqs) = context.read_active_view(engine).map(|view| {
        subtree_nodes
            .iter()
            .filter(|node_id| {
                view.friendly_command_nodes
                    .get(*node_id)
                    .is_some_and(|node| matches!(node.kind, CommandNodeKind::FieldHq { .. }))
            })
            .cloned()
            .collect::<Vec<_>>()
    }) else {
        return StepControl::StopRun;
    };

    for field_hq_id in subtree_field_hqs {
        if engine.victor().is_some() {
            return StepControl::StopRun;
        }
        let explicit_target = explicit_field_hq_targets.get(&field_hq_id).copied();
        if matches!(
            execute_single_field_hq_move(
                context,
                engine,
                active_power,
                &field_hq_id,
                explicit_target,
            ),
            StepControl::StopRun
        ) {
            return StepControl::StopRun;
        }
    }

    StepControl::Continue
}
