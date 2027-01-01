//! The accept and reject rules of the ten naval and air actions (design section 2.3.2).
//!
//! Every rule reads only [`RuleFacts`], so the validator and a direct engine call reach the same
//! verdict from what the active side may know.

mod air;
mod amphibious;
mod convoy;
mod naval;

use fog_of_war::ValidationErrorCode;
use sim_core::{
    AirWingId, HexCoord, HexId, NationId, NavalAirAction, SimError, TaskForceId, UnitId,
    hex_distance,
};

use crate::diplomacy::{is_controlled_by, is_friendly};
use crate::facts::{AirWingFacts, GroundUnitFacts, RuleFacts, TaskForceFacts};
use crate::weather::is_storm;

pub(crate) use convoy::{RouteState, is_on_route, may_escort, may_raid, route_state};

/// A broken rule: the validator's code and fixed text that names no entity or place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RuleBreach {
    /// Code that the validator returns.
    pub code: ValidationErrorCode,
    /// Fixed diagnostic text.
    pub message: &'static str,
}

impl RuleBreach {
    /// Builds a breach from its code and fixed text.
    pub(crate) const fn new(code: ValidationErrorCode, message: &'static str) -> Self {
        Self { code, message }
    }
}

impl From<SimError> for RuleBreach {
    /// Fails closed when a scenario lookup that the earlier checks should guarantee still fails.
    fn from(error: SimError) -> Self {
        Self::new(ValidationErrorCode::RuleViolation, error.message)
    }
}

/// Result of a rule check.
pub(crate) type RuleResult<T = ()> = Result<T, RuleBreach>;

/// Checks one action against every rule of its kind.
///
/// # Errors
///
/// Returns the first [`RuleBreach`] in the order of design section 2.3.2.
pub(crate) fn check_action(facts: &impl RuleFacts, action: &NavalAirAction) -> RuleResult {
    match action {
        NavalAirAction::AssembleTaskForce {
            port_hex,
            ship_ids,
            sea_hex,
            command_node_id,
            owner_nation,
        } => naval::check_assembly(
            facts,
            &naval::Assembly {
                port_hex: *port_hex,
                ship_ids,
                sea_hex: *sea_hex,
                command_node_id,
                owner_nation,
            },
        ),
        NavalAirAction::DisbandTaskForce {
            task_force_id,
            port_hex,
        } => naval::check_disbanding(facts, task_force_id, *port_hex),
        NavalAirAction::MoveTaskForce {
            task_force_id,
            path,
        } => naval::check_move(facts, task_force_id, path),
        NavalAirAction::NavalAttack {
            attacker_task_force_id,
            target_hex,
        } => naval::check_attack(facts, attacker_task_force_id, *target_hex),
        NavalAirAction::EmbarkGroundUnit {
            unit_id,
            task_force_id,
        } => amphibious::check_embarkation(facts, unit_id, task_force_id),
        NavalAirAction::DisembarkGroundUnit {
            task_force_id,
            unit_id,
            target_hex,
        } => amphibious::check_disembarkation(facts, task_force_id, unit_id, *target_hex),
        NavalAirAction::AmphibiousAssault {
            task_force_id,
            unit_id,
            target_hex,
        } => amphibious::check_assault(facts, task_force_id, unit_id, *target_hex),
        NavalAirAction::SetConvoyMission {
            task_force_id,
            route_id,
            mission,
        } => convoy::check_convoy_mission(facts, task_force_id, route_id, *mission),
        NavalAirAction::RebaseAirWing {
            air_wing_id,
            target_airfield_hex,
        } => air::check_rebase(facts, air_wing_id, *target_airfield_hex),
        NavalAirAction::SetAirDirective {
            air_wing_id,
            directive,
            target_hex,
            radius_hexes,
        } => air::check_directive(facts, air_wing_id, *directive, *target_hex, *radius_hexes),
    }
}

/// Requires `owner` to be the active power or an active minor nation it controls.
fn require_controlled(facts: &impl RuleFacts, owner: &NationId) -> RuleResult {
    if is_controlled_by(facts, owner, facts.active_power()) {
        Ok(())
    } else {
        Err(RuleBreach::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "the force is not controlled by the active power",
        ))
    }
}

/// Requires a force that has not used its action this turn.
fn require_unspent(has_acted: bool) -> RuleResult {
    if has_acted {
        Err(RuleBreach::new(
            ValidationErrorCode::AlreadyActed,
            "the force has already acted this turn",
        ))
    } else {
        Ok(())
    }
}

/// Finds a Task Force of the active side that the active power controls, unspent when
/// `must_be_unspent` is set.
fn acting_task_force(
    facts: &impl RuleFacts,
    task_force_id: &TaskForceId,
    must_be_unspent: bool,
) -> RuleResult<TaskForceFacts> {
    let task_force = facts.task_force(task_force_id).ok_or(RuleBreach::new(
        ValidationErrorCode::UnknownVisibleEntity,
        "the task force is not among the active side's forces",
    ))?;
    require_controlled(facts, &task_force.owner_nation)?;
    if must_be_unspent {
        require_unspent(task_force.has_acted)?;
    }
    Ok(task_force)
}

/// Finds an air wing of the active side that the active power controls, unspent when
/// `must_be_unspent` is set.
fn acting_air_wing(
    facts: &impl RuleFacts,
    air_wing_id: &AirWingId,
    must_be_unspent: bool,
) -> RuleResult<AirWingFacts> {
    let wing = facts.air_wing(air_wing_id).ok_or(RuleBreach::new(
        ValidationErrorCode::UnknownVisibleEntity,
        "the air wing is not among the active side's forces",
    ))?;
    require_controlled(facts, &wing.owner_nation)?;
    if must_be_unspent {
        require_unspent(wing.has_acted)?;
    }
    Ok(wing)
}

/// Finds an unspent ground unit of the active side that the active power controls.
fn acting_ground_unit(facts: &impl RuleFacts, unit_id: &UnitId) -> RuleResult<GroundUnitFacts> {
    let unit = facts.ground_unit(unit_id).ok_or(RuleBreach::new(
        ValidationErrorCode::UnknownVisibleEntity,
        "the ground unit is not among the active side's forces",
    ))?;
    require_controlled(facts, &unit.owner_nation)?;
    require_unspent(unit.has_acted)?;
    Ok(unit)
}

/// Converts a coordinate of an action to its hex, requiring it to be on the map.
fn on_map(facts: &impl RuleFacts, coordinate: HexCoord) -> RuleResult<HexId> {
    facts.scenario().hex_id(coordinate).map_err(|_| {
        RuleBreach::new(
            ValidationErrorCode::OutOfBounds,
            "a coordinate of the action is off the map",
        )
    })
}

/// Returns `true` when `hex` is ocean or coastal water.
fn is_sea(facts: &impl RuleFacts, hex: HexId) -> RuleResult<bool> {
    Ok(facts.scenario().static_hex(hex)?.terrain.is_sea())
}

/// Requires a sea hex.
fn require_sea(facts: &impl RuleFacts, hex: HexId) -> RuleResult {
    if is_sea(facts, hex)? {
        Ok(())
    } else {
        Err(RuleBreach::new(
            ValidationErrorCode::InvalidTerrain,
            "the hex is not a sea hex",
        ))
    }
}

/// Requires a land hex.
fn require_land(facts: &impl RuleFacts, hex: HexId) -> RuleResult {
    if is_sea(facts, hex)? {
        Err(RuleBreach::new(
            ValidationErrorCode::InvalidTerrain,
            "the hex is not a land hex",
        ))
    } else {
        Ok(())
    }
}

/// Requires a land hex with a port.
fn require_port(facts: &impl RuleFacts, hex: HexId) -> RuleResult {
    let static_hex = facts.scenario().static_hex(hex)?;
    if static_hex.terrain.is_sea() || static_hex.port_level == 0 {
        Err(RuleBreach::new(
            ValidationErrorCode::InvalidTerrain,
            "the hex is not a land hex with a port",
        ))
    } else {
        Ok(())
    }
}

/// Requires two hexes that share an edge.
fn require_adjacent(first: HexCoord, second: HexCoord, message: &'static str) -> RuleResult {
    if hex_distance(first, second) == 1 {
        Ok(())
    } else {
        Err(RuleBreach::new(ValidationErrorCode::InvalidTarget, message))
    }
}

/// Returns `true` when the owner of `hex` is friendly to the active power.
fn has_friendly_owner(facts: &impl RuleFacts, hex: HexId) -> bool {
    facts
        .hex_owner(hex)
        .is_some_and(|owner| is_friendly(facts, facts.active_power(), &owner))
}

/// Returns `true` when the weather that the facts report at `hex` is a storm.
fn is_storm_at(facts: &impl RuleFacts, hex: HexId) -> bool {
    is_storm(facts.weather_at(hex))
}

/// Requires that neither hex is in a storm.
fn require_no_storm(facts: &impl RuleFacts, first: HexId, second: HexId) -> RuleResult {
    if is_storm_at(facts, first) || is_storm_at(facts, second) {
        Err(RuleBreach::new(
            ValidationErrorCode::RuleViolation,
            "a storm prevents the action",
        ))
    } else {
        Ok(())
    }
}

/// Requires the active power to hold at least `cost` fuel.
fn require_fuel(facts: &impl RuleFacts, cost: i64) -> RuleResult {
    if cost > 0 && facts.active_power_fuel().unwrap_or(0) < cost {
        Err(RuleBreach::new(
            ValidationErrorCode::InsufficientResources,
            "the active power lacks the fuel for the action",
        ))
    } else {
        Ok(())
    }
}
