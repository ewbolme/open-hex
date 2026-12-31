//! The engine entry points: their preconditions and the dispatch to each rule module.

use sim_core::{HexId, MajorPowerId, NationId, NavalAirAction, PlayableSide, WorldState};

use crate::air_actions::{MissionOrder, rebase_air_wing, set_air_directive};
use crate::amphibious::{
    AssaultOrder, amphibious_assault, disembark_ground_unit, embark_ground_unit,
};
use crate::convoy::resolve_routes;
use crate::convoy_mission::set_convoy_mission;
use crate::diplomacy::is_active_nation;
use crate::error::NavalAirError;
use crate::facts_world::WorldFacts;
use crate::reconcile::reconcile_facility;
use crate::resets::{expire_interdiction, expire_missions};
use crate::rules::check_action;
use crate::support::support_ground_attack;
use crate::task_force_actions::{
    AssemblyOrder, assemble_task_force, disband_task_force, move_task_force, naval_attack,
};
use crate::types::NavalAirOutcome;

/// Rejects a call after a side has won.
fn require_running_match(world: &WorldState) -> Result<(), NavalAirError> {
    if world.turn_meta().victor.is_some() {
        Err(NavalAirError::precondition(
            "the match already has a victor",
        ))
    } else {
        Ok(())
    }
}

/// Rejects a call while the active power is unspawned or has capitulated.
fn require_active_power(world: &WorldState) -> Result<(), NavalAirError> {
    let active_nation = NationId::Major {
        id: world.active_power().clone(),
    };
    if is_active_nation(world, &active_nation) {
        Ok(())
    } else {
        Err(NavalAirError::precondition(
            "the active power is unspawned or has capitulated",
        ))
    }
}

/// Rejects a hex that is off the map or not land.
fn require_land_hex(world: &WorldState, hex: HexId) -> Result<(), NavalAirError> {
    let is_land = world
        .static_scenario()
        .static_hex(hex)
        .is_ok_and(|static_hex| !static_hex.terrain.is_sea());
    if is_land {
        Ok(())
    } else {
        Err(NavalAirError::precondition(
            "the hex is not a land hex on the map",
        ))
    }
}

/// Executes one naval or air action for the active power (design sections 2.4 to 2.8). It never
/// advances `action_seq`; the caller does that once after success.
///
/// Hidden forces never cause an error: the action succeeds with one of the outcomes the design
/// defines, such as a meeting engagement or a search.
///
/// # Errors
///
/// Returns `PreconditionFailed` without mutation when a side has won, when the active power is
/// unspawned or capitulated, or when the action breaks a rule that the validator checks. Any
/// other code is an internal fault after which the session must not continue.
pub fn execute_naval_air_action(
    world: &mut WorldState,
    action: &NavalAirAction,
) -> Result<NavalAirOutcome, NavalAirError> {
    require_running_match(world)?;
    require_active_power(world)?;
    check_action(&WorldFacts::new(world), action)
        .map_err(|breach| NavalAirError::precondition(breach.message))?;
    match action {
        NavalAirAction::AssembleTaskForce {
            ship_ids,
            sea_hex,
            command_node_id,
            owner_nation,
            ..
        } => assemble_task_force(
            world,
            &AssemblyOrder {
                ship_ids,
                sea_hex: *sea_hex,
                command_node_id,
                owner_nation,
            },
        ),
        NavalAirAction::DisbandTaskForce {
            task_force_id,
            port_hex,
        } => disband_task_force(world, task_force_id, *port_hex),
        NavalAirAction::MoveTaskForce {
            task_force_id,
            path,
        } => move_task_force(world, task_force_id, path),
        NavalAirAction::NavalAttack {
            attacker_task_force_id,
            target_hex,
        } => naval_attack(world, attacker_task_force_id, *target_hex),
        NavalAirAction::EmbarkGroundUnit {
            unit_id,
            task_force_id,
        } => embark_ground_unit(world, unit_id, task_force_id),
        NavalAirAction::DisembarkGroundUnit {
            task_force_id,
            unit_id,
            target_hex,
        } => disembark_ground_unit(world, task_force_id, unit_id, *target_hex),
        NavalAirAction::AmphibiousAssault {
            task_force_id,
            unit_id,
            target_hex,
        } => amphibious_assault(
            world,
            &AssaultOrder {
                task_force_id,
                unit_id,
                target_hex: *target_hex,
            },
        ),
        NavalAirAction::SetConvoyMission {
            task_force_id,
            route_id,
            mission,
        } => set_convoy_mission(world, task_force_id, route_id, *mission),
        NavalAirAction::RebaseAirWing {
            air_wing_id,
            target_airfield_hex,
        } => rebase_air_wing(world, air_wing_id, *target_airfield_hex),
        NavalAirAction::SetAirDirective {
            air_wing_id,
            directive,
            target_hex,
            radius_hexes,
        } => set_air_directive(
            world,
            &MissionOrder {
                air_wing_id,
                directive: *directive,
                target_hex: *target_hex,
                radius_hexes: *radius_hexes,
            },
        ),
    }
}

/// Resolves close air support sorties and shore bombardment for the active power's deliberate
/// attack on `target_hex`, then sets the world's combat support, or clears it when nothing
/// contributes (design section 2.7.4).
///
/// Call it inside the closure of the attack, after the attack has validated, and call
/// [`clear_ground_attack_support`] when the attack is over.
///
/// # Errors
///
/// Returns `PreconditionFailed` without mutation when a side has won, when the active power is
/// unspawned or capitulated, or when `target_hex` is off the map or not land. Any other code is
/// an internal fault; losses already committed are not undone.
pub fn resolve_ground_attack_support(
    world: &mut WorldState,
    target_hex: HexId,
) -> Result<NavalAirOutcome, NavalAirError> {
    require_running_match(world)?;
    require_active_power(world)?;
    require_land_hex(world, target_hex)?;
    support_ground_attack(world, target_hex)
}

/// Removes the combat support of the last attack. It cannot fail and works after a victory.
pub fn clear_ground_attack_support(world: &mut WorldState) {
    world.clear_combat_support();
}

/// Fights the raider and escort engagement of every active convoy route and overwrites the
/// interdiction of every route (design section 2.8). Call it once per round, after the last
/// power's turn.
///
/// # Errors
///
/// Returns `PreconditionFailed` without mutation when a side has won. Any other code is an
/// internal fault.
pub fn resolve_convoy_operations(world: &mut WorldState) -> Result<NavalAirOutcome, NavalAirError> {
    require_running_match(world)?;
    resolve_routes(world)
}

/// Clears every air directive and convoy mission of `power` and of every minor nation it
/// controls, capitulated or not, and leaves readiness unchanged. It works after a victory.
///
/// # Errors
///
/// Returns `PreconditionFailed` without mutation when `power` is not a major power of the
/// scenario. Any other code is an internal fault.
pub fn expire_power_missions(
    world: &mut WorldState,
    power: &MajorPowerId,
) -> Result<(), NavalAirError> {
    expire_missions(world, power)
}

/// Sets `air_interdiction` to zero on every land hex that is not owned by an active nation of
/// `starting_side`, which ends the interdiction that side inflicted in its last half. It works
/// after a victory.
///
/// # Errors
///
/// It has no precondition. Any error, `SimCoreError` or `IntegerOverflow`, is an internal fault.
pub fn expire_air_interdiction(
    world: &mut WorldState,
    starting_side: PlayableSide,
) -> Result<(), NavalAirError> {
    expire_interdiction(world, starting_side)
}

/// Relocates or destroys the ships docked and the air wings stationed at `hex` that may not stay
/// now that `new_owner` holds it (design section 2.9). The returned events are already
/// attributed, one for each side that lost or moved a force. A repeated call, or a call for an
/// owner that no longer holds the hex, changes nothing. It works after a victory.
///
/// # Errors
///
/// Returns `PreconditionFailed` without mutation when `hex` is off the map or not land. Any
/// other code is an internal fault.
pub fn reconcile_captured_facility(
    world: &mut WorldState,
    hex: HexId,
    new_owner: &NationId,
) -> Result<NavalAirOutcome, NavalAirError> {
    require_land_hex(world, hex)?;
    reconcile_facility(world, hex, new_owner)
}
