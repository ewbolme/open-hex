//! Rules of Task Force assembly, disbanding, movement and attack.

use std::collections::BTreeSet;

use fog_of_war::ValidationErrorCode;
use sim_core::{
    CommandNodeId, CommandNodeKind, EffectiveNavalStats, HexCoord, NationId, NavalShipClass,
    ShipId, TaskForceId, hex_distance,
};

use super::{
    RuleBreach, RuleResult, acting_task_force, has_friendly_owner, on_map, require_adjacent,
    require_controlled, require_fuel, require_no_storm, require_port, require_sea,
};
use crate::CARRIER_STRIKE_RANGE_HEXES;
use crate::facts::{RuleFacts, ShipFacts};
use crate::fuel::{task_force_attack_fuel, task_force_move_fuel};

/// Fields of an `AssembleTaskForce` action.
pub(super) struct Assembly<'action> {
    /// Port the ships leave.
    pub port_hex: HexCoord,
    /// Ships that form the Task Force.
    pub ship_ids: &'action [ShipId],
    /// Sea hex the Task Force forms in.
    pub sea_hex: HexCoord,
    /// Command node the Task Force reports to.
    pub command_node_id: &'action CommandNodeId,
    /// Nation that will own the Task Force.
    pub owner_nation: &'action NationId,
}

/// Returns the effective stats of every ship of a Task Force.
pub(super) fn ship_stats(
    facts: &impl RuleFacts,
    ships: &[ShipFacts],
) -> RuleResult<Vec<EffectiveNavalStats>> {
    ships
        .iter()
        .map(|ship| {
            facts
                .scenario()
                .effective_naval_stats(&ship.unit_type_id, ship.refit_tier)
                .map_err(RuleBreach::from)
        })
        .collect()
}

/// Checks `AssembleTaskForce`: a friendly port next to the sea hex, a non-empty list of distinct
/// controlled ships docked there, a controlled owner nation, and an operational command node of
/// the active power.
pub(super) fn check_assembly(facts: &impl RuleFacts, assembly: &Assembly<'_>) -> RuleResult {
    let mut docked_ships = Vec::new();
    for ship_id in assembly.ship_ids {
        let docked_ship = facts.port_ship(ship_id).ok_or(RuleBreach::new(
            ValidationErrorCode::UnknownVisibleEntity,
            "a ship is not among the active side's forces",
        ))?;
        require_controlled(facts, &docked_ship.ship.owner_nation)?;
        docked_ships.push(docked_ship);
    }
    let port = on_map(facts, assembly.port_hex)?;
    let sea = on_map(facts, assembly.sea_hex)?;
    require_port(facts, port)?;
    require_sea(facts, sea)?;
    if assembly.ship_ids.is_empty() {
        return Err(RuleBreach::new(
            ValidationErrorCode::InvalidTarget,
            "a task force needs at least one ship",
        ));
    }
    let distinct_ships: BTreeSet<&ShipId> = assembly.ship_ids.iter().collect();
    if distinct_ships.len() != assembly.ship_ids.len() {
        return Err(RuleBreach::new(
            ValidationErrorCode::RuleViolation,
            "a ship is listed more than once",
        ));
    }
    if docked_ships
        .iter()
        .any(|docked_ship| docked_ship.port_hex != assembly.port_hex)
    {
        return Err(RuleBreach::new(
            ValidationErrorCode::InvalidTarget,
            "a ship is not docked at the port",
        ));
    }
    require_controlled(facts, assembly.owner_nation)?;
    require_friendly_port(facts, port)?;
    require_adjacent(
        assembly.port_hex,
        assembly.sea_hex,
        "the sea hex is not adjacent to the port",
    )?;
    require_operational_node(facts, assembly.command_node_id)
}

/// Requires a port whose owner is friendly to the active power.
fn require_friendly_port(facts: &impl RuleFacts, port: sim_core::HexId) -> RuleResult {
    if has_friendly_owner(facts, port) {
        Ok(())
    } else {
        Err(RuleBreach::new(
            ValidationErrorCode::RuleViolation,
            "the port is not friendly",
        ))
    }
}

/// Requires a theater or field headquarters of the active power.
fn require_operational_node(facts: &impl RuleFacts, command_node_id: &CommandNodeId) -> RuleResult {
    let is_operational = facts.command_node(command_node_id).is_some_and(|node| {
        &node.major_power_id == facts.active_power()
            && matches!(
                node.kind,
                CommandNodeKind::TheaterBranchCommand | CommandNodeKind::FieldHq { .. }
            )
    });
    if is_operational {
        Ok(())
    } else {
        Err(RuleBreach::new(
            ValidationErrorCode::InvalidCommandNode,
            "the command node is not an operational node of the active power",
        ))
    }
}

/// Checks `DisbandTaskForce`: a friendly port next to the Task Force and nobody embarked. No
/// movement points are needed.
pub(super) fn check_disbanding(
    facts: &impl RuleFacts,
    task_force_id: &TaskForceId,
    port_hex: HexCoord,
) -> RuleResult {
    let task_force = acting_task_force(facts, task_force_id, true)?;
    let port = on_map(facts, port_hex)?;
    require_port(facts, port)?;
    require_friendly_port(facts, port)?;
    require_adjacent(
        task_force.sea_hex,
        port_hex,
        "the port is not adjacent to the task force",
    )?;
    if task_force.embarked_ground_units.is_empty() {
        Ok(())
    } else {
        Err(RuleBreach::new(
            ValidationErrorCode::RuleViolation,
            "a task force with embarked units cannot dock",
        ))
    }
}

/// Checks `MoveTaskForce`: a non-empty path of adjacent sea hexes without a repeat, no longer
/// than the movement points left, and fuel for the whole path. Hidden fleets on the path are not
/// looked at.
pub(super) fn check_move(
    facts: &impl RuleFacts,
    task_force_id: &TaskForceId,
    path: &[HexCoord],
) -> RuleResult {
    let task_force = acting_task_force(facts, task_force_id, true)?;
    let mut path_hexes = Vec::new();
    for step in path {
        path_hexes.push(on_map(facts, *step)?);
    }
    for path_hex in path_hexes {
        require_sea(facts, path_hex)?;
    }
    if path.is_empty() {
        return Err(RuleBreach::new(
            ValidationErrorCode::InvalidTarget,
            "the path is empty",
        ));
    }
    let steps = u8::try_from(path.len())
        .ok()
        .filter(|steps| *steps <= task_force.movement_points_remaining)
        .ok_or(RuleBreach::new(
            ValidationErrorCode::InsufficientMovementPoints,
            "the path is longer than the movement points left",
        ))?;
    require_connected_path(task_force.sea_hex, path)?;
    let stats = ship_stats(facts, &task_force.ships)?;
    require_fuel(facts, task_force_move_fuel(&stats, steps))
}

/// Requires every step to be adjacent to the one before and no hex to be visited twice.
fn require_connected_path(start: HexCoord, path: &[HexCoord]) -> RuleResult {
    let mut visited = BTreeSet::from([start]);
    let mut previous = start;
    for step in path {
        require_adjacent(previous, *step, "a step is not adjacent to the one before")?;
        if !visited.insert(*step) {
            return Err(RuleBreach::new(
                ValidationErrorCode::InvalidTarget,
                "the path visits a hex twice",
            ));
        }
        previous = *step;
    }
    Ok(())
}

/// Checks `NavalAttack`: a sea target at distance `0` or `1`, or up to the carrier strike range
/// with a carrier and no storm at either hex, and fuel. Whether a target is there is not checked.
pub(super) fn check_attack(
    facts: &impl RuleFacts,
    task_force_id: &TaskForceId,
    target_hex: HexCoord,
) -> RuleResult {
    let task_force = acting_task_force(facts, task_force_id, true)?;
    let target = on_map(facts, target_hex)?;
    require_sea(facts, target)?;
    let stats = ship_stats(facts, &task_force.ships)?;
    let distance = hex_distance(task_force.sea_hex, target_hex);
    let has_carrier = stats
        .iter()
        .any(|ship| ship.ship_class == NavalShipClass::Carrier);
    let reach = if has_carrier {
        CARRIER_STRIKE_RANGE_HEXES
    } else {
        1
    };
    if distance > reach {
        return Err(RuleBreach::new(
            ValidationErrorCode::InvalidTarget,
            "the target is out of reach",
        ));
    }
    if distance > 1 {
        require_no_storm(facts, on_map(facts, task_force.sea_hex)?, target)?;
    }
    require_fuel(facts, task_force_attack_fuel(&stats))
}
