//! Two hosts play the real scenario by exchanging turn bundles (G-12): each has one local side and
//! plays its own powers with the Standard AI. What is refused or already applied is checked on a
//! small scenario in `turn_bundles.rs`.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{answer, current_round, match_status, start_request, state_hash};
use europe_atlantic_harness::recorded::PACK_ARCHIVE;
use wasm_bridge::BridgeCore;

/// Rounds that the two hosts play.
const ROUNDS: u64 = 3;
/// Most turns in these rounds: the scenario has six powers.
const MAX_POWER_TURNS: u64 = 6 * ROUNDS;

/// Starts the real scenario on a host that plays `side` only.
fn host_of(side: &str) -> BridgeCore {
    let mut bridge = BridgeCore::new();
    answer(bridge.load_scenario(PACK_ARCHIVE));
    answer(bridge.start_match(&start_request(&[side]).to_string()));
    bridge
}

/// Lets `player` play the active power and hands the closed turn over to `receiver`.
fn play_and_exchange(player: &mut BridgeCore, receiver: &mut BridgeCore) {
    let played = answer(player.play_standard_ai_turn("{}"));
    let turn_seq = played["turn_seq"].as_u64().expect("a turn number");
    let turn_seq = u32::try_from(turn_seq).expect("a small turn number");
    let bundle = player
        .export_turn_bundle(turn_seq)
        .expect("the turn is exported");
    let report = answer(receiver.import_turn_bundle(&bundle));
    assert_eq!(report["outcome"], "applied", "turn {turn_seq}");
}

/// After every exchange both hosts stand at the same state, for three rounds.
#[test]
fn hosts_that_exchange_turn_bundles_stay_at_the_same_state() {
    let mut allied_host = host_of("allies");
    let mut axis_host = host_of("axis");
    let mut turns_played = 0;
    while current_round(&mut allied_host) <= ROUNDS {
        turns_played += 1;
        assert!(turns_played <= MAX_POWER_TURNS, "the rounds do not end");
        if match_status(&mut allied_host)["active_side_id"] == "allies" {
            play_and_exchange(&mut allied_host, &mut axis_host);
        } else {
            play_and_exchange(&mut axis_host, &mut allied_host);
        }
        assert_eq!(
            state_hash(&mut allied_host),
            state_hash(&mut axis_host),
            "turn {turns_played}"
        );
    }
    assert!(turns_played > ROUNDS, "{turns_played}");
}
