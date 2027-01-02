//! `plan_strategic_fallback` (design §2.5.2): the plans of `standard_ai` on the view of the stage,
//! and the refusals that both planner methods share.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, answer, bridge_with_match, failure_code, match_status, planner_request,
    send_accepted, send_operations, state_hash,
};
use common::orders::apply_request;
use common::planning::{candidates_for, directives_for, planner_input};
use common::scenario::{UK_MAIN, small_war, start};
use fog_of_war::SimulationEngine;
use serde_json::{Value, json};
use standard_ai::PlannerInput;
use turn_engine::TurnEngine;
use wasm_bridge::BridgeCore;

/// Starts a match on the small war in which both sides are local.
fn small_war_match() -> BridgeCore {
    bridge_with_match(&small_war(), BOTH_SIDES)
}

/// Asks for the strategic fallback of the first British turn.
fn british_plan(bridge: &mut BridgeCore) -> Value {
    answer(bridge.plan_strategic_fallback(&planner_request("allies", "uk", 1).to_string()))
}

/// Builds the planner input of `engine` in its strategic stage.
fn strategic_input(engine: &TurnEngine) -> PlannerInput<'_> {
    let view = engine
        .stage2_validation_view()
        .expect("fixture: the strategic stage");
    PlannerInput {
        view: view.as_fow_view(),
        ..planner_input(engine)
    }
}

/// In the strategic stage the answer holds the actions and the standing orders that the planners
/// give for what is left after the orders already applied.
#[test]
fn plan_in_the_strategic_stage_counts_what_is_already_spent() {
    let mut engine = start(small_war());
    engine.begin_stage2().expect("fixture: the stage opens");
    let mut bridge = small_war_match();
    send_operations(&mut bridge, &["begin_stage2"]);
    let first_order = candidates_for(&strategic_input(&engine))
        .pop()
        .expect("fixture: an order");
    engine
        .apply_action(&first_order)
        .expect("fixture: a legal order");
    send_accepted(&mut bridge, &apply_request(&first_order));

    let input = strategic_input(&engine);
    assert_eq!(
        british_plan(&mut bridge),
        json!({
            "actions": candidates_for(&input),
            "standing_orders": directives_for(&input).standing_orders,
            "planner_error": null,
            "prior_standing_orders_used": false,
        })
    );
}

/// Outside the strategic stage only standing orders are planned, on the view of the active side.
#[test]
fn plan_outside_the_strategic_stage_has_no_actions() {
    let engine = start(small_war());
    let plan = british_plan(&mut small_war_match());
    assert_eq!(plan["actions"], json!([]));
    let expected_orders = directives_for(&planner_input(&engine)).standing_orders;
    assert_eq!(plan["standing_orders"], json!(expected_orders));
}

/// Planning is a pure read.
#[test]
fn planning_changes_nothing_in_the_match() {
    let mut bridge = small_war_match();
    send_operations(&mut bridge, &["begin_stage2"]);
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    british_plan(&mut bridge);
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
}

/// Prior standing orders that fit reach the planner; others count as none.
#[test]
fn use_of_prior_standing_orders_is_reported() {
    let mut bridge = small_war_match();
    let standing_orders = british_plan(&mut bridge)["standing_orders"].clone();
    for (prior_orders, is_used) in [(standing_orders, true), (json!({ "turn": "one" }), false)] {
        let mut request = planner_request("allies", "uk", 1);
        request["prior_standing_orders"] = prior_orders;
        let plan = answer(bridge.plan_strategic_fallback(&request.to_string()));
        assert_eq!(plan["prior_standing_orders_used"], is_used, "{request}");
    }
}

/// Both planner methods answer only for the turn that is being played.
#[test]
fn planner_request_for_another_turn_is_refused() {
    let cases = [
        ("side", planner_request("axis", "uk", 1)),
        ("power", planner_request("allies", "germany", 1)),
        ("waiting power", planner_request("axis", "germany", 1)),
        ("round", planner_request("allies", "uk", 2)),
    ];
    let mut bridge = small_war_match();
    for (case, mut request) in cases {
        let refusal = bridge.plan_strategic_fallback(&request.to_string());
        assert_eq!(failure_code(refusal), "NOT_ACTIVE_TURN", "{case}");
        request["theater_command_id"] = json!(UK_MAIN);
        let refusal = bridge.plan_theater_fallback(&request.to_string());
        assert_eq!(failure_code(refusal), "NOT_ACTIVE_TURN", "{case}");
    }
}

/// Neither method plans for a side that is played elsewhere.
#[test]
fn planner_request_for_a_side_that_is_not_local_is_refused() {
    let mut bridge = bridge_with_match(&small_war(), &["axis"]);
    let mut request = planner_request("allies", "uk", 1);
    let refusal = bridge.plan_strategic_fallback(&request.to_string());
    assert_eq!(failure_code(refusal), "SIDE_NOT_LOCAL");
    request["theater_command_id"] = json!(UK_MAIN);
    let refusal = bridge.plan_theater_fallback(&request.to_string());
    assert_eq!(failure_code(refusal), "SIDE_NOT_LOCAL");
}
