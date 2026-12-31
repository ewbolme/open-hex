//! Writing a fleet's planned losses to the world: damage, experience, sinkings and the fleet's
//! part of the combat report.

use std::collections::{BTreeMap, BTreeSet};

use fog_of_war::{CombatParticipantRef, RawCombatParticipant};
use sim_core::{HexCoord, NationId, ShipId, TaskForceId, UnitId, WorldState};

use crate::ENGAGEMENT_XP_GAIN;
use crate::error::{NavalAirError, map_sim_error};
use crate::fleet::Squadron;
use crate::reports::{GroupResult, participant};

/// Returns the owners of the ground units aboard a Task Force.
fn passenger_owners(world: &WorldState, task_force_id: &TaskForceId) -> BTreeMap<UnitId, NationId> {
    let entities = world.entities();
    let Some(task_force) = entities.task_forces.get(task_force_id) else {
        return BTreeMap::new();
    };
    task_force
        .embarked_ground_units
        .iter()
        .filter_map(|unit_id| {
            let unit = entities.ground_units.get(unit_id)?;
            Some((unit_id.clone(), unit.owner_nation.clone()))
        })
        .collect()
}

/// Writes the hit points and experience of the surviving ships of one Task Force.
///
/// Survivors gain `ENGAGEMENT_XP_GAIN` when `grants_experience` is set.
fn write_survivors(
    world: &mut WorldState,
    task_force_id: &TaskForceId,
    squadron: &Squadron,
    grants_experience: bool,
) -> Result<(), NavalAirError> {
    for ship in &squadron.ships {
        let is_unchanged = ship.loss_bps == 0 && !grants_experience;
        if ship.remaining_bps() == 0 || is_unchanged {
            continue;
        }
        let veterancy = if grants_experience {
            ship.veterancy.gain(ENGAGEMENT_XP_GAIN)
        } else {
            ship.veterancy
        };
        world
            .set_task_force_ship_hp_and_xp(
                task_force_id,
                &ship.ship_id,
                ship.remaining_bps(),
                veterancy,
                None,
            )
            .map_err(map_sim_error)?;
    }
    Ok(())
}

/// Sinks the ships of one Task Force that reached zero and lists what was destroyed: the Task
/// Force when no ship is left, the ships, and the embarked units that no longer fit.
fn sink_lost_ships(
    world: &mut WorldState,
    task_force_id: &TaskForceId,
    squadron: &Squadron,
    hex: HexCoord,
) -> Result<Vec<RawCombatParticipant>, NavalAirError> {
    let sunk_ships: BTreeSet<ShipId> = squadron
        .ships
        .iter()
        .filter(|ship| ship.remaining_bps() == 0)
        .map(|ship| ship.ship_id.clone())
        .collect();
    let mut destroyed = Vec::new();
    if sunk_ships.is_empty() {
        return Ok(destroyed);
    }
    let owners_of_passengers = passenger_owners(world, task_force_id);
    let drowned_units = world
        .sink_ships_in_task_force(task_force_id, &sunk_ships)
        .map_err(map_sim_error)?;
    if sunk_ships.len() == squadron.ships.len() {
        let task_force_entry = CombatParticipantRef::TaskForce {
            id: task_force_id.clone(),
        };
        destroyed.push(participant(task_force_entry, &squadron.owner_nation, hex));
    }
    for ship in &squadron.ships {
        if sunk_ships.contains(&ship.ship_id) {
            let ship_entry = CombatParticipantRef::Ship {
                id: ship.ship_id.clone(),
            };
            destroyed.push(participant(ship_entry, &ship.owner_nation, hex));
        }
    }
    for unit_id in drowned_units {
        let owner_nation = owners_of_passengers
            .get(&unit_id)
            .unwrap_or(&squadron.owner_nation);
        let unit_entry = CombatParticipantRef::GroundUnit { id: unit_id };
        destroyed.push(participant(unit_entry, owner_nation, hex));
    }
    Ok(destroyed)
}

/// Writes the planned losses of one Task Force, sinks its ships that reached zero and returns
/// its part of the report.
fn commit_squadron(
    world: &mut WorldState,
    squadron: &Squadron,
    grants_experience: bool,
) -> Result<GroupResult, NavalAirError> {
    let task_force_id = squadron.task_force_id.as_ref().ok_or(NavalAirError::new(
        crate::NavalAirErrorCode::SimCoreError,
        "a task force took losses before it was formed",
    ))?;
    let hex = world.hex_coord(squadron.sea_hex).map_err(map_sim_error)?;
    let task_force_entry = CombatParticipantRef::TaskForce {
        id: task_force_id.clone(),
    };
    write_survivors(world, task_force_id, squadron, grants_experience)?;
    Ok(GroupResult {
        participants: vec![participant(task_force_entry, &squadron.owner_nation, hex)],
        losses_bps: squadron
            .ships
            .iter()
            .map(|ship| u32::from(ship.lost_bps()))
            .sum(),
        destroyed: sink_lost_ships(world, task_force_id, squadron, hex)?,
    })
}

/// Writes the planned losses of a fleet and returns its part of the report.
///
/// # Errors
///
/// Returns `SimCoreError` when a mutator rejects a write, which is an internal fault.
pub(crate) fn commit_fleet(
    world: &mut WorldState,
    fleet: &[Squadron],
    grants_experience: bool,
) -> Result<GroupResult, NavalAirError> {
    let mut result = GroupResult::default();
    for squadron in fleet {
        result.merge(commit_squadron(world, squadron, grants_experience)?);
    }
    Ok(result)
}
