//! Closed, strictly non-reflecting error taxonomy and crate-internal error mapping helpers for
//! `match_protocol` (`G-7`, `INV-3`, `INV-4`).

use fog_of_war::{FowError, FowErrorCode, ValidationError, ValidationErrorCode};
use serde::{Deserialize, Serialize};
use turn_engine::TurnEngineError;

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

/// Returns the deterministic Red-phase placeholder [`MatchProtocolError`].
pub(crate) const fn red_stub_error() -> MatchProtocolError {
    MatchProtocolError {
        code: MatchProtocolErrorCode::EngineError,
        message: "unimplemented red stub",
    }
}

/// Returns a distinct Red-phase placeholder [`MatchProtocolError`] for helpers whose expected
/// contract includes `EngineError`.
#[allow(dead_code)]
pub(crate) const fn red_stub_mapper_error() -> MatchProtocolError {
    MatchProtocolError {
        code: MatchProtocolErrorCode::CompressionError,
        message: "unimplemented red stub",
    }
}

/// Returns the deterministic Red-phase placeholder [`FowError`].
pub(crate) const fn red_stub_fow_error() -> FowError {
    FowError {
        code: FowErrorCode::SimCoreError,
        message: "unimplemented red stub",
    }
}

/// Returns the deterministic Red-phase placeholder [`ValidationError`].
pub(crate) fn red_stub_validation_error() -> ValidationError {
    ValidationError::new(ValidationErrorCode::RuleViolation, "unimplemented red stub")
}

/// Maps a [`TurnEngineError`] returned by `TurnEngine::victory_points` to [`MatchProtocolError`].
#[allow(dead_code)]
pub(crate) fn map_turn_engine_error(_error: TurnEngineError) -> MatchProtocolError {
    red_stub_mapper_error()
}

/// Maps a [`FowError`] returned by `ReplayObserverSession::load_replay_snapshot` to
/// [`MatchProtocolError`].
#[allow(dead_code)]
pub(crate) fn map_replay_snapshot_error(_error: FowError) -> MatchProtocolError {
    red_stub_mapper_error()
}

/// Encodes `byte_length` as big-endian `u32`, failing with `IntegerOverflow` if it exceeds `u32`.
#[allow(dead_code)]
pub(crate) fn encode_checked_u32_length(
    _byte_length: usize,
) -> Result<[u8; 4], MatchProtocolError> {
    Err(red_stub_mapper_error())
}

/// Validates outbound `SaveHeader` and uncompressed `SaveBody` byte lengths against protocol caps.
#[allow(dead_code)]
pub(crate) fn validate_save_frame_sizes(
    _header_bytes: usize,
    _body_uncompressed_bytes: usize,
) -> Result<(), MatchProtocolError> {
    Err(red_stub_mapper_error())
}
