//! Non-reflecting error taxonomy and `sim_core` / `fog_of_war` error conversions (`G-1`, `INV-2`).

use fog_of_war::{FowError, FowErrorCode};
use sim_core::SimError;

/// Shared static message returned for absent, foreign, or opposing pending decisions in
/// `execute_campaign_action` so callers cannot distinguish enemy prompts (`CINV-2`).
pub(crate) const UNAVAILABLE_PENDING_DECISION_MESSAGE: &str =
    "campaign decision is not pending for the active power";

/// Closed, strictly non-reflecting error classification for `campaign_and_events`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CampaignErrorCode {
    /// Campaign has already ended with a declared victor.
    MatchEnded,
    /// Active or target major power has capitulated and cannot perform campaign operations.
    InactivePower,
    /// Domain precondition, entity lookup, static effect check, or input bound failed.
    PreconditionFailed,
    /// Turn number, calendar configuration, or proleptic Gregorian date is invalid.
    InvalidCalendar,
    /// Checked integer, day-ordinal, year narrowing, or `next_entity_seq` headroom overflowed.
    IntegerOverflow,
    /// Underlying `sim_core` query or mutator returned an error.
    SimCoreError,
}

/// Strictly non-reflecting error returned by `campaign_and_events` entry points.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct CampaignError {
    /// Machine-readable failure classification.
    pub code: CampaignErrorCode,
    /// Static non-reflecting diagnostic message template.
    pub message: &'static str,
}

impl CampaignError {
    /// Constructs a [`CampaignError`] from a closed error code and static message template.
    pub const fn new(code: CampaignErrorCode, message: &'static str) -> Self {
        Self { code, message }
    }
}

impl From<CampaignError> for FowError {
    /// Maps a [`CampaignError`] into a non-reflecting [`FowError`] preserving static templates.
    fn from(error: CampaignError) -> Self {
        let code = match error.code {
            CampaignErrorCode::MatchEnded => FowErrorCode::MatchEnded,
            CampaignErrorCode::InactivePower => FowErrorCode::InactiveSide,
            CampaignErrorCode::IntegerOverflow => FowErrorCode::IntegerOverflow,
            CampaignErrorCode::PreconditionFailed
            | CampaignErrorCode::InvalidCalendar
            | CampaignErrorCode::SimCoreError => FowErrorCode::SimCoreError,
        };
        Self {
            code,
            message: error.message,
        }
    }
}

/// Converts a `sim_core` error into a non-reflecting [`CampaignError`] with a static template.
pub(crate) fn map_sim_error(error: SimError) -> CampaignError {
    CampaignError::new(CampaignErrorCode::SimCoreError, error.message)
}
