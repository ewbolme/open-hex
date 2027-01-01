//! Fog of war and repeatability: which engine methods the turn player calls, that unseen enemies
//! change nothing, and that equal inputs give equal plans (goal G-5, invariants INV-1 and INV-4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::planning::{directives, directives_for, planner_input, strategic_candidates};
use common::scenario::{
    FIGHTER, GERMANY_MAIN, INFANTRY, MATCH_SEED, UK_MAIN, add_air_wing, add_ground_unit, at,
    front_bundle, give_hexes, hex_mut, rectangle, small_war, start,
};
use common::watched_engine::{EngineCall, WatchedEngine};
use fog_of_war::SimulationEngine;
use standard_ai::{TheaterOrders, TurnOptions, plan_theater, play_power_turn};
use turn_engine::TurnEngine;

/// Methods that INV-4 lets the turn player call, and `state_hash`, which the executor calls.
const ALLOWED_CALLS: [EngineCall; 14] = [
    EngineCall::StaticScenario,
    EngineCall::RoleTopology,
    EngineCall::Turn,
    EngineCall::ActivePower,
    EngineCall::ActiveSideId,
    EngineCall::Stage,
    EngineCall::Victor,
    EngineCall::ActiveFowView,
    EngineCall::Stage2ValidationView,
    EngineCall::BeginStage2,
    EngineCall::FinishStage2,
    EngineCall::ValidateAction,
    EngineCall::ApplyAction,
    EngineCall::StateHash,
];

/// Options without prior orders.
fn options() -> TurnOptions {
    TurnOptions {
        match_seed: MATCH_SEED,
        prior_standing_orders: None,
    }
}

/// Plans every theatre of the active power from its own directives.
fn all_theater_orders(engine: &TurnEngine) -> Vec<TheaterOrders> {
    let input = planner_input(engine);
    let plan = directives_for(&input);
    plan.theater_directives
        .iter()
        .map(|directive| {
            plan_theater(&input, directive, plan.national_focus)
                .expect("the theatre planner returns orders")
        })
        .collect()
}

/// The British and the German turn use only the methods that show the active side's own view.
#[test]
fn the_turn_player_calls_only_the_allowed_methods() {
    let mut engine = start(small_war());
    for power in ["uk", "germany"] {
        let mut watched = WatchedEngine::new(engine);

        play_power_turn(&mut watched, &options()).expect("the turn is played");

        let mut forbidden_calls = watched.calls();
        forbidden_calls.retain(|call| !ALLOWED_CALLS.contains(call));
        assert_eq!(forbidden_calls, [], "{power}");
        engine = watched.engine;
        engine.end_turn().expect("the turn ends");
    }
}

/// Starts a war on a deep map. With `has_hidden_forces` Germany has more units and a wing far
/// behind the front, where nothing British sees them.
fn deep_front(has_hidden_forces: bool) -> TurnEngine {
    let mut bundle = front_bundle(40, 5);
    give_hexes(&mut bundle, "germany", rectangle(at(20, 0), at(39, 4)));
    hex_mut(&mut bundle, at(39, 0)).airfield_level = 1;
    add_ground_unit(&mut bundle, "uk_1", INFANTRY, UK_MAIN, at(17, 1));
    add_ground_unit(&mut bundle, "uk_2", INFANTRY, UK_MAIN, at(17, 3));
    add_ground_unit(
        &mut bundle,
        "german_front",
        INFANTRY,
        GERMANY_MAIN,
        at(20, 2),
    );
    if has_hidden_forces {
        add_ground_unit(
            &mut bundle,
            "german_rear_1",
            INFANTRY,
            GERMANY_MAIN,
            at(36, 2),
        );
        add_ground_unit(
            &mut bundle,
            "german_rear_2",
            INFANTRY,
            GERMANY_MAIN,
            at(38, 3),
        );
        add_air_wing(&mut bundle, "german_wing", FIGHTER, GERMANY_MAIN, at(39, 0));
    }
    start(bundle)
}

/// Starts the game with and the game without hidden forces and checks that they differ.
fn games_with_and_without_hidden_forces() -> [TurnEngine; 2] {
    let games = [deep_front(true), deep_front(false)];
    let [with_hidden, without_hidden] = &games;
    assert_ne!(
        with_hidden.state_hash(),
        without_hidden.state_hash(),
        "fixture: the games differ"
    );
    for game in &games {
        let spotted = &planner_input(game).view.spotted_ground_units;
        assert_eq!(spotted.len(), 1, "fixture: only the front unit is seen");
    }
    games
}

/// Enemy forces that no British unit sees change neither a plan nor the summary.
#[test]
fn unseen_enemies_do_not_change_the_plans() {
    let [with_hidden, without_hidden] = games_with_and_without_hidden_forces();

    assert_eq!(
        strategic_candidates(&with_hidden),
        strategic_candidates(&without_hidden)
    );
    assert_eq!(directives(&with_hidden), directives(&without_hidden));
    assert_eq!(
        all_theater_orders(&with_hidden),
        all_theater_orders(&without_hidden)
    );
}

/// They do not change a played turn either, which has the whole engine at hand.
#[test]
fn unseen_enemies_do_not_change_a_played_turn() {
    let [mut with_hidden, mut without_hidden] = games_with_and_without_hidden_forces();

    let report_with_hidden = play_power_turn(&mut with_hidden, &options()).expect("the turn");
    let report_without_hidden = play_power_turn(&mut without_hidden, &options()).expect("the turn");

    assert_eq!(report_with_hidden, report_without_hidden);
}

/// Planning twice from one view, and from an equal game started anew, gives equal plans.
#[test]
fn equal_inputs_give_equal_plans() {
    let engine = start(small_war());
    let equal_engine = start(small_war());

    for other in [&engine, &equal_engine] {
        assert_eq!(strategic_candidates(&engine), strategic_candidates(other));
        assert_eq!(directives(&engine), directives(other));
        assert_eq!(all_theater_orders(&engine), all_theater_orders(other));
    }
}
