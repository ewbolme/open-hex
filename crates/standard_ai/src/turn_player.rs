//! Turn player: plays the active power's turn through any simulation engine.

use fog_of_war::SimulationEngine;
use serde::{Deserialize, Serialize};
use sim_core::MajorPowerId;
use turn_engine::ReplayStep;

use crate::error::{StandardAiError, not_implemented};
use crate::standing_orders::StandingOrderSummary;

/// What the caller chooses for one power turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnOptions {
    /// Seed of the AI's random streams.
    pub match_seed: u64,
    /// High Command orders that may bind posture and priority, if the caller has any.
    pub prior_standing_orders: Option<StandingOrderSummary>,
}

/// What one power turn did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerTurnReport {
    /// Power whose turn was played.
    pub major_power_id: MajorPowerId,
    /// Round of the turn.
    pub turn: u32,
    /// Every stage change and action the call committed, in order; never `EndTurn`.
    ///
    /// Left out of the serialized report, because `ReplayStep` has no serialized form; a
    /// deserialized report has no steps.
    #[serde(skip)]
    pub steps: Vec<ReplayStep>,
    /// Standing orders of the turn.
    pub standing_orders: StandingOrderSummary,
    /// Candidates the engine refused.
    pub dropped_candidates: u32,
    /// Objectives the executor degraded, over all theatres.
    pub degraded_objectives: u32,
    /// Executor calls made.
    pub theaters_executed: u32,
    /// Units beyond the executor's caps, which got no order, over all theatres.
    pub units_without_orders: u32,
    /// Whether the game ended during the call.
    pub match_ended: bool,
    /// Whether the power was at war with a hostile hex in reach of at least one theatre.
    pub land_contact: bool,
}

/// Plays the active power's turn on `engine` from any stage; the caller then calls `end_turn`.
///
/// # Errors
///
/// Returns [`StandardAiError`] when the game already has a victor, or when the engine or the
/// executor fails. Actions applied before the failure stay applied and are listed in
/// [`StandardAiError::steps_applied`]. Until the turn player is written it always returns an
/// `EngineFault` and leaves `engine` unchanged.
pub fn play_power_turn<E: SimulationEngine>(
    _engine: &mut E,
    _options: &TurnOptions,
) -> Result<PowerTurnReport, StandardAiError> {
    Err(not_implemented())
}
