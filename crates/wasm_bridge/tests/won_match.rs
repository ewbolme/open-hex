//! A match that is won inside a turn (design §2.3.1, §2.3.2, §2.8; INV-2): the bridge closes the
//! won turn itself, takes no more orders, and opens both sides only once the match is sealed.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, answer, bridge_with_match, bridge_with_scenario, error_codes, failure,
    failure_code, match_status, planner_request, send, send_accepted, state_hash,
};
use common::executor_fixtures::uk_west_request;
use common::orders::{apply_request, entrench, winning_answer};
use common::protocol_fixtures::mid_turn_victory_bundle;
use common::sessions::{ended_unsealed_bridge, load_request};
use common::staff::{dispatch_request, records_request};
use serde_json::{Value, json};
use tactical_executor::FallbackPolicyMode;
use wasm_bridge::BridgeCore;

/// Plays the order that wins the match inside the first turn.
fn won_match(local_sides: &[&str]) -> BridgeCore {
    let mut bridge = bridge_with_match(&mid_turn_victory_bundle(), local_sides);
    let response = send_accepted(&mut bridge, &winning_answer());
    assert_eq!(response["kind"], "action_applied");
    bridge
}

/// Lists every envelope request that would change a match, for the British turn.
fn changing_requests() -> [Value; 5] {
    let plan_request = uk_west_request(1939, None, FallbackPolicyMode::Hold, None);
    [
        json!({ "op": "begin_stage2" }),
        json!({ "op": "finish_stage2" }),
        apply_request(&entrench("uk_infantry_1")),
        json!({ "op": "execute_theater_plan", "request": plan_request }),
        json!({ "op": "end_turn" }),
    ]
}

/// Asserts that every changing request is answered with the code of an ended match.
fn assert_orders_are_answered_as_ended(bridge: &mut BridgeCore) {
    for request in changing_requests() {
        let response = send(bridge, &request);
        let [_, fow_error_code, validation_code] = error_codes(&response);
        assert!(
            fow_error_code == "MATCH_ENDED" || validation_code == "MATCH_ENDED",
            "{request}: {response}"
        );
    }
}

/// The winning order closes its turn before it is answered.
#[test]
fn winning_order_seals_the_match() {
    let status = match_status(&mut won_match(BOTH_SIDES));
    let fields = ["victor", "sealed", "turn_seq", "open_turn_steps"];
    assert_eq!(
        fields.map(|field| &status[field]),
        [&json!("allies"), &json!(true), &json!(1), &json!(0)]
    );
}

/// The won turn is closed under its number and holds no end of turn.
#[test]
fn won_turn_is_closed_under_its_number() {
    let won_turn = answer(won_match(BOTH_SIDES).export_turn_bundle(1));
    assert_eq!(won_turn["header"]["idempotency_key"], "turn-1");
    let steps = won_turn["steps"].as_array().expect("a list of steps");
    assert!(
        steps.iter().all(|step| step["kind"] != "end_turn"),
        "{won_turn}"
    );
}

/// A plan sent after the victory gets the answer that the orchestrator takes for a victory.
#[test]
fn theater_plan_after_a_victory_is_answered_with_the_end_of_the_match() {
    let [_, _, _, execute_request, _] = changing_requests();
    let response = send(&mut won_match(BOTH_SIDES), &execute_request);
    assert_eq!(
        error_codes(&response),
        [
            &json!("TACTICAL_ERROR"),
            &json!("MATCH_ENDED"),
            &Value::Null
        ]
    );
}

/// Every order after the end says that the match has ended and changes nothing.
#[test]
fn orders_after_the_end_are_answered_as_ended() {
    let mut bridge = won_match(BOTH_SIDES);
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    assert_orders_are_answered_as_ended(&mut bridge);
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
}

/// The local-side rule does not hide the end: the answer is the same on the host of the loser.
#[test]
fn orders_after_the_end_are_answered_as_ended_on_the_other_host_too() {
    let save = won_match(BOTH_SIDES)
        .save_match()
        .expect("a sealed match is saved");
    let mut bridge = bridge_with_scenario(&mid_turn_victory_bundle());
    answer(bridge.load_match(&save, &load_request(&["axis"]).to_string()));
    assert_orders_are_answered_as_ended(&mut bridge);
}

/// The Standard AI and both planners refuse a match that has ended.
#[test]
fn standard_ai_refuses_an_ended_match() {
    let mut bridge = won_match(BOTH_SIDES);
    let mut request = planner_request("allies", "uk", 1);
    assert_eq!(
        failure_code(bridge.play_standard_ai_turn("{}")),
        "MATCH_ENDED"
    );
    let strategic = bridge.plan_strategic_fallback(&request.to_string());
    assert_eq!(failure_code(strategic), "MATCH_ENDED");
    request["theater_command_id"] = json!("uk_theater_west");
    let theater = bridge.plan_theater_fallback(&request.to_string());
    assert_eq!(failure_code(theater), "MATCH_ENDED");
}

/// Once the match is sealed, each side's host may read the other side: the whole map, its records
/// and its turns.
#[test]
fn sealed_match_opens_both_sides() {
    let mut bridge = won_match(&["allies"]);
    answer(bridge.get_observer_view("live"));
    answer(bridge.get_staff_records(&records_request("live", "axis")));
    let observer = json!({ "source": "live", "viewer": { "kind": "observer" } });
    answer(bridge.get_render_data(&observer.to_string()));
}

/// A victory whose turn cannot be closed is still answered normally and shown as not sealed.
#[test]
fn victory_that_cannot_be_sealed_is_shown_as_not_sealed() {
    let status = match_status(&mut ended_unsealed_bridge(BOTH_SIDES));
    assert_eq!(
        [&status["victor"], &status["sealed"]],
        [&json!("allies"), &json!(false)]
    );
    assert_eq!([&status["turn_seq"], &status["open_turn_steps"]], [1, 1]);
}

/// Without the seal no order is taken either.
#[test]
fn orders_after_an_unsealed_victory_are_answered_as_ended() {
    assert_orders_are_answered_as_ended(&mut ended_unsealed_bridge(BOTH_SIDES));
}

/// Without the seal nothing crosses the sides, though the match has ended.
#[test]
fn unsealed_match_keeps_the_sides_apart() {
    let mut bridge = ended_unsealed_bridge(&["allies"]);
    let observer = json!({ "source": "live", "viewer": { "kind": "observer" } }).to_string();
    for error in [
        failure(bridge.get_observer_view("live")),
        failure(bridge.get_render_data(&observer)),
    ] {
        assert_eq!(error["code"], "FOW_ERROR");
        assert_eq!(error["fow_error_code"], "OBSERVER_NOT_ALLOWED");
    }
    let enemy = json!({ "source": "live", "viewer": { "kind": "side", "side_id": "axis" } });
    assert_eq!(
        failure_code(bridge.get_render_data(&enemy.to_string())),
        "SIDE_NOT_LOCAL"
    );
    let records = bridge.get_staff_records(&records_request("live", "axis"));
    assert_eq!(failure_code(records), "SIDE_NOT_LOCAL");
}

/// A local side can still be read while the seal is missing.
#[test]
fn local_side_is_read_in_an_unsealed_match() {
    let mut bridge = ended_unsealed_bridge(&["allies"]);
    let request = json!({ "op": "get_fow_view", "side_id": "allies" });
    assert_eq!(send(&mut bridge, &request)["kind"], "fow_view");
}

/// Saving, exporting the won turn and opening the replay try the seal again and report why it
/// fails.
#[test]
fn methods_that_need_the_seal_report_why_it_fails() {
    let mut bridge = ended_unsealed_bridge(BOTH_SIDES);
    for (method, error) in [
        ("save_match", failure(bridge.save_match())),
        ("export_turn_bundle", failure(bridge.export_turn_bundle(2))),
        (
            "open_replay_from_match",
            failure(bridge.open_replay_from_match()),
        ),
    ] {
        assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR", "{method}");
        assert_eq!(
            error["match_protocol_error_code"], "IDEMPOTENCY_CONFLICT",
            "{method}"
        );
    }
}

/// While the seal is missing, the staff of the power that won may still record its last dispatch,
/// which belongs to the open turn.
#[test]
fn dispatch_for_the_open_turn_is_stored_in_an_unsealed_match() {
    let mut bridge = ended_unsealed_bridge(BOTH_SIDES);
    let request = dispatch_request("allies", "usa", "The war is over.");
    assert!(bridge.record_staff_dispatch(&request.to_string()).is_ok());
    let records = answer(bridge.get_staff_records(&records_request("live", "allies")));
    assert_eq!(records["dispatches"][0]["turn_seq"], 2);
}
