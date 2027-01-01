//! The engine that a seat hands to its AI: it refuses `end_turn` and every look at the other side.

use std::cell::Cell;
use std::sync::Arc;

use fog_of_war::{
    ApplyActionError, ApplyActionResult, CombatReportLog, EndTurnResult, FowError, FowErrorCode,
    FowView, ObserverView, RenderSlice, SimulationEngine, Stage2ValidationView, TheaterFowSlice,
    TurnEventLog, TurnExecutionStage, ValidationError,
};
use sim_core::{
    CommandNodeId, HexRect, MajorPowerId, PlayableSide, RoleTopology, SideId, StaticScenario,
    TurnAction, WorldStateHash,
};
use turn_engine::TurnEngine;

use crate::seat::SeatFaultKind;

/// Forwards every call to an engine except `end_turn`, the observer views and a query for a side
/// other than the one that was active when it was created. It remembers each refusal.
pub struct RestrictedEngine<'engine> {
    /// The engine that answers the permitted calls.
    engine: &'engine mut TurnEngine,
    /// The only side that may be asked about.
    permitted_side: SideId,
    /// Whether a query was refused. Queries take `&self`, hence the cell.
    has_refused_query: Cell<bool>,
    /// Whether an end of the turn was refused.
    has_refused_end_turn: bool,
}

impl<'engine> RestrictedEngine<'engine> {
    /// Restricts `engine` to the side that is active now.
    pub fn new(engine: &'engine mut TurnEngine) -> Self {
        let permitted_side = engine.active_side_id().clone();
        Self {
            engine,
            permitted_side,
            has_refused_query: Cell::new(false),
            has_refused_end_turn: false,
        }
    }

    /// Returns the fault that the refusals so far amount to: `ForbiddenQuery` when a query was
    /// refused, otherwise `ForeignStep` when `end_turn` was, and `None` when nothing was.
    pub fn refusal(&self) -> Option<SeatFaultKind> {
        if self.has_refused_query.get() {
            Some(SeatFaultKind::ForbiddenQuery)
        } else if self.has_refused_end_turn {
            Some(SeatFaultKind::ForeignStep)
        } else {
            None
        }
    }

    /// Refuses a query about any side but the permitted one.
    fn permit(&self, side: &SideId) -> Result<(), FowError> {
        if *side == self.permitted_side {
            return Ok(());
        }
        Err(self.refuse_query(
            FowErrorCode::InactiveSide,
            "a seat may ask only about the side it plays",
        ))
    }

    /// Notes a refused query and builds its error.
    fn refuse_query(&self, code: FowErrorCode, message: &'static str) -> FowError {
        self.has_refused_query.set(true);
        FowError { code, message }
    }

    /// Builds the error of a refused observer view.
    fn refuse_observer(&self) -> FowError {
        self.refuse_query(
            FowErrorCode::ObserverNotAllowed,
            "a seat may not use the observer views",
        )
    }
}

impl SimulationEngine for RestrictedEngine<'_> {
    fn static_scenario(&self) -> &Arc<StaticScenario> {
        self.engine.static_scenario()
    }

    fn role_topology(&self) -> &RoleTopology {
        self.engine.role_topology()
    }

    fn turn(&self) -> u32 {
        self.engine.turn()
    }

    fn active_side(&self) -> PlayableSide {
        self.engine.active_side()
    }

    fn active_side_id(&self) -> &SideId {
        self.engine.active_side_id()
    }

    fn active_power(&self) -> &MajorPowerId {
        self.engine.active_power()
    }

    fn victor(&self) -> Option<PlayableSide> {
        self.engine.victor()
    }

    fn stage(&self) -> TurnExecutionStage {
        self.engine.stage()
    }

    fn state_hash(&self) -> WorldStateHash {
        self.engine.state_hash()
    }

    fn active_fow_view(&self) -> Result<&FowView, FowError> {
        self.engine.active_fow_view()
    }

    fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        self.permit(side)?;
        self.engine.fow_view(side)
    }

    fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        self.permit(side)?;
        self.engine
            .theater_fow_slice(side, major_power_id, theater_node_id, ao_margin_hexes)
    }

    fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.permit(side)?;
        self.engine.render_slice(side, viewport)
    }

    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        self.engine.stage2_validation_view()
    }

    fn observer_view(&self) -> Result<ObserverView, FowError> {
        Err(self.refuse_observer())
    }

    fn observer_render_slice(&self, _viewport: HexRect) -> Result<RenderSlice, FowError> {
        Err(self.refuse_observer())
    }

    fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError> {
        self.permit(side)?;
        self.engine.turn_event_log(side)
    }

    fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError> {
        self.permit(side)?;
        self.engine.combat_reports(side)
    }

    fn begin_stage2(&mut self) -> Result<(), FowError> {
        self.engine.begin_stage2()
    }

    fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        self.engine.finish_stage2()
    }

    fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError> {
        self.engine.validate_action(action)
    }

    fn apply_action(&mut self, action: &TurnAction) -> Result<ApplyActionResult, ApplyActionError> {
        self.engine.apply_action(action)
    }

    fn end_turn(&mut self) -> Result<EndTurnResult, FowError> {
        self.has_refused_end_turn = true;
        Err(FowError {
            code: FowErrorCode::StageViolation,
            message: "a seat may not end its turn; the referee does",
        })
    }
}
