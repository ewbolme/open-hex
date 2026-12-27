#![cfg(feature = "testkit")]

//! Feature-gated (`testkit`) tests covering [`ReferenceEngine`] staging helpers, Stage 2 orders,
//! live ground/naval/air mutations, negative domain validation, turn readiness refresh, and
//! [`run_simulation_engine_conformance_suite`] across full, ground-only, missing-fixture, and
//! fault-injected engines (`INV-3 / G-3`).

mod common;

use std::sync::{Arc, Mutex};

use common::{baseline_bundle, baseline_world, hex_id, major_nation, minor_nation, slug};
use fog_of_war::testkit::{
    ConformanceFixture, EngineCapabilities, ReferenceEngine,
    run_simulation_engine_conformance_suite,
};
use fog_of_war::{
    ApplyActionError, ApplyActionResult, CombatReportLog, CompositeActionValidator,
    DomainActionValidator, EndTurnResult, FowError, FowErrorCode, FowTracker, FowView,
    GroundUnitLocationView, ObserverView, RenderSlice, ReplayObserverSession, SimulationEngine,
    Stage2ValidationView, TheaterFowSlice, TurnEventLog, TurnExecutionStage, ValidationError,
    ValidationErrorCode, ValidationView, is_stage2_permitted_action,
};
use sim_core::{
    ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirDirectiveKind, AirWingState,
    CampaignAction, CommandNodeId, CommandNodeKind, CommandableEntityRef, ConvoyMissionAssignment,
    ConvoyMissionKind, DiplomaticStatusView, EconomyAction, GroundAction, GroundUnitLocation,
    GroundUnitState, HexCoord, HexRect, MAX_JS_SAFE_INT, MajorPowerId, NationId, NavalAirAction,
    PlayableSide, PortShipState, RoleTopology, SafeI64, SideId, StaticScenario, TurnAction,
    VeterancyXp, WorldState, WorldStateHash, hex_distance,
};

/// Minimal contract-faithful ground validator operating strictly over [`ValidationView`] and
/// [`StaticScenario`] without ever touching [`WorldState`] (`INV-3`).
struct GroundReferenceValidator;

impl GroundReferenceValidator {
    /// Returns `true` iff `owner_nation` is controlled by `view.active_power()`.
    fn is_controlled_by_active_power(view: &ValidationView<'_>, owner_nation: &NationId) -> bool {
        match owner_nation {
            NationId::Major { id } => id == view.active_power(),
            NationId::Minor { .. } => view
                .nation_diplomatic_status(owner_nation)
                .and_then(|status| status.controlling_major_power)
                .is_some_and(|controller| &controller == view.active_power()),
        }
    }

    /// Validates `GroundAction::ReassignCommand` ownership and target command node rules.
    fn validate_reassign(
        view: &ValidationView<'_>,
        target: &CommandableEntityRef,
        new_command_node_id: &CommandNodeId,
    ) -> Result<(), ValidationError> {
        let owner_nation = match target {
            CommandableEntityRef::GroundUnit { id } => {
                view.friendly_ground_unit(id).map(|unit| unit.owner_nation)
            }
            CommandableEntityRef::PortShip { id } => {
                view.friendly_port_ship(id).map(|ship| ship.owner_nation)
            }
            CommandableEntityRef::TaskForce { id } => view
                .friendly_task_force(id)
                .map(|task_force| task_force.owner_nation),
            CommandableEntityRef::AirWing { id } => view
                .friendly_air_wing(id)
                .map(|air_wing| air_wing.owner_nation),
        }
        .ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::UnknownVisibleEntity,
                "target entity is not visible or friendly",
            )
        })?;

        if !Self::is_controlled_by_active_power(view, &owner_nation) {
            return Err(ValidationError::new(
                ValidationErrorCode::NotOwnedByActivePower,
                "target entity is not controlled by active power",
            ));
        }

        let target_node = view
            .friendly_command_node(new_command_node_id)
            .ok_or_else(|| {
                ValidationError::new(
                    ValidationErrorCode::InvalidCommandNode,
                    "target command node does not exist",
                )
            })?;
        let is_operational_node = matches!(
            target_node.kind,
            CommandNodeKind::TheaterBranchCommand | CommandNodeKind::FieldHq { .. }
        );
        if &target_node.major_power_id != view.active_power() || !is_operational_node {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidCommandNode,
                "target command node must be an operational node owned by active power",
            ));
        }
        Ok(())
    }

    /// Validates `GroundAction::MoveUnit` ownership, readiness, adjacency, terrain, occupancy, and MP.
    fn validate_move(
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        unit_id: &sim_core::UnitId,
        path: &[HexCoord],
    ) -> Result<(), ValidationError> {
        let unit = view.friendly_ground_unit(unit_id).ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::UnknownVisibleEntity,
                "ground unit is not visible or friendly",
            )
        })?;
        if !Self::is_controlled_by_active_power(view, &unit.owner_nation) {
            return Err(ValidationError::new(
                ValidationErrorCode::NotOwnedByActivePower,
                "ground unit is not controlled by active power",
            ));
        }
        if unit.has_acted {
            return Err(ValidationError::new(
                ValidationErrorCode::AlreadyActed,
                "ground unit has already acted this turn",
            ));
        }
        let mut cursor_coord = match unit.location {
            GroundUnitLocationView::LandHex { coord } => coord,
            GroundUnitLocationView::Embarked { .. } => {
                return Err(ValidationError::new(
                    ValidationErrorCode::RuleViolation,
                    "embarked ground unit cannot execute land movement",
                ));
            }
        };
        if path.is_empty() {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "movement path must not be empty",
            ));
        }
        if path.len() > usize::from(unit.movement_points_remaining) {
            return Err(ValidationError::new(
                ValidationErrorCode::InsufficientMovementPoints,
                "movement path exceeds remaining movement points",
            ));
        }
        for &step_coord in path {
            let step_hex = scenario.hex_id(step_coord).map_err(|_| {
                ValidationError::new(
                    ValidationErrorCode::OutOfBounds,
                    "movement path step is out of bounds",
                )
            })?;
            if hex_distance(cursor_coord, step_coord) != 1 {
                return Err(ValidationError::new(
                    ValidationErrorCode::InvalidTarget,
                    "movement path steps must be adjacent",
                ));
            }
            let static_hex = scenario.static_hex(step_hex).map_err(|_| {
                ValidationError::new(
                    ValidationErrorCode::OutOfBounds,
                    "movement path step is out of bounds",
                )
            })?;
            if !static_hex.terrain.is_land() {
                return Err(ValidationError::new(
                    ValidationErrorCode::InvalidTerrain,
                    "ground unit cannot enter non-land terrain",
                ));
            }
            if view.friendly_ground_unit_at(step_hex).is_some()
                || view.spotted_ground_unit_at(step_hex).is_some()
            {
                return Err(ValidationError::new(
                    ValidationErrorCode::TargetOccupied,
                    "destination hex is occupied",
                ));
            }
            cursor_coord = step_coord;
        }
        Ok(())
    }
}

impl DomainActionValidator for GroundReferenceValidator {
    fn validate(
        &self,
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        action: &TurnAction,
    ) -> Result<(), ValidationError> {
        let TurnAction::Ground {
            action: ground_action,
        } = action
        else {
            return Err(ValidationError::new(
                ValidationErrorCode::DomainNotSupported,
                "ground validator handles only ground actions",
            ));
        };
        match ground_action {
            GroundAction::ReassignCommand {
                target,
                new_command_node_id,
            } => Self::validate_reassign(view, target, new_command_node_id),
            GroundAction::MoveUnit { unit_id, path } => {
                Self::validate_move(view, scenario, unit_id, path)
            }
            _ => Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "unsupported ground action in minimal validator",
            )),
        }
    }
}

/// Single contract violation injected into [`FaultyEngine`] to verify the conformance suite rejects
/// broken engine implementations (`INV-3`).
#[derive(Debug, Clone, Copy)]
enum InjectedFault {
    AcceptLiveActionInStage2,
    AcceptDisabledEconomyDomain,
    ExposeObserverPreVictory,
    UnfrozenStage2Visibility,
}

/// Parameterized [`SimulationEngine`] wrapper injecting one isolated contract fault into
/// [`ReferenceEngine`].
struct FaultyEngine {
    inner: ReferenceEngine,
    fault: InjectedFault,
    unfrozen_tracker: Mutex<FowTracker>,
    leaked_stage2_view: Option<FowView>,
}

impl FaultyEngine {
    /// Wraps `inner` with one configured [`InjectedFault`].
    fn new(inner: ReferenceEngine, fault: InjectedFault) -> Self {
        let unfrozen_tracker = Mutex::new(FowTracker::new(inner.static_scenario().bundle_hash()));
        Self {
            inner,
            fault,
            unfrozen_tracker,
            leaked_stage2_view: None,
        }
    }
}

impl SimulationEngine for FaultyEngine {
    fn static_scenario(&self) -> &Arc<StaticScenario> {
        self.inner.static_scenario()
    }

    fn role_topology(&self) -> &RoleTopology {
        self.inner.role_topology()
    }

    fn turn(&self) -> u32 {
        self.inner.turn()
    }

    fn active_side(&self) -> PlayableSide {
        self.inner.active_side()
    }

    fn active_side_id(&self) -> &SideId {
        self.inner.active_side_id()
    }

    fn active_power(&self) -> &MajorPowerId {
        self.inner.active_power()
    }

    fn victor(&self) -> Option<PlayableSide> {
        self.inner.victor()
    }

    fn stage(&self) -> TurnExecutionStage {
        self.inner.stage()
    }

    fn state_hash(&self) -> WorldStateHash {
        self.inner.state_hash()
    }

    fn active_fow_view(&self) -> Result<&FowView, FowError> {
        if matches!(self.fault, InjectedFault::UnfrozenStage2Visibility)
            && let Some(ref leaked_view) = self.leaked_stage2_view
        {
            return Ok(leaked_view);
        }
        self.inner.active_fow_view()
    }

    fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        if matches!(self.fault, InjectedFault::UnfrozenStage2Visibility)
            && side == self.inner.active_side_id()
            && let Some(ref leaked_view) = self.leaked_stage2_view
        {
            return Ok(leaked_view.clone());
        }
        self.inner.fow_view(side)
    }

    fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        self.inner
            .theater_fow_slice(side, major_power_id, theater_node_id, ao_margin_hexes)
    }

    fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        if matches!(self.fault, InjectedFault::UnfrozenStage2Visibility)
            && self.inner.stage() == TurnExecutionStage::Stage2Strategic
            && side == self.inner.active_side_id()
        {
            let mut tracker = self
                .unfrozen_tracker
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            return tracker.project_render_slice(self.inner.world(), side, viewport);
        }
        self.inner.render_slice(side, viewport)
    }

    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        self.inner.stage2_validation_view()
    }

    fn observer_view(&self) -> Result<ObserverView, FowError> {
        if matches!(self.fault, InjectedFault::ExposeObserverPreVictory)
            && self.inner.victor().is_none()
        {
            let replay = ReplayObserverSession::from_replay_snapshot(self.inner.world().clone());
            return replay.observer_view();
        }
        self.inner.observer_view()
    }

    fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.inner.observer_render_slice(viewport)
    }

    fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError> {
        self.inner.turn_event_log(side)
    }

    fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError> {
        self.inner.combat_reports(side)
    }

    fn begin_stage2(&mut self) -> Result<(), FowError> {
        self.leaked_stage2_view = None;
        self.inner.begin_stage2()?;
        if matches!(self.fault, InjectedFault::UnfrozenStage2Visibility) {
            let mut tracker = self
                .unfrozen_tracker
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            tracker.sync_side(self.inner.world(), self.inner.active_side_id())?;
        }
        Ok(())
    }

    fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        self.leaked_stage2_view = None;
        self.inner.finish_stage2()
    }

    fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError> {
        match self.fault {
            InjectedFault::AcceptLiveActionInStage2
                if self.inner.stage() == TurnExecutionStage::Stage2Strategic
                    && !is_stage2_permitted_action(action) =>
            {
                Ok(())
            }
            InjectedFault::AcceptDisabledEconomyDomain
                if matches!(action, TurnAction::Economy { .. }) =>
            {
                Ok(())
            }
            _ => self.inner.validate_action(action),
        }
    }

    fn apply_action(&mut self, action: &TurnAction) -> Result<ApplyActionResult, ApplyActionError> {
        match self.fault {
            InjectedFault::AcceptLiveActionInStage2
                if self.inner.stage() == TurnExecutionStage::Stage2Strategic
                    && !is_stage2_permitted_action(action) =>
            {
                return Ok(ApplyActionResult {
                    events: Vec::new(),
                    combat_reports: Vec::new(),
                    visibility_expanded: false,
                });
            }
            InjectedFault::AcceptDisabledEconomyDomain
                if matches!(action, TurnAction::Economy { .. }) =>
            {
                return Ok(ApplyActionResult {
                    events: Vec::new(),
                    combat_reports: Vec::new(),
                    visibility_expanded: false,
                });
            }
            _ => {}
        }

        let result = self.inner.apply_action(action)?;
        if matches!(self.fault, InjectedFault::UnfrozenStage2Visibility)
            && self.inner.stage() == TurnExecutionStage::Stage2Strategic
        {
            let mut tracker = self
                .unfrozen_tracker
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let unfrozen_view = tracker
                .project_fow_view(self.inner.world(), self.inner.active_side_id())
                .map_err(ApplyActionError::Engine)?;
            self.leaked_stage2_view = Some(unfrozen_view);
        }
        Ok(result)
    }

    fn end_turn(&mut self) -> Result<EndTurnResult, FowError> {
        self.leaked_stage2_view = None;
        self.inner.end_turn()
    }
}

/// Builds a canonical [`ConformanceFixture`] with pre-war UK/Canada and seeded UK industrial
/// capacity so Stage 2 `DeclareWar`, `InvestResearch`, `ReassignCommand`, `MoveUnit`, and
/// `RebaseAirWing` all execute cleanly.
fn build_conformance_fixture(capabilities: EngineCapabilities) -> ConformanceFixture {
    let mut bundle = baseline_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("uk")
        .expect("uk exists")
        .initial_belligerent = false;
    bundle
        .factions
        .minor_nations
        .get_mut("canada")
        .expect("canada exists")
        .initial_belligerent = false;
    let mut initial_world =
        WorldState::from_scenario(bundle, 601).expect("build conformance world");
    let mut uk_economy = initial_world.economy().stockpiles["uk"].clone();
    uk_economy.available_ic = 100;
    initial_world
        .set_power_economy(&slug("uk"), uk_economy)
        .expect("seed UK available_ic");

    ConformanceFixture {
        initial_world,
        capabilities,
        stage2_reassign_action: TurnAction::Ground {
            action: GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
            },
        },
        stage2_economy_action: Some(TurnAction::Economy {
            action: EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: SafeI64::new(5).expect("safe"),
            },
        }),
        stage2_campaign_action: Some(TurnAction::Campaign {
            action: CampaignAction::DeclareWar {
                target: major_nation("germany"),
            },
        }),
        live_move_action: TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(1, 2)],
            },
        },
        live_naval_air_action: Some(TurnAction::NavalAir {
            action: NavalAirAction::RebaseAirWing {
                air_wing_id: slug("uk_air_wing_1"),
                target_airfield_hex: HexCoord::new(1, 1),
            },
        }),
        viewport: HexRect {
            min_x: 0,
            min_y: 0,
            max_x: 7,
            max_y: 4,
        },
    }
}

/// Verifies `ReferenceEngine` staging helpers and Stage 2 strategic orders (`InvestResearch`,
/// `QueueProduction`, `ReassignCommand`) produce concrete world/view state deltas (`INV-3 / G-3`).
#[test]
fn reference_engine_staging_helpers_and_stage2_orders_mutate_world_state() {
    let mut world = baseline_world(602);
    let mut uk_economy = world.economy().stockpiles["uk"].clone();
    uk_economy.available_ic = 100;
    world
        .set_power_economy(&slug("uk"), uk_economy)
        .expect("seed UK available_ic");

    let mut engine = ReferenceEngine::new(world);
    assert_eq!(engine.stage(), TurnExecutionStage::TurnStart);
    assert_eq!(engine.active_power(), &slug("uk"));
    assert_eq!(engine.session().world_epoch(), 0);

    let spawned_unit_id = engine
        .spawn_ground_unit(GroundUnitState {
            unit_type_id: slug("infantry_div"),
            owner_nation: major_nation("uk"),
            command_node_id: slug("uk_theater_west"),
            location: GroundUnitLocation::LandHex { hex: hex_id(0, 3) },
            strength_bps: 10_000,
            veterancy: VeterancyXp::ZERO,
            entrenchment: 0,
            movement_points_remaining: 3,
            has_acted: false,
            refit_tier: 0,
        })
        .expect("spawn_ground_unit");
    assert!(
        engine
            .world()
            .entities()
            .ground_units
            .contains_key(&spawned_unit_id)
    );
    engine
        .remove_ground_unit(&spawned_unit_id)
        .expect("remove_ground_unit");
    assert!(
        !engine
            .world()
            .entities()
            .ground_units
            .contains_key(&spawned_unit_id)
    );

    let extra_ship_id = engine
        .add_port_ship(PortShipState {
            unit_type_id: slug("destroyer"),
            owner_nation: major_nation("uk"),
            command_node_id: slug("uk_theater_west"),
            port_hex: hex_id(1, 2),
            hp_bps: 10_000,
            veterancy: VeterancyXp::ZERO,
            refit_tier: 0,
        })
        .expect("add_port_ship");
    assert!(
        engine
            .world()
            .entities()
            .port_ships
            .contains_key(&extra_ship_id)
    );
    let extra_air_id = engine
        .add_air_wing(AirWingState {
            unit_type_id: slug("fighter_wing"),
            owner_nation: major_nation("uk"),
            command_node_id: slug("uk_theater_west"),
            airfield_hex: hex_id(1, 1),
            strength_bps: 10_000,
            veterancy: VeterancyXp::ZERO,
            refit_tier: 0,
            directive: None,
            has_acted: false,
        })
        .expect("add_air_wing");
    assert!(
        engine
            .world()
            .entities()
            .air_wings
            .contains_key(&extra_air_id)
    );

    assert_eq!(
        engine
            .apply_recon_sweep(&slug("allies"), &[hex_id(4, 1)])
            .expect("recon sweep"),
        1
    );
    assert!(
        engine
            .apply_recon_sweep_radius(&slug("allies"), hex_id(4, 1), 1)
            .expect("radius sweep")
            >= 1
    );
    assert!(
        engine
            .active_fow_view()
            .expect("active view")
            .is_hex_visible(hex_id(4, 1))
    );

    engine.begin_stage2().expect("begin_stage2");
    engine
        .apply_action(&TurnAction::Economy {
            action: EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: SafeI64::new(10).expect("safe"),
            },
        })
        .expect("Stage 2 InvestResearch");
    assert_eq!(engine.world().economy().tech_progress_ic["uk"]["armor"], 10);
    assert_eq!(engine.world().economy().stockpiles["uk"].available_ic, 90);

    engine
        .apply_action(&TurnAction::Economy {
            action: EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 1),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
        })
        .expect("Stage 2 QueueProduction");
    assert_eq!(engine.world().economy().production_queue["uk"].len(), 1);

    engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
            },
        })
        .expect("Stage 2 ReassignCommand");
    assert_eq!(
        engine.world().entities().ground_units["uk_infantry_1"].command_node_id,
        slug("uk_theater_reserve")
    );

    let post_stage2 = engine.finish_stage2().expect("finish_stage2");
    assert_eq!(engine.stage(), TurnExecutionStage::LiveExecution);
    assert_eq!(
        post_stage2.friendly_ground_units["uk_infantry_1"].command_node_id,
        slug("uk_theater_reserve")
    );
}

/// Verifies `ReferenceEngine` live ground, HQ, naval (using distinct assembled task forces so no
/// undocumented same-turn `has_acted` reuse is assumed), air ops, canonical turn progression with
/// `refresh_power_turn_readiness`, and `declare_victor` (`INV-3 / G-3`).
#[test]
fn reference_engine_live_ground_naval_air_ops_mutate_state_and_refresh_readiness() {
    let mut engine = ReferenceEngine::new(baseline_world(603));
    let extra_ship_id = engine
        .add_port_ship(PortShipState {
            unit_type_id: slug("destroyer"),
            owner_nation: major_nation("uk"),
            command_node_id: slug("uk_theater_west"),
            port_hex: hex_id(1, 2),
            hp_bps: 10_000,
            veterancy: VeterancyXp::ZERO,
            refit_tier: 0,
        })
        .expect("add extra UK destroyer at (1, 2)");
    let extra_air_id = engine
        .add_air_wing(AirWingState {
            unit_type_id: slug("fighter_wing"),
            owner_nation: major_nation("uk"),
            command_node_id: slug("uk_theater_west"),
            airfield_hex: hex_id(1, 1),
            strength_bps: 10_000,
            veterancy: VeterancyXp::ZERO,
            refit_tier: 0,
            directive: None,
            has_acted: false,
        })
        .expect("add extra UK fighter wing at (1, 1)");

    // Ground MoveUnit and MoveFieldHq with concrete post-action assertions.
    engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(1, 2), HexCoord::new(1, 3)],
            },
        })
        .expect("MoveUnit");
    let moved_unit = &engine.world().entities().ground_units["uk_infantry_1"];
    assert_eq!(
        moved_unit.location,
        GroundUnitLocation::LandHex { hex: hex_id(1, 3) }
    );
    assert_eq!(moved_unit.movement_points_remaining, 1);

    engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_london"),
                target_hex: HexCoord::new(0, 1),
            },
        })
        .expect("MoveFieldHq");
    assert_eq!(
        engine.world().entities().command_nodes["uk_hq_london"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(0, 1),
        }
    );

    // Distinct assembled task forces for MoveTaskForce, SetConvoyMission, and DisbandTaskForce.
    let find_new_task_force = |world: &WorldState, known: &[sim_core::TaskForceId]| {
        world
            .entities()
            .task_forces
            .keys()
            .find(|candidate| !known.contains(candidate))
            .expect("newly assembled task force must exist")
            .clone()
    };
    let mut known_task_forces = vec![slug("germany_task_force_1")];

    engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::AssembleTaskForce {
                port_hex: HexCoord::new(1, 2),
                ship_ids: vec![extra_ship_id.clone()],
                sea_hex: HexCoord::new(2, 2),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
        })
        .expect("AssembleTaskForce A");
    let move_task_force_id = find_new_task_force(engine.world(), &known_task_forces);
    known_task_forces.push(move_task_force_id.clone());
    assert!(
        !engine
            .world()
            .entities()
            .port_ships
            .contains_key(&extra_ship_id)
    );
    engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::MoveTaskForce {
                task_force_id: move_task_force_id.clone(),
                path: vec![HexCoord::new(2, 1)],
            },
        })
        .expect("MoveTaskForce A");
    assert_eq!(
        engine.world().entities().task_forces[&move_task_force_id].sea_hex,
        hex_id(2, 1)
    );
    assert_eq!(
        engine.world().entities().task_forces[&move_task_force_id].movement_points_remaining,
        5
    );

    engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::AssembleTaskForce {
                port_hex: HexCoord::new(1, 2),
                ship_ids: vec![slug("uk_destroyer_1")],
                sea_hex: HexCoord::new(2, 2),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
        })
        .expect("AssembleTaskForce B");
    let escort_task_force_id = find_new_task_force(engine.world(), &known_task_forces);
    known_task_forces.push(escort_task_force_id.clone());
    engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::SetConvoyMission {
                task_force_id: escort_task_force_id.clone(),
                route_id: slug("atlantic_lend_lease"),
                mission: ConvoyMissionKind::Escort,
            },
        })
        .expect("SetConvoyMission B");
    assert_eq!(
        engine.world().entities().task_forces[&escort_task_force_id].convoy_mission,
        Some(ConvoyMissionAssignment {
            route_id: slug("atlantic_lend_lease"),
            mission: ActiveConvoyMissionKind::Escort,
        })
    );

    engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::AssembleTaskForce {
                port_hex: HexCoord::new(1, 2),
                ship_ids: vec![slug("uk_transport_1")],
                sea_hex: HexCoord::new(2, 3),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
        })
        .expect("AssembleTaskForce C");
    let disband_task_force_id = find_new_task_force(engine.world(), &known_task_forces);
    engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::DisbandTaskForce {
                task_force_id: disband_task_force_id.clone(),
                port_hex: HexCoord::new(1, 2),
            },
        })
        .expect("DisbandTaskForce C");
    assert!(
        !engine
            .world()
            .entities()
            .task_forces
            .contains_key(&disband_task_force_id)
    );
    assert!(
        engine
            .world()
            .entities()
            .port_ships
            .contains_key("uk_transport_1")
    );

    // Air ops with concrete post-action has_acted == true BEFORE end_turn.
    engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::RebaseAirWing {
                air_wing_id: extra_air_id.clone(),
                target_airfield_hex: HexCoord::new(0, 1),
            },
        })
        .expect("RebaseAirWing");
    assert_eq!(
        engine.world().entities().air_wings[&extra_air_id].airfield_hex,
        hex_id(0, 1)
    );
    assert!(
        engine.world().entities().air_wings[&extra_air_id].has_acted,
        "extra_air must be marked has_acted == true before end_turn"
    );

    engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::SetAirDirective {
                air_wing_id: slug("uk_air_wing_1"),
                directive: AirDirectiveKind::ReconNavalPatrol,
                target_hex: HexCoord::new(2, 1),
                radius_hexes: 1,
            },
        })
        .expect("SetAirDirective");
    assert_eq!(
        engine.world().entities().air_wings["uk_air_wing_1"]
            .directive
            .as_ref()
            .map(|active| active.directive),
        Some(ActiveAirDirectiveKind::ReconNavalPatrol)
    );
    assert!(engine.world().entities().air_wings["uk_air_wing_1"].has_acted);

    // Turn progression UK -> USA (DeclareWar) -> Germany -> UK Turn 2 refreshes UK readiness.
    let end_uk = engine.end_turn().expect("UK -> USA");
    assert_eq!(end_uk.next_active_power, slug("usa"));
    engine.begin_stage2().expect("USA Stage 2");
    engine
        .apply_action(&TurnAction::Campaign {
            action: CampaignAction::DeclareWar {
                target: major_nation("germany"),
            },
        })
        .expect("USA DeclareWar");
    assert!(engine.world().diplomacy_weather().major_powers["usa"].belligerent);
    engine.finish_stage2().expect("USA finish Stage 2");
    let end_usa = engine.end_turn().expect("USA -> Germany");
    assert_eq!(end_usa.next_active_power, slug("germany"));
    let end_germany = engine.end_turn().expect("Germany -> UK Turn 2");
    assert_eq!(end_germany.next_turn, 2);
    assert_eq!(end_germany.next_active_power, slug("uk"));
    assert!(
        !engine.world().entities().air_wings[&extra_air_id].has_acted,
        "end_turn must refresh next_active_power air wing readiness"
    );
    let refreshed_ground = &engine.world().entities().ground_units["uk_infantry_1"];
    assert_eq!(
        refreshed_ground.movement_points_remaining, 3,
        "end_turn must refresh uk_infantry_1 movement_points_remaining from 1 to 3"
    );
    assert!(
        !refreshed_ground.has_acted,
        "end_turn must refresh next_active_power ground unit readiness"
    );
    let refreshed_task_force = &engine.world().entities().task_forces[&move_task_force_id];
    assert_eq!(
        refreshed_task_force.movement_points_remaining, 6,
        "end_turn must refresh move_task_force_id movement_points_remaining from 5 to 6"
    );
    assert!(
        !refreshed_task_force.has_acted,
        "end_turn must refresh next_active_power task force readiness"
    );

    engine
        .declare_victor(PlayableSide::Allies)
        .expect("declare_victor");
    assert_eq!(engine.victor(), Some(PlayableSide::Allies));
    assert!(engine.observer_view().is_ok());
}

/// Verifies `ReferenceEngine` rejects illegal domain actions with exact `ValidationErrorCode`s
/// (`OutOfBounds`, `InvalidTerrain`, `InsufficientMovementPoints`, `InsufficientResources`,
/// `TargetOccupied`, `NotOwnedByActivePower`) and returns `MatchEnded` when all powers capitulate
/// (`INV-3 / G-3`).
#[test]
fn reference_engine_rejects_illegal_domain_actions_and_all_capitulated_end_turn() {
    let mut world = baseline_world(604);
    let mut uk_economy = world.economy().stockpiles["uk"].clone();
    uk_economy.available_ic = 10;
    world
        .set_power_economy(&slug("uk"), uk_economy)
        .expect("seed UK IC = 10");
    world
        .set_ground_unit_mp_and_acted(&slug("uk_infantry_1"), 1, false)
        .expect("limit uk_infantry_1 to 1 MP");
    world
        .set_hex_owner(hex_id(0, 4), Some(major_nation("uk")))
        .expect("grant UK bottom-edge land hex (0, 4)");
    let edge_unit_id = world.allocate_unit_id().expect("allocate edge unit");
    world
        .spawn_ground_unit(
            edge_unit_id.clone(),
            GroundUnitState {
                unit_type_id: slug("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                location: GroundUnitLocation::LandHex { hex: hex_id(0, 4) },
                strength_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: 3,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn UK ground unit on edge hex (0, 4)");
    assert_eq!(hex_distance(HexCoord::new(0, 4), HexCoord::new(0, 5)), 1);
    assert_eq!(hex_distance(HexCoord::new(1, 1), HexCoord::new(0, 2)), 1);

    let live_engine = ReferenceEngine::new(world.clone());
    let live_negative_cases: &[(&str, TurnAction, ValidationErrorCode)] = &[
        (
            "out_of_bounds_adjacent_path_step",
            TurnAction::Ground {
                action: GroundAction::MoveUnit {
                    unit_id: edge_unit_id,
                    path: vec![HexCoord::new(0, 5)],
                },
            },
            ValidationErrorCode::OutOfBounds,
        ),
        (
            "invalid_sea_terrain_for_ground_unit",
            TurnAction::Ground {
                action: GroundAction::MoveUnit {
                    unit_id: slug("uk_infantry_1"),
                    path: vec![HexCoord::new(2, 1)],
                },
            },
            ValidationErrorCode::InvalidTerrain,
        ),
        (
            "insufficient_movement_points_for_two_step_path",
            TurnAction::Ground {
                action: GroundAction::MoveUnit {
                    unit_id: slug("uk_infantry_1"),
                    path: vec![HexCoord::new(1, 2), HexCoord::new(1, 3)],
                },
            },
            ValidationErrorCode::InsufficientMovementPoints,
        ),
        (
            "target_occupied_adjacent_hex",
            TurnAction::Ground {
                action: GroundAction::MoveUnit {
                    unit_id: slug("uk_infantry_1"),
                    path: vec![HexCoord::new(0, 2)],
                },
            },
            ValidationErrorCode::TargetOccupied,
        ),
        (
            "not_owned_by_active_power_ally_unit",
            TurnAction::Ground {
                action: GroundAction::MoveUnit {
                    unit_id: slug("usa_infantry_1"),
                    path: vec![HexCoord::new(1, 0)],
                },
            },
            ValidationErrorCode::NotOwnedByActivePower,
        ),
    ];
    for (label, action, expected_code) in live_negative_cases {
        let Err(error) = live_engine.validate_action(action) else {
            panic!("illegal live action `{label}` must be rejected");
        };
        assert_eq!(error.code(), *expected_code, "case `{label}`");
    }

    // Stage 2 InsufficientResources when ic_spend exceeds UK available_ic (10).
    let mut stage2_engine = ReferenceEngine::new(world);
    stage2_engine.begin_stage2().expect("enter Stage 2");
    let overspend_action = TurnAction::Economy {
        action: EconomyAction::InvestResearch {
            tech_track_id: slug("armor"),
            ic_spend: SafeI64::new(9_999).expect("safe"),
        },
    };
    assert_eq!(
        stage2_engine
            .validate_action(&overspend_action)
            .expect_err("overspending IC must return InsufficientResources")
            .code(),
        ValidationErrorCode::InsufficientResources
    );

    // Zero non-capitulated playable powers remaining -> end_turn fails closed with MatchEnded.
    let mut all_capitulated_world = baseline_world(605);
    for power_slug in ["uk", "usa", "germany"] {
        all_capitulated_world
            .capitulate_nation(&major_nation(power_slug))
            .expect("capitulate power");
    }
    let mut all_capitulated_engine = ReferenceEngine::new(all_capitulated_world);
    assert_eq!(
        all_capitulated_engine
            .end_turn()
            .expect_err("zero active powers must return MatchEnded")
            .code,
        FowErrorCode::MatchEnded
    );
}

/// Verifies `run_simulation_engine_conformance_suite` passes on full `ReferenceEngine` and a
/// ground-only engine using contract-faithful [`GroundReferenceValidator`], and returns `Err` for
/// every enabled capability flag missing its fixture action (`INV-3 / G-3`).
#[test]
fn conformance_suite_passes_full_and_ground_only_engines_and_rejects_missing_fixtures() {
    let full_fixture = build_conformance_fixture(EngineCapabilities {
        supports_economy: true,
        supports_campaign: true,
        supports_naval_air: true,
    });
    run_simulation_engine_conformance_suite(
        |fixture| ReferenceEngine::new(fixture.initial_world.clone()),
        &full_fixture,
    )
    .expect("full ReferenceEngine must pass conformance suite");

    let ground_only_fixture = build_conformance_fixture(EngineCapabilities {
        supports_economy: false,
        supports_campaign: false,
        supports_naval_air: false,
    });
    run_simulation_engine_conformance_suite(
        |fixture| {
            ReferenceEngine::with_validator(
                fixture.initial_world.clone(),
                CompositeActionValidator::new().with_ground(GroundReferenceValidator),
            )
        },
        &ground_only_fixture,
    )
    .expect("ground-only engine with contract-faithful validator must pass conformance suite");

    type MissingFixtureCase = (&'static str, fn(&mut ConformanceFixture));
    let missing_fixture_cases: &[MissingFixtureCase] = &[
        ("missing_economy_action", |fixture| {
            fixture.stage2_economy_action = None;
        }),
        ("missing_campaign_action", |fixture| {
            fixture.stage2_campaign_action = None;
        }),
        ("missing_naval_air_action", |fixture| {
            fixture.live_naval_air_action = None;
        }),
    ];
    for &(label, clear_action) in missing_fixture_cases {
        let mut broken_fixture = full_fixture.clone();
        clear_action(&mut broken_fixture);
        assert!(
            run_simulation_engine_conformance_suite(
                |fixture| ReferenceEngine::new(fixture.initial_world.clone()),
                &broken_fixture,
            )
            .is_err(),
            "enabled capability case `{label}` must fail conformance suite with Err"
        );
    }
}

/// Verifies `run_simulation_engine_conformance_suite` rejects broken engines injecting each of 4
/// isolated contract faults (Stage 2 live action leak, disabled domain acceptance, pre-victory
/// observer leak, and unfrozen Stage 2 visibility) (`INV-3 / G-3`).
#[test]
fn conformance_suite_rejects_engines_injecting_single_contract_faults() {
    let full_fixture = build_conformance_fixture(EngineCapabilities {
        supports_economy: true,
        supports_campaign: true,
        supports_naval_air: true,
    });
    let ground_only_fixture = build_conformance_fixture(EngineCapabilities {
        supports_economy: false,
        supports_campaign: false,
        supports_naval_air: false,
    });

    let fault_cases: &[(&str, InjectedFault, bool)] = &[
        (
            "accept_live_action_in_stage2",
            InjectedFault::AcceptLiveActionInStage2,
            true,
        ),
        (
            "accept_disabled_economy_domain",
            InjectedFault::AcceptDisabledEconomyDomain,
            false,
        ),
        (
            "expose_observer_pre_victory",
            InjectedFault::ExposeObserverPreVictory,
            true,
        ),
        (
            "unfrozen_stage2_visibility",
            InjectedFault::UnfrozenStage2Visibility,
            true,
        ),
    ];

    for &(label, injected_fault, use_full_capabilities) in fault_cases {
        let fixture = if use_full_capabilities {
            &full_fixture
        } else {
            &ground_only_fixture
        };
        let outcome = run_simulation_engine_conformance_suite(
            |current_fixture| {
                let inner = if use_full_capabilities {
                    ReferenceEngine::new(current_fixture.initial_world.clone())
                } else {
                    ReferenceEngine::with_validator(
                        current_fixture.initial_world.clone(),
                        CompositeActionValidator::new().with_ground(GroundReferenceValidator),
                    )
                };
                FaultyEngine::new(inner, injected_fault)
            },
            fixture,
        );
        assert!(
            outcome.is_err(),
            "conformance suite must reject injected fault `{label}`"
        );
    }
}

/// Regression test (`CODE-001`): verifies `DeclareWar` from a non-belligerent major power rejects
/// unaligned neutrals and minors controlled by a non-belligerent opposing major power with
/// `ValidationError` (zero state-hash drift or partial `belligerent` mutation), while declaring war
/// on an opposing belligerent major power succeeds cleanly (`INV-3`).
#[test]
fn reference_engine_declare_war_rejects_non_belligerent_minor_targets_atomically() {
    let declare_norway = TurnAction::Campaign {
        action: CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
    };

    // (a) Non-belligerent USA declaring war on unaligned neutral minor Norway fails validation atomically.
    let mut neutral_engine = ReferenceEngine::new(baseline_world(610));
    neutral_engine.end_turn().expect("advance UK -> USA");
    assert_eq!(neutral_engine.active_power(), &slug("usa"));
    assert!(
        !neutral_engine
            .active_fow_view()
            .expect("prime USA active_fow_view")
            .diplomacy
            .major_powers["usa"]
            .belligerent
    );
    neutral_engine.begin_stage2().expect("enter USA Stage 2");
    let neutral_hash_before = neutral_engine.state_hash();
    assert!(
        neutral_engine.validate_action(&declare_norway).is_err(),
        "DeclareWar on unaligned neutral minor must fail validate_action"
    );
    assert!(
        matches!(
            neutral_engine.apply_action(&declare_norway),
            Err(ApplyActionError::Validation(_))
        ),
        "DeclareWar on unaligned neutral minor must fail apply_action with ValidationError"
    );
    assert_eq!(
        neutral_engine.state_hash(),
        neutral_hash_before,
        "rejected DeclareWar on unaligned minor must preserve state_hash"
    );
    assert!(
        !neutral_engine
            .active_fow_view()
            .expect("active_fow_view after neutral rejection")
            .diplomacy
            .major_powers["usa"]
            .belligerent
    );
    assert!(!neutral_engine.world().diplomacy_weather().major_powers["usa"].belligerent);

    // (b) Non-belligerent USA declaring war on a minor controlled by non-belligerent Germany fails atomically.
    let mut peaceful_axis_bundle = baseline_bundle();
    peaceful_axis_bundle
        .factions
        .major_powers
        .get_mut("germany")
        .expect("germany exists")
        .initial_belligerent = false;
    let mut aligned_world =
        WorldState::from_scenario(peaceful_axis_bundle, 611).expect("build peaceful axis world");
    aligned_world
        .align_or_spawn_minor_nation(
            &slug("norway"),
            &slug("germany"),
            Some(slug("germany_theater_west")),
        )
        .expect("align Norway to non-belligerent Germany");
    let mut aligned_engine = ReferenceEngine::new(aligned_world);
    aligned_engine.end_turn().expect("advance UK -> USA");
    assert!(
        !aligned_engine
            .active_fow_view()
            .expect("prime aligned USA active_fow_view")
            .diplomacy
            .major_powers["usa"]
            .belligerent
    );
    aligned_engine.begin_stage2().expect("enter USA Stage 2");
    let aligned_hash_before = aligned_engine.state_hash();
    assert!(
        aligned_engine.validate_action(&declare_norway).is_err(),
        "DeclareWar on minor with non-belligerent controller must fail validate_action"
    );
    assert!(
        matches!(
            aligned_engine.apply_action(&declare_norway),
            Err(ApplyActionError::Validation(_))
        ),
        "DeclareWar on minor with non-belligerent controller must fail apply_action with ValidationError"
    );
    assert_eq!(
        aligned_engine.state_hash(),
        aligned_hash_before,
        "rejected DeclareWar on non-belligerent controller minor must preserve state_hash"
    );
    assert!(
        !aligned_engine
            .active_fow_view()
            .expect("active_fow_view after aligned rejection")
            .diplomacy
            .major_powers["usa"]
            .belligerent
    );
    assert!(!aligned_engine.world().diplomacy_weather().major_powers["usa"].belligerent);

    // (c) Valid neighbor: USA declaring war on opposing belligerent major power Germany succeeds.
    let declare_germany = TurnAction::Campaign {
        action: CampaignAction::DeclareWar {
            target: major_nation("germany"),
        },
    };
    neutral_engine
        .validate_action(&declare_germany)
        .expect("valid DeclareWar against opposing belligerent major power must validate");
    neutral_engine
        .apply_action(&declare_germany)
        .expect("valid DeclareWar against opposing belligerent major power must apply");
    assert!(neutral_engine.world().diplomacy_weather().major_powers["usa"].belligerent);
    let post_stage2 = neutral_engine.finish_stage2().expect("finish USA Stage 2");
    assert!(post_stage2.diplomacy.major_powers["usa"].belligerent);
}

/// Regression test (`CODE-002`): verifies `QueueProduction` and `AssembleTaskForce` reject a
/// capitulated aligned minor (`canada`) with `ValidationError` and zero state-hash mutation, while
/// a non-capitulated aligned minor neighbor succeeds cleanly (`INV-3`).
#[test]
fn reference_engine_rejects_capitulated_aligned_minor_as_owner_nation() {
    let queue_canada = TurnAction::Economy {
        action: EconomyAction::QueueProduction {
            unit_type_id: slug("infantry_div"),
            target_hex: HexCoord::new(0, 1),
            command_node_id: slug("uk_theater_west"),
            owner_nation: minor_nation("canada"),
        },
    };
    let assemble_canada = TurnAction::NavalAir {
        action: NavalAirAction::AssembleTaskForce {
            port_hex: HexCoord::new(1, 2),
            ship_ids: vec![slug("uk_destroyer_1")],
            sea_hex: HexCoord::new(2, 2),
            command_node_id: slug("uk_theater_west"),
            owner_nation: minor_nation("canada"),
        },
    };

    // Valid neighbor: active non-capitulated aligned minor Canada succeeds in Stage 2 and live ops.
    let mut active_engine = ReferenceEngine::new(baseline_world(612));
    active_engine.begin_stage2().expect("enter Stage 2");
    active_engine
        .validate_action(&queue_canada)
        .expect("active Canada QueueProduction must validate");
    active_engine
        .apply_action(&queue_canada)
        .expect("active Canada QueueProduction must apply");
    assert_eq!(
        active_engine.world().economy().production_queue["uk"].len(),
        1
    );
    active_engine.finish_stage2().expect("finish Stage 2");
    active_engine
        .validate_action(&assemble_canada)
        .expect("active Canada AssembleTaskForce must validate");
    active_engine
        .apply_action(&assemble_canada)
        .expect("active Canada AssembleTaskForce must apply");
    assert!(
        active_engine
            .world()
            .entities()
            .task_forces
            .values()
            .any(|task_force| task_force.owner_nation == minor_nation("canada"))
    );

    // Capitulated aligned minor Canada must be rejected with ValidationError and zero hash drift.
    let mut capitulated_world = baseline_world(613);
    capitulated_world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate Canada");

    let mut stage2_engine = ReferenceEngine::new(capitulated_world.clone());
    stage2_engine.begin_stage2().expect("enter Stage 2");
    let stage2_hash_before = stage2_engine.state_hash();
    assert!(
        stage2_engine.validate_action(&queue_canada).is_err(),
        "QueueProduction for capitulated aligned minor must fail validate_action"
    );
    assert!(
        matches!(
            stage2_engine.apply_action(&queue_canada),
            Err(ApplyActionError::Validation(_))
        ),
        "QueueProduction for capitulated aligned minor must fail apply_action with ValidationError"
    );
    assert_eq!(
        stage2_engine.state_hash(),
        stage2_hash_before,
        "rejected QueueProduction must leave state_hash unchanged"
    );

    let mut live_engine = ReferenceEngine::new(capitulated_world);
    let live_hash_before = live_engine.state_hash();
    assert!(
        live_engine.validate_action(&assemble_canada).is_err(),
        "AssembleTaskForce for capitulated aligned minor must fail validate_action"
    );
    assert!(
        matches!(
            live_engine.apply_action(&assemble_canada),
            Err(ApplyActionError::Validation(_))
        ),
        "AssembleTaskForce for capitulated aligned minor must fail apply_action with ValidationError"
    );
    assert_eq!(
        live_engine.state_hash(),
        live_hash_before,
        "rejected AssembleTaskForce must leave state_hash unchanged"
    );
}

/// Regression test (`CODE-003`): verifies `run_simulation_engine_conformance_suite` enforces
/// `DomainNotSupported` on disabled domains even when optional disabled fixture actions are `None`,
/// passing a compliant ground-only engine and rejecting `AcceptDisabledEconomyDomain` (`INV-3`).
#[test]
fn conformance_suite_enforces_domain_not_supported_even_when_disabled_fixture_actions_are_none() {
    let mut ground_only_none_fixture = build_conformance_fixture(EngineCapabilities {
        supports_economy: false,
        supports_campaign: false,
        supports_naval_air: false,
    });
    ground_only_none_fixture.stage2_economy_action = None;
    ground_only_none_fixture.stage2_campaign_action = None;
    ground_only_none_fixture.live_naval_air_action = None;

    run_simulation_engine_conformance_suite(
        |fixture| {
            ReferenceEngine::with_validator(
                fixture.initial_world.clone(),
                CompositeActionValidator::new().with_ground(GroundReferenceValidator),
            )
        },
        &ground_only_none_fixture,
    )
    .expect("compliant ground-only engine with None optional fixture actions must pass");

    let faulty_outcome = run_simulation_engine_conformance_suite(
        |fixture| {
            let inner = ReferenceEngine::with_validator(
                fixture.initial_world.clone(),
                CompositeActionValidator::new().with_ground(GroundReferenceValidator),
            );
            FaultyEngine::new(inner, InjectedFault::AcceptDisabledEconomyDomain)
        },
        &ground_only_none_fixture,
    );
    assert!(
        faulty_outcome.is_err(),
        "conformance suite must reject AcceptDisabledEconomyDomain even when disabled fixture actions are None"
    );
}

/// Regression test (`CODE-004`): verifies failed `ReferenceEngine::{spawn_ground_unit,
/// add_port_ship, add_air_wing}` placements return `FowErrorCode::SimCoreError` with bit-identical
/// `state_hash()` (zero `next_entity_seq` leak), while a valid neighbor spawn allocates normally
/// (`INV-3`).
#[test]
fn reference_engine_failed_staging_spawns_do_not_leak_entity_sequence() {
    let mut engine = ReferenceEngine::new(baseline_world(614));
    let initial_hash = engine.state_hash();

    let invalid_ground_error = engine
        .spawn_ground_unit(GroundUnitState {
            unit_type_id: slug("infantry_div"),
            owner_nation: major_nation("uk"),
            command_node_id: slug("uk_theater_west"),
            location: GroundUnitLocation::LandHex { hex: hex_id(2, 2) },
            strength_bps: 10_000,
            veterancy: VeterancyXp::ZERO,
            entrenchment: 0,
            movement_points_remaining: 3,
            has_acted: false,
            refit_tier: 0,
        })
        .expect_err("spawning ground unit on sea hex must fail");
    assert_eq!(invalid_ground_error.code, FowErrorCode::SimCoreError);
    assert_eq!(
        engine.state_hash(),
        initial_hash,
        "failed spawn_ground_unit must preserve world state_hash without leaking next_entity_seq"
    );

    let invalid_ship_error = engine
        .add_port_ship(PortShipState {
            unit_type_id: slug("destroyer"),
            owner_nation: major_nation("uk"),
            command_node_id: slug("uk_theater_west"),
            port_hex: hex_id(0, 3),
            hp_bps: 10_000,
            veterancy: VeterancyXp::ZERO,
            refit_tier: 0,
        })
        .expect_err("adding port ship on non-port hex must fail");
    assert_eq!(invalid_ship_error.code, FowErrorCode::SimCoreError);
    assert_eq!(
        engine.state_hash(),
        initial_hash,
        "failed add_port_ship must preserve world state_hash without leaking next_entity_seq"
    );

    let invalid_air_error = engine
        .add_air_wing(AirWingState {
            unit_type_id: slug("fighter_wing"),
            owner_nation: major_nation("uk"),
            command_node_id: slug("uk_theater_west"),
            airfield_hex: hex_id(0, 3),
            strength_bps: 10_000,
            veterancy: VeterancyXp::ZERO,
            refit_tier: 0,
            directive: None,
            has_acted: false,
        })
        .expect_err("adding air wing on non-airfield hex must fail");
    assert_eq!(invalid_air_error.code, FowErrorCode::SimCoreError);
    assert_eq!(
        engine.state_hash(),
        initial_hash,
        "failed add_air_wing must preserve world state_hash without leaking next_entity_seq"
    );

    // Valid neighbor: spawning on an unoccupied UK land hex succeeds normally.
    let valid_unit_id = engine
        .spawn_ground_unit(GroundUnitState {
            unit_type_id: slug("infantry_div"),
            owner_nation: major_nation("uk"),
            command_node_id: slug("uk_theater_west"),
            location: GroundUnitLocation::LandHex { hex: hex_id(0, 3) },
            strength_bps: 10_000,
            veterancy: VeterancyXp::ZERO,
            entrenchment: 0,
            movement_points_remaining: 3,
            has_acted: false,
            refit_tier: 0,
        })
        .expect("valid neighbor ground unit spawn must succeed");
    assert!(
        engine
            .world()
            .entities()
            .ground_units
            .contains_key(&valid_unit_id)
    );
    assert_ne!(engine.state_hash(), initial_hash);
}

/// Regression test (`CODE-022`): verifies `EconomyAction::InvestResearch` accepts reaching exact
/// `MAX_JS_SAFE_INT` while rejecting any spend pushing `tech_progress_ic` past `MAX_JS_SAFE_INT`
/// with `ValidationErrorCode::RuleViolation`, preserving `state_hash()` and keeping Stage 2 and
/// subsequent `FowView` projections unpoisoned (`INV-3`, `INV-5`).
#[test]
fn reference_engine_invest_research_rejects_safe_i64_overflow_without_poisoning_views() {
    let mut world = baseline_world(615);
    let mut uk_economy = world.economy().stockpiles["uk"].clone();
    uk_economy.available_ic = 20;
    world
        .set_power_economy(&slug("uk"), uk_economy)
        .expect("seed UK available_ic = 20");
    world
        .set_tech_progress_ic(&slug("uk"), &slug("armor"), MAX_JS_SAFE_INT - 5)
        .expect("seed UK armor tech_progress_ic near MAX_JS_SAFE_INT");

    let mut engine = ReferenceEngine::new(world);
    engine.begin_stage2().expect("enter Stage 2");

    // 1. Valid neighbor: reaching exact MAX_JS_SAFE_INT succeeds cleanly.
    let boundary_invest = TurnAction::Economy {
        action: EconomyAction::InvestResearch {
            tech_track_id: slug("armor"),
            ic_spend: SafeI64::new(5).expect("safe"),
        },
    };
    engine
        .validate_action(&boundary_invest)
        .expect("investing up to exact MAX_JS_SAFE_INT must validate");
    engine
        .apply_action(&boundary_invest)
        .expect("investing up to exact MAX_JS_SAFE_INT must apply");
    assert_eq!(
        engine.world().economy().tech_progress_ic["uk"]["armor"],
        MAX_JS_SAFE_INT
    );
    assert!(engine.stage2_validation_view().is_ok());
    assert!(engine.fow_view(&slug("allies")).is_ok());

    // 2. Failure case: overflowing past MAX_JS_SAFE_INT fails validation without mutating or poisoning views.
    let hash_before = engine.state_hash();
    let stage2_ic_before = engine
        .stage2_validation_view()
        .expect("stage2 view before overflow attempt")
        .as_fow_view()
        .economy
        .stockpiles["uk"]
        .available_ic;
    let overflow_invest = TurnAction::Economy {
        action: EconomyAction::InvestResearch {
            tech_track_id: slug("armor"),
            ic_spend: SafeI64::new(1).expect("safe"),
        },
    };

    let validation_error = engine
        .validate_action(&overflow_invest)
        .expect_err("overflowing MAX_JS_SAFE_INT must fail validate_action");
    assert_eq!(validation_error.code(), ValidationErrorCode::RuleViolation);
    match engine.apply_action(&overflow_invest) {
        Err(ApplyActionError::Validation(error)) => {
            assert_eq!(error.code(), ValidationErrorCode::RuleViolation);
        }
        other => panic!(
            "overflowing MAX_JS_SAFE_INT must return ApplyActionError::Validation(RuleViolation), got {other:?}"
        ),
    }
    assert_eq!(
        engine.state_hash(),
        hash_before,
        "rejected overflow InvestResearch must preserve state_hash"
    );
    assert_eq!(
        engine
            .stage2_validation_view()
            .expect("stage2 view must remain valid after rejected overflow")
            .as_fow_view()
            .economy
            .stockpiles["uk"]
            .available_ic,
        stage2_ic_before
    );
    let post_stage2 = engine
        .finish_stage2()
        .expect("finish_stage2 must succeed cleanly after rejected overflow");
    assert_eq!(
        post_stage2.economy.tech_progress_ic["uk"]["armor"].get(),
        MAX_JS_SAFE_INT
    );
    assert!(
        engine.fow_view(&slug("allies")).is_ok(),
        "fow_view must remain unpoisoned after rejected overflow"
    );
}
