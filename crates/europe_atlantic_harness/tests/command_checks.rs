//! The Command check on packs broken in one respect (goal G-5, design §2.5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::BTreeMap;

use common::{PackFault, assert_faults_are_found, major, released_pack, run_release_check, slug};
use europe_atlantic_harness::{AuthoringCheck, LoadedPack};
use scenario_schema::{CommandNodeDef, CommandNodeId, CommandNodeKind, NationId};

/// Adds a theatre of France that commands nothing.
fn add_french_theatre(pack: &mut LoadedPack, theatre: &str) -> CommandNodeId {
    let command_nodes = &mut pack.bundle.oob.command_nodes;
    let high_command = command_nodes
        .iter()
        .find(|(_, node)| {
            node.major_power_id.as_str() == "france"
                && node.kind == CommandNodeKind::NationalHighCommand
        })
        .expect("France has a high command")
        .0
        .clone();
    let theatre_id: CommandNodeId = slug(theatre);
    command_nodes.insert(
        theatre_id.clone(),
        CommandNodeDef {
            major_power_id: slug("france"),
            parent: Some(high_command),
            kind: CommandNodeKind::TheaterBranchCommand,
        },
    );
    theatre_id
}

/// Puts the first force of a major power under a theatre of another power and returns its
/// identifier. Each force is given as its identifier, its owner and its command node.
fn misplace_force<'oob, Identifier: ToString + 'oob>(
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeDef>,
    mut forces: impl Iterator<Item = (&'oob Identifier, &'oob NationId, &'oob mut CommandNodeId)>,
) -> String {
    let (force, owner, command_node) = forces
        .find(|(_, owner, _)| matches!(owner, NationId::Major { .. }))
        .expect("a major power has such a force");
    let (foreign_theatre, _) = command_nodes
        .iter()
        .filter(|(_, node)| node.kind == CommandNodeKind::TheaterBranchCommand)
        .find(|(_, node)| major(node.major_power_id.as_str()) != *owner)
        .expect("another power has a theatre");
    *command_node = foreign_theatre.clone();
    force.to_string()
}

/// Checks a theatre without forces and a force of each kind under another power's theatre.
#[test]
fn command_check_names_the_theatre_or_force_at_fault() {
    let faults: [PackFault; 5] = [
        ("a theatre without a force", |pack| {
            add_french_theatre(pack, "idle_theatre").to_string()
        }),
        ("a ground unit under another power", |pack| {
            let oob = &mut pack.bundle.oob;
            let units = oob.ground_units.iter_mut();
            misplace_force(
                &oob.command_nodes,
                units.map(|(id, unit)| (id, &unit.owner_nation, &mut unit.command_node_id)),
            )
        }),
        ("a ship in port under another power", |pack| {
            let oob = &mut pack.bundle.oob;
            let ships = oob.port_ships.iter_mut();
            misplace_force(
                &oob.command_nodes,
                ships.map(|(id, ship)| (id, &ship.owner_nation, &mut ship.command_node_id)),
            )
        }),
        ("a Task Force under another power", |pack| {
            let oob = &mut pack.bundle.oob;
            let task_forces = oob.task_forces.iter_mut();
            misplace_force(
                &oob.command_nodes,
                task_forces.map(|(id, task_force)| {
                    (
                        id,
                        &task_force.owner_nation,
                        &mut task_force.command_node_id,
                    )
                }),
            )
        }),
        ("an air wing under another power", |pack| {
            let oob = &mut pack.bundle.oob;
            let wings = oob.air_wings.iter_mut();
            misplace_force(
                &oob.command_nodes,
                wings.map(|(id, wing)| (id, &wing.owner_nation, &mut wing.command_node_id)),
            )
        }),
    ];
    assert_faults_are_found(AuthoringCheck::Command, &faults);
}

/// Checks that a theatre whose only force is under its field headquarters counts as in use.
#[test]
fn command_check_counts_forces_under_a_field_headquarters() {
    let mut pack = released_pack();
    let theatre = add_french_theatre(&mut pack, "spare_theatre");
    let headquarters: CommandNodeId = slug("spare_headquarters");
    let paris = pack.bundle.factions.major_powers["france"].capital_hex;
    let oob = &mut pack.bundle.oob;
    oob.command_nodes.insert(
        headquarters.clone(),
        CommandNodeDef {
            major_power_id: slug("france"),
            parent: Some(theatre),
            kind: CommandNodeKind::FieldHq { hex: paris },
        },
    );
    oob.ground_units
        .values_mut()
        .find(|unit| unit.owner_nation == major("france"))
        .expect("France has a ground unit")
        .command_node_id = headquarters;
    let failures = run_release_check(AuthoringCheck::Command, &pack);
    assert!(
        !failures
            .iter()
            .any(|failure| failure.item.contains("spare_theatre")),
        "{failures:?}"
    );
}
