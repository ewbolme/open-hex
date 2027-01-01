//! What a seat is: the operations the referee asks of it and the values they exchange.

use serde::{Deserialize, Serialize};
use turn_engine::ReplayStep;

/// Plays the power turns of one side in one game for one entry.
///
/// A seat is a replica without authority: it keeps its own engine in step by applying every step
/// it is told, and the referee validates everything it answers.
pub trait Seat {
    /// Describes the seat and its engine before any step. The referee reads it once.
    fn describe(&self) -> SeatDescription;

    /// Applies `steps` that others caused, in order, and returns the state hash in lower-case hex.
    ///
    /// # Errors
    ///
    /// Returns [`SeatFault`] when a step cannot be applied or the seat does not answer.
    fn observe(&mut self, steps: &[ReplayStep]) -> Result<String, SeatFault>;

    /// Plays the active power's turn on the seat's own engine, without the end of the turn.
    ///
    /// # Errors
    ///
    /// Returns [`SeatFault`] when the AI fails, asks for something forbidden or does not answer.
    fn play_power_turn(&mut self) -> Result<SeatTurn, SeatFault>;

    /// Tells a started seat that its game is over. Nothing is answered.
    fn stop(&mut self);
}

/// What a seat says about itself before the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeatDescription {
    /// Name of the entry the seat plays for.
    pub entry_name: String,
    /// `standard_ai::AI_VERSION` of the AI in the seat.
    pub ai_version: u32,
    /// Bundle hash of the seat's scenario in lower-case hex.
    pub scenario_bundle_hash: String,
    /// Protocol number the seat speaks.
    pub protocol: u32,
    /// State hash of the seat's engine before any step, in lower-case hex.
    pub state_hash: String,
    /// Baseline commit of a seat built from a revision.
    pub baseline_commit: Option<String>,
    /// Entry commit of a seat built from a revision.
    pub entry_commit: Option<String>,
}

/// What an AI did in one power turn. Its steps never include the end of the turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiTurn {
    /// Steps it applied to its engine, in order.
    pub steps: Vec<ReplayStep>,
    /// What it reports about the turn.
    pub diagnostics: SeatDiagnostics,
}

/// One power turn as a seat played it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatTurn {
    /// Steps of the turn in order, never the end of the turn.
    pub steps: Vec<ReplayStep>,
    /// What the AI reported about its own turn.
    pub diagnostics: SeatDiagnostics,
    /// State hash after the steps, in lower-case hex.
    pub state_hash: String,
}

/// What an AI reported about its own turn. No milestone and no check reads it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeatDiagnostics {
    /// Candidates the engine refused.
    pub dropped_candidates: Option<u32>,
    /// Objectives the executor degraded.
    pub degraded_objectives: Option<u32>,
    /// Units that got no order.
    pub units_without_orders: Option<u32>,
    /// Whether the AI saw a hostile hex in reach.
    pub land_contact: Option<bool>,
}

/// Why a seat is at fault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeatFault {
    /// Kind of the fault.
    pub kind: SeatFaultKind,
    /// Explanation for a reader.
    pub message: String,
    /// Code that a failed turn reported.
    pub code: Option<String>,
    /// Steps that a failed turn reported; they were not applied to the game.
    #[serde(with = "crate::step_form::steps")]
    pub steps: Vec<ReplayStep>,
}

/// Closed list of the faults of a seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SeatFaultKind {
    /// The referee's engine refuses a step.
    RefusedStep,
    /// A step while the other side is active, or an end of the turn.
    ForeignStep,
    /// The turn cannot be ended because the strategic stage was left open.
    UnfinishedTurn,
    /// A query for the other side.
    ForbiddenQuery,
    /// The AI failed in any other way.
    AiError,
    /// The hash after the seat's own turn differs.
    HashMismatch,
    /// An observed step cannot be applied, or the hash after it differs.
    Diverged,
    /// The seat's description does not fit the game.
    Mismatch,
    /// A malformed or oversized line.
    Protocol,
    /// No complete exchange within the time limit.
    Timeout,
    /// The process ended.
    Exited,
    /// The seat could not be started.
    Start,
}

impl SeatFaultKind {
    /// Tells whether another run must show the same fault. Faults that a busy machine can cause
    /// need not recur.
    pub(crate) const fn is_repeatable(self) -> bool {
        !matches!(self, Self::Timeout | Self::Exited | Self::Start)
    }
}

impl SeatFault {
    /// Builds a fault that carries neither code nor steps of a failed turn.
    pub(crate) fn new(kind: SeatFaultKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            code: None,
            steps: Vec::new(),
        }
    }
}
