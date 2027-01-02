//! `plan_strategic_fallback` (design §2.5.2): the plans of `standard_ai` on the view of the stage,
//! and the refusals that both planner methods share.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    answer, bridge_with_match, failure, failure_code, match_status, planner_request, send_accepted,
    send_operations, state_hash, theater_request,
};
use common::orders::apply_request;
use common::planning::{candidates_for, directives_for, planner_input};
use common::scenario::{UK_MAIN, small_war, start};
use common::sessions::{
    bridge_with_save, overfill_british_industry, save_with_changed_world, small_war_match,
};
use common::staff::defensive_standing_orders;
use fog_of_war::SimulationEngine;
use serde_json::{Value, json};
use standard_ai::PlannerInput;
use turn_engine::TurnEngine;
use wasm_bridge::BridgeCore;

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

/// Standing orders of High Command reach the planner: the orders are those that it gives natively
/// under them, which are not those that it gives without them.
#[test]
fn prior_standing_orders_change_the_plan_as_they_do_natively() {
    let engine = start(small_war());
    let prior_orders = defensive_standing_orders();
    let bound_input = PlannerInput {
        prior_standing_orders: Some(&prior_orders),
        ..planner_input(&engine)
    };
    let bound_orders = directives_for(&bound_input).standing_orders;
    let free_orders = directives_for(&planner_input(&engine)).standing_orders;
    assert_ne!(bound_orders, free_orders);

    let mut request = planner_request("allies", "uk", 1);
    request["prior_standing_orders"] = json!(prior_orders);
    let plan = answer(small_war_match().plan_strategic_fallback(&request.to_string()));
    assert_eq!(plan["standing_orders"], json!(bound_orders));
    assert_eq!(plan["prior_standing_orders_used"], true);
}

/// Standing orders that do not fit their type count as none.
#[test]
fn prior_standing_orders_that_do_not_fit_count_as_none() {
    let mut bridge = small_war_match();
    let mut request = planner_request("allies", "uk", 1);
    request["prior_standing_orders"] = json!({ "turn": "one" });
    let plan = answer(bridge.plan_strategic_fallback(&request.to_string()));
    assert_eq!(plan, british_plan(&mut bridge));
}

/// A state that no view can show, here an industry that is too large, refuses both planners with the
/// code of `fog_of_war` and changes nothing.
#[test]
fn state_that_no_view_can_show_is_refused_by_both_planners() {
    let bundle = small_war();
    let save = save_with_changed_world(&bundle, &["turn-1", "turn-2"], overfill_british_industry);
    let mut bridge = bridge_with_save(&bundle, &save);
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    let strategic_request = planner_request("allies", "uk", 2).to_string();
    let theater_request = theater_request("allies", "uk", 2, UK_MAIN).to_string();
    for error in [
        failure(bridge.plan_strategic_fallback(&strategic_request)),
        failure(bridge.plan_theater_fallback(&theater_request)),
    ] {
        assert_eq!(error["code"], "FOW_ERROR");
        assert_eq!(error["fow_error_code"], "INTEGER_OVERFLOW");
    }
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
}

/// Both planner methods answer only for the turn that is being played.
#[test]
fn planner_request_for_another_turn_is_refused() {
    let cases = [
        ("side", ("axis", "uk", 1)),
        ("power", ("allies", "germany", 1)),
        ("waiting power", ("axis", "germany", 1)),
        ("round", ("allies", "uk", 2)),
    ];
    let mut bridge = small_war_match();
    for (case, (side, power, turn)) in cases {
        let request = planner_request(side, power, turn).to_string();
        let refusal = bridge.plan_strategic_fallback(&request);
        assert_eq!(failure_code(refusal), "NOT_ACTIVE_TURN", "{case}");
        let request = theater_request(side, power, turn, UK_MAIN).to_string();
        let refusal = bridge.plan_theater_fallback(&request);
        assert_eq!(failure_code(refusal), "NOT_ACTIVE_TURN", "{case}");
    }
}

/// Neither method plans for a side that is played elsewhere.
#[test]
fn planner_request_for_a_side_that_is_not_local_is_refused() {
    let mut bridge = bridge_with_match(&small_war(), &["axis"]);
    let request = planner_request("allies", "uk", 1).to_string();
    let refusal = bridge.plan_strategic_fallback(&request);
    assert_eq!(failure_code(refusal), "SIDE_NOT_LOCAL");
    let request = theater_request("allies", "uk", 1, UK_MAIN).to_string();
    let refusal = bridge.plan_theater_fallback(&request);
    assert_eq!(failure_code(refusal), "SIDE_NOT_LOCAL");
}
