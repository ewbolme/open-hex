//! Execution of `SetConvoyMission` (design section 2.8).

use sim_core::{
    ActiveConvoyMissionKind, ConvoyMissionAssignment, ConvoyMissionKind, ConvoyRouteId,
    TaskForceId, WorldState,
};

use crate::error::{NavalAirError, map_sim_error};
use crate::fleet::Squadron;
use crate::fuel::{spend_fuel, task_force_attack_fuel};
use crate::types::NavalAirOutcome;

/// Puts a Task Force on a raid or escort mission, which spends it for the turn, or clears its
/// mission for free.
///
/// # Errors
///
/// Returns `PreconditionFailed` when the Task Force is missing or the power cannot pay, and
/// `SimCoreError` when a mutator rejects a validated mission.
pub(crate) fn set_convoy_mission(
    world: &mut WorldState,
    task_force_id: &TaskForceId,
    route_id: &ConvoyRouteId,
    mission: ConvoyMissionKind,
) -> Result<NavalAirOutcome, NavalAirError> {
    let stored_mission = match mission {
        ConvoyMissionKind::Raid => ActiveConvoyMissionKind::Raid,
        ConvoyMissionKind::Escort => ActiveConvoyMissionKind::Escort,
        ConvoyMissionKind::Clear => {
            world
                .set_task_force_convoy_mission(task_force_id, None)
                .map_err(map_sim_error)?;
            return Ok(NavalAirOutcome::default());
        }
    };
    let squadron = Squadron::of_task_force(world, task_force_id)?;
    let stats: Vec<_> = squadron.ships.iter().map(|ship| ship.stats).collect();
    let power = world.active_power().clone();
    spend_fuel(world, &power, task_force_attack_fuel(&stats))?;
    let assignment = ConvoyMissionAssignment {
        route_id: route_id.clone(),
        mission: stored_mission,
    };
    world
        .set_task_force_convoy_mission(task_force_id, Some(assignment))
        .map_err(map_sim_error)?;
    world
        .set_task_force_mp_and_acted(task_force_id, 0, true)
        .map_err(map_sim_error)?;
    Ok(NavalAirOutcome::default())
}
