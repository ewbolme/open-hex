//! The one error type of the crate and its closed list of codes.

/// Machine-readable reason of a [`GymError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GymErrorCode {
    /// An argument or entry name is not accepted, a record does not fit what it is scored
    /// against, or records do not belong to one tournament.
    BadArguments,
    /// The scenario cannot be loaded.
    ScenarioLoad,
    /// The milestone file cannot be read or is refused.
    ExpectationsLoad,
    /// A record cannot be read.
    RecordLoad,
    /// A seat cannot be built.
    SeatBuild,
    /// A seat cannot be started.
    SeatStart,
    /// The record directory cannot be created before the first game.
    RecordWrite,
}

/// Failure of a gym operation. A fault during a game is never a `GymError`: it is an outcome in
/// the game's record.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct GymError {
    /// Machine-readable reason.
    pub code: GymErrorCode,
    /// What is wrong and, for an argument or a file, what to correct.
    pub message: String,
}

impl GymError {
    /// Builds an error from its code and message.
    pub(crate) fn new(code: GymErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}
