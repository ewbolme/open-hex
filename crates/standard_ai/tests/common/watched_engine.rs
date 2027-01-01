//! An engine that passes every call to a real [`TurnEngine`], records it and can fail chosen calls.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use fog_of_war::{
    ApplyActionError, ApplyActionResult, CombatReportLog, EndTurnResult, FowError, FowErrorCode,
    FowView, ObserverView, RenderSlice, SimulationEngine, Stage2ValidationView, TheaterFowSlice,
    TurnEventLog, TurnExecutionStage, ValidationError, ValidationErrorCode,
};
use sim_core::{
    CommandNodeId, HexRect, MajorPowerId, PlayableSide, RoleTopology, SideId, StaticScenario,
    TurnAction, WorldStateHash,
};
use turn_engine::TurnEngine;

/// The methods of [`SimulationEngine`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EngineCall {
    /// `static_scenario`.
    StaticScenario,
    /// `role_topology`.
    RoleTopology,
    /// `turn`.
    Turn,
    /// `active_side`.
    ActiveSide,
    /// `active_side_id`.
    ActiveSideId,
    /// `active_power`.
    ActivePower,
    /// `victor`.
    Victor,
    /// `stage`.
    Stage,
    /// `state_hash`.
    StateHash,
    /// `active_fow_view`.
    ActiveFowView,
    /// `fow_view`.
    FowView,
    /// `theater_fow_slice`.
    TheaterFowSlice,
    /// `render_slice`.
    RenderSlice,
    /// `stage2_validation_view`.
    Stage2ValidationView,
    /// `observer_view`.
    ObserverView,
    /// `observer_render_slice`.
    ObserverRenderSlice,
    /// `turn_event_log`.
    TurnEventLog,
    /// `combat_reports`.
    CombatReports,
    /// `begin_stage2`.
    BeginStage2,
    /// `finish_stage2`.
    FinishStage2,
    /// `validate_action`.
    ValidateAction,
    /// `apply_action`.
    ApplyAction,
    /// `end_turn`.
    EndTurn,
}

/// Which call fails with an engine error, without reaching the real engine.
#[derive(Debug, Clone, Copy)]
pub struct Fault {
    /// Method that fails.
    pub call: EngineCall,
    /// Stage in which its calls are counted.
    pub stage: TurnExecutionStage,
    /// Number of calls in that stage that still succeed.
    pub successes: usize,
    /// Whether every later call in that stage fails as well.
    pub repeats: bool,
}

/// A real engine whose calls are recorded.
pub struct WatchedEngine {
    /// The engine that answers every call that is not failed.
    pub engine: TurnEngine,
    /// Engine error to inject, if any.
    pub fault: Option<Fault>,
    /// Actions that `validate_action` refuses in addition to those the real engine refuses.
    pub refuses: fn(&TurnAction) -> bool,
    calls: RefCell<Vec<EngineCall>>,
    counted_calls: Cell<usize>,
    calls_before_fault: Cell<Option<usize>>,
    last_validated_action: RefCell<Option<TurnAction>>,
    unvalidated_actions: Vec<TurnAction>,
    late_refusals: Vec<ValidationError>,
}

impl WatchedEngine {
    /// Watches `engine` without failing any call.
    pub fn new(engine: TurnEngine) -> Self {
        Self {
            engine,
            fault: None,
            refuses: |_| false,
            calls: RefCell::new(Vec::new()),
            counted_calls: Cell::new(0),
            calls_before_fault: Cell::new(None),
            last_validated_action: RefCell::new(None),
            unvalidated_actions: Vec::new(),
            late_refusals: Vec::new(),
        }
    }

    /// Lists every call so far, in order.
    pub fn calls(&self) -> Vec<EngineCall> {
        self.calls.borrow().clone()
    }

    /// Lists the calls made after the injected error, or `None` when it has not happened.
    pub fn calls_after_fault(&self) -> Option<Vec<EngineCall>> {
        let first_later_call = self.calls_before_fault.get()? + 1;
        Some(self.calls.borrow()[first_later_call..].to_vec())
    }

    /// Lists the actions that were applied although another action, or none, was validated last.
    pub fn unvalidated_actions(&self) -> &[TurnAction] {
        &self.unvalidated_actions
    }

    /// Lists the validation errors with which the real engine answered `apply_action`.
    pub fn late_refusals(&self) -> &[ValidationError] {
        &self.late_refusals
    }

    /// Records `call`.
    fn record(&self, call: EngineCall) {
        self.calls.borrow_mut().push(call);
    }

    /// Records `call` and returns the injected error when this call is to fail.
    fn record_or_fail(&self, call: EngineCall) -> Result<(), FowError> {
        self.record(call);
        let Some(fault) = self.fault else {
            return Ok(());
        };
        if fault.call != call || fault.stage != self.engine.stage() {
            return Ok(());
        }
        let earlier_calls = self.counted_calls.get();
        self.counted_calls.set(earlier_calls + 1);
        let fails =
            earlier_calls == fault.successes || (fault.repeats && earlier_calls > fault.successes);
        if !fails {
            return Ok(());
        }
        if self.calls_before_fault.get().is_none() {
            self.calls_before_fault
                .set(Some(self.calls.borrow().len() - 1));
        }
        Err(FowError {
            code: FowErrorCode::SimCoreError,
            message: "injected engine error",
        })
    }
}

/// Builds the refusal of an action that [`WatchedEngine::refuses`] names.
fn injected_refusal() -> ValidationError {
    ValidationError::new(ValidationErrorCode::RuleViolation, "injected refusal")
}

impl SimulationEngine for WatchedEngine {
    fn static_scenario(&self) -> &Arc<StaticScenario> {
        self.record(EngineCall::StaticScenario);
        self.engine.static_scenario()
    }

    fn role_topology(&self) -> &RoleTopology {
        self.record(EngineCall::RoleTopology);
        self.engine.role_topology()
    }

    fn turn(&self) -> u32 {
        self.record(EngineCall::Turn);
        self.engine.turn()
    }

    fn active_side(&self) -> PlayableSide {
        self.record(EngineCall::ActiveSide);
        self.engine.active_side()
    }

    fn active_side_id(&self) -> &SideId {
        self.record(EngineCall::ActiveSideId);
        self.engine.active_side_id()
    }

    fn active_power(&self) -> &MajorPowerId {
        self.record(EngineCall::ActivePower);
        self.engine.active_power()
    }

    fn victor(&self) -> Option<PlayableSide> {
        self.record(EngineCall::Victor);
        self.engine.victor()
    }

    fn stage(&self) -> TurnExecutionStage {
        self.record(EngineCall::Stage);
        self.engine.stage()
    }

    fn state_hash(&self) -> WorldStateHash {
        self.record(EngineCall::StateHash);
        self.engine.state_hash()
    }

    fn active_fow_view(&self) -> Result<&FowView, FowError> {
        self.record_or_fail(EngineCall::ActiveFowView)?;
        self.engine.active_fow_view()
    }

    fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        self.record(EngineCall::FowView);
        self.engine.fow_view(side)
    }

    fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        self.record(EngineCall::TheaterFowSlice);
        self.engine
            .theater_fow_slice(side, major_power_id, theater_node_id, ao_margin_hexes)
    }

    fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.record(EngineCall::RenderSlice);
        self.engine.render_slice(side, viewport)
    }

    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        self.record_or_fail(EngineCall::Stage2ValidationView)?;
        self.engine.stage2_validation_view()
    }

    fn observer_view(&self) -> Result<ObserverView, FowError> {
        self.record(EngineCall::ObserverView);
        self.engine.observer_view()
    }

    fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.record(EngineCall::ObserverRenderSlice);
        self.engine.observer_render_slice(viewport)
    }

    fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError> {
        self.record(EngineCall::TurnEventLog);
        self.engine.turn_event_log(side)
    }

    fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError> {
        self.record(EngineCall::CombatReports);
        self.engine.combat_reports(side)
    }

    fn begin_stage2(&mut self) -> Result<(), FowError> {
        self.record_or_fail(EngineCall::BeginStage2)?;
        self.engine.begin_stage2()
    }

    fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        self.record_or_fail(EngineCall::FinishStage2)?;
        self.engine.finish_stage2()
    }

    fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError> {
        self.record(EngineCall::ValidateAction);
        self.last_validated_action.replace(Some(action.clone()));
        if (self.refuses)(action) {
            return Err(injected_refusal());
        }
        self.engine.validate_action(action)
    }

    fn apply_action(&mut self, action: &TurnAction) -> Result<ApplyActionResult, ApplyActionError> {
        self.record_or_fail(EngineCall::ApplyAction)
            .map_err(ApplyActionError::Engine)?;
        if self.last_validated_action.take().as_ref() != Some(action) {
            self.unvalidated_actions.push(action.clone());
        }
        if (self.refuses)(action) {
            return Err(ApplyActionError::Validation(injected_refusal()));
        }
        let result = self.engine.apply_action(action);
        if let Err(ApplyActionError::Validation(refusal)) = &result {
            self.late_refusals.push(refusal.clone());
        }
        result
    }

    fn end_turn(&mut self) -> Result<EndTurnResult, FowError> {
        self.record_or_fail(EngineCall::EndTurn)?;
        self.engine.end_turn()
    }
}
