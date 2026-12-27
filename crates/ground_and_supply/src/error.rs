//! Closed non-reflecting error taxonomy and lossless `FowError` conversions for
//! `ground_and_supply`.

use fog_of_war::{FowError, FowErrorCode};
use sim_core::{SimError, SimErrorCode};

/// Closed, strictly non-reflecting error classification for `ground_and_supply`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GroundErrorCode {
    /// Turn number is zero or calendar date inputs/arithmetic are invalid.
    InvalidTurn,
    /// Round rollover would exceed `CalendarSpec::max_rounds`.
    MaxRoundsReached,
    /// Zero non-capitulated playable major powers remain.
    NoActivePowers,
    /// Checked integer, `action_seq`, or PRNG `draw_idx` arithmetic overflowed.
    IntegerOverflow,
    /// Underlying `sim_core` query or mutator failed.
    SimCoreError,
    /// Underlying `fog_of_war` operation failed, preserving its exact [`FowErrorCode`].
    Fow(FowErrorCode),
    /// Direct executor invocation violated a required structural or diplomatic precondition.
    PreconditionFailed,
}

/// Strictly non-reflecting error returned by `ground_and_supply` entry points.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct GroundError {
    /// Machine-readable failure classification.
    pub code: GroundErrorCode,
    /// Static non-reflecting diagnostic message template.
    pub message: &'static str,
}

impl GroundError {
    /// Constructs a [`GroundError`] from a closed code and static diagnostic template.
    pub const fn new(code: GroundErrorCode, message: &'static str) -> Self {
        Self { code, message }
    }
}

impl From<GroundError> for FowError {
    fn from(error: GroundError) -> Self {
        let code = match error.code {
            GroundErrorCode::MaxRoundsReached | GroundErrorCode::NoActivePowers => {
                FowErrorCode::MatchEnded
            }
            GroundErrorCode::IntegerOverflow => FowErrorCode::IntegerOverflow,
            GroundErrorCode::Fow(fow_code) => fow_code,
            GroundErrorCode::InvalidTurn
            | GroundErrorCode::SimCoreError
            | GroundErrorCode::PreconditionFailed => FowErrorCode::SimCoreError,
        };
        Self {
            code,
            message: error.message,
        }
    }
}

/// Converts a `sim_core` [`SimError`] into a [`GroundError`], preserving integer overflow codes.
pub(crate) const fn map_sim_error(error: SimError) -> GroundError {
    let code = match error.code {
        SimErrorCode::IntegerOverflow => GroundErrorCode::IntegerOverflow,
        _ => GroundErrorCode::SimCoreError,
    };
    GroundError::new(code, error.message)
}

/// Converts a `fog_of_war` [`FowError`] into a [`GroundError`], preserving its [`FowErrorCode`].
pub(crate) const fn map_fow_error(error: FowError) -> GroundError {
    GroundError::new(GroundErrorCode::Fow(error.code), error.message)
}
