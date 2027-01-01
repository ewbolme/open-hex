//! The standing-order summary that every AI turn leaves for the next one.
//!
//! Its JSON form is that of `StandingDirectivesSnapshot` in `packages/agent-prompts-and-memory`,
//! so the orchestrator stores it without conversion.

mod binding;
mod summary;
mod texts;

use serde::{Deserialize, Serialize};
use sim_core::{CommandNodeId, MajorPowerId, SideId};
use tactical_executor::OperationalPosture;

pub(crate) use self::binding::{BindingOrder, binding_orders};
pub(crate) use self::summary::summarize_directives;

/// Most entries of a summary that are written or read.
const MAX_SUMMARY_ENTRIES: usize = 32;

/// Who wrote a standing-order summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StandingOrderSource {
    /// The High Command role of the orchestrator; the only source that binds a theatre.
    HighCommand,
    /// The Standard AI, in a turn in which High Command orders bound at least one theatre.
    CarriedForward,
    /// The Standard AI, from the situation alone.
    FallbackSynthesized,
}

/// Standing orders of one theatre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandingOrderEntry {
    /// Command node of the theatre.
    pub theater_command_id: CommandNodeId,
    /// Posture the theatre takes.
    pub posture_guidance: OperationalPosture,
    /// Priority from 1 (highest) to 5.
    pub priority: u8,
    /// The theatre's objectives in English, at most 256 bytes.
    pub objectives_summary: String,
    /// Constraints on the theatre; the Standard AI always leaves this empty.
    pub constraints: Vec<String>,
}

/// Standing orders of one power for one round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandingOrderSummary {
    /// Side of the power.
    pub side_id: SideId,
    /// Power the orders are for.
    pub major_power_id: MajorPowerId,
    /// Round that was planned.
    pub turn: u32,
    /// Who wrote the orders.
    pub source: StandingOrderSource,
    /// Why a fallback was used, at most 256 bytes. The Standard AI leaves it empty for its caller
    /// to fill; an empty value is serialized as `null`, never left out.
    pub fallback_reason: Option<String>,
    /// One or two English sentences on the war and the main effort, at most 1,024 bytes.
    pub national_intent: String,
    /// One entry per theatre, at most 32.
    pub theater_directives: Vec<StandingOrderEntry>,
}
