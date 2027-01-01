//! Parallel batch of games on operating-system threads, with optional timings. Native only.

use std::num::NonZeroUsize;

use serde::{Deserialize, Serialize};

use crate::error::{StandardAiError, not_implemented};
use crate::match_runner::{MatchJob, MatchOptions};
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
/// seed, or `WorkerFailed` when a worker cannot start or stops abnormally. Until the batch is
/// written it always returns an `EngineFault`.
pub fn run_batch(
    _jobs: &[MatchJob],
    _options: &MatchOptions,
    _worker_count: NonZeroUsize,
) -> Result<Vec<MatchSummary>, StandardAiError> {
    Err(not_implemented())
}

/// Plays `jobs` as [`run_batch`] does and also times each game.
///
/// # Errors
///
/// Returns the same errors as [`run_batch`].
pub fn run_batch_timed(
    _jobs: &[MatchJob],
    _options: &MatchOptions,
    _worker_count: NonZeroUsize,
) -> Result<Vec<TimedMatch>, StandardAiError> {
    Err(not_implemented())
}
