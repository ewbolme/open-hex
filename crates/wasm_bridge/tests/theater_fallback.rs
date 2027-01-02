//! `plan_theater_fallback` (design §2.5.2): it applies the garrison actions of a theater once and
//! plans every theater of a turn on one view.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, answer, bridge_with_match, error_codes, failure, failure_code, match_status, save,
    send, send_accepted, send_operations, start_request, state_hash, theater_request,
};
use common::catalog::INFANTRY;
use common::orders::{apply_request, entrench};
use common::planning::{directives_for, planner_input};
use common::scenario::{
    GERMANY_MAIN, UK_MAIN, add_city, add_ground_unit, at, front_with_units, overflowing_economy,
    small_war, start,
};
use common::sessions::{load_request, small_war_match};
use common::staff::{UK_NORTH, defensive_standing_orders};
use fog_of_war::SimulationEngine;
use serde_json::{Value, json};
use sim_core::ScenarioBundle;
use standard_ai::{PlannerInput, StandingOrderSummary, plan_theater};
use turn_engine::TurnEngine;
use wasm_bridge::BridgeCore;

/// Builds a front on which one British unit is the garrison of York and another is free.
fn garrisoned_front() -> ScenarioBundle {
    let mut bundle = front_with_units(&[(12, 1), (12, 2)]);
    add_city(&mut bundle, at(12, 1), "York", 3);
    bundle
}

/// Builds a front on which one British unit is the garrison of London and ending the British turn
/// breaks the engine.
fn breaking_front() -> ScenarioBundle {
    let mut bundle = overflowing_economy("germany");
    add_ground_unit(&mut bundle, "garrison", INFANTRY, UK_MAIN, at(0, 0));
    bundle
}

/// Builds the request for `theater` in the British turn of round `turn`.
fn british_request(theater: &str, turn: u32) -> Value {
    theater_request("allies", "uk", turn, theater)
}

/// Asks for the fallback of `theater` in the first British turn.
fn plan_for(bridge: &mut BridgeCore, theater: &str) -> Value {
    answer(bridge.plan_theater_fallback(&british_request(theater, 1).to_string()))
}

/// Plans `theater` natively on the present view of `engine`, with the given standing orders.
fn native_plan(
    engine: &TurnEngine,
    theater: &str,
    prior_standing_orders: Option<&StandingOrderSummary>,
) -> Value {
    let input = PlannerInput {
        prior_standing_orders,
        ..planner_input(engine)
    };
    let directive_plan = directives_for(&input);
    let mut theater_directives = directive_plan.theater_directives.iter();
    let directive = theater_directives
        .find(|directive| directive.theater_command_id.as_str() == theater)
        .expect("fixture: the theater has a directive");
    let orders = plan_theater(&input, directive, directive_plan.national_focus)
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
            "plan": native_plan(&start(garrisoned_front()), UK_MAIN, None),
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
    let mut bridge = small_war_match();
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

/// The second theater is planned on the view of the first call, although an order has changed what
/// it would plan now.
#[test]
fn every_theater_of_a_turn_is_planned_on_the_first_view() {
    let mut bridge = small_war_match();
    plan_for(&mut bridge, UK_MAIN);
    let order = entrench("uk_north_1");
    send_accepted(&mut bridge, &apply_request(&order));
    let second = plan_for(&mut bridge, UK_NORTH);

    let mut engine = start(small_war());
    let first_plan = native_plan(&engine, UK_NORTH, None);
    engine.apply_action(&order).expect("fixture: a legal order");
    assert_ne!(native_plan(&engine, UK_NORTH, None), first_plan);
    assert_eq!(second["plan"], first_plan);
}

/// The one directive plan is made with the standing orders of the first call, which change the plan
/// of every theater; what a later call sends is not read.
#[test]
fn prior_standing_orders_of_the_first_call_change_every_plan() {
    let prior_orders = defensive_standing_orders();
    let mut bridge = small_war_match();
    let mut first_request = british_request(UK_MAIN, 1);
    first_request["prior_standing_orders"] = json!(prior_orders);
    let first = answer(bridge.plan_theater_fallback(&first_request.to_string()));
    let second = plan_for(&mut bridge, UK_NORTH);
    let engine = start(small_war());
    for (theater, fallback) in [(UK_MAIN, first), (UK_NORTH, second)] {
        let bound_plan = native_plan(&engine, theater, Some(&prior_orders));
        assert_ne!(bound_plan, native_plan(&engine, theater, None), "{theater}");
        assert_eq!(fallback["plan"], bound_plan, "{theater}");
        assert_eq!(fallback["prior_standing_orders_used"], true, "{theater}");
    }
}

/// Standing orders that do not fit their type count as none.
#[test]
fn prior_standing_orders_that_do_not_fit_count_as_none() {
    let mut request = british_request(UK_MAIN, 1);
    request["prior_standing_orders"] = json!({ "turn": "one" });
    let fallback = answer(small_war_match().plan_theater_fallback(&request.to_string()));
    assert_eq!(fallback["prior_standing_orders_used"], false);
    assert_eq!(fallback, plan_for(&mut small_war_match(), UK_MAIN));
}

/// Kept answers end with their turn: the next British turn is planned anew.
#[test]
fn kept_answers_are_dropped_when_the_turn_closes() {
    let mut bridge = small_war_match();
    plan_for(&mut bridge, UK_MAIN);
    send_operations(&mut bridge, &["end_turn", "end_turn"]);
    let second_round = bridge.plan_theater_fallback(&british_request(UK_MAIN, 2).to_string());
    assert_eq!(answer(second_round)["plan"]["operational"]["turn"], 2);
}

/// Kept answers also end when the match is started again, loaded or restored: the same call then
/// applies the garrison action as a step of the new state.
#[test]
fn kept_answers_are_dropped_when_the_match_is_replaced_or_restored() {
    /// Gives `bridge` another state of its match; the bytes are a save from before the first call.
    type Replacement = fn(&mut BridgeCore, &[u8]);
    let replacements: [(&str, Replacement); 3] = [
        ("started again", |bridge, _| {
            answer(bridge.start_match(&start_request(BOTH_SIDES).to_string()));
        }),
        ("loaded", |bridge, earlier_save| {
            answer(bridge.load_match(earlier_save, &load_request(BOTH_SIDES).to_string()));
        }),
        ("restored after an engine fault", |bridge, _| {
            let response = send(bridge, &json!({ "op": "end_turn" }));
            assert_eq!(error_codes(&response)[0], "ENGINE_ERROR");
        }),
    ];
    for (case, replace) in replacements {
        let mut bridge = bridge_with_match(&breaking_front(), BOTH_SIDES);
        let earlier_save = save(&mut bridge);
        plan_for(&mut bridge, UK_MAIN);
        replace(&mut bridge, &earlier_save);
        let open_steps = match_status(&mut bridge)["open_turn_steps"].clone();
        let fallback = plan_for(&mut bridge, UK_MAIN);
        assert_eq!(
            [&open_steps, &fallback["garrison_actions_applied"]],
            [0, 1],
            "{case}"
        );
        assert_eq!(match_status(&mut bridge)["open_turn_steps"], 1, "{case}");
    }
}

/// Only a theater of the active power is planned; any other command is refused and nothing changes.
#[test]
fn command_that_is_no_theater_of_the_active_power_is_refused() {
    let mut bridge = small_war_match();
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    for command in [GERMANY_MAIN, "uk_high_command", "nowhere"] {
        let request = british_request(command, 1).to_string();
        let refusal = bridge.plan_theater_fallback(&request);
        assert_eq!(failure_code(refusal), "INVALID_REQUEST", "{command}");
    }
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
}

/// In the strategic stage no theater is planned.
#[test]
fn theater_plan_in_the_strategic_stage_is_refused() {
    let mut bridge = small_war_match();
    send_operations(&mut bridge, &["begin_stage2"]);
    let request = british_request(UK_MAIN, 1).to_string();
    let error = failure(bridge.plan_theater_fallback(&request));
    assert_eq!(error["code"], "FOW_ERROR");
    assert_eq!(error["fow_error_code"], "STAGE_VIOLATION");
}
