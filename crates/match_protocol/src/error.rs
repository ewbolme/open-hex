//! Closed, strictly non-reflecting error taxonomy and crate-internal error mapping helpers for
//! `match_protocol` (`G-7`, `INV-3`, `INV-4`).

use fog_of_war::{FowError, FowErrorCode};
use serde::{Deserialize, Serialize};
use sim_core::{SimError, SimErrorCode};
use turn_engine::{TurnEngineError, TurnEngineErrorCode};

#[cfg(test)]
pub(crate) use crate::hash_chain::encode_checked_u32_length;
#[cfg(test)]
pub(crate) use crate::save_codec::validate_save_frame_sizes;

/// Closed 17-variant machine-readable failure classification returned across fallible
/// `match_protocol` framing, persistence, `PBEM`, metadata, and replay APIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MatchProtocolErrorCode {
    /// Binary framing, identifier grammar, byte cap, or header/body structural check failed.
    InvalidFormat,
    /// Exact v1 schema, protocol, ruleset, canonical hash, or memory schema version did not match.
    IncompatibleVersion,
    /// Artifact scenario bundle hash does not match the caller's `StaticScenario`.
    ScenarioMismatch,
    /// Inbound `PBEM` bundle `match_id` does not match the target `MatchSession`.
    MatchMismatch,
    /// Save `body_sha256` or domain-tagged hash-chain link failed cryptographic verification.
    HashChainCorrupted,
    /// Turn-0 genesis anchor, checkpoint hash, or post-replay `WorldStateHash` diverged.
    StateHashMismatch,
    /// `MemoryEnvelope` SHA-256 `payload_digest` did not match raw `payload_utf8` bytes.
    MemoryDigestMismatch,
    /// Forbidden credential key, URL scheme, query secret, auth header, or API-key token rejected.
    CredentialRejected,
    /// Requested committed `turn_seq` does not exist in the session history.
    UnknownTurn,
    /// Requested replay cursor lies outside `0..=latest_turn_seq`.
    ReplayTurnOutOfRange,
    /// Duplicate `turn_seq` bundle differed from the previously committed turn record.
    IdempotencyConflict,
    /// Operation violated turn-start, sealed-victory, side-ownership, or sequence boundaries.
    InvalidBoundary,
    /// Operation was rejected because the live `TurnEngine` latched its terminal poison bit.
    SessionPoisoned,
    /// Untrusted UTF-8 JSON failed strict syntax, depth, trailing-token, or schema parsing.
    SerializationError,
    /// Raw RFC 1951 DEFLATE stream failed decompression, size ceiling, or trailing-byte checks.
    CompressionError,
    /// Underlying `turn_engine` or `fog_of_war` execution failed without a more specific code.
    EngineError,
    /// Checked integer sequence or length conversion overflowed its wire bounds.
    IntegerOverflow,
}

/// Strictly non-reflecting error returned across fallible `match_protocol` APIs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct MatchProtocolError {
    /// Closed machine-readable failure classification.
    pub code: MatchProtocolErrorCode,
    /// Static user-safe diagnostic template that never reflects untrusted input.
    pub message: &'static str,
}

impl MatchProtocolError {
    /// Constructs a static non-reflecting [`MatchProtocolError`].
    pub(crate) const fn new(code: MatchProtocolErrorCode, message: &'static str) -> Self {
        Self { code, message }
    }
}

/// Returns the static `MatchProtocolError` for a poisoned `MatchSession`.
pub(crate) const fn poisoned_session_error() -> MatchProtocolError {
    MatchProtocolError::new(
        MatchProtocolErrorCode::SessionPoisoned,
        "match session is poisoned after a prior engine fault",
    )
}

/// Maps a [`TurnEngineError`] returned by `TurnEngine::victory_points` to [`MatchProtocolError`].
pub(crate) fn map_turn_engine_error(error: TurnEngineError) -> MatchProtocolError {
    match error.code {
        TurnEngineErrorCode::SessionPoisoned => poisoned_session_error(),
        TurnEngineErrorCode::Fow(FowErrorCode::StageViolation) => MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidBoundary,
            "operation violates the current turn execution stage boundary",
        ),
        _ => MatchProtocolError::new(
            MatchProtocolErrorCode::EngineError,
            "underlying turn engine operation failed",
        ),
    }
}

/// Maps a [`FowError`] returned by `ReplayObserverSession::load_replay_snapshot` to
/// [`MatchProtocolError`].
pub(crate) fn map_replay_snapshot_error(error: FowError) -> MatchProtocolError {
    match error.code {
        FowErrorCode::IntegerOverflow => MatchProtocolError::new(
            MatchProtocolErrorCode::IntegerOverflow,
            "replay observer session counter overflowed",
        ),
        FowErrorCode::ScenarioMismatch => MatchProtocolError::new(
            MatchProtocolErrorCode::ScenarioMismatch,
            "replay snapshot scenario bundle hash does not match session",
        ),
        _ => MatchProtocolError::new(
            MatchProtocolErrorCode::EngineError,
            "replay observer session rejected snapshot",
        ),
    }
}

/// Maps a [`SimError`] from `MemoryEnvelope::verify_for_world` to [`MatchProtocolError`].
pub(crate) fn map_memory_sim_error(error: SimError) -> MatchProtocolError {
    match error.code {
        SimErrorCode::DigestMismatch => MatchProtocolError::new(
            MatchProtocolErrorCode::MemoryDigestMismatch,
            "memory envelope payload digest does not match payload bytes",
        ),
        SimErrorCode::VersionMismatch => MatchProtocolError::new(
            MatchProtocolErrorCode::IncompatibleVersion,
            "memory envelope schema version does not match supported v1 version",
        ),
        SimErrorCode::PayloadTooLarge => MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "memory envelope payload exceeds the 4 MiB byte ceiling",
        ),
        SimErrorCode::UnknownEntity
        | SimErrorCode::ImmutableSideViolation
        | SimErrorCode::InvalidStateTransition => MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidBoundary,
            "memory envelope violates owner side, power, bank, or turn boundary",
        ),
        _ => MatchProtocolError::new(
            MatchProtocolErrorCode::EngineError,
            "memory envelope verification failed",
        ),
    }
}
