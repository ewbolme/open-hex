//! The list of every identifier of a pack that a client may show to a player.

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::ScenarioBundle;

use super::material_places::places_by_material;

/// Returns every identifier that the pack gives to something.
pub(super) fn collect_identifiers(bundle: &ScenarioBundle) -> BTreeSet<&str> {
    let mut identifiers = BTreeSet::from([bundle.meta.scenario_id.as_str()]);
    identifiers.extend(world_identifiers(bundle));
    identifiers.extend(force_identifiers(bundle));
    identifiers.extend(economy_identifiers(bundle));
    identifiers.extend(event_and_staff_identifiers(bundle));
    identifiers
}

/// Lists the identifiers that are the keys of a table.
fn keys<Identifier: AsRef<str>, Entry>(
    table: &BTreeMap<Identifier, Entry>,
) -> impl Iterator<Item = &str> {
    table.keys().map(AsRef::as_ref)
}

/// Lists zones, sides and nations.
fn world_identifiers(bundle: &ScenarioBundle) -> impl Iterator<Item = &str> {
    keys(&bundle.map.sea_zones)
        .chain(keys(&bundle.weather.zones))
        .chain(keys(&bundle.factions.sides))
        .chain(keys(&bundle.factions.major_powers))
        .chain(keys(&bundle.factions.minor_nations))
}

/// Lists unit types, command nodes, forces and fixed attachments.
fn force_identifiers(bundle: &ScenarioBundle) -> impl Iterator<Item = &str> {
    let order_of_battle = &bundle.oob;
    let task_forces = order_of_battle.task_forces.values();
    let attachments = order_of_battle.fixed_attachments.iter();
    keys(&bundle.unit_types.ground)
        .chain(keys(&bundle.unit_types.naval))
        .chain(keys(&bundle.unit_types.air))
        .chain(keys(&order_of_battle.command_nodes))
        .chain(keys(&order_of_battle.ground_units))
        .chain(keys(&order_of_battle.port_ships))
        .chain(keys(&order_of_battle.task_forces))
        .chain(task_forces.flat_map(|task_force| keys(&task_force.ships)))
        .chain(keys(&order_of_battle.air_wings))
        .chain(attachments.map(|attachment| attachment.id.as_str()))
}

/// Lists materials, convoy routes and technology tracks.
fn economy_identifiers(bundle: &ScenarioBundle) -> impl Iterator<Item = &str> {
    places_by_material(bundle)
        .into_keys()
        .map(|material| material.as_str())
        .chain(keys(&bundle.economy.convoy_routes))
        .chain(keys(&bundle.tech.tracks))
}

/// Lists events, decision options, staff stages and roles.
fn event_and_staff_identifiers(bundle: &ScenarioBundle) -> impl Iterator<Item = &str> {
    let events = bundle.events.events.values();
    let decisions = events.filter_map(|event| event.decision_prompt.as_ref());
    let stages = bundle.roles.staff_cycle.iter();
    keys(&bundle.events.events)
        .chain(decisions.flat_map(|decision| keys(&decision.options)))
        .chain(stages.map(|stage| stage.stage_id.as_str()))
        .chain(bundle.roles.power_roles.values().flat_map(keys))
}
