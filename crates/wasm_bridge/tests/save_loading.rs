//! Loading a save file (design §2.6.3): the draft is replayed on its boundary, a damaged or
//! foreign draft is refused, and a load that fails leaves the open match alone.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, MATCH_SEED_HEX, answer, bridge_with_scenario, failure, failure_code, match_status,
    save, send_accepted, send_operations, state_hash,
};
use common::orders::{apply_request, assemble_task_force, entrench};
use common::protocol_fixtures::{multi_domain_bundle, sandbox_bundle};
use common::save_files::{DRAFT_OFFSET, join_save, split_save};
use common::sessions::{
    THREE_TURNS, load_request, sandbox_match, save_with_changed_world, small_war_match,
    use_up_force_identifiers,
};
use common::staff::{dispatch_request, records_request};
use serde_json::{Value, json};
use sim_core::TurnAction;
use wasm_bridge::BridgeCore;

/// Starts a sandbox match, gives one British order and stores one dispatch.
fn bridge_with_an_open_turn() -> BridgeCore {
    let mut bridge = sandbox_match();
    send_accepted(&mut bridge, &apply_request(&entrench("uk_infantry_1")));
    let request = dispatch_request("allies", "uk", "Dig in.").to_string();
    assert!(bridge.record_staff_dispatch(&request).is_ok());
    bridge
}

/// Returns the draft and the container of a save inside the first British turn.
fn open_turn_save() -> (Value, Vec<u8>) {
    split_save(&save(&mut bridge_with_an_open_turn()))
}

/// Builds a load request for both sides that leaves the draft out.
fn discarding_request() -> String {
    let mut request = load_request(BOTH_SIDES);
    request["discard_draft"] = json!(true);
    request.to_string()
}

/// Loads `file` into a new bridge with the sandbox and returns the bridge and the report.
fn load(file: &[u8], request: &str) -> (BridgeCore, Value) {
    let mut bridge = bridge_with_scenario(&sandbox_bundle());
    let report = answer(bridge.load_match(file, request));
    (bridge, report)
}

/// Returns the refusal of loading `file` for both sides into a new bridge with the sandbox.
fn refusal_code(file: &[u8]) -> String {
    let mut bridge = bridge_with_scenario(&sandbox_bundle());
    failure_code(bridge.load_match(file, &load_request(BOTH_SIDES).to_string()))
}

/// Builds the draft step that applies `action`.
fn step(action: &TurnAction) -> Value {
    json!({ "kind": "apply_action", "action": action })
}

/// A match saved inside a turn comes back with its open turn and the same state.
#[test]
fn open_turn_comes_back_with_the_same_state() {
    let mut saved = bridge_with_an_open_turn();
    let (mut loaded, report) = load(&save(&mut saved), &load_request(BOTH_SIDES).to_string());
    assert_eq!(
        report,
        json!({
            "draft_steps_applied": 1,
            "draft_steps_dropped": 0,
            "draft_records_dropped": 0,
            "draft_discarded": false,
            "state_hash": state_hash(&mut saved),
            "state_hash_matches": true,
            "status": match_status(&mut saved),
        })
    );
    assert_eq!(state_hash(&mut loaded), state_hash(&mut saved));
}

/// An optional field may be `null`, which means the same as leaving it out (design §2.2.2).
#[test]
fn null_discard_draft_loads_as_without_the_field() {
    let file = save(&mut bridge_with_an_open_turn());
    let mut request = load_request(BOTH_SIDES);
    let (_, report_without_the_field) = load(&file, &request.to_string());
    request["discard_draft"] = Value::Null;
    let (_, report) = load(&file, &request.to_string());
    assert_eq!(report, report_without_the_field);
}

/// The dispatch of the open turn comes back with the draft.
#[test]
fn dispatch_of_the_open_turn_comes_back() {
    let mut saved = bridge_with_an_open_turn();
    let (mut loaded, _) = load(&save(&mut saved), &load_request(BOTH_SIDES).to_string());
    let request = records_request("live", "allies");
    assert_eq!(
        answer(loaded.get_staff_records(&request)),
        answer(saved.get_staff_records(&request))
    );
}

/// A save without a draft is loaded as it is; asking to leave a draft out means nothing for it.
#[test]
fn save_at_a_boundary_has_no_draft_to_discard() {
    let mut saved = sandbox_match();
    send_operations(&mut saved, &["end_turn"]);
    let (_, report) = load(&save(&mut saved), &discarding_request());
    assert_eq!(report["draft_discarded"], false);
    assert_eq!(report["state_hash_matches"], true);
    assert_eq!(report["state_hash"], state_hash(&mut saved));
}

/// A step that the engine does not accept any more is skipped and counted; the steps after it are
/// still applied (INV-3).
#[test]
fn draft_step_that_no_longer_applies_is_dropped() {
    let (mut draft, container) = open_turn_save();
    draft["steps"] = json!([
        step(&entrench("germany_infantry_1")),
        step(&entrench("uk_infantry_1")),
    ]);
    let (_, report) = load(
        &join_save(&draft, &container),
        &load_request(BOTH_SIDES).to_string(),
    );
    assert_eq!(
        [
            &report["draft_steps_applied"],
            &report["draft_steps_dropped"]
        ],
        [1, 1]
    );
    assert_eq!(report["status"]["open_turn_steps"], 1);
}

/// When the replayed draft leads to another state than the saved one, the report says so.
#[test]
fn state_that_differs_from_the_saved_one_is_reported() {
    let (mut draft, container) = open_turn_save();
    draft["steps"] = json!([]);
    let (_, report) = load(
        &join_save(&draft, &container),
        &load_request(BOTH_SIDES).to_string(),
    );
    assert_eq!(report["state_hash_matches"], false);
}

/// A dispatch that `match_protocol` refuses is dropped and counted.
#[test]
fn draft_dispatch_that_is_refused_is_dropped() {
    let (mut draft, container) = open_turn_save();
    draft["staff_dispatches"][0]["summary_text"] = json!("key sk-live1234567890abcdef");
    let (mut loaded, report) = load(
        &join_save(&draft, &container),
        &load_request(BOTH_SIDES).to_string(),
    );
    assert_eq!(report["draft_records_dropped"], 1);
    let records = answer(loaded.get_staff_records(&records_request("live", "allies")));
    assert_eq!(records["dispatches"], json!([]));
}

/// A dispatch that the container holds already is stored once and does not count as dropped.
#[test]
fn draft_dispatch_that_the_container_holds_is_not_stored_twice() {
    let mut saved = bridge_with_an_open_turn();
    send_operations(&mut saved, &["end_turn", "begin_stage2"]);
    let (mut draft, container) = split_save(&save(&mut saved));
    let request = records_request("live", "allies");
    let stored = answer(saved.get_staff_records(&request));
    draft["staff_dispatches"] = stored["dispatches"].clone();
    let (mut loaded, report) = load(
        &join_save(&draft, &container),
        &load_request(BOTH_SIDES).to_string(),
    );
    assert_eq!(answer(loaded.get_staff_records(&request)), stored);
    assert_eq!(report["draft_records_dropped"], 0);
}

/// A file that is no save, or whose draft is damaged or belongs elsewhere, is refused.
#[test]
fn damaged_or_foreign_draft_is_refused() {
    let (draft, container) = open_turn_save();
    let file = join_save(&draft, &container);
    let altered = |position: usize| {
        let mut altered_file = file.clone();
        altered_file[position] ^= 1;
        altered_file
    };
    let with_field = |field: &str, content: Value| {
        let mut foreign_draft = draft.clone();
        foreign_draft[field] = content;
        join_save(&foreign_draft, &container)
    };
    let closing_steps = json!([step(&entrench("uk_infantry_1")), { "kind": "end_turn" }]);
    let cases = [
        ("neither form", b"no save at all".to_vec()),
        ("empty file", Vec::new()),
        ("other format version", altered(4)),
        ("wrong digest", altered(10)),
        ("altered draft", altered(DRAFT_OFFSET + 5)),
        ("cut inside the draft", file[..DRAFT_OFFSET + 5].to_vec()),
        (
            "another match",
            with_field("match_id", json!("another-match")),
        ),
        ("another boundary", with_field("turn_seq", json!(1))),
        (
            "step that closes the turn",
            with_field("steps", closing_steps),
        ),
        ("steps of another type", with_field("steps", json!("none"))),
    ];
    for (case, damaged_file) in cases {
        assert_eq!(refusal_code(&damaged_file), "SAVE_FORMAT_INVALID", "{case}");
    }
}

/// Leaving the draft out starts the match at the boundary, also when the draft is damaged.
#[test]
fn discarding_rescues_a_save_with_a_damaged_draft() {
    let (draft, container) = open_turn_save();
    let mut file = join_save(&draft, &container);
    file[DRAFT_OFFSET + 5] ^= 1;
    let (_, report) = load(&file, &discarding_request());
    assert_eq!(report["draft_discarded"], true);
    assert_eq!(report["status"]["open_turn_steps"], 0);
}

/// An open turn belongs to the side that plays it: a host of the other side can load the match only
/// without it.
#[test]
fn draft_of_a_side_that_is_not_local_is_refused_unless_discarded() {
    let (draft, container) = open_turn_save();
    let file = join_save(&draft, &container);
    let mut request = load_request(&["axis"]);
    let mut bridge = bridge_with_scenario(&sandbox_bundle());
    let refusal = bridge.load_match(&file, &request.to_string());
    assert_eq!(failure_code(refusal), "SIDE_NOT_LOCAL");
    request["discard_draft"] = json!(true);
    let report = answer(bridge.load_match(&file, &request.to_string()));
    assert_eq!(report["status"]["local_sides"], json!(["axis"]));
}

/// A draft that breaks the engine is refused and leaves the open match alone; the match loads without
/// it.
#[test]
fn draft_that_breaks_the_engine_is_refused_unless_discarded() {
    let bundle = multi_domain_bundle();
    let container = save_with_changed_world(&bundle, &THREE_TURNS, use_up_force_identifiers);
    let mut bridge = bridge_with_scenario(&bundle);
    answer(bridge.load_match(&container, &load_request(BOTH_SIDES).to_string()));
    send_operations(&mut bridge, &["begin_stage2", "finish_stage2"]);
    let (mut draft, container) = split_save(&save(&mut bridge));
    draft["steps"] = json!([step(&assemble_task_force())]);
    let file = join_save(&draft, &container);
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    let refusal = bridge.load_match(&file, &load_request(BOTH_SIDES).to_string());
    assert_eq!(failure_code(refusal), "SAVE_FORMAT_INVALID");
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
    answer(bridge.load_match(&file, &discarding_request()));
}

/// The sides of a load request follow the rule of a start request.
#[test]
fn load_request_that_breaks_a_rule_is_refused() {
    let file = save(&mut bridge_with_an_open_turn());
    let cases = [
        ("no sides", json!({})),
        ("empty list", load_request(&[])),
        ("side twice", load_request(&["allies", "allies"])),
        ("unknown side", load_request(&["martians"])),
        ("neutral side", load_request(&["neutral_norway"])),
        (
            "unknown field",
            json!({ "local_sides": BOTH_SIDES, "force": true }),
        ),
    ];
    let mut bridge = bridge_with_scenario(&sandbox_bundle());
    for (case, request) in cases {
        let refusal = bridge.load_match(&file, &request.to_string());
        assert_eq!(failure_code(refusal), "INVALID_REQUEST", "{case}");
    }
}

/// A match that was started for one host under the identifier made of its seed cannot become a
/// match of two hosts.
#[test]
fn match_with_an_identifier_of_the_default_form_needs_every_side() {
    let mut saved = bridge_with_scenario(&sandbox_bundle());
    let request = json!({ "match_seed": MATCH_SEED_HEX, "local_sides": BOTH_SIDES });
    answer(saved.start_match(&request.to_string()));
    let file = save(&mut saved);
    let refusal = saved.load_match(&file, &load_request(&["allies"]).to_string());
    assert_eq!(failure_code(refusal), "INVALID_REQUEST");
    answer(saved.load_match(&file, &load_request(BOTH_SIDES).to_string()));
}

/// A save of another scenario is refused with the code of `match_protocol`.
#[test]
fn save_of_another_scenario_is_refused() {
    let file = save(&mut small_war_match());
    let mut bridge = bridge_with_scenario(&sandbox_bundle());
    let error = failure(bridge.load_match(&file, &load_request(BOTH_SIDES).to_string()));
    assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR");
    assert_eq!(error["match_protocol_error_code"], "SCENARIO_MISMATCH");
}

/// A load that fails at the last moment, in the draft, leaves the open match as it was.
#[test]
fn refused_load_keeps_the_open_match() {
    let (mut draft, container) = open_turn_save();
    draft["turn_seq"] = json!(7);
    let mut bridge = bridge_with_an_open_turn();
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    let file = join_save(&draft, &container);
    let _ = failure(bridge.load_match(&file, &load_request(BOTH_SIDES).to_string()));
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
}

/// A loaded match is a new state with its own view epoch.
#[test]
fn loaded_match_takes_the_next_view_epoch() {
    let mut bridge = bridge_with_an_open_turn();
    let file = save(&mut bridge);
    let report = answer(bridge.load_match(&file, &load_request(BOTH_SIDES).to_string()));
    assert_eq!(report["status"]["view_epoch"], 2);
}
