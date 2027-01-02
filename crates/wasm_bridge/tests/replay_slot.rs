//! The replay slot (design §2.2.10, §2.4.1; INV-8): a finished match is watched turn by turn beside
//! the live match, and an unfinished one is not opened.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, MATCH_ID, answer, bridge_with_match, bridge_with_scenario, failure, failure_code,
    match_status, send_operations, state_hash,
};
use common::protocol_fixtures::tiny_two_power_bundle;
use serde_json::{Value, json};
use wasm_bridge::BridgeCore;

/// Turns of the finished match: two powers, two rounds.
const TURNS: usize = 4;

/// Plays a match of two rounds to its end without orders and returns it with the state hash at
/// every boundary, the first one before any turn.
fn finished_match() -> (BridgeCore, Vec<Value>) {
    let mut bridge = bridge_with_match(&tiny_two_power_bundle(2), BOTH_SIDES);
    let mut state_hashes = vec![state_hash(&mut bridge)];
    for _ in 0..TURNS {
        send_operations(&mut bridge, &["end_turn"]);
        state_hashes.push(state_hash(&mut bridge));
    }
    (bridge, state_hashes)
}

/// Plays a match to its end and opens its replay beside it.
fn bridge_with_replay() -> BridgeCore {
    let (mut bridge, _) = finished_match();
    answer(bridge.open_replay_from_match());
    bridge
}

/// Moves the replay and returns its status.
fn move_to(bridge: &mut BridgeCore, request: &Value) -> Value {
    answer(bridge.move_replay(&request.to_string()))
}

/// The replay of a finished match opens before its first turn and does not touch the live match.
#[test]
fn replay_opens_at_turn_zero_beside_the_live_match() {
    let (mut bridge, state_hashes) = finished_match();
    let live = match_status(&mut bridge);
    let status = answer(bridge.open_replay_from_match());
    assert_eq!(
        status,
        json!({
            "match_id": MATCH_ID,
            "turn_seq": 0,
            "latest_turn_seq": TURNS,
            "turn": 1,
            "active_side": "allies",
            "active_power": "uk",
            "victor": null,
            "state_hash": state_hashes[0],
            "view_epoch": 2,
        })
    );
    assert_eq!(match_status(&mut bridge), live);
}

/// Every position shows the state that the live match had there, whichever way it is reached.
#[test]
fn every_position_has_the_state_of_the_live_match() {
    let (mut bridge, state_hashes) = finished_match();
    answer(bridge.open_replay_from_match());
    let forward = json!({ "kind": "step_forward" });
    let backward = json!({ "kind": "step_backward" });
    let moves = [
        (forward.clone(), 1),
        (json!({ "kind": "to_turn", "turn_seq": 4 }), 4),
        (backward, 3),
        (json!({ "kind": "to_turn", "turn_seq": 0 }), 0),
    ];
    for (request, turn_seq) in moves {
        let status = move_to(&mut bridge, &request);
        assert_eq!(status["turn_seq"], turn_seq, "{request}");
        assert_eq!(status["state_hash"], state_hashes[turn_seq], "{request}");
        assert_eq!(answer(bridge.get_replay_status()), status);
    }
}

/// The victor appears at the end of the replay, not before.
#[test]
fn last_position_shows_the_victor() {
    let mut bridge = bridge_with_replay();
    let before_the_end = move_to(&mut bridge, &json!({ "kind": "to_turn", "turn_seq": 3 }));
    assert_eq!(before_the_end["victor"], Value::Null);
    let end = move_to(&mut bridge, &json!({ "kind": "step_forward" }));
    assert_eq!(end["victor"], match_status(&mut bridge)["victor"]);
}

/// A move past either end is refused and leaves the position.
#[test]
fn move_past_an_end_is_refused() {
    let mut bridge = bridge_with_replay();
    let cases = [
        (0, json!({ "kind": "step_backward" })),
        (0, json!({ "kind": "to_turn", "turn_seq": 5 })),
        (4, json!({ "kind": "step_forward" })),
    ];
    for (position, request) in cases {
        move_to(
            &mut bridge,
            &json!({ "kind": "to_turn", "turn_seq": position }),
        );
        let error = failure(bridge.move_replay(&request.to_string()));
        assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR", "{request}");
        assert_eq!(
            error["match_protocol_error_code"], "REPLAY_TURN_OUT_OF_RANGE",
            "{request}"
        );
        assert_eq!(answer(bridge.get_replay_status())["turn_seq"], position);
    }
}

/// A match that is still running is not replayed, from the live match or from any save of it,
/// because a save holds both sides' secrets.
#[test]
fn unfinished_match_is_not_replayed() {
    let mut bridge = bridge_with_match(&tiny_two_power_bundle(2), BOTH_SIDES);
    assert_eq!(
        failure_code(bridge.open_replay_from_match()),
        "REPLAY_NOT_FINISHED"
    );
    for operation in ["begin_stage2", "finish_stage2"] {
        let save = bridge.save_match().expect("the match is saved");
        let refusal = bridge.open_replay_from_save(&save);
        assert_eq!(failure_code(refusal), "REPLAY_NOT_FINISHED");
        send_operations(&mut bridge, &[operation]);
    }
}

/// A save of a finished match is replayed without a live match.
#[test]
fn replay_of_a_save_needs_no_live_match() {
    let (mut finished, state_hashes) = finished_match();
    let save = finished.save_match().expect("the match is saved");
    let mut bridge = bridge_with_scenario(&tiny_two_power_bundle(2));
    let status = answer(bridge.open_replay_from_save(&save));
    assert_eq!(status["latest_turn_seq"], TURNS);
    assert_eq!(status["state_hash"], state_hashes[0]);
    assert_eq!(failure_code(bridge.get_match_status()), "MATCH_NOT_OPEN");
}

/// A replay that is opened anew replaces the open one; a refused one does not.
#[test]
fn only_a_successful_opening_replaces_the_open_replay() {
    let mut bridge = bridge_with_replay();
    let moved = move_to(&mut bridge, &json!({ "kind": "step_forward" }));
    let _ = failure(bridge.open_replay_from_save(b"no save"));
    assert_eq!(answer(bridge.get_replay_status()), moved);
    let reopened = answer(bridge.open_replay_from_match());
    assert_eq!([&reopened["turn_seq"], &reopened["view_epoch"]], [0, 3]);
}

/// Each side's view and the whole map can be read at the replay's position.
#[test]
fn replay_shows_each_side_and_the_whole_map() {
    let mut bridge = bridge_with_replay();
    move_to(&mut bridge, &json!({ "kind": "to_turn", "turn_seq": 2 }));
    for side in BOTH_SIDES {
        let view = answer(bridge.get_replay_fow_view(side));
        assert_eq!(
            [&view["viewing_side"], &view["turn"]],
            [&json!(side), &json!(2)]
        );
    }
    assert_eq!(answer(bridge.get_observer_view("replay"))["turn"], 2);
}

/// Render data of a replay carries the replay's epoch and may be read for any viewer.
#[test]
fn render_data_of_a_replay_carries_its_own_epoch() {
    let mut bridge = bridge_with_replay();
    let viewers = [
        json!({ "kind": "side", "side_id": "axis" }),
        json!({ "kind": "observer" }),
    ];
    for viewer in viewers {
        let request = json!({ "source": "replay", "viewer": viewer });
        let render_data = answer(bridge.get_render_data(&request.to_string()));
        assert_eq!(render_data["view_epoch"], 2, "{request}");
        assert_eq!(
            render_data["is_observer"],
            json!(viewer["kind"] == "observer")
        );
    }
}

/// A side that the scenario does not have gives the refusal of `fog_of_war`.
#[test]
fn replay_view_of_an_unknown_side_is_refused() {
    let error = failure(bridge_with_replay().get_replay_fow_view("martians"));
    assert_eq!(error["code"], "FOW_ERROR");
    assert_eq!(error["fow_error_code"], "UNKNOWN_SIDE");
}

/// Closing the replay keeps the live match.
#[test]
fn closed_replay_leaves_the_live_match() {
    let mut bridge = bridge_with_replay();
    let live = match_status(&mut bridge);
    assert!(bridge.close_replay().is_ok());
    assert_eq!(failure_code(bridge.get_replay_status()), "REPLAY_NOT_OPEN");
    assert_eq!(match_status(&mut bridge), live);
}
