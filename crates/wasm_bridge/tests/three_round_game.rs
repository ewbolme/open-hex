//! The recorded game of three rounds on the real pack through the bridge (G-9; INV-1). The same
//! test runs natively and on `wasm32`, so both end in the hash that `europe_atlantic_harness`
//! records.

mod common;

use common::bridge::{BOTH_SIDES, MATCH_SEED_HEX, answer, match_status, state_hash};
use europe_atlantic_harness::recorded::{
    AI_THREE_ROUND_STATE_HASH, PACK_ARCHIVE, RECORDED_MATCH_SEED,
};
use serde_json::json;
use wasm_bridge::BridgeCore;

/// Rounds of the recorded game.
const ROUNDS: u64 = 3;

/// The Standard AI plays every power for three rounds and reaches the recorded state.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn three_rounds_of_the_standard_ai_end_in_the_recorded_state() {
    assert_eq!(MATCH_SEED_HEX, format!("{RECORDED_MATCH_SEED:016x}"));
    let mut bridge = BridgeCore::new();
    answer(bridge.load_scenario(PACK_ARCHIVE));
    let request = json!({ "match_seed": MATCH_SEED_HEX, "local_sides": BOTH_SIDES });
    answer(bridge.start_match(&request.to_string()));
    while match_status(&mut bridge)["turn"].as_u64() <= Some(ROUNDS) {
        let played = answer(bridge.play_standard_ai_turn("{}"));
        assert!(played["ai_error"].is_null(), "{}", played["ai_error"]);
    }
    assert_eq!(state_hash(&mut bridge), AI_THREE_ROUND_STATE_HASH);
}
