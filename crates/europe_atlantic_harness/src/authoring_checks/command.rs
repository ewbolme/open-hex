//! The Command check: every theatre has a force, and every force of a major power is under its
//! own power.

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{CommandNodeDef, CommandNodeId, CommandNodeKind, NationId, OobSpec};

use super::Fault;
use crate::loaded_pack::LoadedPack;

/// A force of any kind, reduced to what the command rules need.
struct Force<'pack> {
    /// Identifier of the unit, ship, Task Force or air wing.
    identifier: &'pack str,
    /// Nation that owns the force.
    owner: &'pack NationId,
    /// Command node that the force reports to.
    command_node: &'pack CommandNodeId,
}

/// Finds idle theatres and forces of a major power outside its own command tree.
pub(super) fn find_faults(pack: &LoadedPack) -> Vec<Fault> {
    let order_of_battle = &pack.bundle.oob;
    let forces = list_forces(order_of_battle);
    let mut faults = find_idle_theatres(&order_of_battle.command_nodes, &forces);
    faults.extend(find_misplaced_forces(
        &order_of_battle.command_nodes,
        &forces,
    ));
    faults
}

/// Lists the ground units, ships in port, Task Forces and air wings of the start position.
fn list_forces(order_of_battle: &OobSpec) -> Vec<Force<'_>> {
    let ground_units = order_of_battle.ground_units.iter();
    let port_ships = order_of_battle.port_ships.iter();
    let task_forces = order_of_battle.task_forces.iter();
    let air_wings = order_of_battle.air_wings.iter();
    ground_units
        .map(|(id, unit)| (id.as_str(), &unit.owner_nation, &unit.command_node_id))
        .chain(
            port_ships.map(|(id, ship)| (id.as_str(), &ship.owner_nation, &ship.command_node_id)),
        )
        .chain(task_forces.map(|(id, task_force)| {
            let command_node = &task_force.command_node_id;
            (id.as_str(), &task_force.owner_nation, command_node)
        }))
        .chain(air_wings.map(|(id, wing)| (id.as_str(), &wing.owner_nation, &wing.command_node_id)))
        .map(|(identifier, owner, command_node)| Force {
            identifier,
            owner,
            command_node,
        })
        .collect()
}

/// Finds the theatres that command no force, directly or through a field headquarters.
fn find_idle_theatres(
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeDef>,
    forces: &[Force<'_>],
) -> Vec<Fault> {
    let commanding_nodes: BTreeSet<&CommandNodeId> = forces
        .iter()
        .flat_map(|force| chain_of_command(command_nodes, force.command_node))
        .collect();
    command_nodes
        .iter()
        .filter(|(_, node)| node.kind == CommandNodeKind::TheaterBranchCommand)
        .filter(|(node_id, _)| !commanding_nodes.contains(node_id))
        .map(|(node_id, _)| {
            Fault::new(
                node_id.as_str(),
                "the theatre commands no force; put a unit, ship or air wing under it or remove it",
            )
        })
        .collect()
}

/// Lists a command node and the nodes above it.
fn chain_of_command<'pack>(
    command_nodes: &'pack BTreeMap<CommandNodeId, CommandNodeDef>,
    lowest_node: &'pack CommandNodeId,
) -> impl Iterator<Item = &'pack CommandNodeId> {
    std::iter::successors(Some(lowest_node), |node_id| {
        command_nodes.get(*node_id)?.parent.as_ref()
    })
    // A pack that the schema rejects may have nodes above each other in a circle.
    .take(command_nodes.len())
}

/// Finds the forces of a major power whose command node belongs to another power or is missing.
fn find_misplaced_forces(
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeDef>,
    forces: &[Force<'_>],
) -> Vec<Fault> {
    let mut faults = Vec::new();
    for force in forces {
        let NationId::Major { id: owner } = force.owner else {
            continue;
        };
        let commanding_power = command_nodes
            .get(force.command_node)
            .map(|node| &node.major_power_id);
        if commanding_power != Some(owner) {
            faults.push(Fault::new(
                force.identifier,
                format!(
                    "the force belongs to {owner}, but {} is not a command node of {owner}; \
                     put it under a theatre or field headquarters of {owner}",
                    force.command_node
                ),
            ));
        }
    }
    faults
}
