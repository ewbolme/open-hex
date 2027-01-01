//! Pure-Rust authoritative turn-phase orchestrator and action-only replay runner composing
//! `sim_core`, `fog_of_war`, and all four simulation domain crates (`ground_and_supply`,
//! `economy_and_production`, `campaign_and_events`, and `naval_and_air_ops`) into a unified
//! [`TurnEngine`] implementing [`fog_of_war::SimulationEngine`] (`CINV-1`, `CINV-2`, `CINV-4`,
//! `CINV-6`, `CINV-8`).

#[cfg(test)]
mod unit_tests;

use std::sync::Arc;

use fog_of_war::{
    AnnotatedDomainEvent, ApplyActionError, ApplyActionResult, CombatReportLog,
    DomainActionValidator, EndTurnResult, FowError, FowErrorCode, FowSession, FowView,
    ObserverView, RawCombatReport, RenderSlice, SimulationEngine, Stage2ValidationView,
    TheaterFowSlice, TurnEventLog, TurnExecutionStage, ValidationError,
};
use sim_core::{
    CommandNodeId, DomainEvent, HexCoord, HexId, HexRect, MajorPowerId, PlayableSide, RoleTopology,
    ScenarioBundle, SideId, StaticScenario, TurnAction, UnitId, WorldState, WorldStateHash,
};

/// Closed, strictly non-reflecting failure classification returned by [`TurnEngine`] constructors
/// and privileged read helpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TurnEngineErrorCode {
    /// Campaign has already ended with a declared victor.
    MatchEnded,
    /// Fresh Turn-1 initialization precondition failed prior to mutation.
    PreconditionFailed,
    /// Checked integer or sequence arithmetic overflowed.
    IntegerOverflow,
    /// Engine latched its fail-closed poison bit after a post-write closure fault.
    SessionPoisoned,
    /// Underlying `sim_core` validation or lookup failed.
    SimCoreError,
    /// Underlying `fog_of_war` or domain closure error mapped to a [`FowErrorCode`].
    Fow(FowErrorCode),
}

/// Strictly non-reflecting error returned by [`TurnEngine`] constructors, [`TurnEngine::world`],
/// and [`TurnEngine::victory_points`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct TurnEngineError {
    /// Machine-readable failure classification.
    pub code: TurnEngineErrorCode,
    /// Static non-reflecting diagnostic message template.
    pub message: &'static str,
}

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

/// Root cause of a failed step during action-only replay.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReplayStepError {
    /// Scenario initialization failed in [`replay_from_static_scenario`] (`step_index == 0`).
    #[error(transparent)]
    Initialization(#[from] TurnEngineError),
    /// Replayed action failed read-only pre-mutation validation.
    #[error(transparent)]
    Validation(#[from] ValidationError),
    /// Replayed lifecycle call or action execution failed at the engine boundary.
    #[error(transparent)]
    Engine(#[from] FowError),
}

/// Error returned by [`replay_steps`] and [`replay_from_static_scenario`] identifying the 0-based
/// failing step index alongside its non-reflecting root cause.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("replay failed at step {step_index}: {cause}")]
pub struct ReplayError {
    /// Zero-based index of the failing [`ReplayStep`] (or `0` on initialization failure).
    pub step_index: usize,
    /// Underlying non-reflecting failure cause.
    pub cause: ReplayStepError,
}

/// Pure-Rust authoritative four-domain turn-phase orchestrator implementing [`SimulationEngine`].
#[derive(Debug)]
pub struct TurnEngine {
    /// Authoritative `fog_of_war` session wrapping the owned `WorldState`.
    #[cfg_attr(not(test), allow(dead_code))]
    session: FowSession,
}

impl TurnEngine {
    /// Validates `bundle`, seeds a fresh Turn-1 [`WorldState`] with `match_seed`, and executes
    /// Turn-1 initialization through [`TurnEngine::new`].
    ///
    /// # Errors
    ///
    /// Returns [`TurnEngineError`] with `SimCoreError`, `IntegerOverflow`, `MatchEnded`,
    /// `PreconditionFailed`, or `Fow` on invalid scenarios or initialization failures.
    pub fn from_scenario(bundle: ScenarioBundle, match_seed: u64) -> Result<Self, TurnEngineError> {
        let _ = (bundle, match_seed);
        unimplemented!("turn_engine not yet implemented")
    }

    /// Seeds a fresh Turn-1 [`WorldState`] from pre-validated `scenario` and `match_seed`, then
    /// executes Turn-1 initialization through [`TurnEngine::new`].
    ///
    /// # Errors
    ///
    /// Returns [`TurnEngineError`] with `SimCoreError`, `IntegerOverflow`, `MatchEnded`,
    /// `PreconditionFailed`, or `Fow` on seeding or initialization failures.
    pub fn from_static_scenario(
        scenario: Arc<StaticScenario>,
        match_seed: u64,
    ) -> Result<Self, TurnEngineError> {
        let _ = (scenario, match_seed);
        unimplemented!("turn_engine not yet implemented")
    }

    /// Wraps a fresh Turn-1 `world` in a [`TurnEngine`] and runs Turn-1 land supply, Round-1
    /// campaign events/reconciliation, and opening power economy activation.
    ///
    /// # Security (`CINV-2`, `RSK-134`)
    ///
    /// Tier 3 privileged API ingesting unmasked authoritative [`WorldState`]; authorized strictly
    /// for `match_protocol` and test fixtures. Checkpoints and mid-round worlds must use
    /// [`TurnEngine::from_world_unmodified`].
    ///
    /// # Errors
    ///
    /// Checks `MatchEnded` ahead of `PreconditionFailed` (`turn == 1`, `action_seq == 0`,
    /// `active_side == Allies`, lexicographically smallest active `Allies` power,
    /// `max_rounds >= 1`), and surfaces closure failures under `Fow`.
    pub fn new(world: WorldState) -> Result<Self, TurnEngineError> {
        let _ = world;
        unimplemented!("turn_engine not yet implemented")
    }

    /// Wraps an existing or checkpoint-restored `world` with zero mutation and empty per-side turn
    /// log buffers.
    ///
    /// # Security (`CINV-2`, `RSK-134`)
    ///
    /// Tier 3 privileged API ingesting unmasked authoritative [`WorldState`]; authorized strictly
    /// for `match_protocol` checkpoint restoration and test fixtures.
    pub fn from_world_unmodified(world: WorldState) -> Self {
        let _ = world;
        unimplemented!("turn_engine not yet implemented")
    }

    /// Infallibly returns `true` iff a prior post-write closure fault latched the terminal
    /// fail-closed poison bit.
    pub fn is_poisoned(&self) -> bool {
        unimplemented!("turn_engine not yet implemented")
    }

    /// Returns a privileged read-only borrow of the authoritative [`WorldState`].
    ///
    /// # Security (`CINV-2`, `RSK-134`)
    ///
    /// Tier 3 privileged API exposing unmasked ground truth (including unspotted entities, hidden
    /// stockpiles, pending decisions, transient reveals, and `action_seq`); authorized strictly
    /// for `match_protocol` persistence/keyframe minting and test fixtures.
    ///
    /// # Errors
    ///
    /// Fails closed with [`TurnEngineErrorCode::SessionPoisoned`] when [`Self::is_poisoned`] is
    /// `true`.
    pub fn world(&self) -> Result<&WorldState, TurnEngineError> {
        unimplemented!("turn_engine not yet implemented")
    }

    /// Returns the public `(allies_victory_points, axis_victory_points)` scoreboard (`CINV-2`-safe).
    ///
    /// # Errors
    ///
    /// Fails closed in precedence order with [`TurnEngineErrorCode::SessionPoisoned`] when
    /// poisoned, `TurnEngineErrorCode::Fow(FowErrorCode::StageViolation)` during
    /// `TurnExecutionStage::Stage2Strategic`, or [`TurnEngineErrorCode::SimCoreError`] on an
    /// owner-slot lookup failure.
    pub fn victory_points(&self) -> Result<(i64, i64), TurnEngineError> {
        unimplemented!("turn_engine not yet implemented")
    }

    /// Executes `action` through `TurnEngine`'s authoritative write-fenced closure using
    /// `validator` (delegated by [`SimulationEngine::apply_action`] with `&self.validator`).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn apply_action_with_validator(
        &mut self,
        validator: &dyn DomainActionValidator,
        action: &TurnAction,
    ) -> Result<ApplyActionResult, ApplyActionError> {
        let _ = (validator, action);
        unimplemented!("turn_engine not yet implemented")
    }
}

impl SimulationEngine for TurnEngine {
    fn static_scenario(&self) -> &Arc<StaticScenario> {
        unimplemented!("turn_engine not yet implemented")
    }

    fn role_topology(&self) -> &RoleTopology {
        unimplemented!("turn_engine not yet implemented")
    }

    fn turn(&self) -> u32 {
        unimplemented!("turn_engine not yet implemented")
    }

    fn active_side(&self) -> PlayableSide {
        unimplemented!("turn_engine not yet implemented")
    }

    fn active_side_id(&self) -> &SideId {
        unimplemented!("turn_engine not yet implemented")
    }

    fn active_power(&self) -> &MajorPowerId {
        unimplemented!("turn_engine not yet implemented")
    }

    fn victor(&self) -> Option<PlayableSide> {
        unimplemented!("turn_engine not yet implemented")
    }

    fn stage(&self) -> TurnExecutionStage {
        unimplemented!("turn_engine not yet implemented")
    }

    fn state_hash(&self) -> WorldStateHash {
        unimplemented!("turn_engine not yet implemented")
    }

    fn active_fow_view(&self) -> Result<&FowView, FowError> {
        unimplemented!("turn_engine not yet implemented")
    }

    fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        let _ = side;
        unimplemented!("turn_engine not yet implemented")
    }

    fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        let _ = (side, major_power_id, theater_node_id, ao_margin_hexes);
        unimplemented!("turn_engine not yet implemented")
    }

    fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        let _ = (side, viewport);
        unimplemented!("turn_engine not yet implemented")
    }

    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        unimplemented!("turn_engine not yet implemented")
    }

    fn observer_view(&self) -> Result<ObserverView, FowError> {
        unimplemented!("turn_engine not yet implemented")
    }

    fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        let _ = viewport;
        unimplemented!("turn_engine not yet implemented")
    }

    fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError> {
        let _ = side;
        unimplemented!("turn_engine not yet implemented")
    }

    fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError> {
        let _ = side;
        unimplemented!("turn_engine not yet implemented")
    }

    fn begin_stage2(&mut self) -> Result<(), FowError> {
        unimplemented!("turn_engine not yet implemented")
    }

    fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        unimplemented!("turn_engine not yet implemented")
    }

    fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError> {
        let _ = action;
        unimplemented!("turn_engine not yet implemented")
    }

    fn apply_action(&mut self, action: &TurnAction) -> Result<ApplyActionResult, ApplyActionError> {
        let _ = action;
        unimplemented!("turn_engine not yet implemented")
    }

    fn end_turn(&mut self) -> Result<EndTurnResult, FowError> {
        unimplemented!("turn_engine not yet implemented")
    }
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
    let _ = (engine, steps);
    unimplemented!("turn_engine not yet implemented")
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
    let _ = (scenario, match_seed, steps);
    unimplemented!("turn_engine not yet implemented")
}

/// Returns `true` iff `world_epoch` has headroom for both Phase A and Phase B rollover closures
/// (`world_epoch.checked_add(2).is_some()`).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn has_epoch_headroom(world_epoch: u64) -> bool {
    let _ = world_epoch;
    unimplemented!("turn_engine not yet implemented")
}

/// Runs the four read-only deliberate `AttackHex` pre-checks (`hex_id`, live attacker/defender
/// `strength_bps > 0`, `effective_ground_stats`, and target `weather_zones`) prior to invoking
/// combat support (`design.md` §2.3.2).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn precheck_attack_hex_inputs(
    world: &WorldState,
    attacker_id: &UnitId,
    target_hex: HexCoord,
) -> Result<HexId, FowError> {
    let _ = (world, attacker_id, target_hex);
    unimplemented!("turn_engine not yet implemented")
}

/// Executes deliberate `AttackHex` combat-support setup, ground combat, and unconditional
/// `clear_ground_attack_support` teardown (`design.md` §2.3.2).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn execute_attack_hex_step(
    world: &mut WorldState,
    attacker_id: &UnitId,
    target_hex: HexCoord,
) -> Result<(Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError> {
    let _ = (world, attacker_id, target_hex);
    unimplemented!("turn_engine not yet implemented")
}

/// Reconciles distinct captured port/airfield `HexId`s from `events` in ascending `HexId` order
/// against live post-step ownership, skipping hexes whose live owner is `None` (`design.md`
/// §2.3.4 Item 1).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn reconcile_captured_facilities(
    world: &mut WorldState,
    events: &[DomainEvent],
) -> Result<Vec<AnnotatedDomainEvent>, FowError> {
    let _ = (world, events);
    unimplemented!("turn_engine not yet implemented")
}
