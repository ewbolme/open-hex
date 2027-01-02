//! Turn bundles between two hosts (design §2.2.9, §2.8): what may be exported, what is applied and
//! what is refused without a trace. The exchange on the real pack is in `email_match.rs`.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    answer, bridge_with_match, bridge_with_scenario, failure, failure_code, match_status,
    send_accepted, send_operations, start_request, state_hash,
};
use common::orders::{apply_request, entrench, winning_answer};
use common::protocol_fixtures::{mid_turn_victory_bundle, sandbox_bundle};
use common::sessions::sandbox_match;
use serde_json::{Value, json};
use wasm_bridge::BridgeCore;

/// Starts the same sandbox match on two hosts, the first with the Allies and the second with the
/// Axis, and lets the Allies close their two turns.
fn two_hosts_after_the_allied_turns() -> [BridgeCore; 2] {
    let [mut allied_host, axis_host] =
        [["allies"], ["axis"]].map(|side| bridge_with_match(&sandbox_bundle(), &side));
    send_operations(&mut allied_host, &["end_turn", "end_turn"]);
    [allied_host, axis_host]
}

/// Exports a closed turn.
fn exported(bridge: &mut BridgeCore, turn_seq: u32) -> String {
    bridge
        .export_turn_bundle(turn_seq)
        .expect("the turn is exported")
}

/// Returns the code of `match_protocol` with which `bundle_json` is refused, after checking that
/// the match did not change.
fn refused_import_code(bridge: &mut BridgeCore, bundle_json: &str) -> Value {
    let before = (match_status(bridge), state_hash(bridge));
    let error = failure(bridge.import_turn_bundle(bundle_json));
    assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR");
    assert_eq!((match_status(bridge), state_hash(bridge)), before);
    error["match_protocol_error_code"].clone()
}

/// The next turn of the other side is applied; both hosts then stand at the same state.
#[test]
fn imported_turn_brings_the_host_to_the_same_state() {
    let [mut allied_host, mut axis_host] = two_hosts_after_the_allied_turns();
    for turn_seq in [1, 2] {
        let report = answer(axis_host.import_turn_bundle(&exported(&mut allied_host, turn_seq)));
        assert_eq!(report["outcome"], "applied");
        assert_eq!(report["status"], match_status(&mut axis_host));
        assert_eq!(report["status"]["turn_seq"], turn_seq);
    }
    assert_eq!(state_hash(&mut axis_host), state_hash(&mut allied_host));
}

/// An applied turn is a new state of the match: cached chunks no longer count.
#[test]
fn imported_turn_takes_the_next_view_epoch() {
    let [mut allied_host, mut axis_host] = two_hosts_after_the_allied_turns();
    let report = answer(axis_host.import_turn_bundle(&exported(&mut allied_host, 1)));
    assert_eq!(report["status"]["view_epoch"], 2);
}

/// A turn that arrives twice is recognised and changes nothing, the view epoch included.
#[test]
fn turn_that_was_applied_before_changes_nothing() {
    let [mut allied_host, mut axis_host] = two_hosts_after_the_allied_turns();
    let first_turn = exported(&mut allied_host, 1);
    answer(axis_host.import_turn_bundle(&first_turn));
    let before = match_status(&mut axis_host);
    let report = answer(axis_host.import_turn_bundle(&first_turn));
    assert_eq!(
        report,
        json!({ "outcome": "already_applied", "status": before })
    );
}

/// A turn that comes too early is refused.
#[test]
fn turn_after_the_next_one_is_refused() {
    let [mut allied_host, mut axis_host] = two_hosts_after_the_allied_turns();
    let second_turn = exported(&mut allied_host, 2);
    assert_eq!(
        refused_import_code(&mut axis_host, &second_turn),
        "INVALID_BOUNDARY"
    );
}

/// Another version of a turn that was applied before is refused, so that a split match is noticed.
#[test]
fn other_version_of_an_applied_turn_is_refused() {
    let [mut allied_host, mut axis_host] = two_hosts_after_the_allied_turns();
    answer(axis_host.import_turn_bundle(&exported(&mut allied_host, 1)));
    let mut second_allied_host = bridge_with_match(&sandbox_bundle(), &["allies"]);
    send_accepted(
        &mut second_allied_host,
        &apply_request(&entrench("uk_infantry_1")),
    );
    send_operations(&mut second_allied_host, &["end_turn"]);
    let other_version = exported(&mut second_allied_host, 1);
    assert_eq!(
        refused_import_code(&mut axis_host, &other_version),
        "IDEMPOTENCY_CONFLICT"
    );
}

/// A turn with a field that the format does not know is refused for this field alone: without it the
/// same host applies the turn.
#[test]
fn turn_with_an_unknown_field_is_refused() {
    let [mut allied_host, mut axis_host] = two_hosts_after_the_allied_turns();
    let first_turn = exported(&mut allied_host, 1);
    let mut altered_turn: Value = serde_json::from_str(&first_turn).expect("a bundle is JSON");
    altered_turn["comment"] = json!("well played");
    let before = (match_status(&mut axis_host), state_hash(&mut axis_host));
    let _ = failure(axis_host.import_turn_bundle(&altered_turn.to_string()));
    assert_eq!(
        (match_status(&mut axis_host), state_hash(&mut axis_host)),
        before
    );
    let report = answer(axis_host.import_turn_bundle(&first_turn));
    assert_eq!(report["outcome"], "applied");
}

/// A turn of a match with another identifier is refused.
#[test]
fn turn_of_another_match_is_refused() {
    let mut other_match = bridge_with_scenario(&sandbox_bundle());
    let mut request = start_request(&["allies"]);
    request["match_id"] = json!("another-match");
    answer(other_match.start_match(&request.to_string()));
    send_operations(&mut other_match, &["end_turn"]);
    let [_, mut axis_host] = two_hosts_after_the_allied_turns();
    let foreign_turn = exported(&mut other_match, 1);
    assert_eq!(
        refused_import_code(&mut axis_host, &foreign_turn),
        "MATCH_MISMATCH"
    );
}

/// A turn of a local side comes from play or a save and never from a bundle.
#[test]
fn turn_of_a_local_side_is_not_imported() {
    let [mut allied_host, _] = two_hosts_after_the_allied_turns();
    let first_turn = exported(&mut allied_host, 1);
    let mut lone_host = sandbox_match();
    let refusal = lone_host.import_turn_bundle(&first_turn);
    assert_eq!(failure_code(refusal), "INVALID_REQUEST");
}

/// While the match is running a host hands out its own turns only.
#[test]
fn turn_of_a_side_that_is_not_local_is_not_exported() {
    let [mut allied_host, mut axis_host] = two_hosts_after_the_allied_turns();
    answer(axis_host.import_turn_bundle(&exported(&mut allied_host, 1)));
    assert_eq!(
        failure_code(axis_host.export_turn_bundle(1)),
        "SIDE_NOT_LOCAL"
    );
}

/// A turn that is not closed yet has no bundle.
#[test]
fn turn_that_is_not_closed_is_not_exported() {
    let [mut allied_host, _] = two_hosts_after_the_allied_turns();
    for turn_seq in [0, 3, u32::MAX] {
        let error = failure(allied_host.export_turn_bundle(turn_seq));
        assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR", "{turn_seq}");
        assert_eq!(
            error["match_protocol_error_code"], "UNKNOWN_TURN",
            "{turn_seq}"
        );
    }
}

/// The turn that wins the match ends and seals it on the host of the loser too, which may then
/// export the turns of both sides.
#[test]
fn imported_victory_seals_the_match() {
    let bundle = mid_turn_victory_bundle();
    let mut allied_host = bridge_with_match(&bundle, &["allies"]);
    send_accepted(&mut allied_host, &winning_answer());
    let won_turn = exported(&mut allied_host, 1);
    let mut axis_host = bridge_with_match(&bundle, &["axis"]);
    let report = answer(axis_host.import_turn_bundle(&won_turn));
    assert_eq!(
        [&report["status"]["victor"], &report["status"]["sealed"]],
        [&json!("allies"), &json!(true)]
    );
    assert_eq!(exported(&mut axis_host, 1), won_turn);
}
