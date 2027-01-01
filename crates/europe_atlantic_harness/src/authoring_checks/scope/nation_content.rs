//! What single nations must have: forces, commands, mobilization, technology and convoys.

use std::ops::RangeInclusive;

use scenario_schema::{CommandNodeKind, ConvoyRouteDef, HexCoord, NationId, ScenarioBundle};

use super::super::Fault;
use super::super::map_grid::MapGrid;
use super::super::nations::nation_identifier;
use super::counts::{at_least, check_count, count_ships};
use super::roster::{MAJOR_POWERS, RosterPower, UNALIGNED_MINORS};

/// The unaligned minor nation that mobilizes no force.
const NATION_WITHOUT_ARMY: &str = "iceland";

/// Number of theatres that each major power may have.
const THEATRES: RangeInclusive<usize> = 3..=8;

/// Last column of the American coast block.
const LAST_AMERICAN_COLUMN: u16 = 35;

/// Soviet ports that a convoy round the North Cape can reach.
const ARCTIC_PORTS: [&str; 2] = ["Murmansk", "Arkhangelsk"];

/// Finds the nations that lack something the design requires of them.
pub(super) fn find_faults(bundle: &ScenarioBundle, grid: &MapGrid) -> Vec<Fault> {
    let mut faults = find_force_shortfalls(bundle);
    faults.extend(find_mobilization_faults(bundle));
    for power in &MAJOR_POWERS {
        faults.extend(find_power_shortfalls(bundle, power));
    }
    faults.extend(find_missing_convoys(bundle, grid));
    faults
}

/// Finds the aligned minor nations with too few forces at the start.
fn find_force_shortfalls(bundle: &ScenarioBundle) -> Vec<Fault> {
    let order_of_battle = &bundle.oob;
    let ground_units = |nation: &str| {
        let units = order_of_battle.ground_units.values();
        units
            .filter(|unit| is_minor(&unit.owner_nation, nation))
            .count()
    };
    let polish_wings = order_of_battle
        .air_wings
        .values()
        .filter(|wing| is_minor(&wing.owner_nation, "poland"))
        .count();
    let polish_ships = count_ships(order_of_battle, |owner| is_minor(owner, "poland"));
    [
        ("poland: ground units", ground_units("poland"), 25),
        ("poland: air wings", polish_wings, 2),
        ("poland: ships", polish_ships, 2),
        ("slovakia: ground units", ground_units("slovakia"), 2),
    ]
    .into_iter()
    .filter_map(|(item, count, minimum)| check_count(item, count, &at_least(minimum)))
    .collect()
}

/// Tells whether an owner is the minor nation with the given identifier.
fn is_minor(owner: &NationId, nation: &str) -> bool {
    matches!(owner, NationId::Minor { .. }) && nation_identifier(owner) == nation
}

/// Finds the unaligned minor nations that mobilize too few forces, or some without an army.
fn find_mobilization_faults(bundle: &ScenarioBundle) -> Vec<Fault> {
    UNALIGNED_MINORS
        .iter()
        .filter_map(|&nation| {
            let forces = bundle.oob.minor_mobilization_forces.get(nation);
            let bounds = if nation == NATION_WITHOUT_ARMY {
                0..=0
            } else {
                at_least(2)
            };
            let item = format!("{nation}: mobilization forces");
            check_count(item, forces.map_or(0, Vec::len), &bounds)
        })
        .collect()
}

/// Finds what a major power lacks in theatres, field headquarters and technology.
fn find_power_shortfalls(bundle: &ScenarioBundle, power: &RosterPower) -> Vec<Fault> {
    let identifier = power.identifier;
    let count_nodes = |is_counted: fn(CommandNodeKind) -> bool| {
        let nodes = bundle.oob.command_nodes.values();
        nodes
            .filter(|node| node.major_power_id.as_str() == identifier && is_counted(node.kind))
            .count()
    };
    let theatres = count_nodes(|kind| kind == CommandNodeKind::TheaterBranchCommand);
    let headquarters = count_nodes(|kind| matches!(kind, CommandNodeKind::FieldHq { .. }));
    let needed_headquarters = if power.starts_at_war { 2 } else { 1 };
    let affinities = bundle.tech.national_affinities.get(identifier);
    let affinity_count = affinities.map_or(0, |tracks| {
        tracks.values().filter(|&&affinity| affinity > 0).count()
    });
    [
        ("theatres", theatres, THEATRES),
        (
            "field headquarters",
            headquarters,
            at_least(needed_headquarters),
        ),
        ("technology affinity", affinity_count, at_least(1)),
    ]
    .into_iter()
    .filter_map(|(content, count, bounds)| {
        check_count(format!("{identifier}: {content}"), count, &bounds)
    })
    .collect()
}

/// Finds the convoy routes that the design names and the pack lacks.
fn find_missing_convoys(bundle: &ScenarioBundle, grid: &MapGrid) -> Vec<Fault> {
    let has_route = |is_wanted: &dyn Fn(&ConvoyRouteDef) -> bool| {
        bundle.economy.convoy_routes.values().any(is_wanted)
    };
    let ends_in_arctic_port = |route: &ConvoyRouteDef| {
        let city = grid
            .hex(route.dest_port)
            .and_then(|hex| hex.city_name.as_deref());
        city.is_some_and(|name| ARCTIC_PORTS.contains(&name))
    };
    let requirements = [
        (
            "uk: convoy route to france",
            has_route(&|route| joins(route, "uk", "france")),
            "no route joins the two powers",
        ),
        (
            "usa: convoy route to uk",
            has_route(&|route| joins(route, "usa", "uk") && crosses_atlantic(route)),
            "no route joins the two powers across the Atlantic",
        ),
        (
            "uk: convoy route to ussr",
            has_route(&|route| {
                route.sender.as_str() == "uk"
                    && route.receiver.as_str() == "ussr"
                    && ends_in_arctic_port(route)
            }),
            "no route runs from the uk to Murmansk or Arkhangelsk",
        ),
    ];
    requirements
        .into_iter()
        .filter(|(_, is_present, _)| !is_present)
        .map(|(item, _, problem)| {
            Fault::new(item, format!("{problem}; add one to data/economy.toml"))
        })
        .collect()
}

/// Tells whether a route runs between two powers in either direction.
fn joins(route: &ConvoyRouteDef, power: &str, other_power: &str) -> bool {
    let ends = (route.sender.as_str(), route.receiver.as_str());
    ends == (power, other_power) || ends == (other_power, power)
}

/// Tells whether exactly one port of a route lies in the American coast block.
fn crosses_atlantic(route: &ConvoyRouteDef) -> bool {
    let is_american = |port: HexCoord| port.x <= LAST_AMERICAN_COLUMN;
    is_american(route.origin_port) != is_american(route.dest_port)
}
