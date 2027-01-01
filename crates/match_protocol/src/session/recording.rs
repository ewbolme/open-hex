//! Scoped [`SimulationEngine`] adapter returned by [`MatchSession::recording_engine_mut`]
//! (`G-5`, `INV-2`, `INV-4`).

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

use super::{MatchSession, ensure_live_mutable_fow};

/// Scoped [`SimulationEngine`] adapter returned by [`MatchSession::recording_engine_mut`] that
/// enforces poison, post-victory, and sealed-victory guards while recording successful steps.
#[derive(Debug)]
pub struct RecordingSimulationEngine<'session> {
    /// Borrowed parent live match session receiving recorded `ProtocolReplayStep` entries.
    session: &'session mut MatchSession,
}

impl<'session> RecordingSimulationEngine<'session> {
    /// Wraps `session` in a scoped recording adapter.
    pub(super) fn new(session: &'session mut MatchSession) -> Self {
        Self { session }
    }
}

impl SimulationEngine for RecordingSimulationEngine<'_> {
    fn static_scenario(&self) -> &Arc<StaticScenario> {
        self.session.engine.static_scenario()
    }

    fn role_topology(&self) -> &RoleTopology {
        self.session.engine.role_topology()
    }

    fn turn(&self) -> u32 {
        self.session.engine.turn()
    }

    fn active_side(&self) -> PlayableSide {
        self.session.engine.active_side()
    }

    fn active_side_id(&self) -> &SideId {
        self.session.engine.active_side_id()
    }

    fn active_power(&self) -> &MajorPowerId {
        self.session.engine.active_power()
    }

    fn victor(&self) -> Option<PlayableSide> {
        self.session.engine.victor()
    }

    fn stage(&self) -> TurnExecutionStage {
        self.session.engine.stage()
    }

    fn state_hash(&self) -> WorldStateHash {
        self.session.engine.state_hash()
    }

    fn active_fow_view(&self) -> Result<&FowView, FowError> {
        self.session.active_fow_view()
    }

    fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        self.session.fow_view(side)
    }

    fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        self.session
            .theater_fow_slice(side, major_power_id, theater_node_id, ao_margin_hexes)
    }

    fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.session.render_slice(side, viewport)
    }

    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        self.session.stage2_validation_view()
    }

    fn observer_view(&self) -> Result<ObserverView, FowError> {
        self.session.observer_view()
    }

    fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.session.observer_render_slice(viewport)
    }

    fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError> {
        self.session.turn_event_log(side)
    }

    fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError> {
        self.session.combat_reports(side)
    }

    fn begin_stage2(&mut self) -> Result<(), FowError> {
        self.session.begin_stage2()
    }

    fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        self.session.finish_stage2()
    }

    fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError> {
        self.session.validate_action(action)
    }

    fn apply_action(&mut self, action: &TurnAction) -> Result<ApplyActionResult, ApplyActionError> {
        self.session.apply_action(action)
    }

    fn end_turn(&mut self) -> Result<EndTurnResult, FowError> {
        ensure_live_mutable_fow(&self.session.engine)?;
        Err(FowError {
            code: FowErrorCode::StageViolation,
            message: "unkeyed end_turn is rejected on RecordingSimulationEngine",
        })
    }
}
