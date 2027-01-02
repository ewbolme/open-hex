//! Staff dispatches and memory banks (design §2.2.11, §2.8; INV-2, INV-11): what the bridge assigns,
//! who may write and read, and that a save keeps them.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, answer, bridge_with_match, bridge_with_scenario, failure, failure_code, save,
    send_accepted, send_operations,
};
use common::orders::winning_answer;
use common::protocol_fixtures::{make_memory_envelope, mid_turn_victory_bundle, sandbox_bundle};
use common::sessions::{load_request, sandbox_match};
use common::staff::{dispatch_request, records_request};
use serde_json::{Value, json};
use sim_core::MemoryBankKind;
use wasm_bridge::BridgeCore;

/// Most bytes of a dispatch text that `match_protocol` stores.
const MAX_SUMMARY_BYTES: usize = 2_048;

/// Stores one dispatch of an allied power.
fn record(bridge: &mut BridgeCore, power: &str, summary_text: &str) {
    let request = dispatch_request("allies", power, summary_text).to_string();
    assert!(bridge.record_staff_dispatch(&request).is_ok(), "{power}");
}

/// Reads the records of the Allies in the live match.
fn allied_records(bridge: &mut BridgeCore) -> Value {
    answer(bridge.get_staff_records(&records_request("live", "allies")))
}

/// Builds a memory bank of Britain as JSON.
fn british_bank(kind: MemoryBankKind, payload: &str) -> Value {
    json!(make_memory_envelope("allies", "uk", 1, kind, payload))
}

/// Stores a dispatch and a memory bank of `power` in the first round and returns both as they are
/// read back; `sequence` is the number of the dispatch and `turn_seq` that of the power's turn.
fn store_records_of(
    bridge: &mut BridgeCore,
    (side, power): (&str, &str),
    (sequence, turn_seq): (u32, u32),
) -> Value {
    let mut dispatch = dispatch_request(side, power, &format!("Report of {power}."));
    assert!(bridge.record_staff_dispatch(&dispatch.to_string()).is_ok());
    dispatch["sequence"] = json!(sequence);
    dispatch["turn_seq"] = json!(turn_seq);
    dispatch["campaign_turn"] = json!(1);
    let bank = json!(make_memory_envelope(
        side,
        power,
        1,
        MemoryBankKind::Intel,
        "{}"
    ));
    assert!(bridge.set_memory_envelope(side, &bank.to_string()).is_ok());
    json!({ "dispatches": [dispatch], "memory_envelopes": [bank] })
}

/// Dispatches are numbered in the order they are stored and belong to the power's present turn, or
/// to its last one when that is closed. The round is that of the turn.
#[test]
fn bridge_assigns_the_number_the_turn_and_the_round() {
    let mut bridge = sandbox_match();
    record(&mut bridge, "uk", "in the first turn");
    send_operations(&mut bridge, &["end_turn"]);
    record(&mut bridge, "usa", "in the second turn");
    record(&mut bridge, "uk", "after the first turn");
    send_operations(&mut bridge, &["end_turn", "end_turn"]);
    record(&mut bridge, "uk", "in the fourth turn");
    record(&mut bridge, "usa", "after the second turn");
    let records = allied_records(&mut bridge);
    let dispatches = records["dispatches"]
        .as_array()
        .expect("a list of dispatches");
    let assigned = dispatches.iter().map(|dispatch| {
        ["sequence", "turn_seq", "campaign_turn"].map(|field| dispatch[field].as_u64())
    });
    let expected = [[1, 1, 1], [2, 2, 1], [3, 1, 1], [4, 4, 2], [5, 2, 1]];
    assert!(
        assigned.eq(expected.map(|numbers| numbers.map(Some))),
        "{records}"
    );
}

/// Everything that the client sent is stored beside the assigned fields.
#[test]
fn dispatch_is_read_back_as_it_was_sent() {
    let mut bridge = sandbox_match();
    record(&mut bridge, "uk", "Hold the coast.");
    let mut expected = dispatch_request("allies", "uk", "Hold the coast.");
    for field in ["sequence", "turn_seq", "campaign_turn"] {
        expected[field] = json!(1);
    }
    assert_eq!(allied_records(&mut bridge)["dispatches"], json!([expected]));
}

/// A power that has had no turn has nothing to report.
#[test]
fn dispatch_of_a_power_without_a_turn_is_refused() {
    let request = dispatch_request("axis", "germany", "Waiting.").to_string();
    let refusal = sandbox_match().record_staff_dispatch(&request);
    assert_eq!(failure_code(refusal), "INVALID_REQUEST");
}

/// A client cannot choose the fields that the bridge assigns.
#[test]
fn dispatch_request_with_an_assigned_field_is_refused() {
    for field in ["sequence", "turn_seq", "campaign_turn"] {
        let mut request = dispatch_request("allies", "uk", "Hold the coast.");
        request[field] = json!(1);
        let refusal = sandbox_match().record_staff_dispatch(&request.to_string());
        assert_eq!(failure_code(refusal), "INVALID_REQUEST", "{field}");
    }
}

/// A text over the limit is cut before the character that does not fit.
#[test]
fn long_summary_is_cut_at_a_character_boundary() {
    let fitting = "é".repeat(MAX_SUMMARY_BYTES / 2);
    let cases = [
        ("fits exactly", fitting.clone(), fitting.clone()),
        ("one character more", format!("{fitting}é"), fitting.clone()),
        (
            "limit inside a character",
            format!("a{fitting}"),
            format!("a{}", "é".repeat(MAX_SUMMARY_BYTES / 2 - 1)),
        ),
    ];
    for (case, sent, stored) in cases {
        let mut bridge = sandbox_match();
        record(&mut bridge, "uk", &sent);
        let records = allied_records(&mut bridge);
        assert!(
            records["dispatches"][0]["summary_text"] == json!(stored),
            "{case}"
        );
    }
}

/// A newer bank takes the place of the older one of its kind; the other kind stays.
#[test]
fn newest_memory_bank_of_each_kind_is_read_back() {
    let mut bridge = sandbox_match();
    let intelligence = british_bank(MemoryBankKind::Intel, r#"{"contact":"channel"}"#);
    let plans = british_bank(MemoryBankKind::Strategic, r#"{"plan":2}"#);
    let old_plans = british_bank(MemoryBankKind::Strategic, r#"{"plan":1}"#);
    for bank in [&intelligence, &old_plans, &plans] {
        assert!(
            bridge
                .set_memory_envelope("allies", &bank.to_string())
                .is_ok()
        );
    }
    let stored = allied_records(&mut bridge)["memory_envelopes"].clone();
    assert_eq!(stored, json!([intelligence, plans]));
}

/// With both sides on one host each read gives the records of the side that it names and nothing of
/// the other.
#[test]
fn live_read_gives_the_records_of_one_side_only() {
    let mut bridge = sandbox_match();
    let allied = store_records_of(&mut bridge, ("allies", "uk"), (1, 1));
    send_operations(&mut bridge, &["end_turn", "end_turn"]);
    let axis = store_records_of(&mut bridge, ("axis", "germany"), (2, 3));
    for (side, expected) in [("allies", allied), ("axis", axis)] {
        let records = answer(bridge.get_staff_records(&records_request("live", side)));
        assert_eq!(records, expected, "{side}");
    }
}

/// Naming a local side does not help to store a record of the other side's power, here of Germany
/// during its turn.
#[test]
fn record_of_a_power_of_the_other_side_is_refused() {
    let mut bridge = bridge_with_match(&sandbox_bundle(), &["allies"]);
    send_operations(&mut bridge, &["end_turn", "end_turn"]);
    let before = save(&mut bridge);
    let dispatch = dispatch_request("allies", "germany", "Waiting.").to_string();
    let bank = make_memory_envelope("axis", "germany", 1, MemoryBankKind::Intel, "{}");
    for (record, error) in [
        ("dispatch", failure(bridge.record_staff_dispatch(&dispatch))),
        (
            "memory bank",
            failure(bridge.set_memory_envelope("allies", &json!(bank).to_string())),
        ),
    ] {
        assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR", "{record}");
        assert_eq!(
            error["match_protocol_error_code"], "INVALID_BOUNDARY",
            "{record}"
        );
    }
    assert!(save(&mut bridge) == before, "a record was stored");
}

/// A host neither writes nor reads the records of a side that is played elsewhere.
#[test]
fn records_of_a_side_that_is_not_local_are_refused() {
    let mut bridge = bridge_with_match(&sandbox_bundle(), &["axis"]);
    let dispatch = dispatch_request("allies", "uk", "Hold the coast.").to_string();
    let bank = british_bank(MemoryBankKind::Intel, "{}").to_string();
    let codes = [
        failure_code(bridge.record_staff_dispatch(&dispatch)),
        failure_code(bridge.set_memory_envelope("allies", &bank)),
        failure_code(bridge.get_staff_records(&records_request("live", "allies"))),
    ];
    assert_eq!(codes, ["SIDE_NOT_LOCAL"; 3]);
}

/// Text that looks like a credential is refused before it is stored.
#[test]
fn staff_text_with_a_credential_is_refused() {
    let secret = "sk-live1234567890abcdef";
    let mut bridge = sandbox_match();
    let dispatch = dispatch_request("allies", "uk", secret).to_string();
    let bank = british_bank(
        MemoryBankKind::Intel,
        &json!({ "note": secret }).to_string(),
    );
    let errors = [
        failure(bridge.record_staff_dispatch(&dispatch)),
        failure(bridge.set_memory_envelope("allies", &bank.to_string())),
    ];
    for error in errors {
        assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR");
        assert_eq!(error["match_protocol_error_code"], "CREDENTIAL_REJECTED");
    }
    let records = allied_records(&mut bridge);
    assert_eq!(records, json!({ "dispatches": [], "memory_envelopes": [] }));
}

/// Cutting a summary does not hide a credential that lies across the limit: the whole text is
/// refused, although its first 2,048 bytes alone would be stored (CINV-3).
#[test]
fn credential_across_the_summary_limit_is_refused() {
    let address = "//staff:password@host";
    let bytes_before_the_limit = "//staff:pass".len();
    let report = "x".repeat(MAX_SUMMARY_BYTES - bytes_before_the_limit - 1);
    let summary_text = format!("{report} {address}");
    record(
        &mut sandbox_match(),
        "uk",
        &summary_text[..MAX_SUMMARY_BYTES],
    );

    let mut bridge = sandbox_match();
    let dispatch = dispatch_request("allies", "uk", &summary_text).to_string();
    let error = failure(bridge.record_staff_dispatch(&dispatch));
    assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR");
    assert_eq!(error["match_protocol_error_code"], "CREDENTIAL_REJECTED");
    assert_eq!(allied_records(&mut bridge)["dispatches"], json!([]));
}

/// Dispatches of closed turns and memory banks come back from a save (G-10 names the same for the
/// orchestrator's own records).
#[test]
fn staff_records_survive_a_save_and_a_load() {
    let mut saved = sandbox_match();
    record(&mut saved, "uk", "in the first turn");
    let bank = british_bank(MemoryBankKind::Intel, r#"{"contact":"channel"}"#);
    assert!(
        saved
            .set_memory_envelope("allies", &bank.to_string())
            .is_ok()
    );
    send_operations(&mut saved, &["end_turn"]);
    let file = save(&mut saved);
    let mut loaded = bridge_with_scenario(&sandbox_bundle());
    answer(loaded.load_match(&file, &load_request(BOTH_SIDES).to_string()));
    assert_eq!(allied_records(&mut loaded), allied_records(&mut saved));
}

/// After the end the staff can still store what it remembers and report on its last turn.
#[test]
fn staff_records_can_be_written_after_the_end() {
    let mut bridge = bridge_with_match(&mid_turn_victory_bundle(), BOTH_SIDES);
    send_accepted(&mut bridge, &winning_answer());
    record(&mut bridge, "uk", "Victory.");
    let bank = british_bank(MemoryBankKind::Strategic, "{}");
    assert!(
        bridge
            .set_memory_envelope("allies", &bank.to_string())
            .is_ok()
    );
    let records = allied_records(&mut bridge);
    assert_eq!(records["dispatches"][0]["turn_seq"], 1);
    assert_eq!(records["memory_envelopes"], json!([bank]));
}

/// The replay of a finished match shows the records of either side.
#[test]
fn replay_gives_the_records_of_any_side() {
    let mut bridge = bridge_with_match(&mid_turn_victory_bundle(), &["allies"]);
    send_accepted(&mut bridge, &winning_answer());
    let stored = store_records_of(&mut bridge, ("allies", "uk"), (1, 1));
    answer(bridge.open_replay_from_match());
    let allied = answer(bridge.get_staff_records(&records_request("replay", "allies")));
    assert_eq!(allied, stored);
    let axis = answer(bridge.get_staff_records(&records_request("replay", "axis")));
    assert_eq!(axis, json!({ "dispatches": [], "memory_envelopes": [] }));
}
