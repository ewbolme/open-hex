//! The engine during one power turn: stage changes, validated actions and the log of both.

use fog_of_war::{
    ApplyActionError, FowError, FowView, SimulationEngine, Stage2ValidationView, TurnExecutionStage,
};
use sim_core::TurnAction;
use turn_engine::ReplayStep;

use crate::error::StandardAiError;
use crate::failure::engine_fault;

/// What a finished power turn did to the engine.
pub(super) struct SessionOutcome {
    /// Every stage change and action, in order.
    pub(super) steps: Vec<ReplayStep>,
    /// Actions of the turn player that the engine refused.
    pub(super) refused_actions: u32,
    /// Whether an action ended the game.
    pub(super) match_ended: bool,
}

/// Borrowed engine with the record of everything the turn player has committed to it.
pub(super) struct EngineSession<'engine, E: SimulationEngine> {
    /// The engine that holds the game.
    engine: &'engine mut E,
    /// Every stage change and action so far, in order.
    steps: Vec<ReplayStep>,
    /// Actions of the turn player that the engine refused.
    refused_actions: u32,
    /// Whether the strategic stage is open. Kept here because the engine may not be asked for its
    /// stage after an error.
    strategic_stage_open: bool,
    /// Whether an action of this turn ended the game.
    match_ended: bool,
}

impl<'engine, E: SimulationEngine> EngineSession<'engine, E> {
    /// Borrows `engine` for one power turn without changing it.
    pub(super) fn new(engine: &'engine mut E) -> Self {
        Self {
            engine,
            steps: Vec::new(),
            refused_actions: 0,
            strategic_stage_open: false,
            match_ended: false,
        }
    }

    /// Returns the engine for reading.
    pub(super) fn engine(&self) -> &E {
        self.engine
    }

    /// Tells whether an action of this turn ended the game.
    pub(super) fn match_ended(&self) -> bool {
        self.match_ended
    }

    /// Opens the strategic stage at the start of a turn and takes over one that is already open. A
    /// turn that is entered later has no strategic stage any more.
    pub(super) fn enter_strategic_stage(&mut self) -> Result<(), StandardAiError> {
        match self.engine.stage() {
            TurnExecutionStage::TurnStart => {
                self.engine.begin_stage2().map_err(engine_fault)?;
                self.steps.push(ReplayStep::BeginStage2);
                self.strategic_stage_open = true;
            }
            TurnExecutionStage::Stage2Strategic => self.strategic_stage_open = true,
            TurnExecutionStage::LiveExecution => {}
        }
        Ok(())
    }

    /// Closes the strategic stage if it is open. After a victory it stays open, because the engine
    /// refuses to leave it.
    pub(super) fn leave_strategic_stage(&mut self) -> Result<(), StandardAiError> {
        if self.strategic_stage_open && !self.match_ended {
            self.close_strategic_stage().map_err(engine_fault)?;
        }
        Ok(())
    }

    /// Closes the strategic stage and logs it.
    fn close_strategic_stage(&mut self) -> Result<(), FowError> {
        self.engine.finish_stage2()?;
        self.steps.push(ReplayStep::FinishStage2);
        self.strategic_stage_open = false;
        Ok(())
    }

    /// Returns the view that shows the effect of every action so far. In the strategic stage that
    /// is the validation view, because the ordinary view is frozen at turn start.
    pub(super) fn decision_view(&self) -> Result<&FowView, StandardAiError> {
        if self.strategic_stage_open {
            self.engine
                .stage2_validation_view()
                .map(Stage2ValidationView::as_fow_view)
                .map_err(engine_fault)
        } else {
            self.live_view()
        }
    }

    /// Returns the ordinary view of the active side.
    pub(super) fn live_view(&self) -> Result<&FowView, StandardAiError> {
        self.engine.active_fow_view().map_err(engine_fault)
    }

    /// Applies `actions` in order, each validated just before; a refused one is dropped and
    /// counted. Stops when the game ends.
    pub(super) fn apply_valid_actions(
        &mut self,
        actions: &[TurnAction],
    ) -> Result<(), StandardAiError> {
        for action in actions {
            if self.match_ended {
                break;
            }
            self.apply_if_valid(action)?;
        }
        Ok(())
    }

    /// Validates and applies one action, or counts it as refused.
    fn apply_if_valid(&mut self, action: &TurnAction) -> Result<(), StandardAiError> {
        if self.engine.validate_action(action).is_err() {
            self.refused_actions = self.refused_actions.saturating_add(1);
            return Ok(());
        }
        match self.engine.apply_action(action) {
            Ok(_) => {
                self.steps.push(ReplayStep::Action(action.clone()));
                self.note_victory();
                Ok(())
            }
            // A refusal changes nothing, whichever of the two calls makes it.
            Err(ApplyActionError::Validation(_)) => {
                self.refused_actions = self.refused_actions.saturating_add(1);
                Ok(())
            }
            Err(ApplyActionError::Engine(error)) => Err(engine_fault(error)),
        }
    }

    /// Lends the engine to the tactical executor. Its actions must be logged afterwards with
    /// [`Self::log_executed_actions`].
    pub(super) fn engine_for_executor(&mut self) -> &mut E {
        self.engine
    }

    /// Logs the actions that the tactical executor has applied.
    pub(super) fn log_executed_actions(&mut self, applied_actions: Vec<TurnAction>) {
        self.steps
            .extend(applied_actions.into_iter().map(ReplayStep::Action));
    }

    /// Remembers whether the game now has a victor.
    pub(super) fn note_victory(&mut self) {
        self.match_ended = self.engine.victor().is_some();
    }

    /// Hands over the record of a turn that was played to its end.
    pub(super) fn finish(&mut self) -> SessionOutcome {
        SessionOutcome {
            steps: std::mem::take(&mut self.steps),
            refused_actions: self.refused_actions,
            match_ended: self.match_ended,
        }
    }

    /// Completes `error` for the caller: tries once to close an open strategic stage, makes no
    /// other engine call, and adds the applied steps.
    pub(super) fn abandon(&mut self, error: StandardAiError) -> StandardAiError {
        let stage_closed = self.strategic_stage_open && self.close_strategic_stage().is_ok();
        let message = if stage_closed {
            error.message
        } else {
            format!("{}; the session may be unusable", error.message)
        };
        StandardAiError {
            code: error.code,
            message,
            steps_applied: std::mem::take(&mut self.steps),
            stage_on_return: stage_closed.then_some(TurnExecutionStage::LiveExecution),
        }
    }
}
