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
use sim_core::{CommandNodeId, MajorPowerId, RoleCommandNodeKind};
use standard_ai::{
    MatchOptions, MatchOutcome, MatchSummary, StandingOrderSummary, TurnOptions, play_power_turn,
};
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

/// What one power turn left behind.
struct PlayedTurn {
    /// Power and round, for messages.
    label: String,
    /// Result of the command-tree check after the turn.
    command_tree: Result<(), String>,
    /// Theatres of the power in the role topology.
    theaters: Vec<CommandNodeId>,
    /// Power and round that the summary must name.
    turn: (MajorPowerId, u32),
    /// Summary of the turn.
    summary: StandingOrderSummary,
}

/// The power turns of the same three rounds played by hand, once for all tests that look at each
/// turn, or the first error.
static POWER_TURNS: LazyLock<Result<Vec<PlayedTurn>, String>> = LazyLock::new(play_power_turns);

/// Returns the power turns of the first rounds.
fn power_turns() -> &'static [PlayedTurn] {
    POWER_TURNS.as_deref().expect("every power turn is played")
}

/// Plays three rounds turn by turn and examines the engine after each turn.
fn play_power_turns() -> Result<Vec<PlayedTurn>, String> {
    let mut engine = TurnEngine::from_scenario(released_pack().bundle, RECORDED_MATCH_SEED)
        .expect("fixture: the released pack starts a game");
    let options = TurnOptions {
        match_seed: RECORDED_MATCH_SEED,
        prior_standing_orders: None,
    };
    let mut turns = Vec::new();
    while engine.turn() <= ROUNDS {
        let power = engine.active_power().clone();
        let turn = engine.turn();
        let label = format!("{power} in round {turn}");
        let report =
            play_power_turn(&mut engine, &options).map_err(|error| format!("{label}: {error}"))?;
        let world = engine
            .world()
            .map_err(|error| format!("{label}: {error}"))?;
        turns.push(PlayedTurn {
            command_tree: world.verify_cinv6().map_err(|error| error.to_string()),
            theaters: theaters_of(&engine, &power),
            turn: (power, turn),
            summary: report.standing_orders,
            label,
        });
        engine.end_turn().map_err(|error| error.to_string())?;
    }
    Ok(turns)
}

/// Lists the theatres of `power` in node order.
fn theaters_of(engine: &TurnEngine, power: &MajorPowerId) -> Vec<CommandNodeId> {
    let nodes = &engine.role_topology().major_powers[power].command_tree;
    nodes
        .iter()
        .filter(|(_, node)| node.kind == RoleCommandNodeKind::TheaterBranchCommand)
        .map(|(theater, _)| theater.clone())
        .collect()
}

/// The command tree is sound after every power turn.
#[test]
fn every_power_turn_leaves_a_sound_command_tree() {
    for played in power_turns() {
        assert_eq!(played.command_tree, Ok(()), "{}", played.label);
    }
}

/// Every report holds a summary of the power and round played, with one entry per theatre.
#[test]
fn every_power_turn_leaves_a_summary_of_all_theatres() {
    for played in power_turns() {
        let summary = &played.summary;
        let entries: Vec<CommandNodeId> = summary
            .theater_directives
            .iter()
            .map(|entry| entry.theater_command_id.clone())
            .collect();
        assert!(!entries.is_empty(), "{}", played.label);
        assert_eq!(entries, played.theaters, "{}", played.label);
        let named_turn = (summary.major_power_id.clone(), summary.turn);
        assert_eq!(named_turn, played.turn, "{}", played.label);
    }
}

/// Every summary keeps to the caps of §2.4: texts, priorities and serialized size.
#[test]
fn every_summary_stays_within_its_caps() {
    for played in power_turns() {
        let (label, summary) = (&played.label, &played.summary);
        assert!(summary.national_intent.len() <= 1_024, "{label}");
        for entry in &summary.theater_directives {
            assert!(entry.objectives_summary.len() <= 256, "{label}");
            assert!((1..=5).contains(&entry.priority), "{label}");
        }
        let serialized = serde_json::to_string(summary).expect("serializable");
        assert!(serialized.len() < 16_384, "{label}");
    }
}
