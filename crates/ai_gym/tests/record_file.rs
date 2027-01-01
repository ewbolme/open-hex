//! The record as a JSON file and its strict reading (design §2.2.3, §2.3.1).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GameOptions, GameRecord, GymErrorCode, SeatFaultKind, load_record};
use common::games::{fault, forfeit_fault, play_script, stop_after};
use common::orders::entrench;
use common::records::quiet_record;
use common::scenario::{UK, small_war};
use common::scratch::ScratchDirectory;
use serde_json::{Value, json};

/// Serializes a record as the gym writes it.
fn record_json(record: &GameRecord) -> Value {
    serde_json::to_value(record).expect("a record has a JSON form")
}

/// A record with every optional part is the same after it was written and read.
#[test]
fn saved_record_reads_back_unchanged() {
    let options = GameOptions {
        keep_steps: true,
        snapshot_every: Some(1),
        ..stop_after(2)
    };
    let turns = vec![(1, UK, vec![entrench("uk_rear")])];
    let record = play_script(small_war(), turns, &options);
    let directory = ScratchDirectory::new();
    let path = directory.write("record.json", &record_json(&record).to_string());
    assert_eq!(load_record(&path), Ok(record));
}

/// The steps that a failed turn reported survive the file.
#[test]
fn saved_forfeit_keeps_code_and_steps_of_its_fault() {
    let mut reported = fault(SeatFaultKind::AiError);
    reported.code = Some("ENGINE_FAULT".to_owned());
    reported.steps = vec![entrench("uk_rear")];
    let mut record = quiet_record(1);
    record.outcome = ai_gym::GameOutcome::Forfeit {
        side: sim_core::PlayableSide::Allies,
        fault: reported.clone(),
    };
    let directory = ScratchDirectory::new();
    let path = directory.write("record.json", &record_json(&record).to_string());
    let loaded = load_record(&path).expect("the record is sound");
    assert_eq!(forfeit_fault(&loaded).1, &reported);
}

/// A file that is not exactly a record is refused.
#[test]
fn file_that_is_not_a_record_is_refused() {
    let mut with_unknown_field = record_json(&quiet_record(1));
    with_unknown_field["comment"] = json!("hello");
    let mut with_unknown_nested_field = record_json(&quiet_record(1));
    with_unknown_nested_field["rounds"][0]["comment"] = json!("hello");
    let mut without_field = record_json(&quiet_record(1));
    without_field
        .as_object_mut()
        .expect("a record is an object")
        .remove("final_round");
    let cases = [
        ("empty file", String::new()),
        ("other JSON", "[]".to_owned()),
        ("unknown field", with_unknown_field.to_string()),
        (
            "unknown nested field",
            with_unknown_nested_field.to_string(),
        ),
        ("missing field", without_field.to_string()),
        (
            "text after the record",
            format!("{} {{}}", record_json(&quiet_record(1))),
        ),
    ];
    let directory = ScratchDirectory::new();
    for (case, text) in cases {
        let path = directory.write("record.json", &text);
        let error = load_record(&path).expect_err(case);
        assert_eq!(error.code, GymErrorCode::RecordLoad, "{case}");
    }
}

/// A file that does not exist is refused.
#[test]
fn missing_file_is_refused() {
    let directory = ScratchDirectory::new();
    let error = load_record(&directory.path().join("nothing.json")).expect_err("no such file");
    assert_eq!(error.code, GymErrorCode::RecordLoad);
}

/// Two records of one game are written byte by byte alike, with the parts in the order of the
/// design.
#[test]
fn record_is_written_in_a_fixed_field_order() {
    let record_text = || {
        let record = play_script(small_war(), Vec::new(), &stop_after(1));
        serde_json::to_string(&record).expect("a record has a JSON form")
    };
    let text = record_text();
    assert_eq!(text, record_text());
    let positions = ["scenario_id", "seed", "outcome", "rounds", "capitulations"]
        .map(|key| text.find(&format!("\"{key}\":")).expect(key));
    assert!(positions.is_sorted(), "{positions:?}");
}

/// An absent commit is written as `null`.
#[test]
fn absent_commit_is_written_as_null() {
    let record = record_json(&quiet_record(1));
    assert_eq!(record.get("baseline_commit"), Some(&Value::Null));
}

/// Kept steps have the form of the seat protocol.
#[test]
fn kept_steps_have_the_form_of_the_protocol() {
    let options = GameOptions {
        keep_steps: true,
        ..stop_after(1)
    };
    let turns = vec![(1, UK, vec![entrench("uk_rear")])];
    let record = record_json(&play_script(small_war(), turns, &options));
    assert_eq!(
        record["steps"],
        json!([
            {
                "kind": "action",
                "action": {
                    "domain": "ground",
                    "action": { "kind": "entrench_unit", "unit_id": "uk_rear" }
                }
            },
            { "kind": "end_turn" },
            { "kind": "end_turn" }
        ])
    );
}

/// A field inside the outcome that a record does not have is refused like any other.
#[test]
fn unknown_field_in_the_outcome_is_refused() {
    let mut record = record_json(&quiet_record(1));
    record["outcome"]["Victory"]["comment"] = json!("hello");
    let directory = ScratchDirectory::new();
    let path = directory.write("record.json", &record.to_string());
    let error = load_record(&path).expect_err("the outcome has no comment");
    assert_eq!(error.code, GymErrorCode::RecordLoad);
}

/// A record without the keys of optional values loads, and the values read as absent.
#[test]
fn missing_optional_keys_read_as_absent() {
    let options = GameOptions {
        keep_steps: true,
        ..stop_after(1)
    };
    let mut record = record_json(&play_script(small_war(), Vec::new(), &options));
    let keys = record.as_object_mut().expect("a record is an object");
    for key in ["steps", "final_state_hash"] {
        let removed = keys.remove(key);
        assert!(removed.is_some_and(|value| !value.is_null()), "{key}");
    }
    let directory = ScratchDirectory::new();
    let path = directory.write("record.json", &record.to_string());
    let loaded = load_record(&path).expect("the keys are optional");
    assert_eq!((loaded.steps, loaded.final_state_hash), (None, None));
}
