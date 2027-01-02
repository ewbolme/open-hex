//! Envelope requests over a recorded match (design §2.3.1, §2.3.3; INV-3, INV-10): what is
//! recorded, how a turn closes and what a refused request leaves behind.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, answer, bridge_with_match, bridge_with_scenario, error_codes, failure_code,
    match_status, send, send_accepted, send_operations, state_hash,
};
use common::orders::{apply_request, capture_request, entrench, winning_answer};
use common::protocol_fixtures::{mid_turn_victory_bundle, sandbox_bundle};
use common::scenario::MATCH_SEED;
use common::sessions::{bridge_with_save, sandbox_match, save_with_foreign_key};
use serde_json::{Value, json};
use tactical_executor::MAX_STDIO_LINE_BYTES;
use wasm_bridge::BridgeCore;

/// Returns the bundle of a closed turn as JSON.
fn exported_turn(bridge: &mut BridgeCore, turn_seq: u32) -> Value {
    answer(bridge.export_turn_bundle(turn_seq))
}

/// Without a match the envelope answers as the shared host does before its first match.
#[test]
fn request_without_a_match_is_answered_as_not_initialized() {
    let mut bridge = bridge_with_scenario(&sandbox_bundle());
    let response = send(&mut bridge, &json!({ "op": "get_state_summary" }));
    assert_eq!(error_codes(&response)[0], "MATCH_NOT_INITIALIZED");
}

/// Stage changes, the order and the end of the turn are all in the closed turn, in their order.
#[test]
fn closed_turn_holds_every_step_that_was_taken() {
    let mut bridge = sandbox_match();
    send_operations(&mut bridge, &["begin_stage2", "finish_stage2"]);
    send_accepted(&mut bridge, &apply_request(&entrench("uk_infantry_1")));
    send_operations(&mut bridge, &["end_turn"]);
    assert_eq!(
        exported_turn(&mut bridge, 1)["steps"],
        json!([
            { "kind": "begin_stage2" },
            { "kind": "finish_stage2" },
            { "kind": "apply_action", "action": entrench("uk_infantry_1") },
            { "kind": "end_turn" },
        ])
    );
}

/// The actions of a theater plan are steps of the turn, and the match is in the state that the
/// answer names.
#[test]
fn actions_of_a_theater_plan_are_recorded_as_steps() {
    let mut bridge = sandbox_match();
    let response = send_accepted(&mut bridge, &capture_request(MATCH_SEED));
    let execution = &response["result"];
    assert_eq!(execution["final_state_hash"], state_hash(&mut bridge));
    let actions = execution["applied_actions"].as_array().expect("a list");
    assert!(!actions.is_empty(), "{response}");

    send_operations(&mut bridge, &["end_turn"]);
    let mut expected_steps: Vec<Value> = actions
        .iter()
        .map(|action| json!({ "kind": "apply_action", "action": action }))
        .collect();
    expected_steps.push(json!({ "kind": "end_turn" }));
    assert_eq!(
        exported_turn(&mut bridge, 1)["steps"],
        json!(expected_steps)
    );
}

/// The key of a turn is made of the number of the turn that is being closed, not of the round.
#[test]
fn turns_are_closed_under_their_numbers() {
    let mut bridge = sandbox_match();
    for turn_seq in 1..=4 {
        send_operations(&mut bridge, &["end_turn"]);
        let header = &exported_turn(&mut bridge, turn_seq)["header"];
        assert_eq!(header["idempotency_key"], format!("turn-{turn_seq}"));
    }
}

/// During the strategic stage the turn cannot be ended; it stays open as it was.
#[test]
fn ending_the_turn_in_the_strategic_stage_is_a_stage_violation() {
    let mut bridge = sandbox_match();
    send_operations(&mut bridge, &["begin_stage2"]);
    let before = match_status(&mut bridge);
    let response = send(&mut bridge, &json!({ "op": "end_turn" }));
    assert_eq!(
        error_codes(&response),
        [
            &json!("ENGINE_ERROR"),
            &json!("STAGE_VIOLATION"),
            &Value::Null
        ]
    );
    assert_eq!(match_status(&mut bridge), before);
}

/// A turn that cannot be closed because its key is taken stays open with its orders, and the
/// error carries no fog-of-war code.
#[test]
fn end_of_turn_refused_for_its_key_leaves_the_turn_open() {
    let bundle = sandbox_bundle();
    let mut bridge = bridge_with_save(&bundle, &save_with_foreign_key(&bundle));
    send_accepted(&mut bridge, &apply_request(&entrench("usa_infantry_1")));
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    let response = send(&mut bridge, &json!({ "op": "end_turn" }));
    assert_eq!(
        error_codes(&response),
        [&json!("ENGINE_ERROR"), &Value::Null, &Value::Null]
    );
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
}

/// An order for a unit of the enemy is refused and leaves the state and the steps alone.
#[test]
fn illegal_order_changes_nothing() {
    let mut bridge = sandbox_match();
    send_accepted(&mut bridge, &apply_request(&entrench("uk_infantry_1")));
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    let response = send(&mut bridge, &apply_request(&entrench("germany_infantry_1")));
    assert_eq!(error_codes(&response)[0], "VALIDATION_FAILED");
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
}

/// Checking an order records nothing.
#[test]
fn validated_order_is_not_applied() {
    let mut bridge = sandbox_match();
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    let request = json!({ "op": "validate_action", "action": entrench("uk_infantry_1") });
    assert_eq!(
        send(&mut bridge, &request),
        json!({ "kind": "validation_ok" })
    );
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
}

/// Text that is no request of the envelope is answered inside the envelope.
#[test]
fn text_that_is_no_request_is_answered_with_invalid_request() {
    let mut bridge = sandbox_match();
    for text in [
        "",
        "not json",
        "[]",
        "{}",
        r#"{"op":"declare_victory"}"#,
        r#"{"op":"end_turn","force":true}"#,
        r#"{"op":"get_state_summary"} trailing"#,
    ] {
        let response: Value =
            serde_json::from_str(&bridge.handle_request(text)).expect("an answer is JSON");
        assert_eq!(error_codes(&response)[0], "INVALID_REQUEST", "{text}");
    }
}

/// A request text over the limit of 32 MiB is refused for its size.
#[test]
fn request_text_over_the_limit_is_refused_for_its_size() {
    let mut bridge = sandbox_match();
    let text = " ".repeat(MAX_STDIO_LINE_BYTES + 1);
    let response: Value =
        serde_json::from_str(&bridge.handle_request(&text)).expect("an answer is JSON");
    assert_eq!(error_codes(&response)[0], "FRAMING_LIMIT_EXCEEDED");
}

/// Shutting down closes the match and the replay; the scenario stays and the bridge goes on.
#[test]
fn shutdown_closes_the_match_and_the_replay() {
    let mut bridge = bridge_with_finished_match_and_replay();
    let response = send(&mut bridge, &json!({ "op": "shutdown" }));
    assert_eq!(response, json!({ "kind": "shutdown_ack" }));
    assert_eq!(failure_code(bridge.get_match_status()), "MATCH_NOT_OPEN");
    assert_eq!(failure_code(bridge.get_replay_status()), "REPLAY_NOT_OPEN");
    answer(bridge.get_scenario_summary());
}

/// Through a borrowed transport the same request is answered alike and closes nothing.
#[test]
fn shutdown_of_a_borrowed_transport_closes_nothing() {
    let mut bridge = bridge_with_finished_match_and_replay();
    let before = (
        match_status(&mut bridge),
        answer(bridge.get_replay_status()),
    );
    let response: Value =
        serde_json::from_str(&bridge.handle_transport_request(r#"{"op":"shutdown"}"#))
            .expect("an answer is JSON");
    assert_eq!(response, json!({ "kind": "shutdown_ack" }));
    assert_eq!(
        (
            match_status(&mut bridge),
            answer(bridge.get_replay_status())
        ),
        before
    );
}

/// Every other request of a borrowed transport reaches the match.
#[test]
fn request_of_a_borrowed_transport_changes_the_match() {
    let mut bridge = sandbox_match();
    let _ = bridge.handle_transport_request(r#"{"op":"begin_stage2"}"#);
    assert_eq!(match_status(&mut bridge)["stage"], "stage2_strategic");
}

/// Wins a match and opens its replay beside it.
fn bridge_with_finished_match_and_replay() -> BridgeCore {
    let mut bridge = bridge_with_match(&mid_turn_victory_bundle(), BOTH_SIDES);
    send_accepted(&mut bridge, &winning_answer());
    answer(bridge.open_replay_from_match());
    bridge
}
