//! Internal Rust error taxonomy for `tactical_executor` pre-validation, Stage 2a deltas,
//! base64 decoding, and host factory operations (`design.md` §2.2.3).

use fog_of_war::FowErrorCode;

/// Machine-readable internal error classification returned by `tactical_executor` APIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TacticalErrorCode {
    /// Request failed root scope, ownership, role-topology, or view-precondition checks.
    InvalidScope,
    /// Execution attempted during an incompatible `TurnExecutionStage`.
    StageViolation,
    /// Execution attempted after a permanent campaign victor was declared.
    MatchEnded,
    /// Underlying Fog-of-War session returned an error.
    Fow(FowErrorCode),
    /// Checked integer arithmetic or counter conversion overflowed bounds.
    IntegerOverflow,
    /// Input string violated strict RFC 4648 base64 syntax or canonical zero padding bits.
    InvalidBase64,
    /// Encoded or framed payload exceeded configured byte ceilings.
    FramingLimitExceeded,
}

/// Strictly non-reflecting internal error returned by `tactical_executor` public entry points.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct TacticalError {
    /// Machine-readable failure classification.
    pub code: TacticalErrorCode,
    /// Static non-reflecting diagnostic message.
    pub message: &'static str,
}

impl TacticalError {
    /// Constructs a [`TacticalError`] from a closed code and a static diagnostic template.
    pub const fn new(code: TacticalErrorCode, message: &'static str) -> Self {
        Self { code, message }
    }
}
