//! What one side may not know does not reach it (design §2.8; INV-2): a hidden enemy unit appears
//! in no answer for the other side while the match is running.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{answer, bridge_with_match, failure, planner_request, send_accepted};
use common::catalog::INFANTRY;
use common::scenario::{GERMANY_MAIN, UK_MAIN, add_ground_unit, at, front_bundle};
use common::staff::records_request;
use serde_json::json;
use wasm_bridge::BridgeCore;

/// Name of the German unit that no British unit can see.
const HIDDEN_UNIT: &str = "unseen_division";

/// Starts a match for the Allies alone with a British unit in the west and the hidden German unit
/// in Berlin, 39 hexes away.
fn match_with_a_hidden_enemy() -> BridgeCore {
    let mut bundle = front_bundle(40, 4);
    add_ground_unit(&mut bundle, "british", INFANTRY, UK_MAIN, at(1, 1));
    add_ground_unit(&mut bundle, HIDDEN_UNIT, INFANTRY, GERMANY_MAIN, at(39, 0));
    bridge_with_match(&bundle, &["allies"])
}

/// Every answer that the Allies can get during their turn leaves the unit out.
#[test]
fn hidden_enemy_unit_is_in_no_answer_for_the_other_side() {
    let mut bridge = match_with_a_hidden_enemy();
    let theater_slice = json!({
        "op": "get_theater_fow_slice",
        "major_power_id": "uk",
        "theater_command_id": UK_MAIN,
        "ao_margin_hexes": 8,
    });
    let viewer = json!({ "kind": "side", "side_id": "allies" });
    let render_request = json!({ "source": "live", "viewer": viewer }).to_string();
    let mut theater_request = planner_request("allies", "uk", 1);
    theater_request["theater_command_id"] = json!(UK_MAIN);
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
            "theater plan",
            answer(bridge.plan_theater_fallback(&theater_request.to_string())),
        ),
        ("AI turn", answer(bridge.play_standard_ai_turn("{}"))),
    ];
    for (name, answer) in answers {
        assert!(!answer.to_string().contains(HIDDEN_UNIT), "{name}");
    }
}

/// The whole map without fog is refused while the match is running.
#[test]
fn observer_view_of_a_running_match_is_refused() {
    let error = failure(match_with_a_hidden_enemy().get_observer_view("live"));
    assert_eq!(error["code"], "FOW_ERROR");
    assert_eq!(error["fow_error_code"], "OBSERVER_NOT_ALLOWED");
}
