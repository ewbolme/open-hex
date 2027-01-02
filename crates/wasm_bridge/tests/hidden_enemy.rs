//! What one side may not know does not reach it (design §2.8; INV-2): a hidden enemy unit appears
//! in no answer for the other side while the match is running.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    answer, bridge_with_match, failure, planner_request, render_request, send_accepted,
    theater_request,
};
use common::catalog::INFANTRY;
use common::scenario::{GERMANY_MAIN, UK_MAIN, add_ground_unit, at, front_bundle};
use common::staff::records_request;
use serde_json::json;
use wasm_bridge::BridgeCore;

/// Name of the German unit that no British unit can see.
const HIDDEN_UNIT: &str = "unseen_division";

/// Starts a match for `local_side` alone with a British unit in the west and the hidden German unit
/// in Berlin, 39 hexes away.
fn match_with_a_hidden_enemy(local_side: &str) -> BridgeCore {
    let mut bundle = front_bundle(40, 4);
    add_ground_unit(&mut bundle, "british", INFANTRY, UK_MAIN, at(1, 1));
    add_ground_unit(&mut bundle, HIDDEN_UNIT, INFANTRY, GERMANY_MAIN, at(39, 0));
    bridge_with_match(&bundle, &[local_side])
}

/// Every answer that the Allies can get during their turn leaves the unit out.
#[test]
fn hidden_enemy_unit_is_in_no_answer_for_the_other_side() {
    let mut bridge = match_with_a_hidden_enemy("allies");
    let theater_slice = json!({
        "op": "get_theater_fow_slice",
        "major_power_id": "uk",
        "theater_command_id": UK_MAIN,
        "ao_margin_hexes": 8,
    });
    let viewer = json!({ "kind": "side", "side_id": "allies" });
    let render_request = render_request("live", &viewer).to_string();
    let strategic_request = planner_request("allies", "uk", 1).to_string();
    let theater_request = theater_request("allies", "uk", 1, UK_MAIN).to_string();
    let answers = [
        (
            "state summary",
            send_accepted(&mut bridge, &json!({ "op": "get_state_summary" })),
        ),
        (
            "view",
            send_accepted(&mut bridge, &json!({ "op": "get_fow_view" })),
        ),
        ("theater slice", send_accepted(&mut bridge, &theater_slice)),
        (
            "turn logs",
            send_accepted(&mut bridge, &json!({ "op": "get_turn_logs" })),
        ),
        ("match status", answer(bridge.get_match_status())),
        (
            "render data",
            answer(bridge.get_render_data(&render_request)),
        ),
        (
            "staff records",
            answer(bridge.get_staff_records(&records_request("live", "allies"))),
        ),
        ("scenario summary", answer(bridge.get_scenario_summary())),
        (
            "scenario reference",
            answer(bridge.get_scenario_reference()),
        ),
        (
            "strategic plan",
            answer(bridge.plan_strategic_fallback(&strategic_request)),
        ),
        (
            "theater plan",
            answer(bridge.plan_theater_fallback(&theater_request)),
        ),
        ("AI turn", answer(bridge.play_standard_ai_turn("{}"))),
    ];
    for (name, answer) in answers {
        assert!(!answer.to_string().contains(HIDDEN_UNIT), "{name}");
    }
}

/// The unit is in the match: the view of its own side names it.
#[test]
fn hidden_unit_is_in_the_view_of_its_own_side() {
    let request = json!({ "op": "get_fow_view", "side_id": "axis" });
    let view = send_accepted(&mut match_with_a_hidden_enemy("axis"), &request);
    assert!(view.to_string().contains(HIDDEN_UNIT));
}

/// The whole map without fog is refused while the match is running.
#[test]
fn observer_view_of_a_running_match_is_refused() {
    let error = failure(match_with_a_hidden_enemy("allies").get_observer_view("live"));
    assert_eq!(error["code"], "FOW_ERROR");
    assert_eq!(error["fow_error_code"], "OBSERVER_NOT_ALLOWED");
}
