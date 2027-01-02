//! `plan_theater_fallback` (design §2.5.2): it applies the garrison actions of a theater once and
//! plans every theater of a turn on one view.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, answer, bridge_with_match, failure, failure_code, match_status, planner_request,
    send_accepted, send_operations, state_hash,
};
use common::orders::{apply_request, entrench};
use common::planning::{directives, planner_input};
use common::scenario::{GERMANY_MAIN, UK_MAIN, add_city, at, front_with_units, small_war, start};
use serde_json::{Value, json};
use sim_core::ScenarioBundle;
use standard_ai::plan_theater;
use wasm_bridge::BridgeCore;

/// Second British theater of the small war.
const UK_NORTH: &str = "uk_north";

/// Builds a front on which one British unit is the garrison of York and another is free.
fn garrisoned_front() -> ScenarioBundle {
    let mut bundle = front_with_units(&[(12, 1), (12, 2)]);
    add_city(&mut bundle, at(12, 1), "York", 3);
    bundle
}

/// Builds the request for `theater` in the British turn of round `turn`.
fn theater_request(theater: &str, turn: u32) -> Value {
    let mut request = planner_request("allies", "uk", turn);
    request["theater_command_id"] = json!(theater);
    request
}

/// Asks for the fallback of `theater` in the first British turn.
fn plan_for(bridge: &mut BridgeCore, theater: &str) -> Value {
    answer(bridge.plan_theater_fallback(&theater_request(theater, 1).to_string()))
}

/// Plans `theater` natively on the view at the start of the first British turn.
fn native_plan(bundle: ScenarioBundle, theater: &str) -> Value {
    let engine = start(bundle);
    let directive_plan = directives(&engine);
    let mut theater_directives = directive_plan.theater_directives.iter();
    let directive = theater_directives
        .find(|directive| directive.theater_command_id.as_str() == theater)
        .expect("fixture: the theater has a directive");
    let orders = plan_theater(
        &planner_input(&engine),
        directive,
        directive_plan.national_focus,
    )
    .expect("fixture: the planner returns orders");
    json!(orders.plan)
}

/// The garrison entrenches as a recorded step, and the answer holds the plan for the others.
#[test]
fn garrison_actions_are_applied_as_steps() {
    let mut bridge = bridge_with_match(&garrisoned_front(), BOTH_SIDES);
    let fallback = plan_for(&mut bridge, UK_MAIN);
    assert_eq!(
        fallback,
        json!({
            "plan": native_plan(garrisoned_front(), UK_MAIN),
            "garrison_actions_applied": 1,
            "garrison_actions_refused": 0,
            "planner_error": null,
            "match_ended": false,
            "prior_standing_orders_used": false,
        })
    );
    assert_eq!(match_status(&mut bridge)["open_turn_steps"], 1);
    send_operations(&mut bridge, &["end_turn"]);
    let closed_turn = answer(bridge.export_turn_bundle(1));
    assert_eq!(
        closed_turn["steps"][0],
        json!({ "kind": "apply_action", "action": entrench("unit_0") })
    );
}

/// A second call for the same theater returns the first answer and applies nothing.
#[test]
fn repeated_call_returns_the_kept_answer() {
    let mut bridge = bridge_with_match(&garrisoned_front(), BOTH_SIDES);
    let first = plan_for(&mut bridge, UK_MAIN);
    let after_first = (match_status(&mut bridge), state_hash(&mut bridge));
    assert_eq!(plan_for(&mut bridge, UK_MAIN), first);
    assert_eq!(
        (match_status(&mut bridge), state_hash(&mut bridge)),
        after_first
    );
}

/// A garrison action that the engine refuses is counted, dropped and no step: here the garrison
/// has already entrenched after the plan was made for the other theater.
#[test]
fn refused_garrison_action_is_counted() {
    let mut bridge = bridge_with_match(&small_war(), BOTH_SIDES);
    plan_for(&mut bridge, UK_NORTH);
    send_accepted(&mut bridge, &apply_request(&entrench("uk_garrison")));
    let steps = match_status(&mut bridge)["open_turn_steps"].clone();
    let fallback = plan_for(&mut bridge, UK_MAIN);
    assert_eq!(
        [
            &fallback["garrison_actions_applied"],
            &fallback["garrison_actions_refused"]
        ],
        [0, 1]
    );
    assert_eq!(match_status(&mut bridge)["open_turn_steps"], steps);
}

/// The second theater is planned on the view of the first call, although the match has moved on.
#[test]
fn every_theater_of_a_turn_is_planned_on_the_first_view() {
    let mut bridge = bridge_with_match(&small_war(), BOTH_SIDES);
    plan_for(&mut bridge, UK_MAIN);
    send_accepted(&mut bridge, &apply_request(&entrench("uk_north_1")));
    let second = plan_for(&mut bridge, UK_NORTH);
    assert_eq!(second["plan"], native_plan(small_war(), UK_NORTH));
}

/// The one directive plan is made with the prior orders of the first call; what a later call sends
/// is not read.
#[test]
fn later_theaters_report_the_prior_orders_of_the_first_call() {
    let prior_orders = directives(&start(small_war())).standing_orders;
    let mut bridge = bridge_with_match(&small_war(), BOTH_SIDES);
    let mut first_request = theater_request(UK_MAIN, 1);
    first_request["prior_standing_orders"] = json!(prior_orders);
    let first = answer(bridge.plan_theater_fallback(&first_request.to_string()));
    let second = plan_for(&mut bridge, UK_NORTH);
    assert_eq!(
        [
            &first["prior_standing_orders_used"],
            &second["prior_standing_orders_used"]
        ],
        [true, true]
    );
}

/// Kept answers end with their turn: the next British turn is planned anew.
#[test]
fn kept_answers_are_dropped_when_the_turn_closes() {
    let mut bridge = bridge_with_match(&small_war(), BOTH_SIDES);
    plan_for(&mut bridge, UK_MAIN);
    send_operations(&mut bridge, &["end_turn", "end_turn"]);
    let second_round = bridge.plan_theater_fallback(&theater_request(UK_MAIN, 2).to_string());
    assert_eq!(answer(second_round)["plan"]["operational"]["turn"], 2);
}

/// Only a theater of the active power is planned; any other command is refused and nothing changes.
#[test]
fn command_that_is_no_theater_of_the_active_power_is_refused() {
    let mut bridge = bridge_with_match(&small_war(), BOTH_SIDES);
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    for command in [GERMANY_MAIN, "uk_high_command", "nowhere"] {
        let request = theater_request(command, 1).to_string();
        let refusal = bridge.plan_theater_fallback(&request);
        assert_eq!(failure_code(refusal), "INVALID_REQUEST", "{command}");
    }
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
}

/// In the strategic stage no theater is planned.
#[test]
fn theater_plan_in_the_strategic_stage_is_refused() {
    let mut bridge = bridge_with_match(&small_war(), BOTH_SIDES);
    send_operations(&mut bridge, &["begin_stage2"]);
    let request = theater_request(UK_MAIN, 1).to_string();
    let error = failure(bridge.plan_theater_fallback(&request));
    assert_eq!(error["code"], "FOW_ERROR");
    assert_eq!(error["fow_error_code"], "STAGE_VIOLATION");
}
