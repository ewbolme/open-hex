//! Conformance of the envelope (design §2.3.1, §4.3.1): one script of requests gets the same
//! answers from the bridge and from `tactical_executor`'s shared host over the same engine state.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{BOTH_SIDES, bridge_with_match, send};
use common::executor_fixtures::uk_west_request;
use common::orders::{apply_request, entrench, winning_answer};
use common::protocol_fixtures::{
    mid_turn_victory_bundle, multi_domain_bundle, multi_domain_three_turns,
};
use match_protocol::ProtocolReplayStep;
use serde_json::{Value, json};
use sim_core::ScenarioBundle;
use tactical_executor::{EngineTransportHost, FallbackPolicyMode, MatchSeedHex};
use turn_engine::TurnEngine;

/// Seed of both engines, equal to [`common::bridge::MATCH_SEED_HEX`].
const MATCH_SEED: u64 = 1939;

/// Sends `script` to the bridge and to the shared host and asserts equal answers. The text of an
/// error message is left out, because the bridge may word its own refusals.
fn assert_equal_answers(bundle: &ScenarioBundle, script: &[Value]) {
    let engine = TurnEngine::from_scenario(bundle.clone(), MATCH_SEED).expect("fixture: starts");
    let mut host = EngineTransportHost::from_engine(engine, MatchSeedHex::from_u64(MATCH_SEED));
    let mut bridge = bridge_with_match(bundle, BOTH_SIDES);
    for request in script {
        let host_request = serde_json::from_value(request.clone()).expect("fixture: a request");
        let host_answer = json!(host.handle_request(host_request));
        let bridge_answer = send(&mut bridge, request);
        assert_eq!(
            without_message(bridge_answer),
            without_message(host_answer),
            "{request}"
        );
    }
}

/// Removes the message of an error answer and of the validation error inside it.
fn without_message(mut answer: Value) -> Value {
    for error_path in ["/error", "/error/validation_error"] {
        if let Some(error) = answer
            .pointer_mut(error_path)
            .and_then(Value::as_object_mut)
        {
            error.remove("message");
        }
    }
    answer
}

/// Turns a recorded turn into the envelope requests that play it.
fn requests_of_turn(steps: &[ProtocolReplayStep]) -> Vec<Value> {
    steps
        .iter()
        .map(|step| match step {
            ProtocolReplayStep::BeginStage2 {} => json!({ "op": "begin_stage2" }),
            ProtocolReplayStep::FinishStage2 {} => json!({ "op": "finish_stage2" }),
            ProtocolReplayStep::ApplyAction { action } => apply_request(action),
            ProtocolReplayStep::EndTurn {} => json!({ "op": "end_turn" }),
        })
        .collect()
}

/// Lists every request that only reads, for the British theater of the sandbox.
fn reads() -> Vec<Value> {
    vec![
        json!({ "op": "abi_version" }),
        json!({ "op": "get_state_summary" }),
        json!({ "op": "get_fow_view" }),
        json!({ "op": "get_fow_view", "side_id": "axis" }),
        json!({
            "op": "get_theater_fow_slice",
            "major_power_id": "uk",
            "theater_command_id": "uk_theater_west",
            "ao_margin_hexes": 2,
        }),
        json!({ "op": "get_turn_logs" }),
        json!({ "op": "get_stage2_delta_summary" }),
        json!({ "op": "validate_action", "action": entrench("canada_infantry_1") }),
    ]
}

/// Builds the request that lets the executor hold the British theater without a plan.
fn hold_request(match_seed: u64) -> Value {
    let request = uk_west_request(match_seed, None, FallbackPolicyMode::Hold, None);
    json!({ "op": "execute_theater_plan", "request": request })
}

/// A British turn with orders in both stages, with every read before, between and after them.
#[test]
fn answers_of_a_whole_turn_equal_those_of_the_shared_host() {
    let [british_turn, american_turn, german_turn] = multi_domain_three_turns();
    let mut script = reads();
    for request in requests_of_turn(&british_turn) {
        script.push(request);
        script.extend(reads());
    }
    script.extend(requests_of_turn(&american_turn));
    script.extend(requests_of_turn(&german_turn));
    script.extend(reads());
    assert_equal_answers(&multi_domain_bundle(), &script);
}

/// Requests that the engine or the executor refuses get the same codes.
#[test]
fn refusals_equal_those_of_the_shared_host() {
    let script = [
        json!({ "op": "finish_stage2" }),
        json!({ "op": "begin_stage2" }),
        json!({ "op": "begin_stage2" }),
        json!({ "op": "end_turn" }),
        hold_request(MATCH_SEED),
        apply_request(&entrench("uk_infantry_1")),
        json!({ "op": "finish_stage2" }),
        hold_request(MATCH_SEED + 1),
        hold_request(MATCH_SEED),
        apply_request(&entrench("germany_infantry_1")),
        json!({ "op": "get_theater_fow_slice", "major_power_id": "uk", "theater_command_id": "nowhere" }),
    ];
    assert_equal_answers(&multi_domain_bundle(), &script);
}

/// After a victory inside the turn the requests that would change the match are answered alike.
#[test]
fn answers_after_a_victory_equal_those_of_the_shared_host() {
    let script = [
        winning_answer(),
        json!({ "op": "begin_stage2" }),
        json!({ "op": "finish_stage2" }),
        apply_request(&entrench("uk_infantry_1")),
        hold_request(MATCH_SEED),
        json!({ "op": "end_turn" }),
        json!({ "op": "get_state_summary" }),
        json!({ "op": "get_turn_logs" }),
    ];
    assert_equal_answers(&mid_turn_victory_bundle(), &script);
}
