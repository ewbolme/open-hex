//! The first three rounds of a Standard AI game on the released pack, in a debug build: legality,
//! repeatability, replay, the recorded hash and the command tree after every power turn
//! (`standard_ai` goals G-1, G-3 and G-6, invariants INV-2, INV-5, INV-6 and INV-7).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::sync::LazyLock;

use common::released_pack;
use europe_atlantic_harness::ai_game::play_released_pack;
use europe_atlantic_harness::recorded::{AI_THREE_ROUND_STATE_HASH, RECORDED_MATCH_SEED};
use fog_of_war::SimulationEngine;
use standard_ai::{MatchOptions, MatchOutcome, MatchSummary, TurnOptions, play_power_turn};
use turn_engine::TurnEngine;

/// Rounds that every game of this file plays.
const ROUNDS: u32 = 3;

/// The three-round game with the recorded seed, played once for all tests that read its record.
static FIRST_ROUNDS: LazyLock<MatchSummary> = LazyLock::new(play_first_rounds);

/// Plays the released pack for three rounds and replays the step log.
fn play_first_rounds() -> MatchSummary {
    let options = MatchOptions {
        round_limit: Some(ROUNDS),
        verify_replay: true,
        ..MatchOptions::default()
    };
    play_released_pack(RECORDED_MATCH_SEED, &options)
}

/// The game reaches the round limit without an error.
#[test]
fn the_first_rounds_are_played_without_a_failure() {
    assert_eq!(FIRST_ROUNDS.outcome, MatchOutcome::RoundLimitReached);
    assert_eq!(FIRST_ROUNDS.final_turn, Some(ROUNDS));
}

/// Replaying the step log without the AI gives the final hash of the game.
#[test]
fn the_step_log_replays_to_the_same_hash() {
    assert_eq!(FIRST_ROUNDS.replay_verified, Some(true));
}

/// A second game with the same seed gives an equal record.
#[test]
fn a_second_game_is_equal() {
    assert_eq!(FIRST_ROUNDS.outcome, MatchOutcome::RoundLimitReached);
    assert_eq!(play_first_rounds(), *FIRST_ROUNDS);
}

/// The final hash is the one that the harness records for native Rust and `wasm32`.
#[test]
fn the_final_hash_equals_the_recorded_value() {
    assert_eq!(
        FIRST_ROUNDS.final_state_hash.as_deref(),
        Some(AI_THREE_ROUND_STATE_HASH)
    );
}

/// After every power turn the command tree is sound and the report holds a summary of the power
/// that has played, with one entry per theatre.
#[test]
fn every_power_turn_leaves_a_sound_command_tree_and_a_summary() {
    let mut engine = TurnEngine::from_scenario(released_pack().bundle, RECORDED_MATCH_SEED)
        .expect("fixture: the released pack starts a game");
    let options = TurnOptions {
        match_seed: RECORDED_MATCH_SEED,
        prior_standing_orders: None,
    };
    while engine.turn() <= ROUNDS {
        let power = engine.active_power().clone();
        let turn = engine.turn();

        let report = play_power_turn(&mut engine, &options)
            .unwrap_or_else(|error| panic!("{power} in round {turn}: {error}"));

        let world = engine.world().expect("the session is sound");
        world
            .verify_cinv6()
            .unwrap_or_else(|error| panic!("{power} in round {turn}: {error}"));
        let summary = report.standing_orders;
        assert_eq!(summary.major_power_id, power);
        assert_eq!(summary.turn, turn);
        assert!(!summary.theater_directives.is_empty(), "{power}");
        engine.end_turn().expect("the turn ends");
    }
}
