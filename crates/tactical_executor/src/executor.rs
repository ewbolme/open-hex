//! Swappable [`TacticalExecutor`] trait, pure-Rust [`DeterministicTacticalExecutor`], and shared
//! committed-action / partial-commit halt execution context (`design.md` §2.2.3, §2.3.3).

mod air_phase;
mod ground_phase;
mod hq_phase;
mod naval_phase;

use fog_of_war::{
    ApplyActionError, CombatReport, FilteredDomainEvent, FowView, SimulationEngine,
    TurnExecutionStage, ValidationErrorCode,
};
use sim_core::{DigestHex, TurnAction};

use crate::dto::{
    DegradedObjectiveNote, DegradedObjectiveReason, TacticalExecuteRequest,
    TacticalExecuteResponse, TacticalHaltCode, TacticalHaltError,
};
use crate::error::{TacticalError, TacticalErrorCode};
use crate::pathfinding::PathfindingCache;
use crate::validation::{ObjectiveOrigin, validate_theater_plan_bundle_internal};

use self::air_phase::execute_air_phase;
use self::ground_phase::{GroundPhaseInput, execute_ground_phase};
use self::hq_phase::execute_field_hq_phase;
use self::naval_phase::execute_naval_phase;

/// Swappable tactical execution boundary decoupling Stage 3 theater plans from hex-level simulation.
pub trait TacticalExecutor {
    /// Validates and executes `request` live against `engine`, returning committed actions,
    /// aggregated filtered outputs, degradation diagnostics, and final state hash.
    ///
    /// # Errors
    ///
    /// Returns [`TacticalError`] with zero engine mutation when stage or root-scope pre-checks fail.
    fn execute_theater_plan<E: SimulationEngine>(
        &self,
        engine: &mut E,
        request: &TacticalExecuteRequest,
    ) -> Result<TacticalExecuteResponse, TacticalError>;
}

/// Default deterministic CPU implementation of [`TacticalExecutor`].
#[derive(Debug, Clone, Copy, Default)]
pub struct DeterministicTacticalExecutor;

/// Control flow signal returned by phase runners when victory or a mid-execution halt terminates execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StepControl {
    /// Proceed to the next action or phase.
    Continue,
    /// Stop remaining phases cleanly (either campaign victory occurred or `halted_error` was set).
    StopRun,
}

/// Outcome of validating and attempting to apply a single [`TurnAction`] live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActionAttemptResult {
    /// Action validated and committed into `engine` and `applied_actions`.
    Committed,
    /// Action failed `validate_action` with zero mutation (optional note already recorded).
    ValidationRejected,
    /// Execution halted due to `victor().is_some()` or a mid-execution engine/validation fault.
    StopRun,
}

/// Mutable per-call execution state shared across Phases A–D of [`DeterministicTacticalExecutor`].
pub(super) struct ExecutionContext {
    /// Committed actions pushed strictly after `engine.apply_action` returned `Ok`.
    applied_actions: Vec<TurnAction>,
    /// Aggregated filtered domain events from committed actions.
    events: Vec<FilteredDomainEvent>,
    /// Aggregated filtered combat reports from committed actions.
    combat_reports: Vec<CombatReport>,
    /// `true` iff any domain activated `FallbackPolicy`.
    fallback_used: bool,
    /// Validation and runtime degraded-objective diagnostics.
    degraded_objectives: Vec<DegradedObjectiveNote>,
    /// `true` iff any committed live action expanded visibility.
    visibility_expanded: bool,
    /// Isolated per-call `AiRngKey` step counter.
    pub(super) ai_step_seq: u64,
    /// Optional non-fatal mid-execution halt metadata retaining partial commits.
    pub(super) halted_error: Option<TacticalHaltError>,
    /// Per-`state_revision` spatial index and backward Dijkstra caches.
    pub(super) pathfinding_cache: PathfindingCache,
}

impl ExecutionContext {
    /// Initializes an execution context seeded with validation fallback state and diagnostics.
    fn new(fallback_used: bool, degraded_objectives: Vec<DegradedObjectiveNote>) -> Self {
        Self {
            applied_actions: Vec::new(),
            events: Vec::new(),
            combat_reports: Vec::new(),
            fallback_used,
            degraded_objectives,
            visibility_expanded: false,
            ai_step_seq: 0,
            halted_error: None,
            pathfinding_cache: PathfindingCache::default(),
        }
    }

    /// Reads the live active [`FowView`], recording a partial-commit `FowError` halt on failure.
    pub(super) fn read_active_view<'a, E: SimulationEngine>(
        &mut self,
        engine: &'a E,
    ) -> Option<&'a FowView> {
        match engine.active_fow_view() {
            Ok(view) => Some(view),
            Err(fow_error) => {
                self.halted_error = Some(TacticalHaltError {
                    code: TacticalHaltCode::FowError,
                    fow_error_code: Some(fow_error.code),
                });
                None
            }
        }
    }

    /// Appends one runtime [`DegradedObjectiveNote`] preserving original submitted-plan provenance.
    pub(super) fn record_degraded_note(
        &mut self,
        origin: ObjectiveOrigin,
        reason: DegradedObjectiveReason,
    ) {
        self.degraded_objectives.push(DegradedObjectiveNote {
            domain: origin.domain,
            objective_index: Some(origin.objective_index),
            reason,
            from_prior_plan: origin.from_prior_plan,
        });
    }

    /// Checks `victor()`, validates `action`, applies it if valid, and preserves partial commits
    /// on any mid-execution halt (`design.md` §2.3.3 #2–#3).
    pub(super) fn try_validate_and_apply<E: SimulationEngine>(
        &mut self,
        engine: &mut E,
        action: TurnAction,
        planned_origin: Option<ObjectiveOrigin>,
    ) -> ActionAttemptResult {
        if engine.victor().is_some() {
            return ActionAttemptResult::StopRun;
        }
        if let Err(validation_error) = engine.validate_action(&action) {
            if let Some(origin) = planned_origin {
                let reason = match validation_error.code() {
                    ValidationErrorCode::DomainNotSupported => {
                        DegradedObjectiveReason::DomainNotSupported
                    }
                    _ => DegradedObjectiveReason::ValidationRejected,
                };
                self.record_degraded_note(origin, reason);
            }
            return ActionAttemptResult::ValidationRejected;
        }
        match engine.apply_action(&action) {
            Ok(outcome) => {
                self.applied_actions.push(action);
                self.events.extend(outcome.events);
                self.combat_reports.extend(outcome.combat_reports);
                self.visibility_expanded |= outcome.visibility_expanded;
                ActionAttemptResult::Committed
            }
            Err(ApplyActionError::Engine(fow_error)) => {
                self.halted_error = Some(TacticalHaltError {
                    code: TacticalHaltCode::FowError,
                    fow_error_code: Some(fow_error.code),
                });
                ActionAttemptResult::StopRun
            }
            Err(ApplyActionError::Validation(_)) => {
                self.halted_error = Some(TacticalHaltError {
                    code: TacticalHaltCode::UnexpectedValidationFailure,
                    fow_error_code: None,
                });
                ActionAttemptResult::StopRun
            }
        }
    }

    /// Consumes this context and stamps `final_state_hash` into a [`TacticalExecuteResponse`].
    fn finish<E: SimulationEngine>(mut self, engine: &E) -> TacticalExecuteResponse {
        let ai_steps_executed = match u32::try_from(self.ai_step_seq) {
            Ok(count) => count,
            Err(_) => {
                if self.halted_error.is_none() {
                    self.halted_error = Some(TacticalHaltError {
                        code: TacticalHaltCode::IntegerOverflow,
                        fow_error_code: None,
                    });
                }
                u32::MAX
            }
        };
        TacticalExecuteResponse {
            applied_actions: self.applied_actions,
            events: self.events,
            combat_reports: self.combat_reports,
            fallback_used: self.fallback_used,
            degraded_objectives: self.degraded_objectives,
            visibility_expanded: self.visibility_expanded,
            ai_steps_executed,
            final_state_hash: DigestHex(engine.state_hash().0),
            halted_error: self.halted_error,
        }
    }
}

impl TacticalExecutor for DeterministicTacticalExecutor {
    fn execute_theater_plan<E: SimulationEngine>(
        &self,
        engine: &mut E,
        request: &TacticalExecuteRequest,
    ) -> Result<TacticalExecuteResponse, TacticalError> {
        if engine.stage() == TurnExecutionStage::Stage2Strategic {
            return Err(TacticalError::new(
                TacticalErrorCode::StageViolation,
                "cannot execute Stage 3 theater plan during Stage2Strategic",
            ));
        }

        let validated = {
            let initial_view = engine.active_fow_view().map_err(|fow_error| {
                TacticalError::new(TacticalErrorCode::Fow(fow_error.code), fow_error.message)
            })?;
            validate_theater_plan_bundle_internal(
                initial_view,
                engine.static_scenario(),
                engine.role_topology(),
                request,
            )?
        };

        let mut context = ExecutionContext::new(
            validated.public_plan.fallback_used,
            validated.public_plan.degraded_objectives,
        );

        // Phase A — Air Directives.
        if let Some(air_plan) = &validated.public_plan.air
            && matches!(
                execute_air_phase(
                    &mut context,
                    engine,
                    &air_plan.directives,
                    &validated.air_origins,
                ),
                StepControl::StopRun
            )
        {
            return Ok(context.finish(engine));
        }

        // Phase B — Naval Missions.
        let embark_claimed_units = if let Some(naval_plan) = &validated.public_plan.naval {
            let (step, claimed_units) = execute_naval_phase(
                &mut context,
                engine,
                &request.theater_command_id,
                &naval_plan.missions,
                &validated.naval_origins,
            );
            if matches!(step, StepControl::StopRun) {
                return Ok(context.finish(engine));
            }
            claimed_units
        } else {
            std::collections::BTreeSet::new()
        };

        // Phase C — Ground Combined-Arms Execution (or Hold Fallback).
        let ground_input = GroundPhaseInput {
            request,
            subtree_nodes: &validated.subtree_nodes,
            ground_hold_fallback: validated.public_plan.ground_hold_fallback,
            operational: validated.public_plan.operational.as_ref(),
            ground_origins: &validated.ground_origins,
            embark_claimed_units: &embark_claimed_units,
        };
        if matches!(
            execute_ground_phase(&mut context, engine, &ground_input),
            StepControl::StopRun
        ) {
            return Ok(context.finish(engine));
        }

        // Phase D — Field HQ Positioning.
        let _ = execute_field_hq_phase(
            &mut context,
            engine,
            &request.major_power_id,
            &validated.subtree_nodes,
            validated.public_plan.operational.as_ref(),
            &validated.ground_origins,
        );

        Ok(context.finish(engine))
    }
}
