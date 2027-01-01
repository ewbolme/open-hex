//! Pure-Rust action-only replay runner operating strictly through [`SimulationEngine`] without
//! invoking AI or tactical planners (`G-5`, `INV-1`, `RSK-034`, `RSK-133`).

use std::sync::Arc;

use fog_of_war::{ApplyActionError, SimulationEngine};
use sim_core::{MajorPowerId, PlayableSide, StaticScenario, TurnAction, WorldStateHash};

use crate::engine::TurnEngine;
use crate::error::{ReplayError, ReplayStepError};

/// One deterministic step executed by [`replay_steps`] and [`replay_from_static_scenario`]
/// strictly through [`SimulationEngine`] without invoking AI or tactical controllers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayStep {
    /// Enters `TurnExecutionStage::Stage2Strategic`.
    BeginStage2,
    /// Exits `TurnExecutionStage::Stage2Strategic` into `TurnExecutionStage::LiveExecution`.
    FinishStage2,
    /// Applies a single domain [`TurnAction`].
    Action(TurnAction),
    /// Completes the active major power's turn.
    EndTurn,
}

/// Summary of the final engine cursor, victor, and canonical state hash after action-only replay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayOutcome {
    /// Total number of [`ReplayStep`] entries applied before completion.
    pub steps_applied: usize,
    /// Final 1-based campaign turn number.
    pub final_turn: u32,
    /// Final active playable faction side.
    pub final_active_side: PlayableSide,
    /// Final active major power identifier.
    pub final_active_power: MajorPowerId,
    /// Declared campaign victor, if any.
    pub victor: Option<PlayableSide>,
    /// Canonical SHA-256 [`WorldStateHash`] after applying all steps.
    pub final_state_hash: WorldStateHash,
}

/// Applies `steps` sequentially strictly through [`SimulationEngine`] methods without invoking AI
/// or tactical planners, returning [`ReplayOutcome`] on complete success.
///
/// Forward-only frame condition: on failure at `step_index`, steps `0..step_index` remain
/// committed in `engine` while the failing step leaves `engine` unchanged unless `E` latched a
/// post-write fault state.
///
/// # Errors
///
/// Returns [`ReplayError`] naming the exact 0-based `step_index` and [`ReplayStepError`] cause on
/// the first failing step.
pub fn replay_steps<E: SimulationEngine>(
    engine: &mut E,
    steps: &[ReplayStep],
) -> Result<ReplayOutcome, ReplayError> {
    for (step_index, step) in steps.iter().enumerate() {
        let step_result = match step {
            ReplayStep::BeginStage2 => engine.begin_stage2().map_err(ReplayStepError::Engine),
            ReplayStep::FinishStage2 => engine
                .finish_stage2()
                .map(|_| ())
                .map_err(ReplayStepError::Engine),
            ReplayStep::Action(action) => {
                engine
                    .apply_action(action)
                    .map(|_| ())
                    .map_err(|apply_error| match apply_error {
                        ApplyActionError::Validation(validation_error) => {
                            ReplayStepError::Validation(validation_error)
                        }
                        ApplyActionError::Engine(fow_error) => ReplayStepError::Engine(fow_error),
                    })
            }
            ReplayStep::EndTurn => engine
                .end_turn()
                .map(|_| ())
                .map_err(ReplayStepError::Engine),
        };
        if let Err(cause) = step_result {
            return Err(ReplayError { step_index, cause });
        }
    }

    Ok(ReplayOutcome {
        steps_applied: steps.len(),
        final_turn: engine.turn(),
        final_active_side: engine.active_side(),
        final_active_power: engine.active_power().clone(),
        victor: engine.victor(),
        final_state_hash: engine.state_hash(),
    })
}

/// Initializes a fresh [`TurnEngine`] from `scenario` and `match_seed`, executes `steps` via
/// [`replay_steps`], and returns both the final [`TurnEngine`] and its [`ReplayOutcome`].
///
/// # Errors
///
/// Returns [`ReplayError`] with `step_index: 0` and [`ReplayStepError::Initialization`] if
/// engine initialization fails, or the first failing step's index and cause from [`replay_steps`].
pub fn replay_from_static_scenario(
    scenario: Arc<StaticScenario>,
    match_seed: u64,
    steps: &[ReplayStep],
) -> Result<(TurnEngine, ReplayOutcome), ReplayError> {
    let mut engine =
        TurnEngine::from_static_scenario(scenario, match_seed).map_err(|error| ReplayError {
            step_index: 0,
            cause: ReplayStepError::Initialization(error),
        })?;
    let outcome = replay_steps(&mut engine, steps)?;
    Ok((engine, outcome))
}
