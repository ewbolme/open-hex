//! How a game of `run_match` ends: victory, round limit, failure, replay verification and
//! repeatability (design §2.2.5, goals G-2 and G-3, invariants INV-1 and INV-2). What the record
//! counts is in `match_records.rs`.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::match_summaries::assert_no_final_values;
use common::scenario::{MATCH_SEED, match_job, overflowing_economy, short_war, slug, small_war};
use sim_core::PlayableSide;
use standard_ai::{MatchOptions, MatchOutcome, MatchSummary, StandardAiErrorCode, run_match};

/// Last round of [`small_war`].
const MAX_ROUNDS: u32 = 4;

/// Plays the small war with `options`.
fn play_small_war(options: &MatchOptions) -> MatchSummary {
    run_match(&match_job(small_war(), MATCH_SEED), options)
}

/// Options that stop the game after `round_limit`.
fn limited_to(round_limit: u32) -> MatchOptions {
    MatchOptions {
        round_limit: Some(round_limit),
        ..MatchOptions::default()
    }
}

/// Tells whether the game ended with a victor.
fn has_victor(summary: &MatchSummary) -> bool {
    matches!(summary.outcome, MatchOutcome::Victory { .. })
}

/// A game without a limit ends with a victor by the last round of the scenario and has all final
/// values.
#[test]
fn a_game_ends_with_a_victor() {
    let summary = play_small_war(&MatchOptions::default());

    assert!(has_victor(&summary), "{:?}", summary.outcome);
    assert!(summary.final_turn.is_some_and(|turn| turn <= MAX_ROUNDS));
    assert!(summary.allied_victory_points.is_some());
    assert!(summary.axis_victory_points.is_some());
    let hash = summary.final_state_hash.expect("a final hash");
    let is_lower_hex = |character: char| matches!(character, '0'..='9' | 'a'..='f');
    assert_eq!(hash.len(), 64);
    assert!(hash.chars().all(is_lower_hex), "{hash}");
}

/// The side that takes the only enemy capital wins before the last round.
#[test]
fn taking_the_enemy_capital_wins_the_game() {
    let bundle = short_war();
    let max_rounds = bundle.meta.calendar.max_rounds;

    let summary = run_match(&match_job(bundle, MATCH_SEED), &MatchOptions::default());

    assert_eq!(
        summary.outcome,
        MatchOutcome::Victory {
            side: PlayableSide::Allies
        }
    );
    assert!(summary.final_turn.is_some_and(|turn| turn < max_rounds));
}

/// A game with the limit N is stopped after the last power turn of round N.
#[test]
fn a_round_limit_stops_the_game_after_that_round() {
    let summary = play_small_war(&limited_to(2));

    assert_eq!(summary.outcome, MatchOutcome::RoundLimitReached);
    assert_eq!(summary.final_turn, Some(2));
    assert_eq!(summary.power_turns, 4, "two powers play two rounds");
    assert!(summary.final_state_hash.is_some());
    assert!(summary.allied_victory_points.is_some());
}

/// A limit at or beyond the last round does not change the game, which ends with its victor.
#[test]
fn a_late_round_limit_does_not_change_the_game() {
    let unlimited = play_small_war(&MatchOptions::default());
    assert!(has_victor(&unlimited), "{:?}", unlimited.outcome);

    for round_limit in [MAX_ROUNDS, MAX_ROUNDS + 10] {
        assert_eq!(
            play_small_war(&limited_to(round_limit)),
            unlimited,
            "limit {round_limit}"
        );
    }
}

/// On request the log of a finished and of a stopped game is replayed without the AI and gives
/// the same hash; otherwise the record says nothing about it.
#[test]
fn a_requested_replay_confirms_the_final_hash() {
    for (case, round_limit, verify_replay, expected) in [
        ("finished game", None, true, Some(true)),
        ("stopped game", Some(2), true, Some(true)),
        ("not requested", Some(1), false, None),
    ] {
        let summary = play_small_war(&MatchOptions {
            round_limit,
            verify_replay,
            ..MatchOptions::default()
        });
        assert!(summary.final_state_hash.is_some(), "{case}: the game ended");
        assert_eq!(summary.replay_verified, expected, "{case}");
    }
}

/// The same scenario and seed give the same record, step log included.
#[test]
fn the_same_seed_gives_the_same_game() {
    let options = MatchOptions {
        verify_replay: true,
        keep_steps: true,
        record_rounds: true,
        ..MatchOptions::default()
    };

    let summary = play_small_war(&options);

    assert!(has_victor(&summary), "{:?}", summary.outcome);
    assert_eq!(summary, play_small_war(&options));
}

/// The engine breaks when the first British turn ends, because the German economy that it starts then
/// overflows. The record names that turn, counts it, and has neither final values nor the result of a
/// replay.
#[test]
fn a_failure_in_the_middle_of_a_game_keeps_what_was_counted() {
    let job = match_job(overflowing_economy("germany"), MATCH_SEED);
    let options = MatchOptions {
        verify_replay: true,
        ..MatchOptions::default()
    };

    let summary = run_match(&job, &options);

    assert_no_final_values(&summary);
    let MatchOutcome::Failed {
        code,
        turn,
        major_power_id,
        ..
    } = summary.outcome
    else {
        panic!("the game breaks: {:?}", summary.outcome);
    };
    assert_eq!(code, StandardAiErrorCode::EngineFault);
    assert_eq!(turn, Some(1));
    assert_eq!(major_power_id, Some(slug("uk")));
    assert_eq!(summary.power_turns, 1);
    assert!(summary.applied_actions > 0, "Britain spends its economy");
    assert_eq!(summary.replay_verified, None);
}
