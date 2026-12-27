//! Phase C live ground combined-arms execution: hold fallback, deterministic unit assignment,
//! adjacent-attacker priority, posture-aware attack ranking with `AiRngKey` tie-breaking, bounded
//! land movement, unconditional post-move FoW follow-up, and decoupled stationary entrenchment
//! (`design.md` §2.3.3 #1–#2 Phase C).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use fog_of_war::{FowView, GroundUnitLocationView, SimulationEngine};
use ground_and_supply::{MAX_ENTRENCHMENT, attack_fuel_cost};
use sim_core::{
    AiRngKey, CommandNodeId, GroundAction, HexCoord, HexId, MajorPowerId, StaticScenario,
    TurnAction, UnitId, can_attack_or_raid, hex_distance, odd_q_neighbors,
};

use crate::dto::{
    DegradedObjectiveReason, GroundObjective, OperationalPlan, OperationalPosture,
    TacticalExecuteRequest, TacticalHaltCode, TacticalHaltError,
};
use crate::validation::{ObjectiveOrigin, has_friendly_access_hex, is_nation_controlled_by_power};

use super::{ActionAttemptResult, ExecutionContext, StepControl};

/// Unit-compatible ground objective paired with its original submitted-plan provenance.
#[derive(Clone, Copy)]
struct TrackedGroundObjective<'a> {
    /// Sanitized unit-compatible ground objective.
    objective: &'a GroundObjective,
    /// Original submitted-plan provenance for runtime degradation diagnostics.
    origin: ObjectiveOrigin,
}

impl<'a> TrackedGroundObjective<'a> {
    /// Returns the objective's priority weight.
    fn priority(self) -> u8 {
        match self.objective {
            GroundObjective::CaptureHex { priority, .. }
            | GroundObjective::HoldHex { priority, .. }
            | GroundObjective::AdvanceAxis { priority, .. } => *priority,
            GroundObjective::RelocateFieldHq { .. } => 0,
        }
    }

    /// Returns the objective's `assigned_units` slice.
    fn assigned_units(self) -> &'a [UnitId] {
        match self.objective {
            GroundObjective::CaptureHex { assigned_units, .. }
            | GroundObjective::HoldHex { assigned_units, .. }
            | GroundObjective::AdvanceAxis { assigned_units, .. } => assigned_units.as_slice(),
            GroundObjective::RelocateFieldHq { .. } => &[],
        }
    }
}

/// Assignment linking one ready subtree ground unit to a unit-compatible objective.
#[derive(Clone, Copy)]
struct GroundUnitAssignment<'a> {
    /// Assigned unit-compatible objective and provenance.
    tracked: TrackedGroundObjective<'a>,
    /// `true` for explicit `assigned_units`, `false` for idle auto-assignment.
    is_explicit: bool,
}

/// Read-only inputs to Phase C ground execution bundled for clean signature ergonomics.
pub(super) struct GroundPhaseInput<'a> {
    /// Original theater execution request.
    pub(super) request: &'a TacticalExecuteRequest,
    /// Authorized theater command subtree.
    pub(super) subtree_nodes: &'a BTreeSet<CommandNodeId>,
    /// `true` iff ground fallback resolved to stationary `Hold` entrenchment.
    pub(super) ground_hold_fallback: bool,
    /// Sanitized operational plan when present.
    pub(super) operational: Option<&'a OperationalPlan>,
    /// Original objective origins aligned with `operational.objectives`.
    pub(super) ground_origins: &'a [ObjectiveOrigin],
    /// Ground units claimed by surviving Phase B `EmbarkUnit` objectives.
    pub(super) embark_claimed_units: &'a BTreeSet<UnitId>,
}

/// Posture and objective targeting context for one adjacent-attack candidate evaluation.
#[derive(Clone, Copy)]
struct AttackQuery<'a> {
    /// Acting ground unit identifier.
    unit_id: &'a UnitId,
    /// Current land hex coordinate of `unit_id`.
    unit_coord: HexCoord,
    /// Active operational posture.
    posture: OperationalPosture,
    /// Assigned ground objective.
    objective: &'a GroundObjective,
    /// Active live target hex coordinate of `objective`.
    target_hex: HexCoord,
}

/// Result of evaluating legal adjacent hostile `AttackHex` targets for one ground unit.
enum AttackSelection {
    /// No legal adjacent attack satisfies posture and fuel rules.
    None,
    /// Single or `AiRngKey`-selected target hex coordinate.
    Selected(HexCoord),
    /// Mid-execution integer overflow halted execution.
    Halted,
}

/// Resolves the live target hex of `objective` under `view` (`AdvanceAxis` picks the first
/// non-friendly-access waypoint, or the final waypoint if all are friendly-owned).
fn resolve_active_target_hex(
    view: &FowView,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    objective: &GroundObjective,
) -> Option<HexCoord> {
    match objective {
        GroundObjective::CaptureHex { target_hex, .. }
        | GroundObjective::HoldHex { target_hex, .. } => Some(*target_hex),
        GroundObjective::AdvanceAxis { waypoints, .. } => {
            for &waypoint in waypoints {
                let Ok(hex_id) = scenario.hex_id(waypoint) else {
                    continue;
                };
                if !has_friendly_access_hex(view, active_power, hex_id) {
                    return Some(waypoint);
                }
            }
            waypoints.last().copied()
        }
        GroundObjective::RelocateFieldHq { .. } => None,
    }
}

/// Collects ready (`!has_acted`) non-embarked subtree land units in ascending `UnitId` order.
fn collect_ready_subtree_land_units(
    view: &FowView,
    active_power: &MajorPowerId,
    subtree_nodes: &BTreeSet<CommandNodeId>,
) -> Vec<(UnitId, HexCoord)> {
    let mut ready_units = Vec::new();
    for (unit_id, unit) in &view.friendly_ground_units {
        if unit.has_acted {
            continue;
        }
        if !is_nation_controlled_by_power(view, &unit.owner_nation, active_power) {
            continue;
        }
        if !subtree_nodes.contains(&unit.command_node_id) {
            continue;
        }
        if let GroundUnitLocationView::LandHex { coord } = unit.location {
            ready_units.push((unit_id.clone(), coord));
        }
    }
    ready_units
}

/// Entrenches eligible land units in `unit_ids` (caller guarantees ascending `UnitId` order).
fn entrench_eligible_units<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    unit_ids: &[UnitId],
) -> StepControl {
    for unit_id in unit_ids {
        if engine.victor().is_some() {
            return StepControl::StopRun;
        }
        let Some(is_eligible) = context.read_active_view(engine).map(|view| {
            view.friendly_ground_units.get(unit_id).is_some_and(|unit| {
                matches!(unit.location, GroundUnitLocationView::LandHex { .. })
                    && !unit.has_acted
                    && unit.movement_points_remaining > 0
                    && unit.entrenchment < MAX_ENTRENCHMENT
            })
        }) else {
            return StepControl::StopRun;
        };
        if !is_eligible {
            continue;
        }
        let entrench_action = TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: unit_id.clone(),
            },
        };
        if matches!(
            context.try_validate_and_apply(engine, entrench_action, None),
            ActionAttemptResult::StopRun
        ) {
            return StepControl::StopRun;
        }
    }
    StepControl::Continue
}

/// Returns `true` iff posture rules allow `unit_coord` to attack an adjacent enemy at `enemy_coord`.
fn posture_allows_attack(
    posture: OperationalPosture,
    objective: &GroundObjective,
    unit_coord: HexCoord,
    target_hex: HexCoord,
    enemy_coord: HexCoord,
) -> bool {
    match posture {
        OperationalPosture::Offensive | OperationalPosture::Balanced => true,
        OperationalPosture::Defensive => {
            matches!(
                objective,
                GroundObjective::HoldHex { .. } | GroundObjective::CaptureHex { .. }
            ) && (enemy_coord == target_hex
                || hex_distance(enemy_coord, target_hex) < hex_distance(unit_coord, target_hex))
        }
        OperationalPosture::Hold => false,
    }
}

/// Collects legal adjacent hostile `AttackHex` candidates ranked by
/// `(is_objective_target DESC, defender.strength_bps ASC, defender.entrenchment ASC)` without
/// emitting probe noise.
fn collect_best_adjacent_attack_candidates<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &E,
    view: &FowView,
    query: AttackQuery<'_>,
) -> Vec<(HexId, HexCoord)> {
    let scenario = engine.static_scenario();
    let Some(unit) = view.friendly_ground_units.get(query.unit_id) else {
        return Vec::new();
    };
    let Ok(stats) = scenario.effective_ground_stats(&unit.unit_type_id, unit.refit_tier) else {
        return Vec::new();
    };
    let available_fuel = view
        .economy
        .stockpiles
        .get(&view.active_power)
        .map_or(0, |stockpile| stockpile.fuel.get());
    if available_fuel < attack_fuel_cost(stats.fuel_use) {
        return Vec::new();
    }

    let spatial_index = context.pathfinding_cache.spatial_index(view, scenario);
    let mut best_score: Option<(bool, u16, u8)> = None;
    let mut tied_targets: Vec<(HexId, HexCoord)> = Vec::new();

    for (_, neighbor_coord) in odd_q_neighbors(
        query.unit_coord,
        scenario.map_width(),
        scenario.map_height(),
    ) {
        if !posture_allows_attack(
            query.posture,
            query.objective,
            query.unit_coord,
            query.target_hex,
            neighbor_coord,
        ) {
            continue;
        }
        let Ok(neighbor_hex) = scenario.hex_id(neighbor_coord) else {
            continue;
        };
        let Some(defender_id) = spatial_index.spotted_ground_by_hex.get(&neighbor_hex) else {
            continue;
        };
        let Some(defender) = view.spotted_ground_units.get(defender_id) else {
            continue;
        };
        if !can_attack_or_raid(view, &view.active_power, &defender.owner_nation).unwrap_or(false) {
            continue;
        }

        let probe_action = TurnAction::Ground {
            action: GroundAction::AttackHex {
                attacker_id: query.unit_id.clone(),
                target_hex: neighbor_coord,
            },
        };
        if engine.validate_action(&probe_action).is_err() {
            continue;
        }

        let candidate_score = (
            neighbor_coord != query.target_hex,
            defender.strength_bps,
            defender.entrenchment,
        );
        match best_score {
            None => {
                best_score = Some(candidate_score);
                tied_targets.push((neighbor_hex, neighbor_coord));
            }
            Some(current_best) if candidate_score < current_best => {
                best_score = Some(candidate_score);
                tied_targets.clear();
                tied_targets.push((neighbor_hex, neighbor_coord));
            }
            Some(current_best) if candidate_score == current_best => {
                tied_targets.push((neighbor_hex, neighbor_coord));
            }
            Some(_) => {}
        }
    }

    tied_targets.sort_by_key(|(hex_id, _)| *hex_id);
    tied_targets
}

/// Selects the best adjacent hostile `AttackHex` target, breaking equal-score ties strictly via
/// isolated `AiRngKey::draw_bounded_u64` (`design.md` §2.3.3 #1).
fn select_adjacent_attack_target<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &E,
    request: &TacticalExecuteRequest,
    query: AttackQuery<'_>,
) -> AttackSelection {
    let Some((turn, tied_targets)) = context.read_active_view(engine).map(|view| {
        let turn = view.turn;
        let tied = collect_best_adjacent_attack_candidates(context, engine, view, query);
        (turn, tied)
    }) else {
        return AttackSelection::Halted;
    };

    match tied_targets.as_slice() {
        [] => AttackSelection::None,
        [(_, single_coord)] => AttackSelection::Selected(*single_coord),
        multiple_targets => {
            let Some(next_step_seq) = context
                .ai_step_seq
                .checked_add(1)
                .filter(|&seq| u32::try_from(seq).is_ok())
            else {
                context.halted_error = Some(TacticalHaltError {
                    code: TacticalHaltCode::IntegerOverflow,
                    fow_error_code: None,
                });
                return AttackSelection::Halted;
            };
            let rng_key = AiRngKey {
                match_seed: request.match_seed.to_u64(),
                turn,
                major_power_id: request.major_power_id.clone(),
                role_id: request.role_id.clone(),
                ai_step_seq: context.ai_step_seq,
            };
            let mut draw_index = 0_u32;
            let Ok(chosen_raw) =
                rng_key.draw_bounded_u64(multiple_targets.len() as u64, &mut draw_index)
            else {
                context.halted_error = Some(TacticalHaltError {
                    code: TacticalHaltCode::IntegerOverflow,
                    fow_error_code: None,
                });
                return AttackSelection::Halted;
            };
            context.ai_step_seq = next_step_seq;
            let chosen_coord = usize::try_from(chosen_raw)
                .ok()
                .and_then(|index| multiple_targets.get(index))
                .map(|(_, coord)| *coord);
            match chosen_coord {
                Some(coord) => AttackSelection::Selected(coord),
                None => {
                    context.halted_error = Some(TacticalHaltError {
                        code: TacticalHaltCode::IntegerOverflow,
                        fow_error_code: None,
                    });
                    AttackSelection::Halted
                }
            }
        }
    }
}

/// Evaluates whether a ready stationary or post-move unit should emit `EntrenchUnit`.
fn should_entrench_unit(
    posture: OperationalPosture,
    objective: &GroundObjective,
    unit_coord: HexCoord,
    movement_points_remaining: u8,
    entrenchment: u8,
) -> bool {
    if movement_points_remaining == 0 || entrenchment >= MAX_ENTRENCHMENT {
        return false;
    }
    let on_entrench_hold_hex = matches!(
        objective,
        GroundObjective::HoldHex {
            target_hex,
            entrench: true,
            ..
        } if *target_hex == unit_coord
    );
    on_entrench_hold_hex
        || matches!(
            posture,
            OperationalPosture::Hold | OperationalPosture::Defensive
        )
}

/// Assigns explicit and idle ready subtree land units deterministically (`design.md` §2.3.3 Phase C).
fn assign_ground_units<'a>(
    view: &FowView,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    ready_units: &[(UnitId, HexCoord)],
    unit_objectives: &[TrackedGroundObjective<'a>],
    embark_claimed_units: &BTreeSet<UnitId>,
) -> (BTreeMap<UnitId, GroundUnitAssignment<'a>>, Vec<UnitId>) {
    let ready_coords: BTreeMap<&UnitId, HexCoord> = ready_units
        .iter()
        .map(|(unit_id, coord)| (unit_id, *coord))
        .collect();

    let mut ordered_objectives: Vec<TrackedGroundObjective<'a>> = unit_objectives.to_vec();
    ordered_objectives
        .sort_by_key(|tracked| (Reverse(tracked.priority()), tracked.origin.objective_index));

    let mut assignments: BTreeMap<UnitId, GroundUnitAssignment<'a>> = BTreeMap::new();
    for tracked in &ordered_objectives {
        for unit_id in tracked.assigned_units() {
            if ready_coords.contains_key(unit_id) {
                assignments.insert(
                    unit_id.clone(),
                    GroundUnitAssignment {
                        tracked: *tracked,
                        is_explicit: true,
                    },
                );
            }
        }
    }

    let empty_objectives: Vec<(TrackedGroundObjective<'a>, HexCoord)> = unit_objectives
        .iter()
        .copied()
        .filter(|tracked| tracked.assigned_units().is_empty())
        .filter_map(|tracked| {
            resolve_active_target_hex(view, scenario, active_power, tracked.objective)
                .map(|target| (tracked, target))
        })
        .collect();

    let mut unassigned_idle_units = Vec::new();
    for (unit_id, unit_coord) in ready_units {
        if assignments.contains_key(unit_id) || embark_claimed_units.contains(unit_id) {
            continue;
        }
        let best_empty = empty_objectives
            .iter()
            .copied()
            .min_by_key(|&(tracked, target)| {
                (
                    Reverse(tracked.priority()),
                    hex_distance(*unit_coord, target),
                    tracked.origin.objective_index,
                )
            });
        if let Some((tracked, _)) = best_empty {
            assignments.insert(
                unit_id.clone(),
                GroundUnitAssignment {
                    tracked,
                    is_explicit: false,
                },
            );
        } else {
            unassigned_idle_units.push(unit_id.clone());
        }
    }

    (assignments, unassigned_idle_units)
}

/// Executes one assigned ground unit's full live turn sequence (attack, or move + post-move
/// follow-up, or decoupled stationary entrenchment).
fn execute_single_ground_unit<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    request: &TacticalExecuteRequest,
    posture: OperationalPosture,
    unit_id: &UnitId,
    assignment: GroundUnitAssignment<'_>,
    emitted_unreachable_objectives: &mut BTreeSet<u32>,
) -> StepControl {
    if engine.victor().is_some() {
        return StepControl::StopRun;
    }
    let scenario = engine.static_scenario().clone();

    let Some(unit_snapshot) = context.read_active_view(engine).map(|view| {
        let unit = view.friendly_ground_units.get(unit_id)?;
        if unit.has_acted {
            return None;
        }
        let GroundUnitLocationView::LandHex { coord } = unit.location else {
            return None;
        };
        let target_hex = resolve_active_target_hex(
            view,
            &scenario,
            &request.major_power_id,
            assignment.tracked.objective,
        )?;
        Some((coord, target_hex))
    }) else {
        return StepControl::StopRun;
    };
    let Some((unit_coord, target_hex)) = unit_snapshot else {
        return StepControl::Continue;
    };

    // Step 1: Attempt legal adjacent AttackHex if posture and fuel allow.
    match select_adjacent_attack_target(
        context,
        engine,
        request,
        AttackQuery {
            unit_id,
            unit_coord,
            posture,
            objective: assignment.tracked.objective,
            target_hex,
        },
    ) {
        AttackSelection::Halted => return StepControl::StopRun,
        AttackSelection::Selected(attack_hex) => {
            let attack_action = TurnAction::Ground {
                action: GroundAction::AttackHex {
                    attacker_id: unit_id.clone(),
                    target_hex: attack_hex,
                },
            };
            return match context.try_validate_and_apply(engine, attack_action, None) {
                ActionAttemptResult::StopRun => StepControl::StopRun,
                ActionAttemptResult::Committed | ActionAttemptResult::ValidationRejected => {
                    StepControl::Continue
                }
            };
        }
        AttackSelection::None => {}
    }

    // Step 2: Otherwise compute bounded land path and commit MoveUnit when not already at target.
    let mut committed_move = false;
    if unit_coord != target_hex {
        let path_option = {
            let Some(view) = context.read_active_view(engine) else {
                return StepControl::StopRun;
            };
            context
                .pathfinding_cache
                .find_bounded_land_path(view, &scenario, unit_id, target_hex)
        };
        match path_option {
            Some(path) => {
                let move_action = TurnAction::Ground {
                    action: GroundAction::MoveUnit {
                        unit_id: unit_id.clone(),
                        path,
                    },
                };
                let origin_for_note = assignment.is_explicit.then_some(assignment.tracked.origin);
                match context.try_validate_and_apply(engine, move_action, origin_for_note) {
                    ActionAttemptResult::StopRun => return StepControl::StopRun,
                    ActionAttemptResult::Committed => committed_move = true,
                    ActionAttemptResult::ValidationRejected => committed_move = false,
                }
            }
            None => {
                if assignment.is_explicit
                    && emitted_unreachable_objectives
                        .insert(assignment.tracked.origin.objective_index)
                {
                    context.record_degraded_note(
                        assignment.tracked.origin,
                        DegradedObjectiveReason::UnreachableTarget,
                    );
                }
            }
        }
    }

    // Step 3: Live FoW adaptation post-move follow-up OR decoupled stationary entrenchment.
    let Some(post_snapshot) = context.read_active_view(engine).map(|view| {
        let unit = view.friendly_ground_units.get(unit_id)?;
        if unit.has_acted {
            return None;
        }
        let GroundUnitLocationView::LandHex { coord } = unit.location else {
            return None;
        };
        let refreshed_target = resolve_active_target_hex(
            view,
            &scenario,
            &request.major_power_id,
            assignment.tracked.objective,
        )?;
        Some((
            coord,
            refreshed_target,
            unit.movement_points_remaining,
            unit.entrenchment,
        ))
    }) else {
        return StepControl::StopRun;
    };
    let Some((current_coord, refreshed_target, remaining_mp, entrenchment)) = post_snapshot else {
        return StepControl::Continue;
    };

    if committed_move {
        match select_adjacent_attack_target(
            context,
            engine,
            request,
            AttackQuery {
                unit_id,
                unit_coord: current_coord,
                posture,
                objective: assignment.tracked.objective,
                target_hex: refreshed_target,
            },
        ) {
            AttackSelection::Halted => return StepControl::StopRun,
            AttackSelection::Selected(followup_target) => {
                let attack_action = TurnAction::Ground {
                    action: GroundAction::AttackHex {
                        attacker_id: unit_id.clone(),
                        target_hex: followup_target,
                    },
                };
                return match context.try_validate_and_apply(engine, attack_action, None) {
                    ActionAttemptResult::StopRun => StepControl::StopRun,
                    ActionAttemptResult::Committed | ActionAttemptResult::ValidationRejected => {
                        StepControl::Continue
                    }
                };
            }
            AttackSelection::None => {}
        }
    }

    if should_entrench_unit(
        posture,
        assignment.tracked.objective,
        current_coord,
        remaining_mp,
        entrenchment,
    ) {
        let entrench_action = TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: unit_id.clone(),
            },
        };
        if matches!(
            context.try_validate_and_apply(engine, entrench_action, None),
            ActionAttemptResult::StopRun
        ) {
            return StepControl::StopRun;
        }
    }

    StepControl::Continue
}

/// Executes Phase C ground combined-arms operations (or hold fallback entrenchment).
pub(super) fn execute_ground_phase<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    input: &GroundPhaseInput<'_>,
) -> StepControl {
    let scenario = engine.static_scenario().clone();
    let Some(ready_units) = context.read_active_view(engine).map(|view| {
        collect_ready_subtree_land_units(view, &input.request.major_power_id, input.subtree_nodes)
    }) else {
        return StepControl::StopRun;
    };

    if input.ground_hold_fallback {
        let hold_unit_ids: Vec<UnitId> = ready_units
            .into_iter()
            .filter(|(unit_id, _)| !input.embark_claimed_units.contains(unit_id))
            .map(|(unit_id, _)| unit_id)
            .collect();
        return entrench_eligible_units(context, engine, &hold_unit_ids);
    }

    let Some(plan) = input.operational else {
        return StepControl::Continue;
    };

    let unit_objectives: Vec<TrackedGroundObjective<'_>> = plan
        .objectives
        .iter()
        .zip(input.ground_origins.iter().copied())
        .filter(|(objective, _)| !matches!(objective, GroundObjective::RelocateFieldHq { .. }))
        .map(|(objective, origin)| TrackedGroundObjective { objective, origin })
        .collect();

    if plan.posture == OperationalPosture::Hold
        || (plan.posture == OperationalPosture::Defensive && unit_objectives.is_empty())
    {
        let hold_unit_ids: Vec<UnitId> = ready_units
            .into_iter()
            .filter(|(unit_id, _)| !input.embark_claimed_units.contains(unit_id))
            .map(|(unit_id, _)| unit_id)
            .collect();
        return entrench_eligible_units(context, engine, &hold_unit_ids);
    }

    let Some((assignments, unassigned_idle_units)) = context.read_active_view(engine).map(|view| {
        assign_ground_units(
            view,
            &scenario,
            &input.request.major_power_id,
            &ready_units,
            &unit_objectives,
            input.embark_claimed_units,
        )
    }) else {
        return StepControl::StopRun;
    };

    // Combined-arms execution order: already-adjacent legal attackers in Offensive/Balanced first,
    // ties broken strictly by ascending UnitId.
    let mut execution_order: Vec<(bool, UnitId)> = Vec::with_capacity(assignments.len());
    {
        let Some(view) = context.read_active_view(engine) else {
            return StepControl::StopRun;
        };
        for (unit_id, &assignment) in &assignments {
            let is_adjacent_attacker =
                matches!(
                    plan.posture,
                    OperationalPosture::Offensive | OperationalPosture::Balanced
                ) && view.friendly_ground_units.get(unit_id).is_some_and(|unit| {
                    let GroundUnitLocationView::LandHex { coord } = unit.location else {
                        return false;
                    };
                    let Some(target_hex) = resolve_active_target_hex(
                        view,
                        &scenario,
                        &input.request.major_power_id,
                        assignment.tracked.objective,
                    ) else {
                        return false;
                    };
                    !collect_best_adjacent_attack_candidates(
                        context,
                        engine,
                        view,
                        AttackQuery {
                            unit_id,
                            unit_coord: coord,
                            posture: plan.posture,
                            objective: assignment.tracked.objective,
                            target_hex,
                        },
                    )
                    .is_empty()
                });
            execution_order.push((!is_adjacent_attacker, unit_id.clone()));
        }
    }
    execution_order.sort();

    let mut emitted_unreachable_objectives = BTreeSet::new();
    for (_, unit_id) in execution_order {
        let Some(&assignment) = assignments.get(&unit_id) else {
            continue;
        };
        if matches!(
            execute_single_ground_unit(
                context,
                engine,
                input.request,
                plan.posture,
                &unit_id,
                assignment,
                &mut emitted_unreachable_objectives,
            ),
            StepControl::StopRun
        ) {
            return StepControl::StopRun;
        }
    }

    if matches!(
        plan.posture,
        OperationalPosture::Defensive | OperationalPosture::Hold
    ) {
        return entrench_eligible_units(context, engine, &unassigned_idle_units);
    }

    StepControl::Continue
}
