//! Match runner: plays one whole AI-versus-AI game.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sim_core::StaticScenario;

use crate::error::not_implemented;
use crate::match_summary::MatchSummary;

/// One game to play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchJob {
    /// Identifier that the summary carries.
    pub scenario_id: String,
    /// Scenario to play, shared between the jobs of a batch.
    pub scenario: Arc<StaticScenario>,
    /// Seed of the game and of the AI's random streams.
    pub seed: u64,
}

/// What a game records and when it stops. The default plays to a victory and records nothing extra.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchOptions {
    /// Last round to play, or `None` to play until a side wins.
    pub round_limit: Option<u32>,
    /// Whether to replay the step log without the AI and compare the hashes.
    pub verify_replay: bool,
    /// Whether the summary keeps the step log.
    pub keep_steps: bool,
    /// Whether the summary holds one digest per round.
    pub record_rounds: bool,
}

/// Plays the game of `job`, with the Standard AI for every power, and returns its summary.
///
/// A failure never panics; it is reported as [`crate::MatchOutcome::Failed`]. Until the runner is
/// written every game fails with an `EngineFault`.
pub fn run_match(job: &MatchJob, _options: &MatchOptions) -> MatchSummary {
    let failure = not_implemented();
    MatchSummary::failed_before_start(
        job.scenario_id.clone(),
        job.seed,
        failure.code,
        failure.message,
    )
}
