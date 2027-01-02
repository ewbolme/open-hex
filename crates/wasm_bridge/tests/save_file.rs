//! Writing and inspecting a save file (design §2.6.2, §2.7.1): the plain container at a clean
//! boundary, the draft of an open turn beside it, and the size limit in both directions.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, MATCH_ID, MATCH_SEED_HEX, answer, bridge_with_match, bridge_with_scenario,
    failure_code, match_status, send_accepted, send_operations, state_hash,
};
use common::executor_fixtures::encode_base64;
use common::orders::{apply_request, entrench, winning_answer};
use common::protocol_fixtures::{make_memory_envelope, mid_turn_victory_bundle, sandbox_bundle};
use common::save_files::split_save;
use common::sessions::load_request;
use common::staff::dispatch_request;
use match_protocol::{MatchSession, PROTOCOL_VERSION};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sim_core::{MAX_MEMORY_PAYLOAD_BYTES, MemoryBankKind, RULESET_VERSION, StaticScenario};
use wasm_bridge::{BridgeCore, BridgeError};

/// Largest save file that the bridge writes or reads.
const MAX_SAVE_FILE_BYTES: usize = 16 * 1024 * 1024;

/// Starts a match on the sandbox in which both sides are local.
fn sandbox_match() -> BridgeCore {
    bridge_with_match(&sandbox_bundle(), BOTH_SIDES)
}

/// Saves the match of `bridge`.
fn save(bridge: &mut BridgeCore) -> Vec<u8> {
    bridge.save_match().expect("the match is saved")
}

/// Loads a container natively with `match_protocol`, as another host would.
fn native_session(container: &[u8]) -> MatchSession {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("fixture: valid scenario");
    MatchSession::from_save_bytes(scenario, container).expect("a container of match_protocol")
}

/// Lists the summaries of the dispatches in `draft`.
fn draft_summaries(draft: &Value) -> Vec<&str> {
    let dispatches = draft["staff_dispatches"]
        .as_array()
        .expect("a list of dispatches");
    let summaries = dispatches
        .iter()
        .map(|dispatch| dispatch["summary_text"].as_str());
    summaries.map(|summary| summary.expect("a text")).collect()
}

/// Between two turns the file is the container of `match_protocol` and nothing else.
#[test]
fn save_at_a_boundary_is_the_container_of_match_protocol() {
    let mut bridge = sandbox_match();
    send_operations(&mut bridge, &["end_turn"]);
    let file = save(&mut bridge);
    assert_eq!(&file[..4], b"OHSV");
    assert_eq!(
        json!(native_session(&file).state_hash()),
        state_hash(&mut bridge)
    );
}

/// A won and sealed match stands at a boundary too.
#[test]
fn save_of_a_sealed_match_is_the_container_of_match_protocol() {
    let mut bridge = bridge_with_match(&mid_turn_victory_bundle(), BOTH_SIDES);
    send_accepted(&mut bridge, &winning_answer());
    assert_eq!(&save(&mut bridge)[..4], b"OHSV");
}

/// Inside a turn the file is the last boundary and a draft of what was done since.
#[test]
fn save_inside_a_turn_holds_the_boundary_and_a_draft() {
    let mut bridge = sandbox_match();
    send_operations(&mut bridge, &["end_turn"]);
    let boundary_hash = state_hash(&mut bridge);
    send_accepted(&mut bridge, &apply_request(&entrench("usa_infantry_1")));
    let (draft, container) = split_save(&save(&mut bridge));
    assert_eq!(
        draft,
        json!({
            "match_id": MATCH_ID,
            "turn_seq": 1,
            "state_hash": state_hash(&mut bridge),
            "steps": [{ "kind": "apply_action", "action": entrench("usa_infantry_1") }],
            "staff_dispatches": [],
        })
    );
    assert_eq!(
        json!(native_session(&container).state_hash()),
        boundary_hash
    );
}

/// The draft holds the first dispatch of the open turn and every later one, also one of a closed
/// turn; the container holds those before them.
#[test]
fn draft_holds_the_dispatches_from_the_first_open_one_on() {
    let mut bridge = sandbox_match();
    send_operations(&mut bridge, &["end_turn"]);
    for (power, summary) in [("uk", "closed"), ("usa", "open"), ("uk", "closed and late")] {
        let request = dispatch_request("allies", power, summary).to_string();
        assert!(bridge.record_staff_dispatch(&request).is_ok(), "{summary}");
    }
    let (draft, container) = split_save(&save(&mut bridge));
    assert_eq!(draft_summaries(&draft), ["open", "closed and late"]);
    let session = native_session(&container);
    let kept = session.staff_dispatches_for_side(session.active_side_id());
    assert_eq!(kept.len(), 1);
}

/// Saving is a pure read, at a boundary and inside a turn.
#[test]
fn saving_changes_nothing_in_the_match() {
    let mut bridge = sandbox_match();
    for operation in ["begin_stage2", "finish_stage2"] {
        let before = (match_status(&mut bridge), state_hash(&mut bridge));
        save(&mut bridge);
        assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
        send_operations(&mut bridge, &[operation]);
    }
}

/// The headers of both forms can be read without a scenario.
#[test]
fn inspecting_a_save_reads_its_header_without_a_scenario() {
    let mut bridge = sandbox_match();
    send_operations(&mut bridge, &["end_turn"]);
    let at_boundary = save(&mut bridge);
    send_operations(&mut bridge, &["begin_stage2"]);
    let inside_turn = save(&mut bridge);
    let bundle_hash = answer(bridge.get_scenario_summary())["bundle_hash"].clone();
    for (file, has_draft) in [(at_boundary, false), (inside_turn, true)] {
        assert_eq!(
            answer(BridgeCore::new().inspect_save(&file)),
            json!({
                "has_draft": has_draft,
                "protocol_version": PROTOCOL_VERSION,
                "ruleset_version": RULESET_VERSION,
                "scenario_bundle_hash": bundle_hash,
                "match_id": MATCH_ID,
                "match_seed": MATCH_SEED_HEX,
                "turn_seq": 1,
                "victor": null,
            })
        );
    }
}

/// Calls each method that reads a save file with `file` and returns its refusal.
fn refusals_of(file: &[u8]) -> [(&'static str, String); 3] {
    let mut bridge = bridge_with_scenario(&sandbox_bundle());
    let code = |refusal: Result<String, BridgeError>| failure_code(refusal);
    [
        ("inspect_save", code(bridge.inspect_save(file))),
        (
            "load_match",
            code(bridge.load_match(file, &load_request(BOTH_SIDES).to_string())),
        ),
        (
            "open_replay_from_save",
            code(bridge.open_replay_from_save(file)),
        ),
    ]
}

/// A file over the limit is refused for its size; one of exactly the limit is read and refused for
/// what it is.
#[test]
fn file_over_the_limit_is_refused_for_its_size() {
    let file = vec![0; MAX_SAVE_FILE_BYTES + 1];
    for (method, code) in refusals_of(&file) {
        assert_eq!(code, "SAVE_TOO_LARGE", "{method}");
    }
    for (method, code) in refusals_of(&file[1..]) {
        assert_eq!(code, "SAVE_FORMAT_INVALID", "{method}");
    }
}

/// Makes a memory bank of the largest size that hardly compresses.
fn incompressible_payload(bank_number: u32) -> String {
    let text_length = MAX_MEMORY_PAYLOAD_BYTES as usize - 2;
    let noise: Vec<u8> = (0_u32..)
        .flat_map(|block| Sha256::digest([bank_number.to_le_bytes(), block.to_le_bytes()].concat()))
        .take(text_length.div_ceil(4) * 3)
        .collect();
    let text = encode_base64(&noise).replace(['+', '/', '='], "0");
    format!("\"{}\"", &text[..text_length])
}

/// A match whose memory banks make the file larger than the limit cannot be saved, and stays as
/// it was.
#[test]
fn match_that_is_too_large_to_save_is_refused_and_unchanged() {
    let mut bridge = sandbox_match();
    let powers = [("allies", "uk"), ("allies", "usa"), ("axis", "germany")];
    let kinds = [MemoryBankKind::Intel, MemoryBankKind::Strategic];
    let banks = powers
        .iter()
        .flat_map(|power| kinds.map(|kind| (power, kind)));
    for (bank_number, (&(side, power), kind)) in (0..).zip(banks) {
        let payload = incompressible_payload(bank_number);
        let bank = json!(make_memory_envelope(side, power, 1, kind, &payload));
        assert!(
            bridge.set_memory_envelope(side, &bank.to_string()).is_ok(),
            "{power}"
        );
    }
    let before = match_status(&mut bridge);
    assert_eq!(failure_code(bridge.save_match()), "SAVE_TOO_LARGE");
    assert_eq!(match_status(&mut bridge), before);
}
