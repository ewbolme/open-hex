//! Land-only vertical-slice [`SimulationEngine`] wrapping [`FowSession`] and
//! [`GroundActionValidator`] over the canonical `ground_and_supply` tick cadence (`G-6`, `INV-6`).

use std::sync::Arc;

use fog_of_war::{
    ApplyActionError, ApplyActionResult, CombatReportLog, CompositeActionValidator, EndTurnResult,
    FowError, FowErrorCode, FowSession, FowView, ObserverView, RenderSlice, SimulationEngine,
    Stage2ValidationView, TheaterFowSlice, TurnEventLog, TurnExecutionStage, ValidationError,
};
use sim_core::{
    CommandNodeId, HexRect, MajorPowerId, PlayableSide, RoleTopology, ScenarioBundle, SideId,
    StaticScenario, TurnAction, WorldState, WorldStateHash,
};

use crate::error::{GroundError, map_sim_error};
use crate::executor::execute_ground_action;
use crate::turn_lifecycle::{
    compute_next_turn_cursor, initialize_land_state, run_land_turn_transition,
};
use crate::validator::GroundActionValidator;

/// Land-only vertical-slice [`SimulationEngine`] wrapping [`FowSession`] and
/// [`GroundActionValidator`] over the canonical `ground_and_supply` tick cadence.
#[derive(Debug)]
pub struct GroundSliceEngine {
    session: FowSession,
    validator: CompositeActionValidator,
}

impl GroundSliceEngine {
    /// Initializes Turn-1 land supply on `world` (without rolling Turn-1 weather) and wraps it in
    /// a [`GroundSliceEngine`].
    ///
    /// # Errors
    ///
    /// Returns [`GroundError`] if [`initialize_land_state`] fails.
    pub fn new(mut world: WorldState) -> Result<Self, GroundError> {
        initialize_land_state(&mut world)?;
        Ok(Self::from_world_unmodified(world))
    }

    /// Validates `bundle`, initializes `WorldState` with `match_seed`, runs initial land supply,
    /// and returns a [`GroundSliceEngine`].
    ///
    /// # Errors
    ///
    /// Returns [`GroundError`] if scenario initialization or [`initialize_land_state`] fails.
    pub fn from_scenario(bundle: ScenarioBundle, match_seed: u64) -> Result<Self, GroundError> {
        let world = WorldState::from_scenario(bundle, match_seed).map_err(map_sim_error)?;
        Self::new(world)
    }

    /// Initializes `WorldState` from a pre-validated `scenario` and `match_seed`, runs initial
    /// land supply, and returns a [`GroundSliceEngine`].
    ///
    /// # Errors
    ///
    /// Returns [`GroundError`] if world seeding or [`initialize_land_state`] fails.
    pub fn from_static_scenario(
        scenario: Arc<StaticScenario>,
        match_seed: u64,
    ) -> Result<Self, GroundError> {
        let world =
            WorldState::from_static_scenario(scenario, match_seed).map_err(map_sim_error)?;
        Self::new(world)
    }

    /// Wraps an existing or checkpoint-restored [`WorldState`] with zero mutation.
    pub fn from_world_unmodified(world: WorldState) -> Self {
        Self {
            session: FowSession::new(world),
            validator: CompositeActionValidator::new().with_ground(GroundActionValidator),
        }
    }

    /// Borrows the underlying [`FowSession`] read-only.
    pub fn session(&self) -> &FowSession {
        &self.session
    }

    /// Borrows the authoritative [`WorldState`] read-only.
    pub fn world(&self) -> &WorldState {
        self.session.world()
    }
}

impl SimulationEngine for GroundSliceEngine {
    fn static_scenario(&self) -> &Arc<StaticScenario> {
        self.session.static_scenario()
    }

    fn role_topology(&self) -> &RoleTopology {
        self.session.role_topology()
    }

    fn turn(&self) -> u32 {
        self.session.turn()
    }

    fn active_side(&self) -> PlayableSide {
        self.session.active_side()
    }

    fn active_side_id(&self) -> &SideId {
        self.session.active_side_id()
    }

    fn active_power(&self) -> &MajorPowerId {
        self.session.active_power()
    }

    fn victor(&self) -> Option<PlayableSide> {
        self.session.victor()
    }

    fn stage(&self) -> TurnExecutionStage {
        self.session.stage()
    }

    fn state_hash(&self) -> WorldStateHash {
        self.session.state_hash()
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
        self.session.validate_action(&self.validator, action)
    }

    fn apply_action(&mut self, action: &TurnAction) -> Result<ApplyActionResult, ApplyActionError> {
        self.session
            .execute_action(&self.validator, action, |world| {
                if world.turn_meta().action_seq.checked_add(1).is_none() {
                    return Err(FowError {
                        code: FowErrorCode::IntegerOverflow,
                        message: "action_seq reached u64::MAX ceiling",
                    });
                }
                let TurnAction::Ground {
                    action: ground_action,
                } = action
                else {
                    return Err(FowError {
                        code: FowErrorCode::SimCoreError,
                        message: "unsupported non-ground action reached GroundSliceEngine",
                    });
                };

                let outcome =
                    execute_ground_action(world, ground_action).map_err(FowError::from)?;
                let _ = world
                    .advance_action_seq()
                    .map_err(map_sim_error)
                    .map_err(FowError::from)?;
                Ok((outcome.events, outcome.combat_reports))
            })
    }

    fn end_turn(&mut self) -> Result<EndTurnResult, FowError> {
        self.session.complete_turn(|world| {
            let next_cursor = compute_next_turn_cursor(world).map_err(FowError::from)?;
            run_land_turn_transition(world, &next_cursor).map_err(FowError::from)?;
            Ok((Vec::new(), Vec::new()))
        })
    }
}
