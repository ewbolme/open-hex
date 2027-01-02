#![cfg_attr(
    not(test),
    deny(
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

//! Pure-Rust transport-agnostic match session, portable `OHSV` save container, relay-ready
//! play-by-email (`PBEM`) delta turn-bundle, domain-tagged `SHA-256` hash-chain, `CINV-3`
//! streaming credential scanner, and RAM-bounded keyframed replay subsystem for `open-hex`
//! (`CINV-1`, `CINV-2`, `CINV-3`, `CINV-4`, `CINV-7`).

mod error;
mod hash_chain;
mod pbem_codec;
mod replay;
mod save_codec;
mod save_validation;
mod scanner;
mod session;
#[cfg(test)]
mod unit_tests;
mod version_precheck;
mod wire;

pub use error::{MatchProtocolError, MatchProtocolErrorCode};
pub use replay::ReplaySession;
pub use scanner::scan_text_for_credentials;
pub use session::{MatchSession, RecordingSimulationEngine};
pub use wire::{
    CommittedTurnRecord, DispatchProvenance, ImportBundleOutcome, PbemTurnBundle,
    PbemTurnBundleHeader, ProtocolReplayStep, ReplayCacheStats, SaveHeader, StaffDispatchRecord,
};

/// Exact supported v1 protocol version required on save containers and `PBEM` turn bundles.
pub const PROTOCOL_VERSION: &str = "1.0";
/// Four-byte ASCII magic prefix identifying framed portable save containers.
pub const SAVE_CONTAINER_MAGIC: [u8; 4] = *b"OHSV";
/// Binary framing version byte preceding the little-endian header length.
pub const SAVE_FORMAT_VERSION: u8 = 1;
/// Hard cap on checkpoints retained inside `SaveBody`.
pub const MAX_RETAINED_CHECKPOINTS: usize = 16;
/// Sliding-window cap on retained staff dispatch records inside `SaveBody`.
pub const MAX_RETAINED_STAFF_DISPATCHES: usize = 256;
/// Per-record UTF-8 byte ceiling on `StaffDispatchRecord::summary_text`.
pub const MAX_DISPATCH_TEXT_BYTES: usize = 2_048;
/// Maximum byte length of `match_id` (`^[A-Za-z0-9._-]{1,128}$`).
pub const MAX_MATCH_ID_BYTES: usize = 128;
/// Maximum byte length of `idempotency_key` (`^[A-Za-z0-9._:/-]{1,128}$`).
pub const MAX_IDEMPOTENCY_KEY_BYTES: usize = 128;
/// Per-field UTF-8 byte ceiling on `DispatchProvenance::provider_id` and `model_id`.
pub const MAX_PROVIDER_OR_MODEL_ID_BYTES: usize = 128;
/// Per-record UTF-8 byte ceiling on `DispatchProvenance::fallback_cause`.
pub const MAX_FALLBACK_CAUSE_BYTES: usize = 64;
/// Default WebAssembly RAM ceiling (16 MiB) for `ReplaySession`'s unified LRU keyframe cache.
pub const DEFAULT_REPLAY_CACHE_BYTES: u64 = 16_777_216;
/// Pre-allocation ceiling (64 KiB) on the uncompressed UTF-8 JSON `SaveHeader` frame.
pub const MAX_SAVE_HEADER_BYTES: usize = 65_536;
/// Operational ceiling (256 MiB) on uncompressed `SaveBody` JSON during encode and decode.
pub const MAX_SAVE_BODY_UNCOMPRESSED_BYTES: usize = 268_435_456;
/// Operational byte cap (16 MiB) on UTF-8 JSON `PbemTurnBundle` payloads during decode and encode.
pub const MAX_PBEM_BUNDLE_BYTES: usize = 16_777_216;
