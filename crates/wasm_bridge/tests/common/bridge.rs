//! Calls of the dispatch core: starting a match, sending envelope requests and reading answers.

use fog_of_war::RenderSlice;
use serde_json::{Value, json};
use sim_core::ScenarioBundle;
use wasm_bridge::{BridgeCore, BridgeError};

use super::executor_fixtures::{build_stored_zip_bytes, bundle_to_pack_files};

/// Identifier of every match that [`bridge_with_match`] starts.
pub const MATCH_ID: &str = "bridge-test";
/// Seed of every match that [`bridge_with_match`] starts: [`super::scenario::MATCH_SEED`] as the
/// envelope writes it.
pub const MATCH_SEED_HEX: &str = "0000000000000793";
/// Both playable sides, for a match that is played on one host.
pub const BOTH_SIDES: &[&str] = &["allies", "axis"];

/// Packs `bundle` into an `.openhex` archive without art.
pub fn archive_of(bundle: &ScenarioBundle) -> Vec<u8> {
    build_stored_zip_bytes(&bundle_to_pack_files(bundle))
}

/// Creates a bridge with `bundle` loaded and no match.
pub fn bridge_with_scenario(bundle: &ScenarioBundle) -> BridgeCore {
    let mut bridge = BridgeCore::new();
    answer(bridge.load_scenario(&archive_of(bundle)));
    bridge
}

/// Builds the start request of a match with the given local sides.
pub fn start_request(local_sides: &[&str]) -> Value {
    json!({ "match_seed": MATCH_SEED_HEX, "local_sides": local_sides, "match_id": MATCH_ID })
}

/// Creates a bridge with a new match on `bundle` in which `local_sides` are local.
pub fn bridge_with_match(bundle: &ScenarioBundle, local_sides: &[&str]) -> BridgeCore {
    let mut bridge = bridge_with_scenario(bundle);
    answer(bridge.start_match(&start_request(local_sides).to_string()));
    bridge
}

/// Builds the request of a fallback planner for the turn of `power` in round `turn`.
pub fn planner_request(side: &str, power: &str, turn: u32) -> Value {
    json!({ "side_id": side, "major_power_id": power, "turn": turn })
}

/// Builds the request of the theater planner for `theater` in the turn of `power` in round `turn`.
pub fn theater_request(side: &str, power: &str, turn: u32, theater: &str) -> Value {
    let mut request = planner_request(side, power, turn);
    request["theater_command_id"] = json!(theater);
    request
}

/// Builds a request for the whole map of the live match or the replay that holds no chunk yet.
pub fn render_request(source: &str, viewer: &Value) -> Value {
    json!({ "source": source, "viewer": viewer, "held_chunks": [] })
}

/// Asserts that `render_data` is `slice` beside the two fields that only the bridge knows.
pub fn assert_map_is_slice(render_data: &Value, slice: &RenderSlice) {
    let mut expected = json!(slice);
    for bridge_field in ["view_epoch", "chunk_ids"] {
        expected[bridge_field] = render_data[bridge_field].clone();
    }
    assert_eq!(*render_data, expected);
}

/// Saves the live match.
pub fn save(bridge: &mut BridgeCore) -> Vec<u8> {
    bridge.save_match().expect("the match is saved")
}

/// Parses the result of a method that must succeed.
pub fn answer(result: Result<String, BridgeError>) -> Value {
    let text = result.unwrap_or_else(|error| panic!("the call failed: {}", error.to_json()));
    serde_json::from_str(&text).expect("a result is JSON text")
}

/// Returns the `BridgeErrorDto` of a method that must fail.
pub fn failure<Output>(result: Result<Output, BridgeError>) -> Value {
    let error = result.err().expect("the call is refused");
    serde_json::from_str(&error.to_json()).expect("an error is JSON text")
}

/// Returns the bridge error code of a method that must fail.
pub fn failure_code<Output>(result: Result<Output, BridgeError>) -> String {
    let error = result.err().expect("the call is refused");
    error.code().to_owned()
}

/// Sends one envelope request and returns the answer, which may be an error.
pub fn send(bridge: &mut BridgeCore, request: &Value) -> Value {
    serde_json::from_str(&bridge.handle_request(&request.to_string()))
        .expect("an envelope answer is JSON text")
}

/// Sends one envelope request that must not be answered with an error.
pub fn send_accepted(bridge: &mut BridgeCore, request: &Value) -> Value {
    let response = send(bridge, request);
    assert_ne!(response["kind"], "error", "{request}: {response}");
    response
}

/// Sends the requests named by `operations`, none of which has a field, and expects success.
pub fn send_operations(bridge: &mut BridgeCore, operations: &[&str]) {
    for operation in operations {
        send_accepted(bridge, &json!({ "op": operation }));
    }
}

/// Returns the code, the fog-of-war code and the validation code of an envelope error.
pub fn error_codes(response: &Value) -> [&Value; 3] {
    assert_eq!(response["kind"], "error", "{response}");
    let error = &response["error"];
    [
        &error["code"],
        &error["fow_error_code"],
        &error["validation_error"]["code"],
    ]
}

/// Returns the `MatchStatusDto` of the live match.
pub fn match_status(bridge: &mut BridgeCore) -> Value {
    answer(bridge.get_match_status())
}

/// Returns the round that the live match is in.
pub fn current_round(bridge: &mut BridgeCore) -> u64 {
    match_status(bridge)["turn"]
        .as_u64()
        .expect("a round number")
}

/// Returns the state hash of the live match, read through the envelope.
pub fn state_hash(bridge: &mut BridgeCore) -> Value {
    let response = send_accepted(bridge, &json!({ "op": "get_state_summary" }));
    response["summary"]["state_hash"].clone()
}
