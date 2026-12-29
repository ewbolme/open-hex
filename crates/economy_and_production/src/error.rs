//! Closed, strictly non-reflecting error taxonomy and infallible `FowError` conversion for
//! `economy_and_production` (`G-1`, `INV-2`).

use fog_of_war::{FowError, FowErrorCode};
use sim_core::{SimError, SimErrorCode};

/// Closed, strictly non-reflecting error classification for `economy_and_production`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EconomyErrorCode {
    /// Campaign has already ended with a declared victor.
    MatchEnded,
    /// Target or active major power has capitulated and cannot execute economic phases or actions.
    InactivePower,
    /// Domain precondition, entity lookup, or input bound check failed before mutation.
    PreconditionFailed,
    /// Checked integer, safe-JS bound, or entity sequence arithmetic overflowed.
    IntegerOverflow,
    /// Underlying `sim_core` query or mutator failed.
    SimCoreError,
}

/// Strictly non-reflecting error returned by `economy_and_production` entry points.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct EconomyError {
    /// Machine-readable failure classification.
    pub code: EconomyErrorCode,
    /// Static non-reflecting diagnostic message template.
    pub message: &'static str,
}

impl EconomyError {
    /// Constructs an [`EconomyError`] from a closed error code and static message template.
    pub const fn new(code: EconomyErrorCode, message: &'static str) -> Self {
        Self { code, message }
    }
}

impl From<EconomyError> for FowError {
    fn from(error: EconomyError) -> Self {
        let code = match error.code {
            EconomyErrorCode::MatchEnded => FowErrorCode::MatchEnded,
            EconomyErrorCode::IntegerOverflow => FowErrorCode::IntegerOverflow,
            EconomyErrorCode::InactivePower
            | EconomyErrorCode::PreconditionFailed
            | EconomyErrorCode::SimCoreError => FowErrorCode::SimCoreError,
        };
        Self {
            code,
            message: error.message,
        }
    }
}

/// Maps an underlying [`SimError`] into a non-reflecting [`EconomyError`], preserving integer
/// overflow classification.
pub(crate) fn map_sim_error(sim_error: SimError) -> EconomyError {
    match sim_error.code {
        SimErrorCode::IntegerOverflow => EconomyError::new(
            EconomyErrorCode::IntegerOverflow,
            "underlying simulation arithmetic overflowed",
        ),
        _ => EconomyError::new(
            EconomyErrorCode::SimCoreError,
            "underlying sim_core operation failed",
        ),
    }
}
