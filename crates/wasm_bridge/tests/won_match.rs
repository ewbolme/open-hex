//! A match that is won inside a turn (design §2.3.1, §2.3.2, §2.8; INV-2): the bridge closes the
//! won turn itself, takes no more orders, and opens both sides only once the match is sealed.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, answer, bridge_with_match, bridge_with_scenario, error_codes, failure,
    failure_code, match_status, planner_request, render_request, save, send, send_accepted,
    send_operations, state_hash, theater_request,
};
use common::orders::{apply_request, entrench, hold_theater_request, winning_answer};
use common::protocol_fixtures::mid_turn_victory_bundle;
use common::scenario::{MATCH_SEED, static_scenario};
use common::sessions::{ended_unsealed_bridge, load_request};
use common::staff::{dispatch_request, records_request};
use match_protocol::MatchSession;
use scenario_schema::ConditionExpr;
use serde_json::{Value, json};
use sim_core::ScenarioBundle;
use wasm_bridge::BridgeCore;

/// Plays the order that wins the match inside the first turn.
fn won_match(local_sides: &[&str]) -> BridgeCore {
    let mut bridge = bridge_with_match(&mid_turn_victory_bundle(), local_sides);
    let response = send_accepted(&mut bridge, &winning_answer());
    assert_eq!(response["kind"], "action_applied");
    bridge
}

/// Lists every envelope request that would change a match, for the British turn.
fn changing_requests() -> [Value; 5] {
    [
        json!({ "op": "begin_stage2" }),
        json!({ "op": "finish_stage2" }),
        apply_request(&entrench("uk_infantry_1")),
        hold_theater_request(MATCH_SEED),
        json!({ "op": "end_turn" }),
    ]
}

/// Asserts that every changing request is answered with the code of an ended match.
fn assert_orders_are_answered_as_ended(bridge: &mut BridgeCore) {
    for request in changing_requests() {
        let response = send(bridge, &request);
        let [_, fow_error_code, validation_code] = error_codes(&response);
        assert!(
            fow_error_code == "MATCH_ENDED" || validation_code == "MATCH_ENDED",
            "{request}: {response}"
        );
    }
}

/// The winning order closes its turn before it is answered.
#[test]
fn winning_order_seals_the_match() {
    let status = match_status(&mut won_match(BOTH_SIDES));
    let fields = ["victor", "sealed", "turn_seq", "open_turn_steps"];
    assert_eq!(
        fields.map(|field| &status[field]),
        [&json!("allies"), &json!(true), &json!(1), &json!(0)]
    );
}

/// The won turn is closed under its number and holds no end of turn.
#[test]
fn won_turn_is_closed_under_its_number() {
    let won_turn = answer(won_match(BOTH_SIDES).export_turn_bundle(1));
    assert_eq!(won_turn["header"]["idempotency_key"], "turn-1");
    let steps = won_turn["steps"].as_array().expect("a list of steps");
    assert!(
        steps.iter().all(|step| step["kind"] != "end_turn"),
        "{won_turn}"
    );
}

/// A plan sent after the victory gets the answer that the orchestrator takes for a victory.
#[test]
fn theater_plan_after_a_victory_is_answered_with_the_end_of_the_match() {
    let [_, _, _, execute_request, _] = changing_requests();
    let response = send(&mut won_match(BOTH_SIDES), &execute_request);
    assert_eq!(
        error_codes(&response),
        [
            &json!("TACTICAL_ERROR"),
            &json!("MATCH_ENDED"),
            &Value::Null
        ]
    );
}

/// Every order after the end says that the match has ended and changes nothing.
#[test]
fn orders_after_the_end_are_answered_as_ended() {
    let mut bridge = won_match(BOTH_SIDES);
    let before = (match_status(&mut bridge), state_hash(&mut bridge));
    assert_orders_are_answered_as_ended(&mut bridge);
    assert_eq!((match_status(&mut bridge), state_hash(&mut bridge)), before);
}

/// The local-side rule does not hide the end: the answer is the same on the host of the loser.
#[test]
fn orders_after_the_end_are_answered_as_ended_on_the_other_host_too() {
    let save = save(&mut won_match(BOTH_SIDES));
    let mut bridge = bridge_with_scenario(&mid_turn_victory_bundle());
    answer(bridge.load_match(&save, &load_request(&["axis"]).to_string()));
    assert_orders_are_answered_as_ended(&mut bridge);
}

/// The Standard AI and both planners refuse a match that has ended.
#[test]
fn standard_ai_refuses_an_ended_match() {
    let mut bridge = won_match(BOTH_SIDES);
    let request = theater_request("allies", "uk", 1, "uk_theater_west");
    assert_eq!(
        failure_code(bridge.play_standard_ai_turn("{}")),
        "MATCH_ENDED"
    );
    let strategic = bridge.plan_strategic_fallback(&planner_request("allies", "uk", 1).to_string());
    assert_eq!(failure_code(strategic), "MATCH_ENDED");
    let theater = bridge.plan_theater_fallback(&request.to_string());
    assert_eq!(failure_code(theater), "MATCH_ENDED");
}

/// Words of the German staff in [`match_won_in_the_second_round`].
const GERMAN_DISPATCH: &str = "Hold the Rhine.";

/// Plays a match in which the Allies win in the second round, after a German turn with a dispatch,
/// and loads it on the host of the Allies. Returns the bridge and the save.
fn match_won_in_the_second_round() -> (BridgeCore, Vec<u8>) {
    let bundle = late_victory_bundle();
    let mut bridge = bridge_with_match(&bundle, BOTH_SIDES);
    send_operations(&mut bridge, &["end_turn", "end_turn"]);
    let dispatch = dispatch_request("axis", "germany", GERMAN_DISPATCH).to_string();
    assert!(bridge.record_staff_dispatch(&dispatch).is_ok());
    send_operations(&mut bridge, &["end_turn"]);
    send_accepted(&mut bridge, &winning_answer());
    let sealed_save = save(&mut bridge);
    let mut allied_host = bridge_with_scenario(&bundle);
    answer(allied_host.load_match(&sealed_save, &load_request(&["allies"]).to_string()));
    (allied_host, sealed_save)
}

/// Moves the decision that wins the match to the second round.
fn late_victory_bundle() -> ScenarioBundle {
    let mut bundle = mid_turn_victory_bundle();
    for event in bundle.events.events.values_mut() {
        event.condition = ConditionExpr::TurnAtLeast { turn: 2 };
    }
    bundle
}

/// Loads the save of [`match_won_in_the_second_round`] natively.
fn native_match(sealed_save: &[u8]) -> MatchSession {
    MatchSession::from_save_bytes(static_scenario(late_victory_bundle()), sealed_save)
        .expect("fixture: a container of match_protocol")
}

/// Once the match is sealed, the host of one side may see everything without fog, as
/// `match_protocol` shows it for the same save.
#[test]
fn sealed_match_shows_the_view_without_fog() {
    let (mut bridge, sealed_save) = match_won_in_the_second_round();
    let native_view = native_match(&sealed_save).observer_view();
    assert_eq!(
        answer(bridge.get_observer_view("live")),
        json!(native_view.expect("fixture: a view"))
    );
}

/// The map without fog is the slice that `match_protocol` gives for the same save.
#[test]
fn sealed_match_shows_the_map_without_fog() {
    let (mut bridge, sealed_save) = match_won_in_the_second_round();
    let request = render_request("live", &json!({ "kind": "observer" })).to_string();
    let render_data = answer(bridge.get_render_data(&request));
    let map = serde_json::from_value(render_data["viewport"].clone()).expect("a rectangle");
    let native_slice = native_match(&sealed_save).observer_render_slice(map);
    let mut expected = json!(native_slice.expect("fixture: a slice"));
    for bridge_field in ["view_epoch", "chunk_ids"] {
        expected[bridge_field] = render_data[bridge_field].clone();
    }
    assert_eq!(render_data, expected);
}

/// The records of the other side can be read too.
#[test]
fn sealed_match_shows_the_records_of_the_other_side() {
    let (mut bridge, _) = match_won_in_the_second_round();
    let records = answer(bridge.get_staff_records(&records_request("live", "axis")));
    assert_eq!(records["dispatches"][0]["summary_text"], GERMAN_DISPATCH);
}

/// The turns of the other side can be exported too.
#[test]
fn sealed_match_hands_out_the_turns_of_the_other_side() {
    let (mut bridge, _) = match_won_in_the_second_round();
    let german_turn = answer(bridge.export_turn_bundle(3));
    assert_eq!(german_turn["header"]["active_side"], "axis");
}

/// A victory whose turn cannot be closed is still answered normally and shown as not sealed.
#[test]
fn victory_that_cannot_be_sealed_is_shown_as_not_sealed() {
    let status = match_status(&mut ended_unsealed_bridge(BOTH_SIDES));
    assert_eq!(
        [&status["victor"], &status["sealed"]],
        [&json!("allies"), &json!(false)]
    );
    assert_eq!([&status["turn_seq"], &status["open_turn_steps"]], [1, 1]);
}

/// Without the seal no order is taken either.
#[test]
fn orders_after_an_unsealed_victory_are_answered_as_ended() {
    assert_orders_are_answered_as_ended(&mut ended_unsealed_bridge(BOTH_SIDES));
}

/// Without the seal nothing crosses the sides, though the match has ended.
#[test]
fn unsealed_match_keeps_the_sides_apart() {
    let mut bridge = ended_unsealed_bridge(&["allies"]);
    let observer = render_request("live", &json!({ "kind": "observer" })).to_string();
    for error in [
        failure(bridge.get_observer_view("live")),
        failure(bridge.get_render_data(&observer)),
    ] {
        assert_eq!(error["code"], "FOW_ERROR");
        assert_eq!(error["fow_error_code"], "OBSERVER_NOT_ALLOWED");
    }
    let enemy = render_request("live", &json!({ "kind": "side", "side_id": "axis" }));
    assert_eq!(
        failure_code(bridge.get_render_data(&enemy.to_string())),
        "SIDE_NOT_LOCAL"
    );
    let records = bridge.get_staff_records(&records_request("live", "axis"));
    assert_eq!(failure_code(records), "SIDE_NOT_LOCAL");
}

/// A local side can still be read while the seal is missing.
#[test]
fn local_side_is_read_in_an_unsealed_match() {
    let mut bridge = ended_unsealed_bridge(&["allies"]);
    let request = json!({ "op": "get_fow_view", "side_id": "allies" });
    assert_eq!(send(&mut bridge, &request)["kind"], "fow_view");
}

/// Saving, exporting the won turn and opening the replay try the seal again and report why it
/// fails.
#[test]
fn methods_that_need_the_seal_report_why_it_fails() {
    let mut bridge = ended_unsealed_bridge(BOTH_SIDES);
    for (method, error) in [
        ("save_match", failure(bridge.save_match())),
        ("export_turn_bundle", failure(bridge.export_turn_bundle(2))),
        (
            "open_replay_from_match",
            failure(bridge.open_replay_from_match()),
        ),
    ] {
        assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR", "{method}");
        assert_eq!(
            error["match_protocol_error_code"], "IDEMPOTENCY_CONFLICT",
            "{method}"
        );
    }
}

/// While the seal is missing, the staff of the power that won may still record its last dispatch,
/// which belongs to the open turn.
#[test]
fn dispatch_for_the_open_turn_is_stored_in_an_unsealed_match() {
    let mut bridge = ended_unsealed_bridge(BOTH_SIDES);
    let request = dispatch_request("allies", "usa", "The war is over.");
    assert!(bridge.record_staff_dispatch(&request.to_string()).is_ok());
    let records = answer(bridge.get_staff_records(&records_request("live", "allies")));
    assert_eq!(records["dispatches"][0]["turn_seq"], 2);
}
