//! The game loop on native Rust and on `wasm32` (invariant INV-9, goal G-3): the same small game
//! is played by the same `run_match` on both targets. The hash that both must share is checked on
//! the real pack in `crates/europe_atlantic_harness`.

mod common;

use common::scenario::{MATCH_SEED, match_job, small_war};
use standard_ai::{MatchOptions, MatchOutcome, run_match};

/// A small game ends with a victor, its log replays to the same hash, and a second game is equal.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn a_small_game_is_played_and_repeated() {
    let options = MatchOptions {
        verify_replay: true,
        ..MatchOptions::default()
    };
    let job = match_job(small_war(), MATCH_SEED);

    let summary = run_match(&job, &options);

    let outcome = &summary.outcome;
    assert!(
        matches!(outcome, MatchOutcome::Victory { .. }),
        "{outcome:?}"
    );
    assert_eq!(summary.replay_verified, Some(true));
    assert_eq!(summary, run_match(&job, &options));
}
