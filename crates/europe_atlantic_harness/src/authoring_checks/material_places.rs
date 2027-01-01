//! Every material that a pack names, with the places where it stands.

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{
    EconomySpec, EventEffect, EventsSpec, MaterialId, MaterialMap, ScenarioBundle, UnitTypeId,
    UnitTypesSpec,
};

use super::event_effects::all_effects;
use crate::hex_label::hex_id_label;

/// A table of materials and the words that say where it stands in the pack.
type MaterialTable<'pack> = (String, &'pack MaterialMap);

/// Returns every material that the pack names, each with the places where it appears.
pub(super) fn places_by_material(
    bundle: &ScenarioBundle,
) -> BTreeMap<&MaterialId, BTreeSet<String>> {
    let mut tables = unit_type_tables(&bundle.unit_types);
    tables.extend(economy_tables(&bundle.economy, bundle.map.width));
    tables.extend(event_tables(&bundle.events));
    let mut places: BTreeMap<&MaterialId, BTreeSet<String>> = BTreeMap::new();
    for (place, materials) in tables {
        for material in materials.keys() {
            places.entry(material).or_default().insert(place.clone());
        }
    }
    places
}

/// Lists the build and refit costs of every unit type.
fn unit_type_tables(unit_types: &UnitTypesSpec) -> Vec<MaterialTable<'_>> {
    let ground_types = unit_types.ground.iter();
    let naval_types = unit_types.naval.iter();
    let air_types = unit_types.air.iter();
    ground_types
        .map(|(id, costs)| (id, &costs.material_costs, &costs.refit_material_costs))
        .chain(
            naval_types.map(|(id, costs)| (id, &costs.material_costs, &costs.refit_material_costs)),
        )
        .chain(
            air_types.map(|(id, costs)| (id, &costs.material_costs, &costs.refit_material_costs)),
        )
        .flat_map(|(unit_type, build, refit)| name_cost_tables(unit_type, build, refit))
        .collect()
}

/// Names the two cost tables of a unit type.
fn name_cost_tables<'pack>(
    unit_type: &UnitTypeId,
    build: &'pack MaterialMap,
    refit: &'pack MaterialMap,
) -> [MaterialTable<'pack>; 2] {
    [
        (format!("the cost of {unit_type}"), build),
        (format!("the refit cost of {unit_type}"), refit),
    ]
}

/// Lists the recipe, stockpiles, deposits and convoy cargoes; a deposit is named by its `(x, y)`
/// on a map of `map_width` columns, as `data/economy.toml` states it.
fn economy_tables(economy: &EconomySpec, map_width: u16) -> Vec<MaterialTable<'_>> {
    let recipe = (
        "the factory recipe".to_owned(),
        &economy.factory_rules.input_recipe,
    );
    let stockpiles = economy
        .initial_stockpiles
        .iter()
        .map(|(power, stockpile)| (format!("the stockpile of {power}"), &stockpile.materials));
    let deposits = economy.deposit_hexes.iter().map(|(hex_id, deposit)| {
        (
            format!("the deposit of hex {}", hex_id_label(*hex_id, map_width)),
            &deposit.yield_per_turn,
        )
    });
    let cargoes = economy
        .convoy_routes
        .iter()
        .map(|(route_id, route)| (format!("the convoy {route_id}"), &route.materials));
    std::iter::once(recipe)
        .chain(stockpiles)
        .chain(deposits)
        .chain(cargoes)
        .collect()
}

/// Lists the grants of every event and decision option.
fn event_tables(events: &EventsSpec) -> Vec<MaterialTable<'_>> {
    let mut tables = Vec::new();
    for (event_id, event) in &events.events {
        for effect in all_effects(event) {
            if let EventEffect::GrantResources { materials, .. } = effect {
                tables.push((format!("a grant of the event {event_id}"), materials));
            }
        }
    }
    tables
}
