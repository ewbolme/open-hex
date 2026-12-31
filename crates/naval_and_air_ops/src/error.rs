//! Error taxonomy of `naval_and_air_ops` and its conversion to `FowError`.

use fog_of_war::{FowError, FowErrorCode};
use ground_and_supply::GroundErrorCode;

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

impl From<NavalAirError> for FowError {
    #[expect(clippy::todo, reason = "red-phase stub")]
    fn from(_error: NavalAirError) -> Self {
        todo!("red-phase stub: NavalAirError conversion")
    }
}
