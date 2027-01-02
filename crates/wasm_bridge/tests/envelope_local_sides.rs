//! The local-side rule of the envelope (design §2.3.1, §2.8; INV-2): while the active side is
//! played elsewhere, no request changes the match or reads what that side may keep private.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, bridge_with_match, error_codes, match_status, send, send_accepted, state_hash,
};
use common::executor_fixtures::uk_west_request;
use common::orders::{apply_request, entrench};
use common::protocol_fixtures::sandbox_bundle;
use serde_json::{Value, json};
use tactical_executor::FallbackPolicyMode;

/// Builds every envelope request that changes the match or reads the active side's private data,
/// for the British turn that opens a sandbox match.
fn requests_for_the_active_side() -> Vec<Value> {
    let plan_request = uk_west_request(1939, None, FallbackPolicyMode::Hold, None);
    vec![
        json!({ "op": "get_fow_view" }),
        json!({
            "op": "get_theater_fow_slice",
            "major_power_id": "uk",
            "theater_command_id": "uk_theater_west",
        }),
        json!({ "op": "get_turn_logs" }),
        json!({ "op": "get_stage2_delta_summary" }),
        json!({ "op": "validate_action", "action": entrench("uk_infantry_1") }),
        json!({ "op": "begin_stage2" }),
        json!({ "op": "finish_stage2" }),
        apply_request(&entrench("uk_infantry_1")),
        json!({ "op": "execute_theater_plan", "request": plan_request }),
        json!({ "op": "end_turn" }),
    ]
}

/// Every such request is refused while only the Axis is local, and changes nothing.
#[test]
fn requests_for_an_active_side_that_is_not_local_are_refused() {
    let mut bridge = bridge_with_match(&sandbox_bundle(), &["axis"]);
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    for request in requests_for_the_active_side() {
        let response = send(&mut bridge, &request);
        assert_eq!(
            error_codes(&response),
            [&json!("INVALID_REQUEST"), &Value::Null, &Value::Null],
            "{request}"
        );
    }
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
}

/// Requests that read only what is public are answered during the turn of a side played elsewhere.
#[test]
fn public_requests_are_answered_while_the_active_side_is_not_local() {
    let mut bridge = bridge_with_match(&sandbox_bundle(), &["axis"]);
    for (operation, expected_kind) in [
        ("abi_version", "abi_version"),
        ("get_state_summary", "state_summary"),
    ] {
        let response = send_accepted(&mut bridge, &json!({ "op": operation }));
        assert_eq!(response["kind"], expected_kind);
    }
}

/// A side that is not local cannot be read by name, whoever is active.
#[test]
fn reads_that_name_a_side_that_is_not_local_are_refused() {
    let reads = [
        json!({ "op": "get_fow_view", "side_id": "axis" }),
        json!({ "op": "get_turn_logs", "side_id": "axis" }),
        json!({
            "op": "get_theater_fow_slice",
            "side_id": "axis",
            "major_power_id": "germany",
            "theater_command_id": "germany_theater_west",
        }),
    ];
    let mut bridge = bridge_with_match(&sandbox_bundle(), &["allies"]);
    for request in reads {
        let response = send(&mut bridge, &request);
        assert_eq!(error_codes(&response)[0], "INVALID_REQUEST", "{request}");
    }
}

/// A local side reads its own view during the turn of the other side, and it is its own.
#[test]
fn local_side_reads_its_own_view_while_it_waits() {
    let mut bridge = bridge_with_match(&sandbox_bundle(), &["axis"]);
    let request = json!({ "op": "get_fow_view", "side_id": "axis" });
    let response = send_accepted(&mut bridge, &request);
    assert_eq!(response["view"]["viewing_side"], "axis");
}

/// Shutting down closes the match during the turn of a side played elsewhere too.
#[test]
fn shutdown_is_accepted_while_the_active_side_is_not_local() {
    let mut bridge = bridge_with_match(&sandbox_bundle(), &["axis"]);
    let response = send(&mut bridge, &json!({ "op": "shutdown" }));
    assert_eq!(response, json!({ "kind": "shutdown_ack" }));
}

/// With both sides local the same requests are not stopped by this rule.
#[test]
fn local_active_side_gives_its_first_order() {
    let mut bridge = bridge_with_match(&sandbox_bundle(), BOTH_SIDES);
    let response = send(&mut bridge, &apply_request(&entrench("uk_infantry_1")));
    assert_eq!(response["kind"], "action_applied");
}
