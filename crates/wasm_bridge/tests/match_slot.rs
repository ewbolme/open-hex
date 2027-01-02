//! Starting a match and reading its status (design §2.2.5, §2.4.1, §2.7.1).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, MATCH_ID, MATCH_SEED_HEX, answer, bridge_with_scenario, failure, failure_code,
    match_status, send_operations, start_request, state_hash,
};
use common::protocol_fixtures::sandbox_bundle;
use common::scenario::{overflowing_economy, small_war};
use common::sessions::{sandbox_match, small_war_match};
use serde_json::{Value, json};

/// Builds a valid start request and puts `value` into its field `field`.
fn start_request_with(field: &str, value: Value) -> String {
    let mut request = start_request(BOTH_SIDES);
    request[field] = value;
    request.to_string()
}

/// A new match stands before its first turn with nothing recorded, in the first view epoch.
#[test]
fn starting_a_match_answers_with_its_status() {
    let mut bridge = bridge_with_scenario(&small_war());
    let status = answer(bridge.start_match(&start_request(BOTH_SIDES).to_string()));
    assert_eq!(
        status,
        json!({
            "match_id": MATCH_ID,
            "match_seed": MATCH_SEED_HEX,
            "local_sides": ["allies", "axis"],
            "turn_seq": 0,
            "turn": 1,
            "active_side_id": "allies",
            "active_power": "uk",
            "stage": "turn_start",
            "open_turn_steps": 0,
            "sealed": false,
            "victor": null,
            "victory_points": { "allies": 13, "axis": 12 },
            "view_epoch": 1,
        })
    );
}

/// Inside the strategic stage the engine gives no victory points; the steps taken are counted.
#[test]
fn status_in_the_strategic_stage_counts_the_step_and_has_no_victory_points() {
    let mut bridge = small_war_match();
    send_operations(&mut bridge, &["begin_stage2"]);
    let status = match_status(&mut bridge);
    assert_eq!(status["stage"], "stage2_strategic");
    assert_eq!(status["open_turn_steps"], 1);
    assert_eq!(status["victory_points"], Value::Null);
}

/// A match played on one host needs no identifier and gets one made of its seed.
#[test]
fn match_identifier_is_made_of_the_seed_when_every_side_is_local() {
    let mut bridge = bridge_with_scenario(&sandbox_bundle());
    let request = json!({ "match_seed": MATCH_SEED_HEX, "local_sides": BOTH_SIDES });
    let status = answer(bridge.start_match(&request.to_string()));
    assert_eq!(status["match_id"], format!("match-{MATCH_SEED_HEX}"));
}

/// A start request that breaks a rule of its type is refused.
#[test]
fn start_request_that_breaks_a_rule_is_refused() {
    let default_form = format!("match-{MATCH_SEED_HEX}");
    let cases = [
        ("no seed", json!({ "local_sides": BOTH_SIDES }).to_string()),
        ("short seed", start_request_with("match_seed", json!("793"))),
        ("upper-case seed", start_request_with("match_seed", json!("00000000000007AB"))),
        ("unknown field", start_request_with("difficulty", json!("hard"))),
        ("no local side", start_request_with("local_sides", json!([]))),
        ("side twice", start_request_with("local_sides", json!(["allies", "allies"]))),
        ("unknown side", start_request_with("local_sides", json!(["martians"]))),
        ("neutral side", start_request_with("local_sides", json!(["allies", "neutral_norway"]))),
        (
            "one local side without an identifier",
            json!({ "match_seed": MATCH_SEED_HEX, "local_sides": ["allies"] }).to_string(),
        ),
        (
            "one local side with an identifier of the default form",
            json!({ "match_seed": MATCH_SEED_HEX, "local_sides": ["allies"], "match_id": default_form })
                .to_string(),
        ),
    ];
    let mut bridge = bridge_with_scenario(&sandbox_bundle());
    for (case, request) in cases {
        assert_eq!(
            failure_code(bridge.start_match(&request)),
            "INVALID_REQUEST",
            "{case}"
        );
    }
}

/// An identifier that `match_protocol` refuses comes back with that crate's own code (INV-11 for
/// the credential).
#[test]
fn match_identifier_refused_by_match_protocol_passes_its_code() {
    let cases = [
        ("has a space", "INVALID_FORMAT"),
        ("sk-live1234567890abcdef", "CREDENTIAL_REJECTED"),
    ];
    let mut bridge = bridge_with_scenario(&sandbox_bundle());
    for (match_id, expected_code) in cases {
        let error = failure(bridge.start_match(&start_request_with("match_id", json!(match_id))));
        assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR", "{match_id}");
        assert_eq!(
            error["match_protocol_error_code"], expected_code,
            "{match_id}"
        );
    }
}

/// A scenario that loads and whose economy breaks the engine at once has no match; the refusal
/// passes the code of `match_protocol`.
#[test]
fn start_on_an_unplayable_scenario_is_refused() {
    let mut bridge = bridge_with_scenario(&overflowing_economy("uk"));
    let error = failure(bridge.start_match(&start_request(BOTH_SIDES).to_string()));
    assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR");
    assert_eq!(error["match_protocol_error_code"], "ENGINE_ERROR");
    assert_eq!(failure_code(bridge.get_match_status()), "MATCH_NOT_OPEN");
}

/// A start that fails leaves the match that is open as it was.
#[test]
fn refused_start_keeps_the_open_match() {
    let mut bridge = sandbox_match();
    send_operations(&mut bridge, &["begin_stage2"]);
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    let _ = failure(bridge.start_match(&start_request_with("match_id", json!("has a space"))));
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
}

/// A new match replaces the open one and takes the next view epoch.
#[test]
fn second_start_replaces_the_match_in_a_new_view_epoch() {
    let mut bridge = sandbox_match();
    send_operations(&mut bridge, &["end_turn"]);
    let status = answer(bridge.start_match(&start_request_with("match_id", json!("second"))));
    assert_eq!(
        [
            &status["match_id"],
            &status["turn_seq"],
            &status["view_epoch"]
        ],
        [&json!("second"), &json!(0), &json!(2)]
    );
}
