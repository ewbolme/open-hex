//! The request `init_match` of the envelope (design §2.3.1): one step that loads a scenario and
//! starts a match, or changes nothing.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, MATCH_SEED_HEX, answer, archive_of, bridge_with_match, error_codes, failure_code,
    match_status, send, send_accepted, state_hash,
};
use common::executor_fixtures::encode_base64;
use common::orders::winning_answer;
use common::protocol_fixtures::mid_turn_victory_bundle;
use common::scenario::{overflowing_economy, small_war};
use common::sessions::sandbox_match;
use serde_json::{Value, json};
use tactical_executor::MAX_OPENHEX_BASE64_DECODED_BYTES;
use wasm_bridge::BridgeCore;

/// Builds an `init_match` request for the given source.
fn init_request(source: Value) -> Value {
    json!({
        "op": "init_match",
        "abi_version": tactical_executor::PROTOCOL_ABI_VERSION,
        "source": source,
        "match_seed": MATCH_SEED_HEX,
    })
}

/// Wraps an archive in the source that the envelope knows for it.
fn archive_source(archive: &[u8]) -> Value {
    json!({ "kind": "open_hex_archive_base64", "openhex_base64": encode_base64(archive) })
}

/// The request makes the match that `load_scenario` and `start_match` make with every side local.
#[test]
fn init_match_equals_loading_and_starting_with_every_side_local() {
    let mut by_methods = BridgeCore::new();
    answer(by_methods.load_scenario(&archive_of(&small_war())));
    let start_request = json!({ "match_seed": MATCH_SEED_HEX, "local_sides": BOTH_SIDES });
    answer(by_methods.start_match(&start_request.to_string()));

    let mut by_envelope = BridgeCore::new();
    let request = init_request(archive_source(&archive_of(&small_war())));
    send_accepted(&mut by_envelope, &request);
    assert_eq!(
        match_status(&mut by_envelope),
        match_status(&mut by_methods)
    );
    assert_eq!(state_hash(&mut by_envelope), state_hash(&mut by_methods));
}

/// The new scenario empties the replay slot too, as loading it by method does.
#[test]
fn init_match_closes_the_open_replay() {
    let mut bridge = bridge_with_match(&mid_turn_victory_bundle(), BOTH_SIDES);
    send_accepted(&mut bridge, &winning_answer());
    answer(bridge.open_replay_from_match());
    send_accepted(
        &mut bridge,
        &init_request(archive_source(&archive_of(&small_war()))),
    );
    assert_eq!(failure_code(bridge.get_replay_status()), "REPLAY_NOT_OPEN");
}

/// A request that fails at any step keeps the scenario and the match that were there.
#[test]
fn refused_init_match_changes_nothing() {
    let mut other_version = init_request(archive_source(&archive_of(&small_war())));
    other_version["abi_version"] = json!("0".repeat(64));
    let unplayable = archive_source(&archive_of(&overflowing_economy("uk")));
    let directory = json!({ "kind": "directory_path", "path": "scenarios/europe_atlantic" });
    let no_base64 = json!({ "kind": "open_hex_archive_base64", "openhex_base64": "*" });
    let largest = vec![b'x'; MAX_OPENHEX_BASE64_DECODED_BYTES];
    let too_large = vec![b'x'; MAX_OPENHEX_BASE64_DECODED_BYTES + 1];
    let cases = [
        ("other version", other_version, "ABI_MISMATCH"),
        (
            "directory",
            init_request(directory),
            "UNSUPPORTED_OPERATION",
        ),
        ("no base64", init_request(no_base64), "SCENARIO_LOAD_FAILED"),
        (
            "no archive",
            init_request(archive_source(b"text")),
            "SCENARIO_LOAD_FAILED",
        ),
        (
            "no archive, of the largest size",
            init_request(archive_source(&largest)),
            "SCENARIO_LOAD_FAILED",
        ),
        (
            "one byte over the limit",
            init_request(archive_source(&too_large)),
            "FRAMING_LIMIT_EXCEEDED",
        ),
        (
            "match cannot start",
            init_request(unplayable),
            "ENGINE_ERROR",
        ),
    ];
    let mut bridge = sandbox_match();
    let before = (
        answer(bridge.get_scenario_summary()),
        match_status(&mut bridge),
    );
    for (case, request, expected_code) in cases {
        let response = send(&mut bridge, &request);
        assert_eq!(error_codes(&response)[0], expected_code, "{case}");
        let after = (
            answer(bridge.get_scenario_summary()),
            match_status(&mut bridge),
        );
        assert_eq!(after, before, "{case}");
    }
}
