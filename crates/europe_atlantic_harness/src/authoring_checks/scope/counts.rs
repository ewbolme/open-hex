//! Counts over the whole pack and the bounds that the design sets for them.

use std::ops::RangeInclusive;

use scenario_schema::{NationId, NavalShipClass, OobSpec, ScenarioBundle};

use super::super::Fault;
use super::super::material_places::places_by_material;

/// Ship classes as the pack writes them, each with the number of unit types it needs.
const SHIP_CLASSES: [(NavalShipClass, &str, usize); 5] = [
    (NavalShipClass::Surface, "surface", 2),
    (NavalShipClass::Capital, "capital", 1),
    (NavalShipClass::Carrier, "carrier", 1),
    (NavalShipClass::Submarine, "submarine", 1),
    (NavalShipClass::Transport, "transport", 1),
];

/// Finds the counts that lie outside the bounds of the design.
pub(super) fn find_faults(bundle: &ScenarioBundle) -> Vec<Fault> {
    let content_counts = world_and_unit_counts(bundle)
        .into_iter()
        .chain(economy_and_event_counts(bundle))
        .filter_map(|(item, count, bounds)| check_count(item, count, &bounds));
    content_counts
        .chain(find_ship_class_shortfalls(bundle))
        .collect()
}

/// Finds the ship classes with too few naval unit types.
fn find_ship_class_shortfalls(bundle: &ScenarioBundle) -> impl Iterator<Item = Fault> {
    SHIP_CLASSES
        .iter()
        .filter_map(|(ship_class, name, minimum)| {
            let ship_types = bundle.unit_types.naval.values();
            let count = ship_types
                .filter(|ship_type| ship_type.ship_class == *ship_class)
                .count();
            (count < *minimum).then(|| {
                Fault::new(
                    *name,
                    format!(
                        "data/unit_types.toml has {count} naval unit types of ship_class \"{name}\" \
                         and needs at least {minimum}; add a naval unit type of that class"
                    ),
                )
            })
        })
}

/// An item with its count and the bounds of that count.
type BoundedCount = (&'static str, usize, RangeInclusive<usize>);

/// Counts zones, unit types and starting forces.
fn world_and_unit_counts(bundle: &ScenarioBundle) -> [BoundedCount; 8] {
    let unit_types = &bundle.unit_types;
    let order_of_battle = &bundle.oob;
    let ships = count_ships(order_of_battle, |_| true);
    [
        ("sea zones", bundle.map.sea_zones.len(), 30..=60),
        ("weather zones", bundle.weather.zones.len(), 6..=12),
        ("ground unit types", unit_types.ground.len(), at_least(6)),
        ("naval unit types", unit_types.naval.len(), at_least(6)),
        ("air unit types", unit_types.air.len(), at_least(4)),
        (
            "ground units",
            order_of_battle.ground_units.len(),
            at_least(400),
        ),
        ("ships", ships, at_least(100)),
        ("air wings", order_of_battle.air_wings.len(), at_least(50)),
    ]
}

/// Counts materials, deposits, routes, technology tracks, events and decisions.
fn economy_and_event_counts(bundle: &ScenarioBundle) -> [BoundedCount; 6] {
    let economy = &bundle.economy;
    let events = &bundle.events.events;
    let decisions = events
        .values()
        .filter(|event| event.decision_prompt.is_some())
        .count();
    [
        ("materials", places_by_material(bundle).len(), 2..=4),
        ("deposits", economy.deposit_hexes.len(), at_least(30)),
        ("convoy routes", economy.convoy_routes.len(), at_least(5)),
        ("technology tracks", bundle.tech.tracks.len(), at_least(4)),
        ("events", events.len(), at_least(13)),
        ("decisions", decisions, at_least(3)),
    ]
}

/// Builds the bounds of a count that has a minimum only.
pub(super) fn at_least(minimum: usize) -> RangeInclusive<usize> {
    minimum..=usize::MAX
}

/// Reports a count outside its bounds.
pub(super) fn check_count(
    item: impl Into<String>,
    count: usize,
    bounds: &RangeInclusive<usize>,
) -> Option<Fault> {
    if bounds.contains(&count) {
        return None;
    }
    let needed = match (*bounds.start(), *bounds.end()) {
        (minimum, usize::MAX) => format!("at least {minimum}"),
        (minimum, maximum) if minimum == maximum => format!("exactly {minimum}"),
        (minimum, maximum) => format!("{minimum} to {maximum}"),
    };
    let next_step = if count < *bounds.start() {
        "add the missing ones"
    } else {
        "remove the surplus"
    };
    Some(Fault::new(
        item,
        format!("the pack has {count} and needs {needed}; {next_step}"),
    ))
}

/// Counts the ships, in ports and in Task Forces, of the owners that satisfy a condition.
pub(super) fn count_ships(
    order_of_battle: &OobSpec,
    is_counted: impl Fn(&NationId) -> bool,
) -> usize {
    let ships_in_port = order_of_battle
        .port_ships
        .values()
        .filter(|ship| is_counted(&ship.owner_nation))
        .count();
    let ships_at_sea: usize = order_of_battle
        .task_forces
        .values()
        .filter(|task_force| is_counted(&task_force.owner_nation))
        .map(|task_force| task_force.ships.len())
        .sum();
    ships_in_port + ships_at_sea
}
