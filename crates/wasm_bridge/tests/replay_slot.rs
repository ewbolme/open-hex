//! The replay slot (design §2.2.10, §2.4.1; INV-8): a finished match is watched turn by turn beside
//! the live match, and an unfinished one is not opened.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, MATCH_ID, answer, assert_map_is_slice, bridge_with_match, bridge_with_scenario,
    failure, failure_code, match_status, render_request, save, send_accepted, send_operations,
    state_hash,
};
use common::orders::{apply_request, entrench};
use common::protocol_fixtures::tiny_two_power_bundle;
use common::scenario::{slug, small_war, static_scenario};
use match_protocol::ReplaySession;
use serde_json::{Value, json};
use wasm_bridge::BridgeCore;

/// Turns of the finished match: two powers, two rounds.
const TURNS: usize = 4;
/// Room for the positions that a native replay keeps.
const NATIVE_CACHE_BYTES: u64 = 64 * 1024 * 1024;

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
        let save = save(&mut bridge);
        let refusal = bridge.open_replay_from_save(&save);
        assert_eq!(failure_code(refusal), "REPLAY_NOT_FINISHED");
        send_operations(&mut bridge, &[operation]);
    }
}

/// A save of a finished match is replayed without a live match.
#[test]
fn replay_of_a_save_needs_no_live_match() {
    let (mut finished, state_hashes) = finished_match();
    let save = save(&mut finished);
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

/// Plays a small war of two rounds in which a British unit entrenches in the third turn, and moves
/// its replay and a native one to the position before that turn. The finished match stays open
/// beside the replay.
fn replays_before_the_third_turn() -> (BridgeCore, ReplaySession) {
    let mut bundle = small_war();
    bundle.meta.calendar.max_rounds = 2;
    let mut bridge = bridge_with_match(&bundle, BOTH_SIDES);
    send_operations(&mut bridge, &["end_turn", "end_turn"]);
    send_accepted(&mut bridge, &apply_request(&entrench("uk_north_1")));
    send_operations(&mut bridge, &["end_turn", "end_turn"]);
    let finished_save = save(&mut bridge);
    let mut native_replay =
        ReplaySession::from_save_bytes(static_scenario(bundle), &finished_save, NATIVE_CACHE_BYTES)
            .expect("fixture: a container of match_protocol");
    native_replay.jump_to_turn(2).expect("fixture: turn 2");
    answer(bridge.open_replay_from_match());
    move_to(&mut bridge, &json!({ "kind": "to_turn", "turn_seq": 2 }));
    (bridge, native_replay)
}

/// Opens the finished save of the two-power scenario in `bridge`, which holds another scenario, and
/// returns the refusal.
fn refusal_of_a_foreign_save(bridge: &mut BridgeCore) -> Value {
    let (mut finished, _) = finished_match();
    let foreign_save = save(&mut finished);
    failure(bridge.open_replay_from_save(&foreign_save))
}

/// A finished save of another scenario is refused with the code of `match_protocol`.
#[test]
fn save_of_another_scenario_is_not_replayed() {
    let (mut bridge, _) = replays_before_the_third_turn();
    let error = refusal_of_a_foreign_save(&mut bridge);
    assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR");
    assert_eq!(error["match_protocol_error_code"], "SCENARIO_MISMATCH");
}

/// A finished save of another scenario leaves the open replay at its position.
#[test]
fn save_of_another_scenario_keeps_the_open_replay() {
    let (mut bridge, _) = replays_before_the_third_turn();
    let before = answer(bridge.get_replay_status());
    let _ = refusal_of_a_foreign_save(&mut bridge);
    assert_eq!(answer(bridge.get_replay_status()), before);
}

/// Each side's view at the replay's position is the one that `match_protocol` shows there.
#[test]
fn replay_shows_the_view_of_each_side_at_its_position() {
    let (mut bridge, native_replay) = replays_before_the_third_turn();
    for side in BOTH_SIDES {
        let native_view = native_replay.fow_view(&slug(side));
        assert_eq!(
            answer(bridge.get_replay_fow_view(side)),
            json!(native_view.expect("fixture: a view")),
            "{side}"
        );
    }
}

/// The view without fog is that of the replay's position too.
#[test]
fn replay_shows_the_view_without_fog_at_its_position() {
    let (mut bridge, native_replay) = replays_before_the_third_turn();
    let native_view = native_replay.observer_view();
    assert_eq!(
        answer(bridge.get_observer_view("replay")),
        json!(native_view.expect("fixture: a view"))
    );
}

/// The map without fog is that of the replay's position and not the last one, which the finished
/// match beside it shows.
#[test]
fn replay_shows_the_map_without_fog_at_its_position() {
    let (mut bridge, mut native_replay) = replays_before_the_third_turn();
    let request = render_request("replay", &json!({ "kind": "observer" })).to_string();
    let render_data = answer(bridge.get_render_data(&request));
    let map = serde_json::from_value(render_data["viewport"].clone()).expect("a rectangle");
    let slice_here = native_replay.observer_render_slice(map);
    native_replay.jump_to_turn(4).expect("fixture: the end");
    let last_slice = native_replay.observer_render_slice(map);
    let units = "/chunks/0/detailed_ground_units";
    assert_ne!(
        render_data.pointer(units),
        json!(last_slice.expect("fixture: a slice")).pointer(units)
    );
    assert_map_is_slice(&render_data, &slice_here.expect("fixture: a slice"));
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
        let request = render_request("replay", &viewer);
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
