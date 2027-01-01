//! Closed, strictly non-reflecting error types and error conversions for `turn_engine` (`G-7`).

use fog_of_war::{FowError, FowErrorCode, ValidationError, ValidationErrorCode};
use sim_core::{SimError, SimErrorCode};

/// Closed, strictly non-reflecting failure classification returned by [`crate::TurnEngine`]
/// constructors and privileged read helpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TurnEngineErrorCode {
    /// Campaign has already ended with a declared victor.
    MatchEnded,
    /// Fresh Turn-1 initialization precondition failed prior to mutation.
    PreconditionFailed,
    /// Checked integer or sequence arithmetic overflowed.
    IntegerOverflow,
    /// Engine latched its fail-closed poison bit after a post-write closure fault.
    SessionPoisoned,
    /// Underlying `sim_core` validation or lookup failed.
    SimCoreError,
    /// Underlying `fog_of_war` or domain closure error mapped to a [`FowErrorCode`].
    Fow(FowErrorCode),
}

/// Strictly non-reflecting error returned by [`crate::TurnEngine`] constructors,
/// [`crate::TurnEngine::world`], and [`crate::TurnEngine::victory_points`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct TurnEngineError {
    /// Machine-readable failure classification.
    pub code: TurnEngineErrorCode,
    /// Static non-reflecting diagnostic message template.
    pub message: &'static str,
}

/// Root cause of a failed step during action-only replay.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReplayStepError {
    /// Scenario initialization failed in [`crate::replay_from_static_scenario`] (`step_index == 0`).
    #[error(transparent)]
    Initialization(#[from] TurnEngineError),
    /// Replayed action failed read-only pre-mutation validation.
    #[error(transparent)]
    Validation(#[from] ValidationError),
    /// Replayed lifecycle call or action execution failed at the engine boundary.
    #[error(transparent)]
    Engine(#[from] FowError),
}

/// Error returned by [`crate::replay_steps`] and [`crate::replay_from_static_scenario`]
/// identifying the 0-based failing step index alongside its non-reflecting root cause.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("replay failed at step {step_index}: {cause}")]
pub struct ReplayError {
    /// Zero-based index of the failing [`crate::ReplayStep`] (or `0` on initialization failure).
    pub step_index: usize,
    /// Underlying non-reflecting failure cause.
    pub cause: ReplayStepError,
}

/// Static diagnostic message used when any call rejects a poisoned `TurnEngine`.
const POISONED_SESSION_MESSAGE: &str =
    "turn engine session is poisoned after a prior post-write fault";

/// Constructs a static non-reflecting `FowError` with `FowErrorCode::SimCoreError`.
pub(crate) const fn sim_fow_error(message: &'static str) -> FowError {
    FowError {
        code: FowErrorCode::SimCoreError,
        message,
    }
}

/// Returns the static `FowError` emitted when a fallible `SimulationEngine` method sees poison.
pub(crate) const fn poisoned_fow_error() -> FowError {
    sim_fow_error(POISONED_SESSION_MESSAGE)
}

/// Returns the static `TurnEngineError` emitted when `world()` or `victory_points()` sees poison.
pub(crate) const fn poisoned_turn_error() -> TurnEngineError {
    TurnEngineError {
        code: TurnEngineErrorCode::SessionPoisoned,
        message: POISONED_SESSION_MESSAGE,
    }
}

/// Returns the static `ValidationError` emitted when `validate_action()` sees a poisoned session.
pub(crate) fn poisoned_validation_error() -> ValidationError {
    ValidationError::new(ValidationErrorCode::RuleViolation, POISONED_SESSION_MESSAGE)
}

/// Converts a `sim_core::SimError` into a `TurnEngineError`, keeping integer overflow distinct.
pub(crate) const fn map_sim_error(error: SimError) -> TurnEngineError {
    let code = match error.code {
        SimErrorCode::IntegerOverflow => TurnEngineErrorCode::IntegerOverflow,
        _ => TurnEngineErrorCode::SimCoreError,
    };
    TurnEngineError {
        code,
        message: error.message,
    }
}

/// Converts a `sim_core::SimError` into a `FowError`, keeping integer overflow distinct.
pub(crate) const fn map_sim_to_fow_error(error: SimError) -> FowError {
    let code = match error.code {
        SimErrorCode::IntegerOverflow => FowErrorCode::IntegerOverflow,
        _ => FowErrorCode::SimCoreError,
    };
    FowError {
        code,
        message: error.message,
    }
}
