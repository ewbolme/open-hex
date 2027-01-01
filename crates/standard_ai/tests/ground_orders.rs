//! Ground orders of `plan_theater` at the front: garrisons, capture targets, defence and theatres
//! that only hold (design §2.2.3 and §2.3.2, goal G-4). Advances are in `advance_orders.rs`.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::planning::{
    all_assigned_units, assigned_units, capture_targets, destination, ground_objectives,
    orders_for, planner_input, theater_orders,
};
use common::scenario::{
    ARMOR, FIGHTER, GERMANY_MAIN, INFANTRY, UK_MAIN, add_air_wing, add_city, add_ground_unit, at,
    front_bundle, give_hexes, major_nation, make_sea, set_peace, slug, start,
};
use fog_of_war::{DetailedGroundUnitView, FowView, GroundUnitLocationView};
use sim_core::{GroundAction, ScenarioBundle, TurnAction, hex_distance};
use standard_ai::tuning::{GARRISON_THREAT_DISTANCE, MAX_OFFENSIVE_CAPTURE_TARGETS};
use standard_ai::{PlannerInput, TheaterOrders};
use tactical_executor::{GroundObjective, OperationalPosture};
use turn_engine::TurnEngine;

/// Most ground objectives in one plan, a cap of the tactical executor.
const MAX_OBJECTIVES: usize = 128;
/// Most units in one ground objective, a cap of the tactical executor.
const MAX_ASSIGNED_UNITS: usize = 256;

/// Builds a front of 16 by 4 hexes with Berlin at `(15, 0)` and British units at the given hexes,
/// named `unit_0`, `unit_1` and so on.
fn front_with_units(unit_hexes: &[(u16, u16)]) -> ScenarioBundle {
    let mut bundle = front_bundle(16, 4);
    for (number, &(x, y)) in unit_hexes.iter().enumerate() {
        add_ground_unit(
            &mut bundle,
            &format!("unit_{number}"),
            INFANTRY,
            UK_MAIN,
            at(x, y),
        );
    }
    bundle
}

/// Plans `uk_main` with `posture`.
fn british_orders(engine: &TurnEngine, posture: OperationalPosture) -> TheaterOrders {
    theater_orders(engine, UK_MAIN, posture)
}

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

/// A victory hex far from every enemy needs no garrison, so its unit is free.
#[test]
fn a_unit_on_a_safe_victory_hex_is_free() {
    let safe_hex = at(9, 1);
    assert!(hex_distance(safe_hex, at(15, 0)) > GARRISON_THREAT_DISTANCE);
    let mut bundle = front_with_units(&[(9, 1)]);
    add_city(&mut bundle, safe_hex, "York", 3);

    let orders = british_orders(&start(bundle), OperationalPosture::Offensive);

    assert!(entrenched_garrisons(&orders).is_empty());
    assert_eq!(all_assigned_units(&orders), ["unit_0"]);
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

/// Builds a front on which six German hexes lie in reach of six British units.
fn broad_front() -> ScenarioBundle {
    let mut bundle = front_with_units(&[(11, 0), (11, 1), (11, 2), (11, 3), (12, 2), (12, 3)]);
    let german_hexes = [(15, 1), (15, 2), (15, 3), (14, 2), (14, 3)];
    give_hexes(
        &mut bundle,
        "germany",
        german_hexes.map(|(x, y)| at(x, y)).to_vec(),
    );
    bundle
}

/// Six hostile hexes in reach give an offensive as many targets as the rule allows, Berlin among
/// them, and only hostile ones.
#[test]
fn an_offensive_takes_the_best_few_targets() {
    let engine = start(broad_front());

    let targets = capture_targets(&british_orders(&engine, OperationalPosture::Offensive));

    assert_eq!(targets.len(), MAX_OFFENSIVE_CAPTURE_TARGETS);
    assert!(targets.contains(&at(15, 0)), "{targets:?}");
    let view = planner_input(&engine).view;
    for target in targets {
        let hex = view.hexes.iter().find(|hex| hex.coord == target);
        let owner = hex.and_then(|hex| hex.owner.clone());
        assert_eq!(owner, Some(major_nation("germany")));
    }
}

/// A balanced theatre attacks only the best target.
#[test]
fn a_balanced_theatre_takes_only_the_best_target() {
    let engine = start(broad_front());

    let targets = capture_targets(&british_orders(&engine, OperationalPosture::Balanced));

    assert_eq!(targets, [at(15, 0)]);
}

/// Every free unit of an attacking theatre is named by exactly one objective.
#[test]
fn every_free_unit_is_assigned_once() {
    let orders = british_orders(&start(broad_front()), OperationalPosture::Offensive);

    assert_eq!(
        all_assigned_units(&orders),
        ["unit_0", "unit_1", "unit_2", "unit_3", "unit_4", "unit_5"]
    );
}

/// A target across water is never captured, even under an order to attack; the theatre attacks
/// the other one.
#[test]
fn a_hostile_hex_across_water_is_no_capture_target() {
    let mut bundle = front_with_units(&[(12, 1)]);
    make_sea(&mut bundle, "strait", vec![at(14, 0), at(15, 1), at(14, 1)]);
    give_hexes(&mut bundle, "germany", vec![at(13, 3)]);

    let orders = british_orders(&start(bundle), OperationalPosture::Offensive);

    assert_eq!(capture_targets(&orders), [at(13, 3)]);
}

/// Copies the view of Britain and changes `unit_0` in it.
fn view_with_spent_unit(engine: &TurnEngine, spend: fn(&mut DetailedGroundUnitView)) -> FowView {
    let mut view = planner_input(engine).view.clone();
    let unit = view.friendly_ground_units.get_mut("unit_0");
    spend(unit.expect("fixture: the unit is in the view"));
    view
}

/// A unit that has acted or cannot move any more gets no order.
#[test]
fn only_ready_units_get_orders() {
    let engine = start(front_with_units(&[(12, 1), (12, 2)]));
    let acted = view_with_spent_unit(&engine, |unit| unit.has_acted = true);
    let exhausted = view_with_spent_unit(&engine, |unit| unit.movement_points_remaining = 0);

    for (case, view) in [("has acted", acted), ("no movement left", exhausted)] {
        let input = PlannerInput {
            view: &view,
            ..planner_input(&engine)
        };
        let orders = orders_for(&input, UK_MAIN, OperationalPosture::Offensive, None);
        assert_eq!(all_assigned_units(&orders), ["unit_1"], "{case}");
    }
}

/// A defending theatre holds own hexes, entrenches there and attacks nothing.
#[test]
fn a_defensive_theatre_holds_and_entrenches_own_hexes() {
    let mut bundle = front_with_units(&[(12, 1), (12, 2)]);
    add_ground_unit(&mut bundle, "german", ARMOR, GERMANY_MAIN, at(15, 0));
    let engine = start(bundle);

    let orders = british_orders(&engine, OperationalPosture::Defensive);

    assert_eq!(all_assigned_units(&orders), ["unit_0", "unit_1"]);
    for objective in ground_objectives(&orders) {
        let GroundObjective::HoldHex {
            target_hex,
            entrench,
            ..
        } = objective
        else {
            panic!("a defender only holds: {objective:?}");
        };
        assert!(entrench);
        assert_ne!(target_hex, at(15, 0), "Berlin is not an own hex");
    }
}

/// The one free unit of a defending theatre holds the victory hex near the enemy rather than a
/// plain hex that is nearer.
#[test]
fn a_defensive_theatre_holds_victory_hexes_first() {
    let mut bundle = front_with_units(&[(11, 1)]);
    add_city(&mut bundle, at(12, 1), "York", 3);
    add_ground_unit(&mut bundle, "german", ARMOR, GERMANY_MAIN, at(15, 0));

    let orders = british_orders(&start(bundle), OperationalPosture::Defensive);

    let held_hexes: Vec<_> = ground_objectives(&orders).iter().map(destination).collect();
    assert_eq!(held_hexes, [at(12, 1)]);
}

/// A theatre that only holds needs no plan: the executor's hold fallback covers it. This is so for
/// an order to hold and for a power at peace whatever the directive says.
#[test]
fn a_theatre_that_only_holds_has_no_plan() {
    let war = front_with_units(&[(12, 1)]);
    let mut peace = war.clone();
    set_peace(&mut peace);
    for (case, bundle, posture) in [
        ("hold order", war, OperationalPosture::Hold),
        ("peace", peace, OperationalPosture::Offensive),
    ] {
        let orders = british_orders(&start(bundle), posture);
        assert_eq!(orders.plan, None, "{case}");
    }
}

/// With a wing to order, a holding theatre carries a ground plan that says so without objectives.
#[test]
fn a_holding_theatre_with_a_wing_gets_an_empty_hold_plan() {
    let mut bundle = front_with_units(&[(12, 1)]);
    add_air_wing(&mut bundle, "wing", FIGHTER, UK_MAIN, at(0, 0));

    let orders = british_orders(&start(bundle), OperationalPosture::Hold);

    let plan = orders.plan.expect("the wing has an order");
    assert!(plan.air.is_some());
    let ground_plan = plan.operational.expect("the ground units are covered");
    assert_eq!(ground_plan.posture, OperationalPosture::Hold);
    assert_eq!(ground_plan.objectives, []);
}

/// The ground plan names power, theatre, role and round, and a theatre without wings and ships
/// has no air and no naval plan.
#[test]
fn a_plan_is_addressed_to_its_theatre_and_round() {
    let engine = start(front_with_units(&[(12, 1)]));

    let orders = british_orders(&engine, OperationalPosture::Offensive);

    let plan = orders.plan.expect("the theatre attacks");
    assert_eq!(plan.air, None);
    assert_eq!(plan.naval, None);
    let ground_plan = plan.operational.expect("the theatre attacks by land");
    assert_eq!(ground_plan.major_power_id, slug("uk"));
    assert_eq!(ground_plan.theater_command_id, slug(UK_MAIN));
    assert_eq!(ground_plan.role_id, slug("uk_main_commander"));
    assert_eq!(ground_plan.turn, 1);
    assert_eq!(ground_plan.posture, OperationalPosture::Offensive);
}

/// Builds a defence of 160 British units against one German unit in Berlin.
fn crowded_defence() -> ScenarioBundle {
    let mut bundle = front_bundle(16, 12);
    for number in 0..160 {
        let hex = at(number % 14, number / 14);
        add_ground_unit(
            &mut bundle,
            &format!("unit_{number}"),
            INFANTRY,
            UK_MAIN,
            hex,
        );
    }
    add_ground_unit(&mut bundle, "german", ARMOR, GERMANY_MAIN, at(15, 0));
    bundle
}

/// A defence with more units than the executor takes objectives stays within its caps.
#[test]
fn a_ground_plan_keeps_to_the_caps_of_the_executor() {
    let orders = british_orders(&start(crowded_defence()), OperationalPosture::Defensive);

    let objectives = ground_objectives(&orders);
    assert!(!objectives.is_empty());
    assert!(objectives.len() <= MAX_OBJECTIVES, "{}", objectives.len());
    assert!(
        objectives
            .iter()
            .all(|goal| assigned_units(goal).len() <= MAX_ASSIGNED_UNITS)
    );
}

/// When the caps leave units without an order, these are the ones farthest from the enemy.
#[test]
fn units_beyond_the_caps_are_the_farthest_from_the_enemy() {
    let engine = start(crowded_defence());

    let named = all_assigned_units(&british_orders(&engine, OperationalPosture::Defensive));

    assert!(!named.is_empty());
    let (mut farthest_named, mut nearest_left_out) = (0, u32::MAX);
    for (unit_id, unit) in &planner_input(&engine).view.friendly_ground_units {
        let GroundUnitLocationView::LandHex { coord } = unit.location else {
            panic!("fixture: every unit is on land");
        };
        let distance = hex_distance(coord, at(15, 0));
        if named.iter().any(|name| name == unit_id.as_str()) {
            farthest_named = farthest_named.max(distance);
        } else {
            nearest_left_out = nearest_left_out.min(distance);
        }
    }
    assert!(farthest_named <= nearest_left_out);
}
