//! The one error type of the crate and its closed list of codes.

use fog_of_war::TurnExecutionStage;
use serde::{Deserialize, Serialize};
use turn_engine::ReplayStep;

/// Machine-readable reason of a [`StandardAiError`] or of a failed game.
///
/// Serialized in `SCREAMING_SNAKE_CASE` (for example `"ENGINE_FAULT"`), as the error codes of
/// `sim_core`, `fog_of_war` and `tactical_executor` are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StandardAiErrorCode {
    /// The engine already has a victor on entry.
    MatchEnded,
    /// The power to plan for is not the view's active power.
    NotActivePower,
    /// A directive names a node that is not a theatre of the power.
    UnknownTheater,
    /// The engine returned an error that is not a validation refusal, or the session is poisoned.
    EngineFault,
    /// The tactical executor returned an error or a response that halted.
    TacticalFault,
    /// A checked calculation overflowed.
    IntegerOverflow,
    /// Two batch jobs share the same scenario identifier and seed.
    DuplicateJob,
    /// The game has no victor after its last round.
    GameDidNotEnd,
    /// The replayed step log gave another hash, or the replay ended in an error.
    ReplayMismatch,
    /// The scenario could not be loaded.
    ScenarioLoad,
    /// A batch worker could not start or stopped abnormally.
    WorkerFailed,
}

/// Failure of a planner, of the turn player or of a batch.
///
/// Only [`crate::play_power_turn`] fills `steps_applied` and `stage_on_return`; in every other
/// error they are empty and `None`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct StandardAiError {
    /// Machine-readable reason.
    pub code: StandardAiErrorCode,
    /// Explanation for a developer.
    pub message: String,
    /// Steps the failed call committed before it stopped, in order; they stay applied.
    pub steps_applied: Vec<ReplayStep>,
    /// `LiveExecution` when the failed call could still leave the strategic stage. `None` when it
    /// could not or did not try, in which case the session may be unusable.
    pub stage_on_return: Option<TurnExecutionStage>,
}

/// Builds the error that every function returns until its behaviour is written.
pub(crate) fn not_implemented() -> StandardAiError {
    StandardAiError {
        code: StandardAiErrorCode::EngineFault,
        message: "standard_ai: not implemented".to_owned(),
        steps_applied: Vec::new(),
        stage_on_return: None,
    }
}
