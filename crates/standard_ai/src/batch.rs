//! Parallel batch of games on operating-system threads, with optional timings. Native only.

mod stopwatch;
mod worker_pool;

use std::collections::BTreeMap;
use std::num::NonZeroUsize;

use serde::{Deserialize, Serialize};

use self::stopwatch::Stopwatch;
use self::worker_pool::play_on_workers;
use crate::error::{StandardAiError, StandardAiErrorCode};
use crate::failure::failure;
use crate::match_runner::{MatchJob, MatchOptions, play_match, run_match};
use crate::match_summary::MatchSummary;

/// Wall-clock times of one game, in microseconds. They differ from run to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchTimings {
    /// Median time of an AI power turn.
    pub power_turn_median_micros: u64,
    /// Longest time of an AI power turn.
    pub power_turn_worst_micros: u64,
    /// Time of the whole game without replay verification.
    pub total_micros: u64,
}

/// A game's summary with its wall-clock times.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimedMatch {
    /// The deterministic record of the game.
    pub summary: MatchSummary,
    /// How long the game took.
    pub timings: MatchTimings,
}

/// Plays `jobs` on at most `worker_count` threads and returns the summaries sorted by scenario
/// identifier and seed, whatever the number of workers.
///
/// A game that fails is a summary with a failed outcome, not an error of the batch.
///
/// # Errors
///
/// Returns [`StandardAiError`] with `DuplicateJob` when two jobs share scenario identifier and
/// seed, or `WorkerFailed` when a worker cannot start or stops abnormally.
pub fn run_batch(
    jobs: &[MatchJob],
    options: &MatchOptions,
    worker_count: NonZeroUsize,
) -> Result<Vec<MatchSummary>, StandardAiError> {
    play_on_workers(&sorted_jobs(jobs)?, worker_count, |job| {
        run_match(job, options)
    })
}

/// Plays `jobs` as [`run_batch`] does and also times each game.
///
/// # Errors
///
/// Returns the same errors as [`run_batch`].
pub fn run_batch_timed(
    jobs: &[MatchJob],
    options: &MatchOptions,
    worker_count: NonZeroUsize,
) -> Result<Vec<TimedMatch>, StandardAiError> {
    play_on_workers(&sorted_jobs(jobs)?, worker_count, |job| {
        let mut stopwatch = Stopwatch::start();
        let summary = play_match(job, options, &mut stopwatch);
        TimedMatch {
            summary,
            timings: stopwatch.into_timings(),
        }
    })
}

/// Sorts `jobs` by scenario identifier and seed, and refuses two that share both.
fn sorted_jobs(jobs: &[MatchJob]) -> Result<Vec<&MatchJob>, StandardAiError> {
    let mut sorted: BTreeMap<(&str, u64), &MatchJob> = BTreeMap::new();
    for job in jobs {
        if sorted.insert((&job.scenario_id, job.seed), job).is_some() {
            return Err(failure(
                StandardAiErrorCode::DuplicateJob,
                format!(
                    "two jobs play the scenario {} with the seed {}",
                    job.scenario_id, job.seed
                ),
            ));
        }
    }
    Ok(sorted.into_values().collect())
}
