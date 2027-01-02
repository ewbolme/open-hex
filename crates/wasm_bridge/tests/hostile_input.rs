//! Hostile input to every method (INV-6): each call gives a typed error and never a panic, and no
//! error repeats a word of the input.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, MATCH_SEED_HEX, answer, bridge_with_match, match_status, planner_request,
    send_accepted, start_request, state_hash,
};
use common::executor_fixtures::{build_stored_zip_bytes, bundle_to_pack_files, encode_base64};
use common::orders::{apply_request, entrench, winning_answer};
use common::protocol_fixtures::{make_memory_envelope, mid_turn_victory_bundle, sandbox_bundle};
use common::save_files::join_save;
use common::sessions::load_request;
use common::staff::{dispatch_request, records_request};
use serde_json::{Value, json};
use sim_core::MemoryBankKind;
use wasm_bridge::{BridgeCore, BridgeError};

/// Word that every hostile input carries and no answer may repeat.
const CANARY: &str = "canary-7731";

/// Calls one method with one text.
type TextCall = fn(&mut BridgeCore, &str) -> Result<(), BridgeError>;

/// Every method that takes JSON text, by name.
const JSON_METHODS: [(&str, TextCall); 11] = [
    ("start_match", |bridge, text| {
        bridge.start_match(text).map(drop)
    }),
    ("get_render_data", |bridge, text| {
        bridge.get_render_data(text).map(drop)
    }),
    ("play_standard_ai_turn", |bridge, text| {
        bridge.play_standard_ai_turn(text).map(drop)
    }),
    ("plan_strategic_fallback", |bridge, text| {
        bridge.plan_strategic_fallback(text).map(drop)
    }),
    ("plan_theater_fallback", |bridge, text| {
        bridge.plan_theater_fallback(text).map(drop)
    }),
    ("load_match", |bridge, text| {
        let save = bridge.save_match()?;
        bridge.load_match(&save, text).map(drop)
    }),
    ("move_replay", |bridge, text| {
        bridge.move_replay(text).map(drop)
    }),
    ("record_staff_dispatch", |bridge, text| {
        bridge.record_staff_dispatch(text)
    }),
    ("set_memory_envelope", |bridge, text| {
        bridge.set_memory_envelope("allies", text)
    }),
    ("get_staff_records", |bridge, text| {
        bridge.get_staff_records(text).map(drop)
    }),
    ("import_turn_bundle", |bridge, text| {
        bridge.import_turn_bundle(text).map(drop)
    }),
];

/// Opens a bridge with a running match beside the replay of a finished one on the same scenario,
/// so that no call fails for an empty slot.
fn bridge_with_match_and_replay() -> BridgeCore {
    let mut bridge = bridge_with_match(&mid_turn_victory_bundle(), BOTH_SIDES);
    send_accepted(&mut bridge, &winning_answer());
    answer(bridge.open_replay_from_match());
    answer(bridge.start_match(&start_request(BOTH_SIDES).to_string()));
    bridge
}

/// Asserts that `outcome` is an error with a code and a message that do not repeat the canary, and
/// returns the code.
fn assert_typed_error(case: &str, outcome: Result<(), BridgeError>) -> String {
    let error = outcome.err().unwrap_or_else(|| panic!("{case}: accepted"));
    let error_json = error.to_json();
    assert!(!error_json.contains(CANARY), "{case}: {error_json}");
    let error_value: Value = serde_json::from_str(&error_json).expect("an error is JSON text");
    assert_eq!(error_value["code"], error.code(), "{case}");
    assert!(
        error_value["message"]
            .as_str()
            .is_some_and(|message| !message.is_empty()),
        "{case}"
    );
    error.code().to_owned()
}

/// Text that is not the JSON of a request is refused by every method that takes one.
#[test]
fn malformed_json_is_an_invalid_request_for_every_method() {
    let texts = [
        String::new(),
        CANARY.to_owned(),
        "null".to_owned(),
        format!("[\"{CANARY}\"]"),
        format!("{{\"{CANARY}\":1}}"),
        format!("{{\"side_id\":\"{CANARY}"),
        "[".repeat(100_000),
    ];
    let mut bridge = bridge_with_match_and_replay();
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    for (method, call) in JSON_METHODS {
        for text in &texts {
            let case = format!("{method}: {}", &text[..text.len().min(40)]);
            let code = assert_typed_error(&case, call(&mut bridge, text));
            // `match_protocol` reads a turn bundle itself and may refuse the text with its own code.
            assert!(
                code == "INVALID_REQUEST" || method == "import_turn_bundle",
                "{case}: {code}"
            );
        }
    }
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
}

/// A field that the design does not know is refused, whichever request carries it.
#[test]
fn unknown_field_is_an_invalid_request_for_every_method() {
    let mut theater_request = planner_request("allies", "uk", 1);
    theater_request["theater_command_id"] = json!("uk_theater_west");
    let viewer = json!({ "kind": "observer" });
    let requests = [
        start_request(BOTH_SIDES),
        json!({ "source": "replay", "viewer": viewer }),
        json!({}),
        planner_request("allies", "uk", 1),
        theater_request,
        load_request(BOTH_SIDES),
        json!({ "kind": "step_forward" }),
        dispatch_request("allies", "uk", "Hold the coast."),
        json!(make_memory_envelope(
            "allies",
            "uk",
            1,
            MemoryBankKind::Intel,
            "{}"
        )),
        json!({ "source": "live", "side_id": "allies" }),
    ];
    let mut bridge = bridge_with_match_and_replay();
    for ((method, call), mut request) in JSON_METHODS.into_iter().zip(requests) {
        request[CANARY] = json!(true);
        let code = assert_typed_error(method, call(&mut bridge, &request.to_string()));
        assert_eq!(code, "INVALID_REQUEST", "{method}");
    }
}

/// Well-formed requests that name something unknown are refused without repeating the name.
#[test]
fn unknown_names_are_refused_without_repeating_them() {
    let mut theater_request = planner_request(CANARY, CANARY, 1);
    theater_request["theater_command_id"] = json!(CANARY);
    let viewer = json!({ "kind": "side", "side_id": CANARY });
    let render_request = json!({ "source": "live", "viewer": viewer }).to_string();
    let start = json!({ "match_seed": MATCH_SEED_HEX, "local_sides": [CANARY] }).to_string();
    let bank = json!(make_memory_envelope(
        "allies",
        "uk",
        1,
        MemoryBankKind::Intel,
        "{}"
    ));
    let mut bridge = bridge_with_match_and_replay();
    let outcomes = [
        ("start_match", bridge.start_match(&start).map(drop)),
        ("get_asset_png", bridge.get_asset_png(CANARY).map(drop)),
        (
            "get_observer_view",
            bridge.get_observer_view(CANARY).map(drop),
        ),
        (
            "get_replay_fow_view",
            bridge.get_replay_fow_view(CANARY).map(drop),
        ),
        (
            "get_render_data",
            bridge.get_render_data(&render_request).map(drop),
        ),
        (
            "plan_strategic_fallback",
            bridge
                .plan_strategic_fallback(&planner_request(CANARY, CANARY, 1).to_string())
                .map(drop),
        ),
        (
            "plan_theater_fallback",
            bridge
                .plan_theater_fallback(&theater_request.to_string())
                .map(drop),
        ),
        (
            "record_staff_dispatch",
            bridge.record_staff_dispatch(&dispatch_request("allies", CANARY, "text").to_string()),
        ),
        (
            "set_memory_envelope",
            bridge.set_memory_envelope(CANARY, &bank.to_string()),
        ),
        (
            "get_staff_records",
            bridge
                .get_staff_records(&records_request("live", CANARY))
                .map(drop),
        ),
    ];
    for (method, outcome) in outcomes {
        assert_typed_error(method, outcome);
    }
}

/// Bytes that are no archive and no save are refused by every method that takes bytes.
#[test]
fn hostile_bytes_are_refused_without_repeating_them() {
    let mut files = bundle_to_pack_files(&sandbox_bundle());
    files.insert(
        "data/events.json".to_owned(),
        format!("{{\"{CANARY}\":1}}").into_bytes(),
    );
    let damaged_pack = build_stored_zip_bytes(&files);
    let draft_of_nothing = join_save(&json!({ "match_id": CANARY }), CANARY.as_bytes());
    let huge_draft = [&b"OHWB\x01\x00\xff\xff\xff\xff"[..], CANARY.as_bytes()].concat();
    let huge_header = [&b"OHSV\x01\xff\xff\xff\xff"[..], CANARY.as_bytes()].concat();
    let load_text = load_request(BOTH_SIDES).to_string();
    let mut bridge = bridge_with_match_and_replay();
    for archive in [&damaged_pack[..], CANARY.as_bytes(), b"", b"PK\x03\x04"] {
        assert_typed_error("load_scenario", bridge.load_scenario(archive).map(drop));
    }
    for save in [
        &draft_of_nothing[..],
        &huge_draft,
        &huge_header,
        CANARY.as_bytes(),
        b"OHWB",
    ] {
        assert_typed_error("inspect_save", bridge.inspect_save(save).map(drop));
        assert_typed_error("load_match", bridge.load_match(save, &load_text).map(drop));
        assert_typed_error(
            "open_replay_from_save",
            bridge.open_replay_from_save(save).map(drop),
        );
    }
}

/// The envelope refuses hostile requests inside its own error and repeats nothing of them.
#[test]
fn hostile_envelope_requests_are_answered_without_repeating_them() {
    let damaged_archive = encode_base64(CANARY.as_bytes());
    let source = json!({ "kind": "open_hex_archive_base64", "openhex_base64": damaged_archive });
    let requests = [
        CANARY.to_owned(),
        json!({ "op": CANARY }).to_string(),
        json!({ "op": "get_fow_view", "side_id": CANARY }).to_string(),
        json!({ "op": "get_turn_logs", "side_id": CANARY }).to_string(),
        json!({
            "op": "get_theater_fow_slice",
            "major_power_id": CANARY,
            "theater_command_id": CANARY,
        })
        .to_string(),
        apply_request(&entrench("canary_7731")).to_string(),
        json!({
            "op": "init_match",
            "abi_version": CANARY,
            "source": source,
            "match_seed": MATCH_SEED_HEX,
        })
        .to_string(),
    ];
    let mut bridge = bridge_with_match_and_replay();
    for request in requests {
        let response = bridge.handle_request(&request);
        assert!(
            !response.contains(CANARY) && !response.contains("canary_7731"),
            "{request}"
        );
        let response: Value = serde_json::from_str(&response).expect("an answer is JSON text");
        assert_eq!(response["kind"], "error", "{request}");
    }
}
