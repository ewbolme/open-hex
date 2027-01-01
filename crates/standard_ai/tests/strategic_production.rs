//! Production candidates of `plan_strategic_turn`: length of the queue, class and type of each
//! item, and the limits of the rule (design §2.3.1 rule 3, goal G-4). Arrival hexes and theatres
//! are in `strategic_production_placement.rs`.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::catalog::{ARMOR, BATTLESHIP, DESTROYER, FIGHTER, INFANTRY};
use common::planning::{planner_input, proposed_items, strategic_candidates};
use common::scenario::{
    UK_MAIN, add_air_wing, add_ground_unit, add_port_ship, add_theater, at, front_bundle,
    give_hexes, hex_mut, major_nation, make_sea, set_british_factories, set_peace, slug, start,
};
use economy_and_production::{MAX_PRODUCTION_IC_PER_ITEM_PER_TURN, MAX_PRODUCTION_QUEUE_LEN};
use fog_of_war::SimulationEngine;
use sim_core::{EconomyAction, ScenarioBundle, TurnAction};
use turn_engine::TurnEngine;

/// Most ground units, ships or wings that one theatre may command.
const THEATER_CLASS_LIMIT: usize = 128;
/// Most production orders in one plan.
const MAX_PRODUCTION_CANDIDATES: usize = 24;
/// Items that the 100 industrial capacity of London works on in one turn, plus one.
const FULL_QUEUE: usize = (100 / MAX_PRODUCTION_IC_PER_ITEM_PER_TURN + 1) as usize;

/// Builds a Britain at peace with a port at `(0, 1)` beside London, and nothing but production to
/// spend its 100 industrial capacity on.
fn producing_britain() -> ScenarioBundle {
    let mut bundle = front_bundle(12, 4);
    set_peace(&mut bundle);
    make_sea(&mut bundle, "channel", vec![at(1, 1)]);
    hex_mut(&mut bundle, at(0, 1)).port_level = 2;
    bundle
}

/// Gives Britain `ground` infantry units, `air` fighter wings and `naval` destroyers.
fn add_forces(bundle: &mut ScenarioBundle, ground: u16, air: u16, naval: u16) {
    for column in 0..ground {
        let unit = format!("unit_{column}");
        add_ground_unit(
            bundle,
            &unit,
            INFANTRY,
            UK_MAIN,
            at(column % 11, 2 + column / 11),
        );
    }
    for number in 0..air {
        add_air_wing(
            bundle,
            &format!("wing_{number}"),
            FIGHTER,
            UK_MAIN,
            at(0, 0),
        );
    }
    for number in 0..naval {
        add_port_ship(
            bundle,
            &format!("ship_{number}"),
            DESTROYER,
            UK_MAIN,
            at(0, 1),
        );
    }
}

/// Orders `count` items of `unit_type` before the planner is asked.
fn queue_items(engine: &mut TurnEngine, unit_type: &str, arrival: (u16, u16), count: usize) {
    for _ in 0..count {
        let order = TurnAction::Economy {
            action: EconomyAction::QueueProduction {
                unit_type_id: slug(unit_type),
                target_hex: at(arrival.0, arrival.1),
                command_node_id: slug(UK_MAIN),
                owner_nation: major_nation("uk"),
            },
        };
        engine
            .apply_action(&order)
            .expect("fixture: the item can be queued");
    }
}

/// Names the force class of every item that the planner wants to queue, in order.
fn proposed_classes(engine: &TurnEngine) -> Vec<&'static str> {
    let catalogue = engine.static_scenario().unit_types();
    proposed_items(&strategic_candidates(engine))
        .iter()
        .map(|item| {
            if catalogue.ground.contains_key(item.unit_type.as_str()) {
                "ground"
            } else if catalogue.air.contains_key(item.unit_type.as_str()) {
                "air"
            } else {
                "naval"
            }
        })
        .collect()
}

/// Names the unit type of every item that the planner wants to queue, in order.
fn proposed_types(engine: &TurnEngine) -> Vec<String> {
    proposed_items(&strategic_candidates(engine))
        .into_iter()
        .map(|item| item.unit_type)
        .collect()
}

/// An empty queue is filled to what the capacity works on in one turn, plus one item.
#[test]
fn an_empty_queue_is_filled_to_one_turn_of_work_plus_one() {
    let engine = start(producing_britain());

    assert_eq!(proposed_types(&engine).len(), FULL_QUEUE);
}

/// Capacity that would pay for only a part of one more item does not lengthen the queue.
#[test]
fn capacity_for_a_part_of_an_item_adds_no_item() {
    let mut bundle = producing_britain();
    set_british_factories(&mut bundle, 13);
    let engine = start(bundle);
    let stockpiles = &planner_input(&engine).view.economy.stockpiles;
    let capacity = stockpiles["uk"].available_ic.get();
    assert_ne!(
        capacity % MAX_PRODUCTION_IC_PER_ITEM_PER_TURN,
        0,
        "fixture: {capacity} leaves a part of an item"
    );

    let full_items = usize::try_from(capacity / MAX_PRODUCTION_IC_PER_ITEM_PER_TURN);
    assert_eq!(
        proposed_types(&engine).len(),
        full_items.expect("fixture: an item count") + 1
    );
}

/// Items already queued count toward the length, so only the missing item is proposed.
#[test]
fn queued_items_count_toward_the_queue_length() {
    let mut engine = start(producing_britain());
    queue_items(&mut engine, INFANTRY, (0, 0), FULL_QUEUE - 1);

    assert_eq!(proposed_types(&engine).len(), 1);
}

/// Six ground units, two wings and no ship: the fleet is furthest below its share.
#[test]
fn the_first_item_is_of_the_class_furthest_below_its_share() {
    let mut bundle = producing_britain();
    add_forces(&mut bundle, 6, 2, 0);

    assert_eq!(proposed_classes(&start(bundle)).first(), Some(&"naval"));
}

/// Two ships in the queue fill the fleet's share, so the missing item is a ground unit.
#[test]
fn queued_items_count_toward_the_shares_of_the_classes() {
    let mut bundle = producing_britain();
    add_forces(&mut bundle, 3, 2, 0);
    let mut engine = start(bundle);
    queue_items(&mut engine, DESTROYER, (0, 1), FULL_QUEUE - 1);

    assert_eq!(proposed_classes(&engine), ["ground"]);
}

/// An army without wings and ships gets one of each before it gets a second of either.
#[test]
fn items_proposed_earlier_count_when_the_next_class_is_chosen() {
    let mut bundle = producing_britain();
    add_forces(&mut bundle, 12, 0, 0);

    let mut first_two = proposed_classes(&start(bundle))[..2].to_vec();
    first_two.sort_unstable();

    assert_eq!(first_two, ["air", "naval"]);
}

/// One reason for which a force class cannot be built.
struct Obstacle {
    /// Name of the case.
    name: &'static str,
    /// Ground units, wings and ships that Britain has; the class under test has none.
    forces: (u16, u16, u16),
    /// Class that cannot be built.
    skipped_class: &'static str,
    /// Takes the one thing from the scenario that building the class needs.
    remove_need: fn(&mut ScenarioBundle),
}

/// Lists an obstacle of every kind that the rule names, except a full theatre.
fn obstacles() -> [Obstacle; 5] {
    let without_ships = (6, 2, 0);
    let without_wings = (6, 0, 2);
    [
        Obstacle {
            name: "no port",
            forces: without_ships,
            skipped_class: "naval",
            remove_need: |bundle| hex_mut(bundle, at(0, 1)).port_level = 0,
        },
        Obstacle {
            name: "only a foreign port",
            forces: without_ships,
            skipped_class: "naval",
            remove_need: |bundle| {
                hex_mut(bundle, at(0, 1)).port_level = 0;
                make_sea(bundle, "far_bay", vec![at(9, 3)]);
                give_hexes(bundle, "germany", vec![at(9, 2)]);
                hex_mut(bundle, at(9, 2)).port_level = 1;
            },
        },
        Obstacle {
            name: "no airfield",
            forces: without_wings,
            skipped_class: "air",
            remove_need: |bundle| hex_mut(bundle, at(0, 0)).airfield_level = 0,
        },
        Obstacle {
            name: "no material for a ship",
            forces: without_ships,
            skipped_class: "naval",
            remove_need: remove_steel,
        },
        Obstacle {
            name: "no manpower for a wing",
            forces: without_wings,
            skipped_class: "air",
            remove_need: |bundle| {
                for wing_type in bundle.unit_types.air.values_mut() {
                    wing_type.manpower_cost = 1_000_000_000;
                }
            },
        },
    ]
}

/// Empties the British stock of steel, which armour and ships need.
fn remove_steel(bundle: &mut ScenarioBundle) {
    let stock = bundle.economy.initial_stockpiles.get_mut("uk");
    let stock = stock.expect("fixture: the power has a stock");
    stock.materials.remove("steel");
}

/// A class that cannot be built is skipped and the queue is filled from the others. In each case
/// the class has no force at all and so is furthest below its share.
#[test]
fn a_class_that_cannot_be_built_is_skipped() {
    for obstacle in obstacles() {
        let mut bundle = producing_britain();
        let (ground, air, naval) = obstacle.forces;
        add_forces(&mut bundle, ground, air, naval);
        (obstacle.remove_need)(&mut bundle);

        let classes = proposed_classes(&start(bundle));

        let case = obstacle.name;
        assert_eq!(classes.len(), FULL_QUEUE, "{case}");
        assert!(
            !classes.contains(&obstacle.skipped_class),
            "{case}: {classes:?}"
        );
    }
}

/// Builds a Britain that can build nothing but ships and whose only theatre commands as many as
/// one theatre may.
fn full_fleet() -> ScenarioBundle {
    let mut bundle = producing_britain();
    bundle.unit_types.ground.clear();
    bundle.unit_types.air.clear();
    add_forces(&mut bundle, 0, 0, THEATER_CLASS_LIMIT as u16);
    bundle
}

/// With no theatre that has room for another ship and nothing else to build, nothing is queued.
#[test]
fn nothing_is_queued_when_every_theatre_is_full() {
    assert_eq!(proposed_types(&start(full_fleet())), Vec::<String>::new());
}

/// A second theatre with room takes the ships that the full one cannot.
#[test]
fn a_theatre_with_room_takes_the_items_of_a_full_one() {
    let mut bundle = full_fleet();
    add_theater(&mut bundle, "uk", "uk_reserve");

    let items = proposed_items(&strategic_candidates(&start(bundle)));

    assert_eq!(items.len(), FULL_QUEUE);
    assert!(items.iter().all(|item| item.theater == slug("uk_reserve")));
}

/// The item is of the costliest type whose materials are in stock.
#[test]
fn the_costliest_affordable_type_is_built() {
    let cases = [
        ("steel in stock", true, ARMOR),
        ("no steel in stock", false, INFANTRY),
    ];
    for (case, has_steel, expected_type) in cases {
        let mut bundle = producing_britain();
        add_forces(&mut bundle, 0, 2, 2);
        if !has_steel {
            remove_steel(&mut bundle);
        }

        let types = proposed_types(&start(bundle));

        assert_eq!(
            types.first().map(String::as_str),
            Some(expected_type),
            "{case}"
        );
    }
}

/// The costliest ship is a battleship; a second type of the same cost loses by its identifier.
#[test]
fn types_of_equal_cost_are_chosen_by_identifier() {
    let mut bundle = producing_britain();
    add_forces(&mut bundle, 6, 2, 0);
    let twin = bundle.unit_types.naval[BATTLESHIP].clone();
    bundle.unit_types.naval.insert(slug("ship_type_5"), twin);

    let types = proposed_types(&start(bundle));

    assert_eq!(types.first().map(String::as_str), Some(BATTLESHIP));
}

/// Capacity for a hundred items still gives no more orders than the share of the rule.
#[test]
fn production_stops_at_its_share_of_the_plan() {
    let mut bundle = producing_britain();
    set_british_factories(&mut bundle, 500);

    assert_eq!(
        proposed_types(&start(bundle)).len(),
        MAX_PRODUCTION_CANDIDATES
    );
}

/// The queue never grows beyond the length that the engine accepts.
#[test]
fn the_queue_cap_of_the_engine_limits_production() {
    let mut bundle = producing_britain();
    set_british_factories(&mut bundle, 500);
    let mut engine = start(bundle);
    queue_items(&mut engine, INFANTRY, (0, 0), MAX_PRODUCTION_QUEUE_LEN - 4);

    assert_eq!(proposed_types(&engine).len(), 4);
}
