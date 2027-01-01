//! Match runner: plays one whole AI-versus-AI game. The same loop runs on native targets and on
//! `wasm32`; it reads no clock.

mod diplomacy_reading;
mod game_loop;
mod game_record;
mod game_timer;
mod replay_check;

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sim_core::StaticScenario;
use turn_engine::TurnEngine;

use self::game_loop::{FinishedGame, Game};
use self::game_record::GameRecord;
pub(crate) use self::game_timer::GameTimer;
use self::game_timer::Untimed;
use self::replay_check::confirm_replay;
use crate::error::StandardAiErrorCode;
use crate::match_summary::{MatchOutcome, MatchSummary};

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
/// A failure never panics; it is reported as [`crate::MatchOutcome::Failed`], and the counters then
/// hold what was counted up to it.
pub fn run_match(job: &MatchJob, options: &MatchOptions) -> MatchSummary {
    play_match(job, options, &mut Untimed)
}

/// Plays the game of `job` as [`run_match`] does and tells `timer` when its parts begin and end.
pub(crate) fn play_match(
    job: &MatchJob,
    options: &MatchOptions,
    timer: &mut impl GameTimer,
) -> MatchSummary {
    let record = GameRecord::new(&job.scenario, options);
    let game = match TurnEngine::from_static_scenario(Arc::clone(&job.scenario), job.seed) {
        Ok(engine) => Game::new(engine, job.seed, record).play(options.round_limit, timer),
        Err(error) => FinishedGame {
            record,
            outcome: MatchOutcome::Failed {
                code: StandardAiErrorCode::EngineFault,
                message: format!("the engine could not start the game: {error}"),
                turn: None,
                major_power_id: None,
            },
            final_position: None,
        },
    };
    timer.game_finished();
    summarize(job, options, game)
}

/// Verifies the replay if `options` ask for it and builds the summary of `game`.
///
/// The log of a failed game is not replayed: the failure is what the summary has to say.
fn summarize(job: &MatchJob, options: &MatchOptions, game: FinishedGame) -> MatchSummary {
    let FinishedGame {
        record,
        mut outcome,
        final_position,
    } = game;
    let mut replay_verified = None;
    if options.verify_replay
        && !matches!(outcome, MatchOutcome::Failed { .. })
        && let (Some(steps), Some(position)) = (record.steps(), &final_position)
    {
        let confirmation = confirm_replay(job, steps, &position.state_hash);
        replay_verified = Some(confirmation.is_ok());
        if let Err(mismatch) = confirmation {
            outcome = MatchOutcome::Failed {
                code: StandardAiErrorCode::ReplayMismatch,
                message: mismatch,
                turn: Some(position.turn),
                major_power_id: None,
            };
        }
    }
    record.into_summary(job, options, outcome, final_position, replay_verified)
}
