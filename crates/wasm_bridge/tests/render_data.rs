//! Render data of the live match (design §2.4; INV-5): which chunks are named and sent, the cache
//! rules, and equality with the slice of `fog_of_war`.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, MATCH_ID, answer, bridge_with_match, failure, failure_code, render_request, send,
    send_accepted, send_operations, start_request,
};
use common::catalog::INFANTRY;
use common::orders::{apply_request, entrench};
use common::scenario::{MATCH_SEED, UK_MAIN, add_ground_unit, at, front_bundle, static_scenario};
use match_protocol::MatchSession;
use serde_json::{Value, json};
use sim_core::{HexRect, ScenarioBundle};
use wasm_bridge::BridgeCore;

/// Builds a map of 40 by 20 hexes, which is three chunks wide and two high, with one British unit
/// in the first chunk.
fn six_chunk_bundle() -> ScenarioBundle {
    let mut bundle = front_bundle(40, 20);
    add_ground_unit(&mut bundle, "british", INFANTRY, UK_MAIN, at(3, 3));
    bundle
}

/// Starts a match on the map of six chunks.
fn six_chunk_match() -> BridgeCore {
    bridge_with_match(&six_chunk_bundle(), BOTH_SIDES)
}

/// Builds a request for the whole map as `side` sees it.
fn side_request(side: &str) -> Value {
    render_request("live", &json!({ "kind": "side", "side_id": side }))
}

/// Reads the whole map for the Allies without holding anything.
fn whole_map(bridge: &mut BridgeCore) -> Value {
    answer(bridge.get_render_data(&side_request("allies").to_string()))
}

/// Builds a viewport from its smallest and its largest column and row.
fn viewport([min_x, min_y, max_x, max_y]: [u16; 4]) -> Value {
    json!({ "min_x": min_x, "min_y": min_y, "max_x": max_x, "max_y": max_y })
}

/// Reads the part of the map inside the viewport `corners` for the Allies.
fn map_in(bridge: &mut BridgeCore, corners: [u16; 4]) -> Value {
    let mut request = side_request("allies");
    request["viewport"] = viewport(corners);
    answer(bridge.get_render_data(&request.to_string()))
}

/// Builds a request for the whole map that holds the chunks which `received` brought.
fn request_holding(received: &Value) -> Value {
    let chunks = received["chunks"].as_array().expect("a list of chunks");
    let held = chunks.iter().map(
        |chunk| json!({ "chunk_id": chunk["chunk_id"], "chunk_revision": chunk["chunk_revision"] }),
    );
    let mut request = side_request("allies");
    request["held_epoch"] = received["view_epoch"].clone();
    request["held_chunks"] = held.collect();
    request
}

/// Lists the identifiers of the chunks that `render_data` brings.
fn sent_chunks(render_data: &Value) -> Vec<u64> {
    let chunks = render_data["chunks"].as_array().expect("a list of chunks");
    chunks
        .iter()
        .map(|chunk| chunk["chunk_id"].as_u64().expect("a number"))
        .collect()
}

/// A caller that holds nothing gets every chunk of the map in ascending order, and all that
/// `fog_of_war` knows beside the chunks.
#[test]
fn whole_map_equals_the_slice_of_the_engine() {
    let session = MatchSession::new(static_scenario(six_chunk_bundle()), MATCH_ID, MATCH_SEED)
        .expect("fixture: the match starts");
    let map = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 39,
        max_y: 19,
    };
    let side = session.active_side_id().clone();
    let mut expected = json!(session.render_slice(&side, map).expect("fixture: a slice"));
    expected["view_epoch"] = json!(1);
    expected["chunk_ids"] = json!([0, 1, 2, 3, 4, 5]);
    assert_eq!(whole_map(&mut six_chunk_match()), expected);
}

/// Only chunks that meet the viewport are named and sent, and the viewport is cut to the map.
#[test]
fn viewport_limits_the_chunks_and_is_cut_to_the_map() {
    let cases = [
        ("one chunk", [0, 0, 15, 15], [0, 0, 15, 15], vec![0]),
        (
            "edge of two chunks",
            [15, 0, 16, 0],
            [15, 0, 16, 0],
            vec![0, 1],
        ),
        (
            "past the map",
            [30, 17, 500, 500],
            [30, 17, 39, 19],
            vec![4, 5],
        ),
        ("one hex", [39, 19, 39, 19], [39, 19, 39, 19], vec![5]),
    ];
    let mut bridge = six_chunk_match();
    for (case, asked, cut, chunk_ids) in cases {
        let render_data = map_in(&mut bridge, asked);
        assert_eq!(render_data["chunk_ids"], json!(chunk_ids), "{case}");
        assert_eq!(sent_chunks(&render_data), chunk_ids, "{case}");
        assert_eq!(render_data["viewport"], viewport(cut), "{case}");
    }
}

/// A viewport that is inverted or lies off the map has no chunks, which is no error.
#[test]
fn viewport_without_a_hex_of_the_map_has_no_chunks() {
    let mut bridge = six_chunk_match();
    for (case, corners) in [
        ("inverted", [16, 0, 15, 15]),
        ("inverted inside one chunk", [5, 0, 3, 15]),
        ("off the map", [40, 20, 50, 30]),
    ] {
        let render_data = map_in(&mut bridge, corners);
        assert_eq!(render_data["chunk_ids"], json!([]), "{case}");
        assert_eq!(render_data["chunks"], json!([]), "{case}");
    }
}

/// Chunks that the caller already holds are named and not sent again; the rest of the answer is
/// complete.
#[test]
fn held_chunks_are_not_sent_again() {
    let mut bridge = six_chunk_match();
    let first = whole_map(&mut bridge);
    let second = answer(bridge.get_render_data(&request_holding(&first).to_string()));
    let mut expected = first.clone();
    expected["chunks"] = json!([]);
    assert_eq!(second, expected);
}

/// After one order only the chunk in which something changed is sent.
#[test]
fn changed_chunk_alone_is_sent_after_an_order() {
    let mut bridge = six_chunk_match();
    let first = whole_map(&mut bridge);
    send_accepted(&mut bridge, &apply_request(&entrench("british")));
    let second = answer(bridge.get_render_data(&request_holding(&first).to_string()));
    assert_eq!(sent_chunks(&second), [0]);
}

/// Chunks held under the epoch of an earlier match count for nothing, though their revisions look
/// current.
#[test]
fn chunks_of_another_view_epoch_are_ignored() {
    let mut bridge = six_chunk_match();
    let first = whole_map(&mut bridge);
    answer(bridge.start_match(&start_request(BOTH_SIDES).to_string()));
    let second = answer(bridge.get_render_data(&request_holding(&first).to_string()));
    assert_eq!(second["view_epoch"], 2);
    assert_eq!(sent_chunks(&second), [0, 1, 2, 3, 4, 5]);
}

/// A caller may not hold one chunk twice.
#[test]
fn chunk_held_twice_is_refused() {
    let held = json!({ "chunk_id": 0, "chunk_revision": 1 });
    let mut request = side_request("allies");
    request["held_epoch"] = json!(1);
    request["held_chunks"] = json!([held, held]);
    let refusal = six_chunk_match().get_render_data(&request.to_string());
    assert_eq!(failure_code(refusal), "INVALID_REQUEST");
}

/// A live match shows its map to local sides only.
#[test]
fn map_of_a_side_that_is_not_local_is_refused() {
    let mut bridge = bridge_with_match(&six_chunk_bundle(), &["allies"]);
    let refusal = bridge.get_render_data(&side_request("axis").to_string());
    assert_eq!(failure_code(refusal), "SIDE_NOT_LOCAL");
}

/// The map without fog is refused while the match is running, though both sides are local.
#[test]
fn observer_map_of_a_running_match_is_refused() {
    let request = render_request("live", &json!({ "kind": "observer" }));
    let error = failure(six_chunk_match().get_render_data(&request.to_string()));
    assert_eq!(error["code"], "FOW_ERROR");
    assert_eq!(error["fow_error_code"], "OBSERVER_NOT_ALLOWED");
}

/// In the strategic stage the map of the active side can be read and that of the other cannot.
#[test]
fn strategic_stage_shows_the_map_of_the_active_side_only() {
    let mut bridge = six_chunk_match();
    send_operations(&mut bridge, &["begin_stage2"]);
    let _ = whole_map(&mut bridge);
    let error = failure(bridge.get_render_data(&side_request("axis").to_string()));
    assert_eq!(error["code"], "FOW_ERROR");
    assert_eq!(error["fow_error_code"], "STAGE_VIOLATION");
}

/// An order that is refused raises no revision: nothing is sent again.
#[test]
fn refused_order_changes_no_chunk() {
    let mut bridge = six_chunk_match();
    let first = whole_map(&mut bridge);
    let _ = send(&mut bridge, &apply_request(&entrench("nobody")));
    let second = answer(bridge.get_render_data(&request_holding(&first).to_string()));
    assert!(sent_chunks(&second).is_empty());
}
