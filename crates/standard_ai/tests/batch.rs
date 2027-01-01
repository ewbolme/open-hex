//! Batches: order, worker counts, refused and failing jobs, and timings (design §2.2.5, goal G-3,
//! invariants INV-1 and INV-8).
//!
//! A failure in the middle of a game is in `match_runner.rs`. The public interface gives no way to
//! reach a lost worker or a replay that differs, so the tests of both stand beside the production
//! code, in `worker_pool.rs` and `replay_check.rs`. A record with the code `ReplayMismatch`,
//! `GameDidNotEnd` or `IntegerOverflow` has no test: with a sound engine no game gives one.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::num::NonZeroUsize;

use common::scenario::{match_job, small_war, unplayable_scenario};
use standard_ai::{
    MatchJob, MatchOptions, MatchOutcome, MatchSummary, StandardAiErrorCode, run_batch,
    run_batch_timed, run_match,
};

/// Converts a number of workers.
fn workers(count: usize) -> NonZeroUsize {
    NonZeroUsize::new(count).expect("fixture: at least one worker")
}

/// Options that stop every game early, because these tests are about the batch and not the game.
fn short_games() -> MatchOptions {
    MatchOptions {
        round_limit: Some(2),
        ..MatchOptions::default()
    }
}

/// Describes one small war under the given scenario identifier and seed.
fn named_job(scenario_id: &str, seed: u64) -> MatchJob {
    MatchJob {
        scenario_id: scenario_id.to_owned(),
        ..match_job(small_war(), seed)
    }
}

/// Lists four jobs in an order that is neither sorted by scenario nor by seed.
fn unsorted_jobs() -> Vec<MatchJob> {
    [("west", 9), ("east", 30), ("west", 4), ("east", 7)]
        .map(|(scenario_id, seed)| named_job(scenario_id, seed))
        .into()
}

/// The records come sorted by scenario identifier and then seed, each equal to the record of its
/// game played alone.
#[test]
fn records_are_sorted_by_scenario_and_seed() {
    let summaries = run_batch(&unsorted_jobs(), &short_games(), workers(2)).expect("the batch");

    let expected: Vec<MatchSummary> = [("east", 7), ("east", 30), ("west", 4), ("west", 9)]
        .map(|(scenario_id, seed)| run_match(&named_job(scenario_id, seed), &short_games()))
        .into();
    assert_eq!(summaries, expected);
}

/// One worker, several, and more workers than jobs give the same records.
#[test]
fn the_number_of_workers_does_not_change_the_records() {
    let batch_of = |count| run_batch(&unsorted_jobs(), &short_games(), workers(count));
    let with_one_worker = batch_of(1).expect("the batch");

    for count in [3, 16] {
        assert_eq!(
            batch_of(count).expect("the batch"),
            with_one_worker,
            "{count}"
        );
    }
}

/// Two jobs with the same scenario identifier and seed are refused.
#[test]
fn a_duplicate_job_refuses_the_batch() {
    let twice = [
        named_job("west", 4),
        named_job("east", 7),
        named_job("west", 4),
    ];
    let error = run_batch(&twice, &short_games(), workers(2)).expect_err("a duplicate");
    assert_eq!(error.code, StandardAiErrorCode::DuplicateJob);
}

/// The same seed on two scenarios makes two games.
#[test]
fn one_seed_may_be_played_on_two_scenarios() {
    let same_seed = [named_job("west", 4), named_job("east", 4)];
    let summaries = run_batch(&same_seed, &short_games(), workers(2)).expect("two scenarios");
    assert_eq!(summaries.len(), 2);
}

/// A game that cannot start leaves a failed record with its code and without final values, and the other game of
/// the batch is played.
#[test]
fn a_failed_start_does_not_stop_the_batch() {
    let unplayable = MatchJob {
        scenario_id: "a_unplayable".to_owned(),
        ..match_job(unplayable_scenario(), 1)
    };
    let jobs = [unplayable, named_job("b_playable", 1)];

    let summaries = run_batch(&jobs, &short_games(), workers(1)).expect("the batch goes on");

    let [failed, played] = summaries.as_slice() else {
        panic!("one record per job: {summaries:?}");
    };
    let MatchOutcome::Failed { code, .. } = failed.outcome else {
        panic!("no game can start: {:?}", failed.outcome);
    };
    assert_eq!(code, StandardAiErrorCode::EngineFault);
    assert_eq!(failed.final_turn, None);
    assert_eq!(failed.final_state_hash, None);
    assert_eq!(failed.allied_victory_points, None);
    assert_eq!(failed.axis_victory_points, None);
    assert_eq!(failed.power_turns, 0);
    assert_eq!(played.outcome, MatchOutcome::RoundLimitReached);
}

/// A batch without jobs has no records.
#[test]
fn an_empty_batch_has_no_records() {
    let summaries = run_batch(&[], &short_games(), workers(4)).expect("the batch");

    assert_eq!(summaries, []);
}

/// The timed batch returns the records of the plain one, and its times are in order of size.
#[test]
fn a_timed_batch_returns_the_same_records() {
    let timed = run_batch_timed(&unsorted_jobs(), &short_games(), workers(2)).expect("the batch");

    let plain = run_batch(&unsorted_jobs(), &short_games(), workers(2)).expect("the batch");
    let summaries: Vec<MatchSummary> = timed.iter().map(|game| game.summary.clone()).collect();
    assert_eq!(summaries, plain);
    for timings in timed.iter().map(|game| game.timings) {
        assert!(timings.power_turn_median_micros <= timings.power_turn_worst_micros);
        assert!(timings.power_turn_worst_micros <= timings.total_micros);
        assert!(timings.total_micros > 0);
    }
}
