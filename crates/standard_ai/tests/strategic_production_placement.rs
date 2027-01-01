//! Where new forces arrive and which theatre they join (design §2.3.1 rule 3, goal G-4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::catalog::{DESTROYER, FIGHTER, INFANTRY};
use common::planning::{ProposedItem, candidates_for, planner_input, proposed_items};
use common::scenario::{
    UK_MAIN, add_air_wing, add_city, add_ground_unit, add_port_ship, add_theater, at, front_bundle,
    hex_mut, major_nation, make_sea, set_peace, slug, start,
};
use fog_of_war::FowView;
use sim_core::{HexCoord, ScenarioBundle};
use standard_ai::PlannerInput;
use turn_engine::TurnEngine;

/// Builds a Britain at peace whose catalogue holds only ground, air or ship types, so that the
/// class of every proposed item is known.
fn britain_that_builds(class: &str) -> ScenarioBundle {
    let mut bundle = front_bundle(20, 6);
    set_peace(&mut bundle);
    if class != "ground" {
        bundle.unit_types.ground.clear();
    }
    if class != "air" {
        bundle.unit_types.air.clear();
    }
    if class != "naval" {
        bundle.unit_types.naval.clear();
    }
    bundle
}

/// Returns the first item that Britain wants to queue.
fn first_item(engine: &TurnEngine) -> ProposedItem {
    first_item_in(engine, planner_input(engine).view)
}

/// Returns the first item that Britain wants to queue when it sees `view`.
fn first_item_in(engine: &TurnEngine, view: &FowView) -> ProposedItem {
    let input = PlannerInput {
        view,
        ..planner_input(engine)
    };
    proposed_items(&candidates_for(&input))
        .into_iter()
        .next()
        .expect("the planner fills the production queue")
}

/// Adds a port on the top or bottom edge with its own bay; the port is supplied by itself.
fn add_port(bundle: &mut ScenarioBundle, port: HexCoord, bay: HexCoord, level: u8) {
    make_sea(bundle, &format!("bay_{}", bay.x), vec![bay]);
    hex_mut(bundle, port).port_level = level;
}

/// Ground units arrive at the capital while the power holds it.
#[test]
fn ground_units_arrive_at_the_capital() {
    let mut bundle = britain_that_builds("ground");
    add_city(&mut bundle, at(4, 4), "York", 0);

    assert_eq!(first_item(&start(bundle)).arrival_hex, at(0, 0));
}

/// With the capital in enemy hands they arrive at the supplied own city nearest to it.
#[test]
fn ground_units_arrive_at_the_nearest_city_when_the_capital_is_lost() {
    let mut bundle = britain_that_builds("ground");
    add_city(&mut bundle, at(10, 4), "Leeds", 0);
    add_city(&mut bundle, at(4, 4), "York", 0);
    let engine = start(bundle);
    let mut view = planner_input(&engine).view.clone();
    let capital = view.hexes.first_mut().expect("the map has a first hex");
    assert_eq!(capital.coord, at(0, 0), "fixture: the capital comes first");
    capital.owner = Some(major_nation("germany"));
    capital.supply_level = None;

    assert_eq!(first_item_in(&engine, &view).arrival_hex, at(4, 4));
}

/// Ships arrive at the largest supplied port, not at the one nearest to the capital.
#[test]
fn ships_arrive_at_the_largest_supplied_port() {
    let mut bundle = britain_that_builds("naval");
    add_port(&mut bundle, at(2, 4), at(2, 5), 1);
    add_port(&mut bundle, at(8, 4), at(8, 5), 3);

    assert_eq!(first_item(&start(bundle)).arrival_hex, at(8, 4));
}

/// Wings arrive at an own airfield in supply, not at one that supply does not reach.
#[test]
fn wings_arrive_at_a_supplied_airfield() {
    let mut bundle = britain_that_builds("air");
    hex_mut(&mut bundle, at(0, 0)).airfield_level = 0;
    hex_mut(&mut bundle, at(0, 3)).airfield_level = 1;
    hex_mut(&mut bundle, at(14, 0)).airfield_level = 3;

    assert_eq!(first_item(&start(bundle)).arrival_hex, at(0, 3));
}

/// A new item joins the theatre whose forces stand nearest to the arrival hex. The nearer theatre
/// has the higher identifier, so the order of the command nodes cannot give the same answer.
#[test]
fn a_new_item_joins_the_theatre_nearest_to_its_arrival_hex() {
    /// Adds one force of the class under test to a theatre.
    type AddForce = fn(&mut ScenarioBundle, &str, &str, HexCoord);
    let cases: [(&str, AddForce); 3] = [
        ("ground", |bundle, name, theater, hex| {
            add_ground_unit(bundle, name, INFANTRY, theater, hex);
        }),
        ("air", |bundle, name, theater, hex| {
            hex_mut(bundle, hex).airfield_level = 1;
            add_air_wing(bundle, name, FIGHTER, theater, hex);
        }),
        ("naval", |bundle, name, theater, hex| {
            add_port(bundle, hex, at(hex.x, 5), if hex.x == 2 { 3 } else { 1 });
            add_port_ship(bundle, name, DESTROYER, theater, hex);
        }),
    ];
    for (class, add_force) in cases {
        let mut bundle = britain_that_builds(class);
        add_theater(&mut bundle, "uk", "uk_west");
        // The airfield of London is the only supplied one, because (16, 4) is far from any source.
        add_force(&mut bundle, "far_force", UK_MAIN, at(16, 4));
        add_force(&mut bundle, "near_force", "uk_west", at(2, 4));

        assert_eq!(
            first_item(&start(bundle)).theater,
            slug("uk_west"),
            "{class}"
        );
    }
}
