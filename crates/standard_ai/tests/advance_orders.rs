//! The advance of a theatre with no hostile hex in reach: the shared target, each unit's next
//! point, and whole marches played with the real engine and executor (design §2.3.2,
//! goal G-4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::catalog::INFANTRY;
use common::planning::{
    all_assigned_units, destination, ground_objectives, owner_in_view, theater_orders, turn_options,
};
use common::scenario::{
    UK_MAIN, add_city, add_ground_unit, at, front_bundle, give_hexes, hex_mut, major_nation,
    make_sea, rectangle, start,
};
use fog_of_war::SimulationEngine;
use sim_core::{HexCoord, PlayableSide, ScenarioBundle, hex_distance};
use standard_ai::play_power_turn;
use standard_ai::tuning::ADVANCE_STEP_DISTANCE;
use tactical_executor::OperationalPosture;
use turn_engine::TurnEngine;

/// Builds a land of 24 by 12 hexes with one British unit at `unit_hex` and Berlin at `(23, 0)`.
fn wide_land(unit_hex: HexCoord) -> ScenarioBundle {
    let mut bundle = front_bundle(24, 12);
    add_ground_unit(&mut bundle, "marcher", INFANTRY, UK_MAIN, unit_hex);
    bundle
}

/// Returns the one point that the only unit is sent to in a theatre with the given posture. The
/// kind of the objective is left open: the executor moves toward the hex of every kind.
fn next_point(engine: &TurnEngine, posture: OperationalPosture) -> HexCoord {
    let orders = theater_orders(engine, UK_MAIN, posture);
    assert_eq!(all_assigned_units(&orders), ["marcher"]);
    destination(&ground_objectives(&orders)[0])
}

/// The unit is sent toward Berlin, no farther than one step of the advance. A bound order to attack
/// does the same when nothing is in reach.
#[test]
fn a_unit_far_from_the_enemy_gets_a_point_on_its_way() {
    let unit_hex = at(1, 1);
    let berlin = at(23, 0);
    for posture in [OperationalPosture::Balanced, OperationalPosture::Offensive] {
        let point = next_point(&start(wide_land(unit_hex)), posture);

        let step = hex_distance(unit_hex, point);
        assert!(
            (1..=ADVANCE_STEP_DISTANCE).contains(&step),
            "{posture:?}: {point:?}"
        );
        assert_eq!(
            hex_distance(point, berlin),
            hex_distance(unit_hex, berlin) - step,
            "{posture:?}: {point:?} lies on a shortest way over open land"
        );
    }
}

/// A nearer German hex without victory points does not draw the advance away from Berlin.
#[test]
fn a_hostile_hex_without_victory_points_draws_no_advance() {
    let unit_hex = at(2, 0);
    let mut bundle = wide_land(unit_hex);
    give_hexes(&mut bundle, "germany", vec![at(2, 11)]);

    let point = next_point(&start(bundle), OperationalPosture::Balanced);

    assert!(
        hex_distance(point, at(23, 0)) < hex_distance(unit_hex, at(23, 0)),
        "{point:?}"
    );
    assert!(
        hex_distance(point, at(2, 11)) >= hex_distance(unit_hex, at(2, 11)),
        "{point:?}"
    );
}

/// The target is the victory hex that is nearest by land. A small town ten hexes to the west draws
/// the unit away from Berlin, twelve hexes to the east, unless water makes the way to it longer.
#[test]
fn the_advance_goes_to_the_victory_hex_that_is_nearest_by_land() {
    let (unit_hex, town, berlin) = (at(11, 5), at(1, 5), at(23, 0));
    let inlet = rectangle(at(6, 0), at(6, 10));
    for (case, water, target) in [
        ("open land", vec![], town),
        ("water before the town", inlet, berlin),
    ] {
        let mut bundle = wide_land(unit_hex);
        give_hexes(&mut bundle, "germany", vec![town]);
        add_city(&mut bundle, town, "Town", 1);
        make_sea(&mut bundle, "inlet", water);

        let point = next_point(&start(bundle), OperationalPosture::Balanced);

        assert!(
            hex_distance(point, target) < hex_distance(unit_hex, target),
            "{case}: {point:?}"
        );
    }
}

/// Two units side by side, equally far from a land bridge one hex wide that leads to Berlin, are
/// sent to the same point of it by one shared objective.
#[test]
fn units_with_the_same_next_point_share_one_objective() {
    let mut bundle = front_bundle(24, 3);
    make_sea(&mut bundle, "north", rectangle(at(4, 0), at(22, 0)));
    make_sea(&mut bundle, "south", rectangle(at(4, 2), at(22, 2)));
    add_ground_unit(&mut bundle, "first", INFANTRY, UK_MAIN, at(3, 0));
    add_ground_unit(&mut bundle, "second", INFANTRY, UK_MAIN, at(3, 1));

    let orders = theater_orders(&start(bundle), UK_MAIN, OperationalPosture::Balanced);

    assert_eq!(ground_objectives(&orders).len(), 1);
    assert_eq!(all_assigned_units(&orders), ["first", "second"]);
}

/// A unit holds when no land route leads to the target or when no hostile hex has victory points.
#[test]
fn a_unit_without_a_way_or_a_target_holds() {
    let mut cut_off = wide_land(at(1, 1));
    make_sea(&mut cut_off, "strait", rectangle(at(12, 0), at(12, 11)));
    let mut no_prize = wide_land(at(1, 1));
    hex_mut(&mut no_prize, at(23, 0)).victory_points = 0;
    for (case, bundle) in [("no land route", cut_off), ("no target", no_prize)] {
        let orders = theater_orders(&start(bundle), UK_MAIN, OperationalPosture::Balanced);
        assert_eq!(orders.plan, None, "{case}");
    }
}

/// Lets Britain play its turns, with an idle Germany, until it holds `target`; returns whether it
/// took the hex within `rounds` rounds.
fn captures_within(engine: &mut TurnEngine, target: HexCoord, rounds: u32) -> bool {
    for _ in 0..rounds {
        play_power_turn(engine, &turn_options()).expect("the British turn is played");
        let view = engine.active_fow_view().expect("the British view");
        let owner = owner_in_view(view, target);
        if owner == Some(major_nation("uk")) || engine.victor() == Some(PlayableSide::Allies) {
            return true;
        }
        engine.end_turn().expect("the British turn ends");
        if engine.victor().is_none() {
            engine.end_turn().expect("the idle German turn ends");
        }
    }
    false
}

/// A bay of ten columns and nine rows lies between the unit and Berlin. The straight line crosses
/// it, so the unit has to walk away from Berlin first and then around the bay.
#[test]
fn an_advance_around_a_concave_coast_arrives() {
    let unit_hex = at(4, 0);
    let berlin = at(23, 0);
    assert!(hex_distance(unit_hex, berlin) > 16);
    let mut bundle = wide_land(unit_hex);
    make_sea(&mut bundle, "bay", rectangle(at(7, 0), at(16, 8)));
    // Cities along the coast keep the unit in supply.
    for (x, y) in [(5, 6), (8, 10), (13, 10), (18, 8), (20, 3)] {
        add_city(&mut bundle, at(x, y), &format!("City {x}"), 0);
    }
    let mut engine = start(bundle);

    assert!(captures_within(&mut engine, berlin, 20));
}

/// A plain march over open land arrives as well, in little more than the turns the way takes.
#[test]
fn an_advance_over_open_land_arrives() {
    let mut bundle = wide_land(at(3, 0));
    for x in [6, 11, 16, 20] {
        add_city(&mut bundle, at(x, 1), &format!("City {x}"), 0);
    }

    assert!(captures_within(&mut start(bundle), at(23, 0), 9));
}
