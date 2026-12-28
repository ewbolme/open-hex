//! Phase B live naval mission execution: `AssembleFleet` first, then task-force missions sorted
//! ascending by `TaskForceId`, with bounded sea A*, frontier-first convoy approach, and fresh
//! `!has_acted` post-move gating (`design.md` §2.3.3 #2 Phase B).

use std::collections::BTreeSet;

use fog_of_war::{FowView, GroundUnitLocationView, SimulationEngine};
use sim_core::{
    CommandNodeId, ConvoyMissionKind, ConvoyRouteId, HexCoord, NavalAirAction, StaticScenario,
    TaskForceId, TurnAction, UnitId, hex_distance,
};

use crate::dto::{DegradedObjectiveReason, NavalObjective};
use crate::pathfinding::SeaGoalMode;
use crate::validation::ObjectiveOrigin;

use super::{ActionAttemptResult, ExecutionContext, StepControl};

/// Returns the `TaskForceId` for non-`AssembleFleet` naval missions.
fn mission_task_force_id(mission: &NavalObjective) -> Option<&TaskForceId> {
    match mission {
        NavalObjective::PatrolOrMove { task_force_id, .. }
        | NavalObjective::ConvoyMission { task_force_id, .. }
        | NavalObjective::NavalStrike { task_force_id, .. }
        | NavalObjective::EmbarkUnit { task_force_id, .. }
        | NavalObjective::DisembarkUnit { task_force_id, .. }
        | NavalObjective::AmphibiousLanding { task_force_id, .. }
        | NavalObjective::ReturnToPort { task_force_id, .. } => Some(task_force_id),
        NavalObjective::AssembleFleet { .. } => None,
    }
}

/// Returns `true` iff `sea_hex` belongs to one of `route_id`'s sea zones.
fn is_sea_hex_on_convoy_route(
    scenario: &StaticScenario,
    sea_hex: HexCoord,
    route_id: &ConvoyRouteId,
) -> bool {
    let Ok(route_zones) = scenario.convoy_route_sea_zones(route_id) else {
        return false;
    };
    let Ok(hex_id) = scenario.hex_id(sea_hex) else {
        return false;
    };
    scenario.static_hex(hex_id).is_ok_and(|static_hex| {
        static_hex
            .sea_zone
            .and_then(|slot| scenario.sea_zone_for_slot(slot).ok())
            .is_some_and(|zone_id| route_zones.contains(zone_id))
    })
}

/// Returns `(sea_hex, has_acted)` for `task_force_id` from `view`, if present.
fn lookup_task_force_status(
    view: &FowView,
    task_force_id: &TaskForceId,
) -> Option<(HexCoord, bool)> {
    view.friendly_task_forces
        .get(task_force_id)
        .map(|task_force| (task_force.sea_hex, task_force.has_acted))
}

/// Validates and applies `MoveTaskForce` for `task_force_id` along `path`.
fn apply_task_force_move<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    task_force_id: &TaskForceId,
    path: Vec<HexCoord>,
    origin: ObjectiveOrigin,
) -> ActionAttemptResult {
    let move_action = TurnAction::NavalAir {
        action: NavalAirAction::MoveTaskForce {
            task_force_id: task_force_id.clone(),
            path,
        },
    };
    context.try_validate_and_apply(engine, move_action, Some(origin))
}

/// Moves `task_force_id` adjacent to `target_hex` when not already adjacent, returning `true` iff
/// the task force is now adjacent and still has `!has_acted`.
fn approach_adjacent_and_check_ready<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    task_force_id: &TaskForceId,
    target_hex: HexCoord,
    origin: ObjectiveOrigin,
) -> Result<bool, StepControl> {
    let scenario = engine.static_scenario().clone();
    let Some(task_force_status) = context
        .read_active_view(engine)
        .map(|view| lookup_task_force_status(view, task_force_id))
    else {
        return Err(StepControl::StopRun);
    };
    let Some((current_sea_hex, has_acted)) = task_force_status else {
        return Ok(false);
    };
    if has_acted {
        return Ok(false);
    }
    if hex_distance(current_sea_hex, target_hex) == 1 {
        return Ok(true);
    }

    let path_option = {
        let Some(view) = context.read_active_view(engine) else {
            return Err(StepControl::StopRun);
        };
        context.pathfinding_cache.find_bounded_sea_path(
            view,
            &scenario,
            task_force_id,
            target_hex,
            SeaGoalMode::AdjacentSeaHex,
        )
    };
    let Some(path) = path_option else {
        context.record_degraded_note(origin, DegradedObjectiveReason::UnreachableTarget);
        return Ok(false);
    };

    match apply_task_force_move(context, engine, task_force_id, path, origin) {
        ActionAttemptResult::StopRun => return Err(StepControl::StopRun),
        ActionAttemptResult::ValidationRejected => return Ok(false),
        ActionAttemptResult::Committed => {}
    }

    let Some(fresh_status) = context
        .read_active_view(engine)
        .map(|view| lookup_task_force_status(view, task_force_id))
    else {
        return Err(StepControl::StopRun);
    };
    Ok(fresh_status.is_some_and(|(sea_hex, fresh_acted)| {
        !fresh_acted && hex_distance(sea_hex, target_hex) == 1
    }))
}

/// Moves `task_force_id` adjacent to `target_hex` if needed and applies `action` when ready.
fn approach_and_apply_naval_action<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    task_force_id: &TaskForceId,
    target_hex: HexCoord,
    action: NavalAirAction,
    origin: ObjectiveOrigin,
) -> StepControl {
    match approach_adjacent_and_check_ready(context, engine, task_force_id, target_hex, origin) {
        Ok(true) => match context.try_validate_and_apply(
            engine,
            TurnAction::NavalAir { action },
            Some(origin),
        ) {
            ActionAttemptResult::StopRun => StepControl::StopRun,
            ActionAttemptResult::Committed | ActionAttemptResult::ValidationRejected => {
                StepControl::Continue
            }
        },
        Ok(false) => StepControl::Continue,
        Err(stop) => stop,
    }
}

/// Executes a `PatrolOrMove` naval mission.
fn execute_patrol_or_move<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    task_force_id: &TaskForceId,
    target_hex: HexCoord,
    origin: ObjectiveOrigin,
) -> StepControl {
    let scenario = engine.static_scenario().clone();
    let path_option = {
        let Some(view) = context.read_active_view(engine) else {
            return StepControl::StopRun;
        };
        let Some((sea_hex, has_acted)) = lookup_task_force_status(view, task_force_id) else {
            return StepControl::Continue;
        };
        if has_acted || sea_hex == target_hex {
            return StepControl::Continue;
        }
        context.pathfinding_cache.find_bounded_sea_path(
            view,
            &scenario,
            task_force_id,
            target_hex,
            SeaGoalMode::ExactHex,
        )
    };

    let Some(path) = path_option else {
        context.record_degraded_note(origin, DegradedObjectiveReason::UnreachableTarget);
        return StepControl::Continue;
    };

    if matches!(
        apply_task_force_move(context, engine, task_force_id, path, origin),
        ActionAttemptResult::StopRun
    ) {
        return StepControl::StopRun;
    }
    StepControl::Continue
}

/// Moves an off-route task force onto `route_id` via frontier-first approach, returning `Ok(true)`
/// iff it ends on-route and ready (`!has_acted`).
fn approach_convoy_route<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    scenario: &StaticScenario,
    task_force_id: &TaskForceId,
    route_id: &ConvoyRouteId,
    origin: ObjectiveOrigin,
) -> Result<bool, StepControl> {
    let Ok(route_zones) = scenario.convoy_route_sea_zones(route_id) else {
        return Ok(false);
    };
    let approach_path = {
        let Some(view) = context.read_active_view(engine) else {
            return Err(StepControl::StopRun);
        };
        context.pathfinding_cache.find_convoy_approach_path(
            view,
            scenario,
            task_force_id,
            route_zones,
        )
    };
    let Some(path) = approach_path else {
        context.record_degraded_note(origin, DegradedObjectiveReason::UnreachableTarget);
        return Ok(false);
    };
    match apply_task_force_move(context, engine, task_force_id, path, origin) {
        ActionAttemptResult::StopRun => return Err(StepControl::StopRun),
        ActionAttemptResult::ValidationRejected => return Ok(false),
        ActionAttemptResult::Committed => {}
    }

    let Some(fresh_status) = context
        .read_active_view(engine)
        .map(|view| lookup_task_force_status(view, task_force_id))
    else {
        return Err(StepControl::StopRun);
    };
    Ok(fresh_status.is_some_and(|(sea_hex, fresh_acted)| {
        !fresh_acted && is_sea_hex_on_convoy_route(scenario, sea_hex, route_id)
    }))
}

/// Executes a `ConvoyMission` (`Clear` directly, `Raid`/`Escort` via frontier-first approach).
fn execute_convoy_mission<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    task_force_id: &TaskForceId,
    route_id: &ConvoyRouteId,
    mission: ConvoyMissionKind,
    origin: ObjectiveOrigin,
) -> StepControl {
    let scenario = engine.static_scenario().clone();
    let Some(task_force_status) = context
        .read_active_view(engine)
        .map(|view| lookup_task_force_status(view, task_force_id))
    else {
        return StepControl::StopRun;
    };
    let Some((current_sea_hex, has_acted)) = task_force_status else {
        return StepControl::Continue;
    };
    if has_acted {
        return StepControl::Continue;
    }

    let ready_to_set_mission = if mission == ConvoyMissionKind::Clear
        || is_sea_hex_on_convoy_route(&scenario, current_sea_hex, route_id)
    {
        true
    } else {
        match approach_convoy_route(context, engine, &scenario, task_force_id, route_id, origin) {
            Ok(ready) => ready,
            Err(stop) => return stop,
        }
    };

    if ready_to_set_mission {
        let mission_action = TurnAction::NavalAir {
            action: NavalAirAction::SetConvoyMission {
                task_force_id: task_force_id.clone(),
                route_id: route_id.clone(),
                mission,
            },
        };
        if matches!(
            context.try_validate_and_apply(engine, mission_action, Some(origin)),
            ActionAttemptResult::StopRun
        ) {
            return StepControl::StopRun;
        }
    }

    StepControl::Continue
}

/// Executes an `EmbarkUnit` naval mission, re-verifying fresh `LandHex` status before moving or embarking.
fn execute_embark_unit<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    task_force_id: &TaskForceId,
    unit_id: &UnitId,
    origin: ObjectiveOrigin,
) -> StepControl {
    let Some(unit_coord) = context.read_active_view(engine).map(|view| {
        view.friendly_ground_units
            .get(unit_id)
            .and_then(|unit| match unit.location {
                GroundUnitLocationView::LandHex { coord } => Some(coord),
                GroundUnitLocationView::Embarked { .. } => None,
            })
    }) else {
        return StepControl::StopRun;
    };
    let Some(coastal_coord) = unit_coord else {
        return StepControl::Continue;
    };

    let ready_to_embark = match approach_adjacent_and_check_ready(
        context,
        engine,
        task_force_id,
        coastal_coord,
        origin,
    ) {
        Ok(ready) => ready,
        Err(stop) => return stop,
    };
    if !ready_to_embark {
        return StepControl::Continue;
    }

    let Some(still_on_land) = context.read_active_view(engine).map(|view| {
        view.friendly_ground_units.get(unit_id).is_some_and(|unit| {
            matches!(unit.location, GroundUnitLocationView::LandHex { coord } if coord == coastal_coord)
        })
    }) else {
        return StepControl::StopRun;
    };
    if !still_on_land {
        return StepControl::Continue;
    }

    let embark_action = TurnAction::NavalAir {
        action: NavalAirAction::EmbarkGroundUnit {
            unit_id: unit_id.clone(),
            task_force_id: task_force_id.clone(),
        },
    };
    if matches!(
        context.try_validate_and_apply(engine, embark_action, Some(origin)),
        ActionAttemptResult::StopRun
    ) {
        return StepControl::StopRun;
    }
    StepControl::Continue
}

/// Executes a `DisembarkUnit` or `AmphibiousLanding` mission after re-verifying carrier custody.
fn execute_embarked_dropoff<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    task_force_id: &TaskForceId,
    unit_id: &UnitId,
    target_hex: HexCoord,
    is_amphibious: bool,
    origin: ObjectiveOrigin,
) -> StepControl {
    let Some(embarked_on_carrier) = context.read_active_view(engine).map(|view| {
        view.friendly_ground_units.get(unit_id).is_some_and(|unit| {
            matches!(
                &unit.location,
                GroundUnitLocationView::Embarked {
                    task_force_id: carrier
                } if carrier == task_force_id
            )
        })
    }) else {
        return StepControl::StopRun;
    };
    if !embarked_on_carrier {
        return StepControl::Continue;
    }

    let action = if is_amphibious {
        NavalAirAction::AmphibiousAssault {
            task_force_id: task_force_id.clone(),
            unit_id: unit_id.clone(),
            target_hex,
        }
    } else {
        NavalAirAction::DisembarkGroundUnit {
            task_force_id: task_force_id.clone(),
            unit_id: unit_id.clone(),
            target_hex,
        }
    };
    approach_and_apply_naval_action(context, engine, task_force_id, target_hex, action, origin)
}

/// Executes Phase B `AssembleFleet` objectives in ascending original `objective_index` order.
fn execute_assemble_fleets<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    theater_command_id: &CommandNodeId,
    mut assemble_missions: Vec<(&NavalObjective, ObjectiveOrigin)>,
) -> StepControl {
    assemble_missions.sort_by_key(|(_, origin)| origin.objective_index);
    for (mission, origin) in assemble_missions {
        if engine.victor().is_some() {
            return StepControl::StopRun;
        }
        if let NavalObjective::AssembleFleet {
            port_hex,
            ship_ids,
            sea_hex,
            owner_nation,
        } = mission
        {
            let assemble_action = TurnAction::NavalAir {
                action: NavalAirAction::AssembleTaskForce {
                    port_hex: *port_hex,
                    ship_ids: ship_ids.clone(),
                    sea_hex: *sea_hex,
                    command_node_id: theater_command_id.clone(),
                    owner_nation: owner_nation.clone(),
                },
            };
            if matches!(
                context.try_validate_and_apply(engine, assemble_action, Some(origin)),
                ActionAttemptResult::StopRun
            ) {
                return StepControl::StopRun;
            }
        }
    }
    StepControl::Continue
}

/// Dispatches one non-`AssembleFleet` task-force mission.
fn execute_task_force_mission<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    mission: &NavalObjective,
    origin: ObjectiveOrigin,
) -> StepControl {
    match mission {
        NavalObjective::PatrolOrMove {
            task_force_id,
            target_hex,
        } => execute_patrol_or_move(context, engine, task_force_id, *target_hex, origin),
        NavalObjective::ConvoyMission {
            task_force_id,
            route_id,
            mission: convoy_kind,
        } => execute_convoy_mission(
            context,
            engine,
            task_force_id,
            route_id,
            *convoy_kind,
            origin,
        ),
        NavalObjective::EmbarkUnit {
            task_force_id,
            unit_id,
        } => execute_embark_unit(context, engine, task_force_id, unit_id, origin),
        NavalObjective::DisembarkUnit {
            task_force_id,
            unit_id,
            target_hex,
        } => execute_embarked_dropoff(
            context,
            engine,
            task_force_id,
            unit_id,
            *target_hex,
            false,
            origin,
        ),
        NavalObjective::AmphibiousLanding {
            task_force_id,
            unit_id,
            target_hex,
        } => execute_embarked_dropoff(
            context,
            engine,
            task_force_id,
            unit_id,
            *target_hex,
            true,
            origin,
        ),
        NavalObjective::NavalStrike {
            task_force_id,
            target_hex,
        } => approach_and_apply_naval_action(
            context,
            engine,
            task_force_id,
            *target_hex,
            NavalAirAction::NavalAttack {
                attacker_task_force_id: task_force_id.clone(),
                target_hex: *target_hex,
            },
            origin,
        ),
        NavalObjective::ReturnToPort {
            task_force_id,
            port_hex,
        } => approach_and_apply_naval_action(
            context,
            engine,
            task_force_id,
            *port_hex,
            NavalAirAction::DisbandTaskForce {
                task_force_id: task_force_id.clone(),
                port_hex: *port_hex,
            },
            origin,
        ),
        NavalObjective::AssembleFleet { .. } => StepControl::Continue,
    }
}

/// Executes Phase B surviving naval missions and returns the set of ground `UnitId`s claimed by
/// surviving `EmbarkUnit` objectives (which hold in place during Phase C).
pub(super) fn execute_naval_phase<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    theater_command_id: &CommandNodeId,
    missions: &[NavalObjective],
    origins: &[ObjectiveOrigin],
) -> (StepControl, BTreeSet<UnitId>) {
    let mut embark_claimed_units = BTreeSet::new();
    let mut assemble_missions = Vec::new();
    let mut task_force_missions = Vec::new();

    for (mission, &origin) in missions.iter().zip(origins.iter()) {
        if let NavalObjective::EmbarkUnit { unit_id, .. } = mission {
            embark_claimed_units.insert(unit_id.clone());
        }
        if matches!(mission, NavalObjective::AssembleFleet { .. }) {
            assemble_missions.push((mission, origin));
        } else {
            task_force_missions.push((mission, origin));
        }
    }

    if matches!(
        execute_assemble_fleets(context, engine, theater_command_id, assemble_missions),
        StepControl::StopRun
    ) {
        return (StepControl::StopRun, embark_claimed_units);
    }

    task_force_missions.sort_by(|(left, left_origin), (right, right_origin)| {
        mission_task_force_id(left)
            .cmp(&mission_task_force_id(right))
            .then_with(|| {
                left_origin
                    .objective_index
                    .cmp(&right_origin.objective_index)
            })
    });

    for (mission, origin) in task_force_missions {
        if engine.victor().is_some() {
            return (StepControl::StopRun, embark_claimed_units);
        }
        if matches!(
            execute_task_force_mission(context, engine, mission, origin),
            StepControl::StopRun
        ) {
            return (StepControl::StopRun, embark_claimed_units);
        }
    }

    (StepControl::Continue, embark_claimed_units)
}
