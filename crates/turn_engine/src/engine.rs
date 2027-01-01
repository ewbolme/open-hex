//! Pure-Rust authoritative [`TurnEngine`] and its [`SimulationEngine`] forwarding and
//! write-fenced orchestration implementation (`G-1`, `G-2`, `G-3`, `G-4`, `G-7`, `INV-1`..`INV-7`).

use std::sync::Arc;

use campaign_and_events::{CampaignActionValidator, execute_campaign_action, victory_points};
use economy_and_production::{EconomyActionValidator, execute_economy_action};
use fog_of_war::{
    AnnotatedDomainEvent, ApplyActionError, ApplyActionResult, CombatReportLog,
    CompositeActionValidator, DomainActionValidator, EndTurnResult, FowError, FowErrorCode,
    FowSession, FowView, ObserverView, RawCombatReport, RenderSlice, SimulationEngine,
    Stage2ValidationView, TheaterFowSlice, TurnEventLog, TurnExecutionStage, ValidationError,
};
use ground_and_supply::{GroundActionValidator, execute_ground_action};
use naval_and_air_ops::{NavalAirActionValidator, execute_naval_air_action};
use sim_core::{
    CommandNodeId, GroundAction, HexRect, MajorPowerId, PlayableSide, RoleTopology, ScenarioBundle,
    SideId, StaticScenario, TurnAction, WorldState, WorldStateHash,
};

use crate::error::{
    TurnEngineError, TurnEngineErrorCode, map_sim_error, map_sim_to_fow_error, poisoned_fow_error,
    poisoned_turn_error, poisoned_validation_error,
};
use crate::lifecycle::{
    has_epoch_headroom, run_end_turn_phase_a, run_end_turn_phase_b, run_turn_one_init,
    validate_turn_one_world,
};
use crate::reconciliation::{
    execute_attack_hex_fenced, prioritize_headline_events, reconcile_annotated_facilities,
    reconcile_campaign_pass,
};

/// Pure-Rust authoritative four-domain turn-phase orchestrator implementing [`SimulationEngine`].
///
/// # Poisoned Sessions
///
/// If a post-write closure fault occurs, [`TurnEngine`] latches its terminal fail-closed poison bit
/// (inspectable via [`TurnEngine::is_poisoned`]):
///
/// 1. Every fallible [`SimulationEngine`] method fails closed with `FowErrorCode::SimCoreError`
///    (wrapped in `ApplyActionError::Engine` for `apply_action`), while [`TurnEngine::world`] and
///    [`TurnEngine::victory_points`] return [`TurnEngineErrorCode::SessionPoisoned`].
/// 2. [`SimulationEngine::validate_action`] returns `ValidationErrorCode::RuleViolation` because
///    its error type cannot carry `FowErrorCode::SimCoreError`; callers must never use
///    `validate_action` as a liveness check.
/// 3. Poisoning is terminal: callers must not rely on the infallible metadata/hash getters, take
///    checkpoints, or invoke `replay_steps(engine, &[])` on a poisoned [`TurnEngine`]. Recover
///    solely from a clean checkpoint or by replaying the action log from the last clean checkpoint
///    without the failing action (note: under the strict v1 write-fence, even domain errors whose
///    individual contracts promise zero mutation latch poison when returned from an executor).
#[derive(Debug)]
pub struct TurnEngine {
    /// Authoritative `fog_of_war` session wrapping the owned `WorldState`.
    pub(crate) session: FowSession,
    /// Mounted four-domain read-only action validator.
    validator: CompositeActionValidator,
    /// Terminal fail-closed poison latch set after any post-write closure fault.
    poisoned: bool,
}

/// Builds the standard four-domain [`CompositeActionValidator`] mounted in [`TurnEngine`].
fn build_composite_validator() -> CompositeActionValidator {
    CompositeActionValidator::new()
        .with_ground(GroundActionValidator)
        .with_economy(EconomyActionValidator)
        .with_campaign(CampaignActionValidator)
        .with_naval_air(NavalAirActionValidator)
}

/// Dispatches `action` inside `apply_action`'s closure, setting `should_poison` per the strict
/// Option 1 write-fence (`design.md` §2.3.2).
fn dispatch_action_in_closure(
    world: &mut WorldState,
    action: &TurnAction,
    should_poison: &mut bool,
) -> Result<(Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError> {
    match action {
        TurnAction::Ground {
            action:
                GroundAction::AttackHex {
                    attacker_id,
                    target_hex,
                },
        } => match execute_attack_hex_fenced(world, attacker_id, *target_hex) {
            Ok((mut events, combat_reports)) => {
                *should_poison = true;
                reconcile_annotated_facilities(world, &mut events)?;
                Ok((events, combat_reports))
            }
            Err((error, poison_flag)) => {
                *should_poison = poison_flag;
                Err(error)
            }
        },
        TurnAction::Ground {
            action: ground_action,
        } => {
            *should_poison = true;
            let mut outcome =
                execute_ground_action(world, ground_action).map_err(FowError::from)?;
            reconcile_annotated_facilities(world, &mut outcome.events)?;
            Ok((outcome.events, outcome.combat_reports))
        }
        TurnAction::Economy {
            action: economy_action,
        } => {
            *should_poison = true;
            let _ = execute_economy_action(world, economy_action).map_err(FowError::from)?;
            Ok((Vec::new(), Vec::new()))
        }
        TurnAction::Campaign {
            action: campaign_action,
        } => {
            *should_poison = true;
            let ground_units_before = world.entities().ground_units.len();
            let outcome =
                execute_campaign_action(world, campaign_action).map_err(FowError::from)?;
            let events = reconcile_campaign_pass(world, &outcome.events, ground_units_before)?;
            Ok((events, Vec::new()))
        }
        TurnAction::NavalAir {
            action: naval_air_action,
        } => {
            *should_poison = true;
            let mut outcome =
                execute_naval_air_action(world, naval_air_action).map_err(FowError::from)?;
            reconcile_annotated_facilities(world, &mut outcome.events)?;
            Ok((outcome.events, outcome.combat_reports))
        }
    }
}

/// Runs `action` against `session` and updates `poisoned` strictly according to the §2.3.2
/// Option 1 write-fence.
fn apply_action_on_session(
    session: &mut FowSession,
    poisoned: &mut bool,
    validator: &dyn DomainActionValidator,
    action: &TurnAction,
) -> Result<ApplyActionResult, ApplyActionError> {
    if *poisoned {
        return Err(ApplyActionError::Engine(poisoned_fow_error()));
    }

    let mut should_poison = false;
    let mut closure_succeeded = false;
    let result = session.execute_action(validator, action, |world| {
        if world.turn_meta().action_seq == u64::MAX {
            return Err(FowError {
                code: FowErrorCode::IntegerOverflow,
                message: "action_seq reached u64::MAX ceiling",
            });
        }
        let (mut events, combat_reports) =
            dispatch_action_in_closure(world, action, &mut should_poison)?;
        let _ = world.advance_action_seq().map_err(map_sim_to_fow_error)?;
        prioritize_headline_events(&mut events);
        closure_succeeded = true;
        Ok((events, combat_reports))
    });

    if matches!(result, Err(ApplyActionError::Engine(_))) && (should_poison || closure_succeeded) {
        *poisoned = true;
    }
    result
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
        let world = WorldState::from_scenario(bundle, match_seed).map_err(map_sim_error)?;
        Self::new(world)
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
        let world =
            WorldState::from_static_scenario(scenario, match_seed).map_err(map_sim_error)?;
        Self::new(world)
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
        validate_turn_one_world(&world)?;
        let mut session = FowSession::new(world);
        session
            .mutate_world(run_turn_one_init)
            .map_err(|fow_error| TurnEngineError {
                code: TurnEngineErrorCode::Fow(fow_error.code),
                message: fow_error.message,
            })?;
        Ok(Self {
            session,
            validator: build_composite_validator(),
            poisoned: false,
        })
    }

    /// Wraps an existing or checkpoint-restored `world` with zero mutation, empty per-side turn
    /// log buffers, and `TurnExecutionStage::TurnStart`.
    ///
    /// # Checkpoint Boundary Rule
    ///
    /// Because [`TurnExecutionStage`] is not persisted inside [`WorldState`] or
    /// [`sim_core::WorldStateHash`], resuming a mid-turn world resets the stage to `TurnStart`.
    /// Hosts (such as `match_protocol`) must take checkpoints/keyframes strictly at power-turn
    /// boundaries (`TurnStart`, immediately after [`TurnEngine::new`] or `end_turn`) — never
    /// mid-turn — so replayed `BeginStage2`/`FinishStage2` steps never collide with
    /// `StageViolation`.
    ///
    /// # Security (`CINV-2`, `RSK-134`)
    ///
    /// Tier 3 privileged API ingesting unmasked authoritative [`WorldState`]; authorized strictly
    /// for `match_protocol` checkpoint restoration and test fixtures.
    pub fn from_world_unmodified(world: WorldState) -> Self {
        Self {
            session: FowSession::new(world),
            validator: build_composite_validator(),
            poisoned: false,
        }
    }

    /// Infallibly returns `true` iff a prior post-write closure fault latched the terminal
    /// fail-closed poison bit.
    pub const fn is_poisoned(&self) -> bool {
        self.poisoned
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
        if self.poisoned {
            return Err(poisoned_turn_error());
        }
        Ok(self.session.world())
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
        if self.poisoned {
            return Err(poisoned_turn_error());
        }
        if self.session.stage() == TurnExecutionStage::Stage2Strategic {
            return Err(TurnEngineError {
                code: TurnEngineErrorCode::Fow(FowErrorCode::StageViolation),
                message: "victory_points is unavailable during Stage 2 strategic orders",
            });
        }
        victory_points(self.session.world()).map_err(|campaign_error| TurnEngineError {
            code: TurnEngineErrorCode::SimCoreError,
            message: campaign_error.message,
        })
    }

    /// Executes `action` through `TurnEngine`'s authoritative write-fenced closure using
    /// `validator` (delegated by [`SimulationEngine::apply_action`] with `&self.validator`).
    #[cfg(test)]
    pub(crate) fn apply_action_with_validator(
        &mut self,
        validator: &dyn DomainActionValidator,
        action: &TurnAction,
    ) -> Result<ApplyActionResult, ApplyActionError> {
        apply_action_on_session(&mut self.session, &mut self.poisoned, validator, action)
    }

    /// Returns `Err(poisoned_fow_error())` iff this engine latched the terminal poison bit.
    const fn ensure_unpoisoned_fow(&self) -> Result<(), FowError> {
        if self.poisoned {
            Err(poisoned_fow_error())
        } else {
            Ok(())
        }
    }
}

impl SimulationEngine for TurnEngine {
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
        self.ensure_unpoisoned_fow()?;
        self.session.active_fow_view()
    }

    fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        self.ensure_unpoisoned_fow()?;
        self.session.fow_view(side)
    }

    fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        self.ensure_unpoisoned_fow()?;
        self.session
            .theater_fow_slice(side, major_power_id, theater_node_id, ao_margin_hexes)
    }

    fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.ensure_unpoisoned_fow()?;
        self.session.render_slice(side, viewport)
    }

    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        self.ensure_unpoisoned_fow()?;
        self.session.stage2_validation_view()
    }

    fn observer_view(&self) -> Result<ObserverView, FowError> {
        self.ensure_unpoisoned_fow()?;
        self.session.observer_view()
    }

    fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.ensure_unpoisoned_fow()?;
        self.session.observer_render_slice(viewport)
    }

    fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError> {
        self.ensure_unpoisoned_fow()?;
        self.session.turn_event_log(side)
    }

    fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError> {
        self.ensure_unpoisoned_fow()?;
        self.session.combat_reports(side)
    }

    fn begin_stage2(&mut self) -> Result<(), FowError> {
        self.ensure_unpoisoned_fow()?;
        self.session.begin_stage2()
    }

    fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        self.ensure_unpoisoned_fow()?;
        self.session.finish_stage2()
    }

    fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError> {
        if self.poisoned {
            return Err(poisoned_validation_error());
        }
        self.session.validate_action(&self.validator, action)
    }

    fn apply_action(&mut self, action: &TurnAction) -> Result<ApplyActionResult, ApplyActionError> {
        apply_action_on_session(
            &mut self.session,
            &mut self.poisoned,
            &self.validator,
            action,
        )
    }

    fn end_turn(&mut self) -> Result<EndTurnResult, FowError> {
        self.ensure_unpoisoned_fow()?;
        if self.session.victor().is_some() {
            return Err(FowError {
                code: FowErrorCode::MatchEnded,
                message: "cannot complete turn after a campaign victor is declared",
            });
        }
        if self.session.stage() == TurnExecutionStage::Stage2Strategic {
            return Err(FowError {
                code: FowErrorCode::StageViolation,
                message: "end_turn is prohibited during Stage 2 strategic orders",
            });
        }
        if !has_epoch_headroom(self.session.world_epoch()) {
            return Err(FowError {
                code: FowErrorCode::IntegerOverflow,
                message: "world_epoch lacks headroom for round rollover",
            });
        }

        let mut entered_closure = false;
        let phase_a_result = self.session.complete_turn(|world| {
            entered_closure = true;
            run_end_turn_phase_a(world)
        });
        let mut end_turn_result = match phase_a_result {
            Ok(result) => result,
            Err(error) => {
                if entered_closure {
                    self.poisoned = true;
                }
                return Err(error);
            }
        };

        if end_turn_result.next_turn > end_turn_result.completed_turn
            && self.session.victor().is_none()
        {
            if let Err(error) = self.session.mutate_world(run_end_turn_phase_b) {
                self.poisoned = true;
                return Err(error);
            }
            end_turn_result.next_turn = self.session.turn();
            end_turn_result.next_active_side = self.session.active_side();
            end_turn_result.next_active_power = self.session.active_power().clone();
        }

        Ok(end_turn_result)
    }
}
