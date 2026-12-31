//! Error taxonomy of `naval_and_air_ops` and its conversion to `FowError`.

use fog_of_war::{FowError, FowErrorCode};
use ground_and_supply::{GroundError, GroundErrorCode};
use sim_core::{SimError, SimErrorCode};

/// Machine-readable failure classification of the engine entry points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NavalAirErrorCode {
    /// The caller breached a documented precondition; nothing was changed.
    PreconditionFailed,
    /// Checked integer arithmetic overflowed.
    IntegerOverflow,
    /// A `sim_core` query or mutator failed.
    SimCoreError,
    /// A `fog_of_war` operation failed with this code.
    Fow(FowErrorCode),
    /// A `ground_and_supply` operation failed with this code.
    Ground(GroundErrorCode),
}

/// Failure of an engine entry point, with fixed text that never names entities or places.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct NavalAirError {
    /// Machine-readable failure classification.
    pub code: NavalAirErrorCode,
    /// Fixed diagnostic text.
    pub message: &'static str,
}

impl NavalAirError {
    /// Builds an error from its code and fixed text.
    pub(crate) const fn new(code: NavalAirErrorCode, message: &'static str) -> Self {
        Self { code, message }
    }

    /// Builds the error of a breached precondition, which is always raised before any change.
    pub(crate) const fn precondition(message: &'static str) -> Self {
        Self::new(NavalAirErrorCode::PreconditionFailed, message)
    }

    /// Builds the error of a checked calculation that left its integer type.
    pub(crate) const fn overflow(message: &'static str) -> Self {
        Self::new(NavalAirErrorCode::IntegerOverflow, message)
    }
}

impl From<NavalAirError> for FowError {
    /// Converts to the session's error: overflow and `fog_of_war` codes keep their code, ground
    /// codes convert as `ground_and_supply` does, and everything else is an engine fault.
    fn from(error: NavalAirError) -> Self {
        let code = match error.code {
            NavalAirErrorCode::IntegerOverflow => FowErrorCode::IntegerOverflow,
            NavalAirErrorCode::Fow(fow_code) => fow_code,
            NavalAirErrorCode::Ground(ground_code) => {
                return GroundError::new(ground_code, error.message).into();
            }
            NavalAirErrorCode::PreconditionFailed | NavalAirErrorCode::SimCoreError => {
                FowErrorCode::SimCoreError
            }
        };
        Self {
            code,
            message: error.message,
        }
    }
}

/// Converts a `sim_core` error, keeping integer overflow distinct.
pub(crate) const fn map_sim_error(error: SimError) -> NavalAirError {
    let code = match error.code {
        SimErrorCode::IntegerOverflow => NavalAirErrorCode::IntegerOverflow,
        _ => NavalAirErrorCode::SimCoreError,
    };
    NavalAirError::new(code, error.message)
}

/// Converts a `fog_of_war` error, keeping its code.
pub(crate) const fn map_fow_error(error: FowError) -> NavalAirError {
    NavalAirError::new(NavalAirErrorCode::Fow(error.code), error.message)
}

/// Converts a `ground_and_supply` error, keeping its code.
pub(crate) const fn map_ground_error(error: GroundError) -> NavalAirError {
    NavalAirError::new(NavalAirErrorCode::Ground(error.code), error.message)
}
