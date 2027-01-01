//! Which units `plan_theater` keeps as garrisons, and that it sends nobody to an empty victory hex
//! (design §2.3.2, goal G-4). The other ground orders are in `ground_orders.rs`.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::catalog::INFANTRY;
use common::planning::{
    all_assigned_units, british_orders, destination, ground_objectives, orders_for, planner_input,
};
use common::scenario::{
    GERMANY_MAIN, UK_MAIN, add_british_minor, add_city, add_ground_unit, add_power, add_theater,
    at, front_with_units, give_hexes, major_nation, start,
};
use ground_and_supply::MAX_ENTRENCHMENT;
use sim_core::{GroundAction, ScenarioBundle, TurnAction};
use standard_ai::tuning::GARRISON_THREAT_DISTANCE;
use standard_ai::{PlannerInput, TheaterOrders};
use tactical_executor::OperationalPosture;

/// Lists the units that the garrison actions entrench.
fn entrenched_garrisons(orders: &TheaterOrders) -> Vec<&str> {
    orders
        .garrison_actions
        .iter()
        .map(|action| match action {
            TurnAction::Ground {
                action: GroundAction::EntrenchUnit { unit_id },
            } => unit_id.as_str(),
            other => panic!("a garrison action only entrenches: {other:?}"),
        })
        .collect()
}

/// The unit on a threatened victory hex entrenches there and no objective names it, while the
/// free unit beside it attacks.
#[test]
fn a_garrison_entrenches_and_stays_out_of_the_objectives() {
    let mut bundle = front_with_units(&[(12, 1), (12, 2)]);
    add_city(&mut bundle, at(12, 1), "York", 3);

    let orders = british_orders(&start(bundle), OperationalPosture::Offensive);

    assert_eq!(entrenched_garrisons(&orders), ["unit_0"]);
    assert_eq!(all_assigned_units(&orders), ["unit_1"]);
}

/// Puts `unit_0` on a victory hex at the given distance from Berlin, the only hostile hex.
fn unit_on_victory_hex(distance: u32) -> ScenarioBundle {
    let column = 15 - u16::try_from(distance).expect("fixture: a hex of the map");
    let mut bundle = front_with_units(&[(column, 0)]);
    add_city(&mut bundle, at(column, 0), "York", 3);
    bundle
}

/// Gives the threatened victory hex of `unit_0` to a minor nation that Britain controls.
fn victory_hex_of_a_controlled_minor() -> ScenarioBundle {
    let mut bundle = unit_on_victory_hex(GARRISON_THREAT_DISTANCE);
    add_british_minor(
        &mut bundle,
        "belgium",
        at(15 - GARRISON_THREAT_DISTANCE as u16, 0),
    );
    bundle
}

/// Gives the threatened victory hex of `unit_0` to the United States.
fn victory_hex_of_an_ally() -> ScenarioBundle {
    let mut bundle = unit_on_victory_hex(GARRISON_THREAT_DISTANCE);
    add_power(&mut bundle, "usa", "allies", at(0, 3), "Washington");
    add_theater(&mut bundle, "usa", "usa_main");
    let allied_hex = at(15 - GARRISON_THREAT_DISTANCE as u16, 0);
    give_hexes(&mut bundle, "usa", vec![allied_hex]);
    bundle
}

/// The unit on a victory hex is its garrison only on an own hex, which one of a controlled minor is
/// and one of an ally is not, and only near the enemy. Otherwise it is free.
#[test]
fn a_garrison_needs_an_own_victory_hex_near_the_enemy() {
    let limit = GARRISON_THREAT_DISTANCE;
    for (case, bundle, is_garrison) in [
        ("hostile hex at the limit", unit_on_victory_hex(limit), true),
        ("one hex beyond", unit_on_victory_hex(limit + 1), false),
        ("minor", victory_hex_of_a_controlled_minor(), true),
        ("ally", victory_hex_of_an_ally(), false),
    ] {
        let orders = british_orders(&start(bundle), OperationalPosture::Offensive);

        let (garrisons, free_units) = if is_garrison {
            (vec!["unit_0"], vec![])
        } else {
            (vec![], vec!["unit_0"])
        };
        assert_eq!(entrenched_garrisons(&orders), garrisons, "{case}");
        assert_eq!(all_assigned_units(&orders), free_units, "{case}");
    }
}

/// A hostile unit that has advanced onto British ground threatens a victory hex as well, without any
/// hostile hex near it. A scenario cannot start so, so the view is changed: the hex of the unit,
/// German at the start, has become British.
#[test]
fn a_hostile_unit_near_a_victory_hex_makes_a_garrison() {
    let mut bundle = unit_on_victory_hex(GARRISON_THREAT_DISTANCE + 4);
    let contested_hex = at(8, 1);
    give_hexes(&mut bundle, "germany", vec![contested_hex]);
    add_ground_unit(
        &mut bundle,
        "intruder",
        INFANTRY,
        GERMANY_MAIN,
        contested_hex,
    );
    let engine = start(bundle);
    let mut view = planner_input(&engine).view.clone();
    assert_eq!(view.spotted_ground_units.len(), 1, "fixture: it is seen");
    let hex = view.hexes.iter_mut().find(|hex| hex.coord == contested_hex);
    hex.expect("fixture: a hex of the map").owner = Some(major_nation("uk"));
    let input = PlannerInput {
        view: &view,
        ..planner_input(&engine)
    };

    let orders = orders_for(&input, UK_MAIN, OperationalPosture::Offensive, None);

    assert_eq!(entrenched_garrisons(&orders), ["unit_0"]);
}

/// A garrison that is entrenched as deeply as the engine allows gets no action, and it stays a
/// garrison: no objective names it. No unit starts a game entrenched, so the view is changed.
#[test]
fn a_fully_entrenched_garrison_gets_no_order() {
    let engine = start(unit_on_victory_hex(GARRISON_THREAT_DISTANCE));
    let mut view = planner_input(&engine).view.clone();
    let garrison = view.friendly_ground_units.get_mut("unit_0");
    garrison
        .expect("fixture: the unit is in the view")
        .entrenchment = MAX_ENTRENCHMENT;
    let input = PlannerInput {
        view: &view,
        ..planner_input(&engine)
    };

    let orders = orders_for(&input, UK_MAIN, OperationalPosture::Offensive, None);

    assert!(entrenched_garrisons(&orders).is_empty());
    assert!(all_assigned_units(&orders).is_empty());
}

/// An attacking theatre sends nobody to a threatened victory hex on which no unit stands.
#[test]
fn no_unit_marches_to_an_empty_victory_hex() {
    let mut bundle = front_with_units(&[(12, 1), (12, 2)]);
    add_city(&mut bundle, at(13, 2), "York", 3);

    let orders = british_orders(&start(bundle), OperationalPosture::Offensive);

    let objectives = ground_objectives(&orders);
    assert!(!objectives.is_empty());
    assert!(objectives.iter().all(|goal| destination(goal) != at(13, 2)));
    assert!(entrenched_garrisons(&orders).is_empty());
}
