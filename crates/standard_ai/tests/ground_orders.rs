//! Ground orders of `plan_theater` at the front: capture targets, defence, theatres that only hold
//! and the caps of a plan (design §2.2.3 and §2.3.2, goal G-4). Garrisons are in
//! `garrison_orders.rs` and advances in `advance_orders.rs`.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::catalog::{ARMOR, FIGHTER, INFANTRY};
use common::planning::{
    all_assigned_units, assigned_units, british_orders, capture_targets, destination,
    ground_objectives, orders_for, owner_in_view, planner_input, turn_options,
};
use common::scenario::{
    GERMANY_MAIN, UK_MAIN, add_air_wing, add_city, add_ground_unit, at, front_bundle,
    front_with_units, give_hexes, major_nation, make_sea, set_peace, slug, start,
};
use common::standing_orders::{high_command_summary, standing_order};
use fog_of_war::{DetailedGroundUnitView, FowView, GroundUnitLocationView};
use sim_core::{ScenarioBundle, hex_distance};
use standard_ai::tuning::MAX_OFFENSIVE_CAPTURE_TARGETS;
use standard_ai::{PlannerInput, TurnOptions, play_power_turn};
use tactical_executor::{
    GroundObjective, MAX_ASSIGNED_UNITS_PER_OBJECTIVE, MAX_PLAN_OBJECTIVES, OperationalPosture,
};
use turn_engine::TurnEngine;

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
        let owner = owner_in_view(view, target);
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

/// Two targets eleven hexes apart, each with a unit before it: every unit gets the nearer one.
#[test]
fn free_units_are_split_among_the_targets_by_distance() {
    let mut bundle = front_bundle(16, 12);
    let southern_target = at(15, 11);
    give_hexes(&mut bundle, "germany", vec![southern_target]);
    add_ground_unit(&mut bundle, "northern", INFANTRY, UK_MAIN, at(12, 0));
    add_ground_unit(&mut bundle, "southern", INFANTRY, UK_MAIN, at(12, 11));

    let orders = british_orders(&start(bundle), OperationalPosture::Offensive);

    let mut assignments: Vec<_> = ground_objectives(&orders)
        .iter()
        .map(|goal| (destination(goal), assigned_units(goal).to_vec()))
        .collect();
    assignments.sort();
    assert_eq!(
        assignments,
        [
            (at(15, 0), vec![slug("northern")]),
            (southern_target, vec![slug("southern")]),
        ]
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

/// A defending theatre without victory hexes holds own hexes beside the enemy in Berlin, entrenches
/// there and attacks nothing.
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
        assert_eq!(hex_distance(target_hex, at(15, 0)), 1, "{target_hex:?}");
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

/// British units in [`crowded_defence`].
const CROWD: u16 = 160;

/// Builds a defence of more British units than one plan has objectives against one German unit in
/// Berlin.
fn crowded_defence() -> ScenarioBundle {
    let mut bundle = front_bundle(16, 12);
    for number in 0..CROWD {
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

/// A defence with more units than the executor takes objectives stays within its caps and leaves
/// units out only when it is at one.
#[test]
fn a_ground_plan_keeps_to_the_caps_of_the_executor() {
    let orders = british_orders(&start(crowded_defence()), OperationalPosture::Defensive);

    let objectives = ground_objectives(&orders);
    let named = all_assigned_units(&orders).len();
    assert!(
        objectives.len() <= MAX_PLAN_OBJECTIVES,
        "{}",
        objectives.len()
    );
    assert!(
        named == usize::from(CROWD) || objectives.len() == MAX_PLAN_OBJECTIVES,
        "{named} units in {} objectives",
        objectives.len()
    );
    assert!(
        objectives
            .iter()
            .all(|goal| assigned_units(goal).len() <= MAX_ASSIGNED_UNITS_PER_OBJECTIVE)
    );
}

/// The turn player counts the units that a crowded defence, here one that High Command orders,
/// leaves without an order.
#[test]
fn units_beyond_the_caps_are_counted_in_the_report() {
    let mut engine = start(crowded_defence());
    let orders = british_orders(&engine, OperationalPosture::Defensive);
    let left_out = usize::from(CROWD) - all_assigned_units(&orders).len();
    let defend = standing_order(UK_MAIN, OperationalPosture::Defensive, 1);
    let options = TurnOptions {
        prior_standing_orders: Some(high_command_summary(1, vec![defend])),
        ..turn_options()
    };

    let report = play_power_turn(&mut engine, &options).expect("the turn is played");

    assert_eq!(report.units_without_orders as usize, left_out);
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
