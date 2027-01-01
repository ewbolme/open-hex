//! The engine that a seat hands to its AI: it refuses `end_turn` and every look at the other side.
#![expect(clippy::unimplemented, reason = "stub of the red phase")]

use std::marker::PhantomData;
use std::sync::Arc;

use fog_of_war::{
    ApplyActionError, ApplyActionResult, CombatReportLog, EndTurnResult, FowError, FowView,
    ObserverView, RenderSlice, SimulationEngine, Stage2ValidationView, TheaterFowSlice,
    TurnEventLog, TurnExecutionStage, ValidationError,
};
use sim_core::{
    CommandNodeId, HexRect, MajorPowerId, PlayableSide, RoleTopology, SideId, StaticScenario,
    TurnAction, WorldStateHash,
};

use crate::seat::SeatFaultKind;

/// Forwards every call to an engine except `end_turn`, the observer views and a query for a side
/// other than the one that was active when it was created. It remembers each refusal.
pub struct RestrictedEngine<'engine, E: SimulationEngine> {
    /// The engine that answers the permitted calls.
    engine: PhantomData<&'engine mut E>,
}

impl<'engine, E: SimulationEngine> RestrictedEngine<'engine, E> {
    /// Restricts `engine` to the side that is active now.
    pub fn new(engine: &'engine mut E) -> Self {
        let _ = engine;
        unimplemented!()
    }

    /// Returns the fault that the refusals so far amount to: `ForbiddenQuery` when a query was
    /// refused, otherwise `ForeignStep` when `end_turn` was, and `None` when nothing was.
    pub fn refusal(&self) -> Option<SeatFaultKind> {
        unimplemented!()
    }
}

impl<E: SimulationEngine> SimulationEngine for RestrictedEngine<'_, E> {
    fn static_scenario(&self) -> &Arc<StaticScenario> {
        unimplemented!()
    }

    fn role_topology(&self) -> &RoleTopology {
        unimplemented!()
    }

    fn turn(&self) -> u32 {
        unimplemented!()
    }

    fn active_side(&self) -> PlayableSide {
        unimplemented!()
    }

    fn active_side_id(&self) -> &SideId {
        unimplemented!()
    }

    fn active_power(&self) -> &MajorPowerId {
        unimplemented!()
    }

    fn victor(&self) -> Option<PlayableSide> {
        unimplemented!()
    }

    fn stage(&self) -> TurnExecutionStage {
        unimplemented!()
    }

    fn state_hash(&self) -> WorldStateHash {
        unimplemented!()
    }

    fn active_fow_view(&self) -> Result<&FowView, FowError> {
        unimplemented!()
    }

    fn fow_view(&self, _side: &SideId) -> Result<FowView, FowError> {
        unimplemented!()
    }

    fn theater_fow_slice(
        &self,
        _side: &SideId,
        _major_power_id: &MajorPowerId,
        _theater_node_id: &CommandNodeId,
        _ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        unimplemented!()
    }

    fn render_slice(&self, _side: &SideId, _viewport: HexRect) -> Result<RenderSlice, FowError> {
        unimplemented!()
    }

    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        unimplemented!()
    }

    fn observer_view(&self) -> Result<ObserverView, FowError> {
        unimplemented!()
    }

    fn observer_render_slice(&self, _viewport: HexRect) -> Result<RenderSlice, FowError> {
        unimplemented!()
    }

    fn turn_event_log(&self, _side: &SideId) -> Result<TurnEventLog, FowError> {
        unimplemented!()
    }

    fn combat_reports(&self, _side: &SideId) -> Result<CombatReportLog, FowError> {
        unimplemented!()
    }

    fn begin_stage2(&mut self) -> Result<(), FowError> {
        unimplemented!()
    }

    fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        unimplemented!()
    }

    fn validate_action(&self, _action: &TurnAction) -> Result<(), ValidationError> {
        unimplemented!()
    }

    fn apply_action(
        &mut self,
        _action: &TurnAction,
    ) -> Result<ApplyActionResult, ApplyActionError> {
        unimplemented!()
    }

    fn end_turn(&mut self) -> Result<EndTurnResult, FowError> {
        unimplemented!()
    }
}
