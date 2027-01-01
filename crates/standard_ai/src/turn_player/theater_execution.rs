//! Execution of planned theatres, one after the other, through the tactical executor.

use fog_of_war::SimulationEngine;
use sim_core::MajorPowerId;
use tactical_executor::{
    DeterministicTacticalExecutor, FallbackPolicyMode, MatchSeedHex, TacticalExecuteRequest,
    TacticalExecutor,
};

use super::engine_session::EngineSession;
use super::theater_planning::PlannedTheater;
use crate::error::{StandardAiError, StandardAiErrorCode};
use crate::failure::failure;

/// What the executor reported over all theatres of a turn.
#[derive(Debug, Default)]
pub(super) struct TheaterExecution {
    /// Executor calls made.
    pub(super) theaters_executed: u32,
    /// Objectives that the executor degraded.
    pub(super) degraded_objectives: u32,
}

/// Applies the garrison actions and executes the plan of each theatre in the given order. Stops
/// when the game ends.
pub(super) fn execute_theaters<E: SimulationEngine>(
    session: &mut EngineSession<'_, E>,
    major_power_id: &MajorPowerId,
    match_seed: u64,
    planned_theaters: Vec<PlannedTheater>,
) -> Result<TheaterExecution, StandardAiError> {
    let mut execution = TheaterExecution::default();
    for planned_theater in planned_theaters {
        session.apply_valid_actions(&planned_theater.orders.garrison_actions)?;
        if session.match_ended() {
            break;
        }
        let request = TacticalExecuteRequest {
            match_seed: MatchSeedHex::from_u64(match_seed),
            major_power_id: major_power_id.clone(),
            role_id: planned_theater.directive.role_id,
            theater_command_id: planned_theater.directive.theater_command_id,
            plan: planned_theater.orders.plan,
            fallback_mode: FallbackPolicyMode::Hold,
            prior_plan: None,
        };
        let degraded_objectives = execute_theater(session, &request)?;
        execution.theaters_executed = execution.theaters_executed.saturating_add(1);
        execution.degraded_objectives = execution
            .degraded_objectives
            .saturating_add(degraded_objectives);
        if session.match_ended() {
            break;
        }
    }
    Ok(execution)
}

/// Makes the one executor call of a theatre and returns how many objectives it degraded.
fn execute_theater<E: SimulationEngine>(
    session: &mut EngineSession<'_, E>,
    request: &TacticalExecuteRequest,
) -> Result<u32, StandardAiError> {
    let tactical_fault = |reason: String| {
        failure(
            StandardAiErrorCode::TacticalFault,
            format!("theatre {}: {reason}", request.theater_command_id),
        )
    };
    let response = DeterministicTacticalExecutor
        .execute_theater_plan(session.engine_for_executor(), request)
        .map_err(|error| tactical_fault(format!("the executor failed: {error}")))?;
    session.log_executed_actions(response.applied_actions);
    if let Some(halt) = response.halted_error {
        return Err(tactical_fault(format!(
            "the executor halted with {:?} (engine error {:?})",
            halt.code, halt.fow_error_code
        )));
    }
    session.note_victory();
    Ok(u32::try_from(response.degraded_objectives.len()).unwrap_or(u32::MAX))
}
