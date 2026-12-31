//! Execution of embarking, disembarking and amphibious assault (design section 2.6).

use fog_of_war::CombatDomain;
use ground_and_supply::{
    GroundCombatRequest, attack_fuel_cost, capture_land_hex, resolve_ground_combat,
};
use sim_core::{HexCoord, HexId, NationId, TaskForceId, UnitId, WorldState};

use crate::diplomacy::can_be_fought;
use crate::error::{NavalAirError, map_ground_error, map_sim_error};
use crate::fuel::spend_fuel;
use crate::sea::reveal;
use crate::sides::active_side_id;
use crate::support::{coastal_battery_total, support_ground_attack};
use crate::types::NavalAirOutcome;
use crate::{
    AMPHIBIOUS_ASSAULT_PENALTY_BPS, COASTAL_DEFENSE_BPS_PER_POINT, MAX_COASTAL_DEFENSE_BPS,
    PHASE_AMPHIBIOUS_COMBAT,
};

/// Ends a Task Force's movement for the turn but leaves its action, so it can load or land
/// another unit.
fn anchor_task_force(
    world: &mut WorldState,
    task_force_id: &TaskForceId,
) -> Result<HexId, NavalAirError> {
    let task_force = world
        .entities()
        .task_forces
        .get(task_force_id)
        .ok_or(NavalAirError::precondition("the task force does not exist"))?;
    let (sea_hex, has_acted) = (task_force.sea_hex, task_force.has_acted);
    world
        .set_task_force_mp_and_acted(task_force_id, 0, has_acted)
        .map_err(map_sim_error)?;
    Ok(sea_hex)
}

/// Loads a unit from the shore; it loses its entrenchment and is spent for the turn.
///
/// # Errors
///
/// Returns `SimCoreError` when a mutator rejects a validated embarkation.
pub(crate) fn embark_ground_unit(
    world: &mut WorldState,
    unit_id: &UnitId,
    task_force_id: &TaskForceId,
) -> Result<NavalAirOutcome, NavalAirError> {
    world
        .entrench_ground_unit(unit_id, 0, true)
        .map_err(map_sim_error)?;
    world
        .embark_ground_unit(unit_id, task_force_id)
        .map_err(map_sim_error)?;
    world
        .set_ground_unit_mp_and_acted(unit_id, 0, true)
        .map_err(map_sim_error)?;
    anchor_task_force(world, task_force_id)?;
    Ok(NavalAirOutcome::default())
}

/// Lands a unit on a friendly coast; it is spent for the turn. A unit of a non-active nation on
/// the target, which the validator cannot see, stops the landing and the unit stays aboard.
///
/// # Errors
///
/// Returns `SimCoreError` when a mutator rejects a validated landing.
pub(crate) fn disembark_ground_unit(
    world: &mut WorldState,
    task_force_id: &TaskForceId,
    unit_id: &UnitId,
    target_hex: HexCoord,
) -> Result<NavalAirOutcome, NavalAirError> {
    let target = world.hex_id(target_hex).map_err(map_sim_error)?;
    if world.ground_unit_at(target).is_some() {
        // Only a unit of a non-active nation, which no view lists, can stand here unrefused.
        keep_unit_aboard(world, unit_id)?;
    } else {
        world
            .disembark_ground_unit(unit_id, target)
            .map_err(map_sim_error)?;
    }
    anchor_task_force(world, task_force_id)?;
    Ok(NavalAirOutcome::default())
}

/// Spends a unit whose landing was stopped: it stays aboard and cannot act again this turn.
fn keep_unit_aboard(world: &mut WorldState, unit_id: &UnitId) -> Result<(), NavalAirError> {
    world
        .set_ground_unit_mp_and_acted(unit_id, 0, true)
        .map_err(map_sim_error)
}

/// What the landing unit finds on the target hex.
enum Shore {
    /// No unit holds the hex.
    Empty,
    /// A hostile unit under an active controlling power holds the hex and is fought.
    Defended(UnitId),
    /// A unit that cannot be fought holds the hex, which the active side could not see.
    HeldByBystander,
}

/// Looks at the live target hex.
fn shore_at(world: &WorldState, target: HexId) -> Shore {
    let Some(occupant_id) = world.ground_unit_at(target) else {
        return Shore::Empty;
    };
    let is_fought = world
        .entities()
        .ground_units
        .get(occupant_id)
        .is_some_and(|occupant| can_be_fought(world, world.active_power(), &occupant.owner_nation));
    if is_fought {
        Shore::Defended(occupant_id.clone())
    } else {
        Shore::HeldByBystander
    }
}

/// Fields of a validated `AmphibiousAssault` action.
pub(crate) struct AssaultOrder<'action> {
    /// Task Force that carries the unit.
    pub task_force_id: &'action TaskForceId,
    /// Unit that lands.
    pub unit_id: &'action UnitId,
    /// Land hex to take.
    pub target_hex: HexCoord,
}

/// Lands a unit on a coast that is hostile or unowned: fights its defender with support, takes
/// it without combat when empty, or stays aboard when an unseen unit that cannot be fought holds
/// it.
///
/// # Errors
///
/// Returns `PreconditionFailed` when a force is missing or the power cannot pay, and a ground
/// or `SimCoreError` code when a later step fails, which is an internal fault.
pub(crate) fn amphibious_assault(
    world: &mut WorldState,
    order: &AssaultOrder<'_>,
) -> Result<NavalAirOutcome, NavalAirError> {
    let target = world.hex_id(order.target_hex).map_err(map_sim_error)?;
    let unit =
        world
            .entities()
            .ground_units
            .get(order.unit_id)
            .ok_or(NavalAirError::precondition(
                "the ground unit does not exist",
            ))?;
    let owner_nation = unit.owner_nation.clone();
    let fuel_use = world
        .static_scenario()
        .effective_ground_stats(&unit.unit_type_id, unit.refit_tier)
        .map_err(map_sim_error)?
        .fuel_use;
    let shore = shore_at(world, target);
    let power = world.active_power().clone();
    let own_side = active_side_id(world)?;

    spend_fuel(world, &power, attack_fuel_cost(fuel_use))?;
    let sea_hex = anchor_task_force(world, order.task_force_id)?;
    let outcome = match shore {
        Shore::Empty => take_empty_shore(world, order.unit_id, target, &owner_nation),
        Shore::Defended(defender_id) => {
            storm_shore(world, order.unit_id, sea_hex, &defender_id, target)
        }
        Shore::HeldByBystander => keep_unit_aboard(world, order.unit_id)
            .and_then(|()| reveal(world, &own_side, &[target]))
            .map(|()| NavalAirOutcome::default()),
    };
    // Support never outlives the assault, also when a later step failed.
    world.clear_combat_support();
    outcome
}

/// Lands on an empty hex and captures it.
fn take_empty_shore(
    world: &mut WorldState,
    unit_id: &UnitId,
    target: HexId,
    owner_nation: &NationId,
) -> Result<NavalAirOutcome, NavalAirError> {
    world
        .disembark_ground_unit(unit_id, target)
        .map_err(map_sim_error)?;
    let capture = capture_land_hex(world, target, owner_nation).map_err(map_ground_error)?;
    Ok(NavalAirOutcome {
        events: capture.events,
        combat_reports: Vec::new(),
    })
}

/// Fights the defender of the target hex with support and the landing modifiers.
fn storm_shore(
    world: &mut WorldState,
    unit_id: &UnitId,
    sea_hex: HexId,
    defender_id: &UnitId,
    target: HexId,
) -> Result<NavalAirOutcome, NavalAirError> {
    let battery_bonus = i64::from(coastal_battery_total(world, target))
        .saturating_mul(i64::from(COASTAL_DEFENSE_BPS_PER_POINT))
        .min(i64::from(MAX_COASTAL_DEFENSE_BPS));
    let request = GroundCombatRequest {
        domain: CombatDomain::Amphibious,
        phase_id: PHASE_AMPHIBIOUS_COMBAT,
        attacker_id: unit_id.clone(),
        attacker_hex: sea_hex,
        defender_id: defender_id.clone(),
        target_hex: target,
        allow_combat_support: true,
        allow_retreat: true,
        allow_advance_and_capture: true,
        extra_attacker_bps: AMPHIBIOUS_ASSAULT_PENALTY_BPS,
        extra_defender_bps: i32::try_from(battery_bonus).unwrap_or(MAX_COASTAL_DEFENSE_BPS),
    };
    let mut outcome = support_ground_attack(world, target)?;
    let combat = resolve_ground_combat(world, &request).map_err(map_ground_error)?;
    outcome.events.extend(combat.events);
    outcome.combat_reports.extend(combat.combat_reports);
    Ok(outcome)
}
