//! Read-only zero-clone action validation (`ValidationView`, `CompositeActionValidator`,
//! centralized guard precedence), monotonic `TurnExecutionStage` state machine, Stage 2 uniform
//! map/slice freeze, `Stage2ValidationView` own-active hex sync, Stage 2 victory auto-exit, and
//! live Stage 3 forward-only `visibility_expanded` tracking (`INV-3 / G-3`).

mod common;

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{AllowAllValidator, RejectWithValidator, baseline_world, hex_id, major_nation, slug};
use fog_of_war::{
    AnnotatedDomainEvent, ApplyActionError, CombatDomain, CompositeActionValidator,
    DomainActionValidator, EventAttribution, FowError, FowErrorCode, FowSession, FowTracker,
    FowView, HexVisibility, RawCombatReport, TurnExecutionStage, ValidationError,
    ValidationErrorCode, ValidationView, apply_recon_sweep, derive_side_visibility,
    is_stage2_permitted_action, validate_live_action, validate_stage2_action,
};
use sim_core::{
    CampaignAction, CommandableEntityRef, DiplomaticStatusView, DomainEvent, EconomyAction,
    FixedAttachmentState, GroundAction, GroundUnitLocation, GroundUnitState, HexCoord, HexId,
    HexRect, NavalAirAction, PlayableSide, SafeI64, SideId, StaticScenario, TurnAction,
    VeterancyXp,
};

/// Counting validator recording invocations and checking `ValidationView` economy isolation.
struct CountingValidator {
    call_count: AtomicUsize,
}

impl CountingValidator {
    /// Creates a counter initialized to zero.
    fn new() -> Self {
        Self {
            call_count: AtomicUsize::new(0),
        }
    }
}

impl DomainActionValidator for CountingValidator {
    fn validate(
        &self,
        view: &ValidationView<'_>,
        _scenario: &StaticScenario,
        _action: &TurnAction,
    ) -> Result<(), ValidationError> {
        self.call_count.fetch_add(1, Ordering::Relaxed);
        if view.available_ic(&slug("germany")).is_some() && view.viewing_side() == &slug("allies") {
            return Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "enemy economy leaked into ValidationView",
            ));
        }
        Ok(())
    }
}

/// Closure-backed test validator asserting live `ValidationView` invariants inside `validate_action`.
struct ParityValidator<F: Fn(&ValidationView<'_>)>(F);

impl<F: Fn(&ValidationView<'_>)> DomainActionValidator for ParityValidator<F> {
    fn validate(
        &self,
        view: &ValidationView<'_>,
        _scenario: &StaticScenario,
        _action: &TurnAction,
    ) -> Result<(), ValidationError> {
        (self.0)(view);
        Ok(())
    }
}

/// Maps any `sim_core` error inside test mutator closures into [`FowErrorCode::SimCoreError`].
fn sim_error(_error: sim_core::SimError) -> FowError {
    FowError {
        code: FowErrorCode::SimCoreError,
        message: "sim_core mutator failed in test",
    }
}

/// Verifies `ValidationError` private-field accessor contract, static templates, and JSON
/// round-trip with `deny_unknown_fields` (`INV-3`).
#[test]
fn validation_error_enforces_private_fields_accessors_and_strict_json() {
    let error = ValidationError::new(
        ValidationErrorCode::InsufficientResources,
        "insufficient industrial capacity",
    );
    assert_eq!(error.code(), ValidationErrorCode::InsufficientResources);
    assert_eq!(error.message(), "insufficient industrial capacity");
    assert!(
        error
            .to_string()
            .contains("insufficient industrial capacity")
    );

    let encoded = serde_json::to_string(&error).expect("serialize ValidationError");
    let decoded: ValidationError =
        serde_json::from_str(&encoded).expect("deserialize ValidationError");
    assert_eq!(decoded, error);

    let with_extra = r#"{"code":"MATCH_ENDED","message":"ended","extra":1}"#;
    assert!(
        serde_json::from_str::<ValidationError>(with_extra).is_err(),
        "ValidationError must reject unknown fields"
    );
}

/// Verifies `is_stage2_permitted_action` across all `TurnAction` categories via a table-driven test
/// (`INV-3`).
#[test]
fn is_stage2_permitted_action_classifies_all_action_domains_and_ground_variants() {
    let cases: &[(&str, TurnAction, bool)] = &[
        (
            "economy_invest_research_allowed",
            TurnAction::Economy {
                action: EconomyAction::InvestResearch {
                    tech_track_id: slug("armor"),
                    ic_spend: SafeI64::new(10).expect("safe"),
                },
            },
            true,
        ),
        (
            "campaign_declare_war_allowed",
            TurnAction::Campaign {
                action: CampaignAction::DeclareWar {
                    target: major_nation("germany"),
                },
            },
            true,
        ),
        (
            "ground_reassign_command_allowed",
            TurnAction::Ground {
                action: GroundAction::ReassignCommand {
                    target: CommandableEntityRef::GroundUnit {
                        id: slug("uk_infantry_1"),
                    },
                    new_command_node_id: slug("uk_theater_reserve"),
                },
            },
            true,
        ),
        (
            "ground_move_unit_disallowed",
            TurnAction::Ground {
                action: GroundAction::MoveUnit {
                    unit_id: slug("uk_infantry_1"),
                    path: vec![HexCoord::new(1, 2)],
                },
            },
            false,
        ),
        (
            "ground_attack_hex_disallowed",
            TurnAction::Ground {
                action: GroundAction::AttackHex {
                    attacker_id: slug("uk_infantry_1"),
                    target_hex: HexCoord::new(4, 1),
                },
            },
            false,
        ),
        (
            "ground_entrench_disallowed",
            TurnAction::Ground {
                action: GroundAction::EntrenchUnit {
                    unit_id: slug("uk_infantry_1"),
                },
            },
            false,
        ),
        (
            "ground_move_field_hq_disallowed",
            TurnAction::Ground {
                action: GroundAction::MoveFieldHq {
                    command_node_id: slug("uk_hq_london"),
                    target_hex: HexCoord::new(0, 1),
                },
            },
            false,
        ),
        (
            "naval_air_rebase_disallowed",
            TurnAction::NavalAir {
                action: NavalAirAction::RebaseAirWing {
                    air_wing_id: slug("uk_air_wing_1"),
                    target_airfield_hex: HexCoord::new(1, 1),
                },
            },
            false,
        ),
    ];

    for (label, action, expected) in cases {
        assert_eq!(
            is_stage2_permitted_action(action),
            *expected,
            "is_stage2_permitted_action mismatch for `{label}`"
        );
    }
}

/// Verifies `CompositeActionValidator` mounts and routes all four domains (`with_ground`,
/// `with_economy`, `with_campaign`, `with_naval_air`) and rejects unmounted domains (`INV-3`).
#[test]
fn composite_action_validator_routes_all_four_domains_and_rejects_unmounted_domains() {
    let world = baseline_world(200);
    let scenario = world.static_scenario().clone();
    let mut tracker = FowTracker::new(scenario.bundle_hash());
    let live_view = tracker
        .project_fow_view(&world, &slug("allies"))
        .expect("project allies view");

    let domain_actions: &[(&str, TurnAction, ValidationErrorCode)] = &[
        (
            "ground",
            TurnAction::Ground {
                action: GroundAction::EntrenchUnit {
                    unit_id: slug("uk_infantry_1"),
                },
            },
            ValidationErrorCode::RuleViolation,
        ),
        (
            "economy",
            TurnAction::Economy {
                action: EconomyAction::InvestResearch {
                    tech_track_id: slug("armor"),
                    ic_spend: SafeI64::new(5).expect("safe"),
                },
            },
            ValidationErrorCode::InsufficientResources,
        ),
        (
            "campaign",
            TurnAction::Campaign {
                action: CampaignAction::DeclareWar {
                    target: major_nation("germany"),
                },
            },
            ValidationErrorCode::BelligerentRequired,
        ),
        (
            "naval_air",
            TurnAction::NavalAir {
                action: NavalAirAction::RebaseAirWing {
                    air_wing_id: slug("uk_air_wing_1"),
                    target_airfield_hex: HexCoord::new(1, 1),
                },
            },
            ValidationErrorCode::InvalidTerrain,
        ),
    ];

    let empty_composite = CompositeActionValidator::new();
    let full_composite = CompositeActionValidator::default()
        .with_ground(RejectWithValidator {
            error: ValidationError::new(ValidationErrorCode::RuleViolation, "ground"),
        })
        .with_economy(RejectWithValidator {
            error: ValidationError::new(ValidationErrorCode::InsufficientResources, "economy"),
        })
        .with_campaign(RejectWithValidator {
            error: ValidationError::new(ValidationErrorCode::BelligerentRequired, "campaign"),
        })
        .with_naval_air(RejectWithValidator {
            error: ValidationError::new(ValidationErrorCode::InvalidTerrain, "naval_air"),
        });

    for (domain_name, action, expected_code) in domain_actions {
        assert_eq!(
            validate_live_action(&empty_composite, &live_view, &scenario, action)
                .expect_err("unmounted domain must return DomainNotSupported")
                .code(),
            ValidationErrorCode::DomainNotSupported,
            "empty composite `{domain_name}`"
        );
        assert_eq!(
            validate_live_action(&full_composite, &live_view, &scenario, action)
                .expect_err("mounted domain must dispatch to its validator")
                .code(),
            *expected_code,
            "mounted composite `{domain_name}`"
        );
    }
}

/// Verifies centralized validation guard precedence (`MatchEnded > NotActivePower > WrongTurnPhase
/// > DomainNotSupported`) across live, Stage 2, and all three `NotActivePower` causes with zero
/// world mutation (`INV-3 / G-3`).
#[test]
fn validation_precedence_enforces_guard_order_for_live_and_stage2_actions() {
    let world = baseline_world(201);
    let scenario = world.static_scenario().clone();
    let live_move = TurnAction::Ground {
        action: GroundAction::MoveUnit {
            unit_id: slug("uk_infantry_1"),
            path: vec![HexCoord::new(1, 2)],
        },
    };
    let stage2_economy = TurnAction::Economy {
        action: EconomyAction::InvestResearch {
            tech_track_id: slug("armor"),
            ic_spend: SafeI64::new(5).expect("safe"),
        },
    };
    let empty_composite = CompositeActionValidator::new();

    // 1. Table-driven live precedence covering MatchEnded and all 3 NotActivePower causes.
    let mut tracker = FowTracker::new(scenario.bundle_hash());
    let allies_view = tracker
        .project_fow_view(&world, &slug("allies"))
        .expect("project allies");
    let axis_view = tracker
        .project_fow_view(&world, &slug("axis"))
        .expect("project axis");

    type LivePrecedenceCase = (
        &'static str,
        fn(&FowView, &FowView) -> FowView,
        ValidationErrorCode,
    );
    let live_cases: &[LivePrecedenceCase] = &[
        (
            "wrong_side_not_active_beats_unmounted_domain",
            |_, axis| axis.clone(),
            ValidationErrorCode::NotActivePower,
        ),
        (
            "missing_active_power_beats_unmounted_domain",
            |allies, _| {
                let mut mutated = allies.clone();
                mutated.diplomacy.major_powers.remove("uk");
                mutated
            },
            ValidationErrorCode::NotActivePower,
        ),
        (
            "capitulated_active_power_beats_unmounted_domain",
            |allies, _| {
                let mut mutated = allies.clone();
                mutated
                    .diplomacy
                    .major_powers
                    .get_mut("uk")
                    .expect("uk exists")
                    .capitulated = true;
                mutated
            },
            ValidationErrorCode::NotActivePower,
        ),
        (
            "match_ended_beats_wrong_side_and_unmounted_domain",
            |_, axis| {
                let mut mutated = axis.clone();
                mutated.victor = Some(PlayableSide::Allies);
                mutated
            },
            ValidationErrorCode::MatchEnded,
        ),
        (
            "match_ended_beats_missing_power_and_unmounted_domain",
            |allies, _| {
                let mut mutated = allies.clone();
                mutated.diplomacy.major_powers.remove("uk");
                mutated.victor = Some(PlayableSide::Axis);
                mutated
            },
            ValidationErrorCode::MatchEnded,
        ),
        (
            "match_ended_beats_capitulated_power_and_unmounted_domain",
            |allies, _| {
                let mut mutated = allies.clone();
                mutated
                    .diplomacy
                    .major_powers
                    .get_mut("uk")
                    .expect("uk exists")
                    .capitulated = true;
                mutated.victor = Some(PlayableSide::Axis);
                mutated
            },
            ValidationErrorCode::MatchEnded,
        ),
    ];
    for &(label, build_view, expected_code) in live_cases {
        let candidate_view = build_view(&allies_view, &axis_view);
        assert_eq!(
            validate_live_action(&empty_composite, &candidate_view, &scenario, &live_move)
                .expect_err("live precedence case must fail")
                .code(),
            expected_code,
            "live precedence `{label}`"
        );
    }

    // 2. Stage 2 precedence on BOTH validate_stage2_action and FowSession::validate_action.
    let mut session = FowSession::new(world);
    let before_hash = session.state_hash();
    let before_epoch = session.world_epoch();
    let counter = CountingValidator::new();
    session
        .validate_action(&counter, &live_move)
        .expect("read-only live validate_action succeeds");
    assert_eq!(counter.call_count.load(Ordering::Relaxed), 1);
    assert_eq!(session.state_hash(), before_hash);
    assert_eq!(session.world_epoch(), before_epoch);
    assert_eq!(session.stage(), TurnExecutionStage::TurnStart);

    session.begin_stage2().expect("enter Stage 2");
    let stage2_view = session.stage2_validation_view().expect("Stage 2 view");
    // WrongTurnPhase beats DomainNotSupported.
    assert_eq!(
        validate_stage2_action(&empty_composite, stage2_view, &scenario, &live_move)
            .expect_err("WrongTurnPhase beats DomainNotSupported")
            .code(),
        ValidationErrorCode::WrongTurnPhase
    );
    assert_eq!(
        session
            .validate_action(&empty_composite, &live_move)
            .expect_err("session Stage 2 WrongTurnPhase")
            .code(),
        ValidationErrorCode::WrongTurnPhase
    );
    // Permitted Stage 2 action reaches DomainNotSupported.
    assert_eq!(
        validate_stage2_action(&empty_composite, stage2_view, &scenario, &stage2_economy)
            .expect_err("unmounted economy reaches DomainNotSupported")
            .code(),
        ValidationErrorCode::DomainNotSupported
    );
    assert_eq!(
        session
            .validate_action(&empty_composite, &stage2_economy)
            .expect_err("session Stage 2 DomainNotSupported")
            .code(),
        ValidationErrorCode::DomainNotSupported
    );

    // Capitulating active power UK in Stage 2: NotActivePower beats WrongTurnPhase and DomainNotSupported.
    session
        .execute_action(&AllowAllValidator, &stage2_economy, |mutable_world| {
            mutable_world
                .capitulate_nation(&major_nation("uk"))
                .map_err(sim_error)?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("capitulate active power during Stage 2");
    let capitulated_stage2_view = session.stage2_validation_view().expect("Stage 2 view");
    assert_eq!(
        validate_stage2_action(
            &empty_composite,
            capitulated_stage2_view,
            &scenario,
            &live_move
        )
        .expect_err("NotActivePower beats WrongTurnPhase")
        .code(),
        ValidationErrorCode::NotActivePower
    );
    assert_eq!(
        session
            .validate_action(&empty_composite, &live_move)
            .expect_err("session NotActivePower beats WrongTurnPhase")
            .code(),
        ValidationErrorCode::NotActivePower
    );

    // Declaring victor drops Stage 2; MatchEnded beats NotActivePower and DomainNotSupported.
    session.finish_stage2().expect("exit Stage 2");
    session
        .mutate_world(|mutable_world| {
            mutable_world
                .set_victor(PlayableSide::Axis)
                .map_err(sim_error)?;
            Ok(((), Vec::new(), Vec::new()))
        })
        .expect("declare victor");
    assert_eq!(
        session
            .validate_action(&empty_composite, &live_move)
            .expect_err("MatchEnded beats NotActivePower")
            .code(),
        ValidationErrorCode::MatchEnded
    );
}

/// Verifies `ValidationView` returns exact equal values across `&FowView` and live `FowSession`
/// backing (including friendly task forces, fixed attachments, spotted enemy ZOC, and enemy
/// redactions), and tests `FowTracker::side_visibility` and `FowView::hex_visibility` (`INV-3`).
#[test]
fn validation_view_matches_fow_view_with_exact_value_equality_across_all_accessors() {
    let mut world = baseline_world(202);
    let allies: SideId = slug("allies");
    world
        .set_pending_decision(slug("event_usa_entry"), slug("usa"))
        .expect("set usa pending");
    world
        .set_pending_decision(slug("event_germany_decision"), slug("germany"))
        .expect("set germany pending");
    world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug("uk_aa_london"),
            owner_power: slug("uk"),
            hex: hex_id(1, 1),
            fort_bonus: 1,
            aa_rating: 3,
            coastal_battery: 0,
        })
        .expect("add UK fixed attachment");
    let uk_task_force_id = world
        .allocate_task_force_id()
        .expect("allocate uk task force");
    world
        .assemble_task_force(
            uk_task_force_id.clone(),
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id(2, 3),
            &[slug("uk_destroyer_1")],
        )
        .expect("assemble UK task force");
    apply_recon_sweep(&mut world, &allies, &[hex_id(4, 1)]).expect("reveal Germany armor (4, 1)");

    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
    let tracked_visibility = tracker
        .side_visibility(&world, &allies)
        .expect("FowTracker::side_visibility succeeds")
        .clone();
    let direct_visibility = derive_side_visibility(&world, &allies).expect("direct visibility");
    assert_eq!(tracked_visibility, direct_visibility);

    let fow_view = tracker
        .project_fow_view(&world, &allies)
        .expect("project allies view");
    assert_eq!(
        fow_view.hex_visibility(hex_id(0, 1)),
        HexVisibility::Persistent
    );
    assert_eq!(
        fow_view.hex_visibility(hex_id(4, 1)),
        HexVisibility::Transient
    );
    assert_eq!(fow_view.hex_visibility(hex_id(7, 0)), HexVisibility::Unseen);
    assert_eq!(fow_view.hex_visibility(HexId(9_999)), HexVisibility::Unseen);

    let scenario = world.static_scenario().clone();
    let expected_task_force = fow_view.friendly_task_forces[&uk_task_force_id].clone();
    let expected_attachment = fow_view.friendly_fixed_attachments["uk_aa_london"].clone();
    let expected_spotted_armor = fow_view.spotted_ground_units["germany_armor_1"].clone();
    let expected_spotted_task_force = fow_view.spotted_task_forces["germany_task_force_1"].clone();
    let expected_uk_hex = fow_view.hex_view(hex_id(0, 1)).expect("London hex").clone();
    let expected_uk_unit = fow_view.friendly_ground_units["uk_infantry_1"].clone();
    let expected_uk_ship = fow_view.friendly_port_ships["uk_transport_1"].clone();
    let expected_uk_air = fow_view.friendly_air_wings["uk_air_wing_1"].clone();

    let assert_view_parity = |view: &ValidationView<'_>| {
        assert_eq!(view.viewing_side(), &allies);
        assert_eq!(view.turn(), 1);
        assert_eq!(view.active_side(), PlayableSide::Allies);
        assert_eq!(view.active_power(), &slug("uk"));
        assert_eq!(view.victor(), None);
        assert_eq!(view.map_width(), 8);
        assert_eq!(view.map_height(), 5);
        assert_eq!(
            view.weather_state(&slug("temperate")),
            Some(sim_core::WeatherState::Clear)
        );
        assert_eq!(
            view.major_power_view(&slug("uk")),
            Some(fow_view.diplomacy.major_powers["uk"].clone())
        );
        assert_eq!(
            view.minor_nation_view(&slug("canada")),
            Some(fow_view.diplomacy.minor_nations["canada"].clone())
        );
        assert_eq!(
            view.pending_decision_owner(&slug("event_usa_entry")),
            Some(&slug("usa"))
        );
        assert_eq!(
            view.pending_decision_owner(&slug("event_germany_decision")),
            None
        );
        assert_eq!(
            view.available_ic(&slug("uk")),
            Some(fow_view.economy.stockpiles["uk"].available_ic.get())
        );
        assert_eq!(view.available_ic(&slug("germany")), None);
        assert_eq!(view.fuel(&slug("uk")), Some(200));
        assert_eq!(view.fuel(&slug("germany")), None);
        assert_eq!(view.manpower(&slug("uk")), Some(5_000));
        assert_eq!(view.manpower(&slug("germany")), None);
        assert_eq!(view.material_amount(&slug("uk"), &slug("steel")), Some(60));
        assert_eq!(view.material_amount(&slug("germany"), &slug("steel")), None);
        assert_eq!(
            view.unlocked_tech_tier(&slug("uk"), &slug("armor")),
            Some(0)
        );
        assert_eq!(
            view.unlocked_tech_tier(&slug("germany"), &slug("armor")),
            None
        );
        assert_eq!(view.tech_progress_ic(&slug("uk"), &slug("armor")), Some(0));
        assert_eq!(
            view.tech_progress_ic(&slug("germany"), &slug("armor")),
            None
        );
        assert_eq!(view.production_queue_len(&slug("uk")), Some(0));
        assert_eq!(view.production_queue_len(&slug("germany")), None);
        assert_eq!(
            view.convoy_interdiction_bps(&slug("atlantic_lend_lease")),
            Some(0)
        );
        assert_eq!(view.hex_visibility(hex_id(0, 1)), HexVisibility::Persistent);
        assert_eq!(view.hex_visibility(hex_id(4, 1)), HexVisibility::Transient);
        assert!(view.is_hex_visible(hex_id(0, 1)));
        assert_eq!(view.hex_owner(hex_id(0, 1)), Some(&major_nation("uk")));
        assert_eq!(view.hex_view(hex_id(0, 1)), Some(expected_uk_hex.clone()));
        assert_eq!(
            view.friendly_command_node(&slug("uk_hq_london")),
            fow_view.friendly_command_nodes.get("uk_hq_london")
        );
        assert_eq!(view.friendly_command_node(&slug("germany_hq_front")), None);
        assert_eq!(
            view.friendly_ground_unit(&slug("uk_infantry_1")),
            Some(expected_uk_unit.clone())
        );
        assert_eq!(view.friendly_ground_unit(&slug("germany_armor_1")), None);
        assert_eq!(
            view.friendly_port_ship(&slug("uk_transport_1")),
            Some(expected_uk_ship.clone())
        );
        assert_eq!(view.friendly_port_ship(&slug("germany_port_ship_1")), None);
        assert_eq!(
            view.friendly_task_force(&uk_task_force_id),
            Some(expected_task_force.clone())
        );
        assert_eq!(
            view.friendly_task_force(&slug("germany_task_force_1")),
            None
        );
        assert_eq!(
            view.friendly_air_wing(&slug("uk_air_wing_1")),
            Some(expected_uk_air.clone())
        );
        assert_eq!(view.friendly_air_wing(&slug("germany_air_wing_1")), None);
        assert_eq!(
            view.friendly_fixed_attachment(&slug("uk_aa_london")),
            Some(expected_attachment.clone())
        );
        assert_eq!(
            view.friendly_fixed_attachment(&slug("coastal_battery_germany")),
            None
        );
        assert_eq!(
            view.spotted_ground_unit(&slug("germany_armor_1")),
            Some(expected_spotted_armor.clone())
        );
        assert_eq!(view.spotted_ground_unit(&slug("germany_reserve_1")), None);
        assert_eq!(
            view.spotted_ground_unit_at(hex_id(4, 1)),
            Some(expected_spotted_armor.clone())
        );
        assert_eq!(view.spotted_ground_unit_at(hex_id(7, 2)), None);
        assert_eq!(
            view.spotted_task_force(&slug("germany_task_force_1")),
            Some(expected_spotted_task_force.clone())
        );
        assert_eq!(view.spotted_task_force(&uk_task_force_id), None);
        assert_eq!(
            view.friendly_ground_unit_at(hex_id(1, 1)),
            Some(expected_uk_unit.clone())
        );
        assert_eq!(view.friendly_port_ship_count(hex_id(1, 2)), 1);
        assert_eq!(view.friendly_air_wing_count(hex_id(0, 1)), 1);
        assert_eq!(
            view.nation_diplomatic_status(&major_nation("uk")),
            fow_view.nation_diplomatic_status(&major_nation("uk"))
        );
        assert_eq!(
            view.is_hex_in_spotted_enemy_zoc(&scenario, hex_id(5, 1), &slug("uk")),
            Ok(true)
        );
        assert_eq!(
            view.is_hex_in_spotted_enemy_zoc(&scenario, HexId(9_999), &slug("uk"))
                .expect_err("OOB ZOC fails")
                .code,
            FowErrorCode::OutOfBounds
        );
        assert_eq!(
            view.is_hex_in_spotted_enemy_zoc(&scenario, hex_id(5, 1), &slug("unknown_power"))
                .expect_err("unknown power ZOC fails")
                .code,
            FowErrorCode::UnknownPower
        );
    };

    let from_fow = ValidationView::from_fow_view(&fow_view);
    assert_view_parity(&from_fow);

    let session = FowSession::new(world);
    let action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    session
        .validate_action(&ParityValidator(assert_view_parity), &action)
        .expect("live ValidationView parity succeeds");
}

/// Verifies `TurnExecutionStage` monotonic transitions (`TurnStart -> LiveExecution`, preservation
/// across non-action mutators and rejected actions, `complete_turn` reset) and `MatchEnded`
/// precedence over `StageViolation` across all five gated calls in `LiveExecution` (`INV-3 / G-3`).
#[test]
fn turn_execution_stage_transitions_monotonically_and_gates_post_victory_mutators() {
    let mut session = FowSession::new(baseline_world(203));
    assert_eq!(session.stage(), TurnExecutionStage::TurnStart);

    // Non-action mutators and rejected execute_action preserve TurnStart.
    session
        .apply_recon_sweep(&slug("allies"), &[hex_id(4, 1)])
        .expect("recon sweep in TurnStart");
    session
        .clear_side_transient_reveals(&slug("allies"))
        .expect("clear transient in TurnStart");
    session
        .mutate_world(|world| {
            world.advance_action_seq().map_err(sim_error)?;
            Ok(((), Vec::new(), Vec::new()))
        })
        .expect("mutate_world in TurnStart");
    assert_eq!(session.stage(), TurnExecutionStage::TurnStart);

    let move_action = TurnAction::Ground {
        action: GroundAction::MoveUnit {
            unit_id: slug("uk_infantry_1"),
            path: vec![HexCoord::new(1, 3)],
        },
    };
    let reject_validator = RejectWithValidator {
        error: ValidationError::new(ValidationErrorCode::RuleViolation, "rejected"),
    };
    assert!(matches!(
        session.execute_action(&reject_validator, &move_action, |_| Ok((
            Vec::new(),
            Vec::new()
        ))),
        Err(ApplyActionError::Validation(_))
    ));
    assert!(matches!(
        session.execute_action(&AllowAllValidator, &move_action, |_| Err(FowError {
            code: FowErrorCode::SimCoreError,
            message: "closure failed",
        })),
        Err(ApplyActionError::Engine(_))
    ));
    assert_eq!(session.stage(), TurnExecutionStage::TurnStart);
    assert_eq!(
        session.finish_stage2().expect_err("not in Stage 2").code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        session
            .stage2_validation_view()
            .expect_err("not in Stage 2")
            .code,
        FowErrorCode::StageViolation
    );

    // Direct committed live execute_action transitions TurnStart -> LiveExecution.
    session
        .execute_action(&AllowAllValidator, &move_action, |world| {
            world
                .move_ground_unit(&slug("uk_infantry_1"), hex_id(1, 3), 2, false)
                .map_err(sim_error)?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("direct live move succeeds");
    assert_eq!(session.stage(), TurnExecutionStage::LiveExecution);
    assert_eq!(
        session
            .begin_stage2()
            .expect_err("cannot re-enter Stage 2")
            .code,
        FowErrorCode::StageViolation
    );

    // complete_turn resets stage back to TurnStart for USA.
    session
        .complete_turn(|world| {
            world
                .advance_turn(1, PlayableSide::Allies, slug("usa"))
                .map_err(sim_error)?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("complete_turn resets to TurnStart");
    assert_eq!(session.stage(), TurnExecutionStage::TurnStart);

    // Advance into LiveExecution BEFORE declaring victor so MatchEnded is verified ahead of
    // StageViolation on all five gated calls.
    let usa_entrench = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("usa_infantry_1"),
        },
    };
    session
        .execute_action(&AllowAllValidator, &usa_entrench, |world| {
            world
                .entrench_ground_unit(&slug("usa_infantry_1"), 1, true)
                .map_err(sim_error)?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("advance USA turn into LiveExecution");
    assert_eq!(session.stage(), TurnExecutionStage::LiveExecution);
    session
        .mutate_world(|world| {
            world.set_victor(PlayableSide::Allies).map_err(sim_error)?;
            Ok(((), Vec::new(), Vec::new()))
        })
        .expect("declare victor in LiveExecution");

    assert_eq!(
        session.begin_stage2().expect_err("match ended").code,
        FowErrorCode::MatchEnded
    );
    assert_eq!(
        session.finish_stage2().expect_err("match ended").code,
        FowErrorCode::MatchEnded
    );
    assert_eq!(
        session
            .stage2_validation_view()
            .expect_err("match ended")
            .code,
        FowErrorCode::MatchEnded
    );
    assert_eq!(
        session
            .complete_turn(|_| Ok((Vec::new(), Vec::new())))
            .expect_err("match ended")
            .code,
        FowErrorCode::MatchEnded
    );
    assert_eq!(
        session
            .mutate_world(|_| Ok(((), Vec::new(), Vec::new())))
            .expect_err("match ended")
            .code,
        FowErrorCode::MatchEnded
    );
}

/// Verifies Stage 2 freezes active-side map views (`active_fow_view`, `fow_view`,
/// `theater_fow_slice`, `render_slice`) and rejects non-active reads/logs and all non-action
/// mutators with `StageViolation` (`INV-3 / G-3`).
#[test]
fn stage2_freezes_active_views_and_rejects_non_active_reads_and_mutators() {
    let mut session = FowSession::new(baseline_world(204));
    let allies: SideId = slug("allies");
    let axis: SideId = slug("axis");
    let full_viewport = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 7,
        max_y: 4,
    };

    session.begin_stage2().expect("enter Stage 2");
    assert_eq!(session.stage(), TurnExecutionStage::Stage2Strategic);

    let frozen_fow = session.active_fow_view().expect("frozen active").clone();
    let frozen_theater = session
        .theater_fow_slice(&allies, &slug("uk"), &slug("uk_theater_west"), None)
        .expect("frozen theater");
    let frozen_render = session
        .render_slice(&allies, full_viewport)
        .expect("frozen render");

    assert_eq!(
        session.fow_view(&axis).expect_err("stage2").code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        session
            .theater_fow_slice(&axis, &slug("germany"), &slug("germany_theater_west"), None)
            .expect_err("stage2")
            .code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        session
            .render_slice(&axis, full_viewport)
            .expect_err("stage2")
            .code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        session.turn_event_log(&axis).expect_err("stage2").code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        session.combat_reports(&axis).expect_err("stage2").code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        session
            .mutate_world(|_| Ok(((), Vec::new(), Vec::new())))
            .expect_err("stage2")
            .code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        session
            .apply_recon_sweep(&allies, &[hex_id(7, 2)])
            .expect_err("stage2")
            .code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        session
            .apply_recon_sweep_radius(&allies, hex_id(7, 2), 1)
            .expect_err("stage2")
            .code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        session
            .clear_side_transient_reveals(&allies)
            .expect_err("stage2")
            .code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        session
            .complete_turn(|_| Ok((Vec::new(), Vec::new())))
            .expect_err("stage2")
            .code,
        FowErrorCode::StageViolation
    );

    let stage2_action = TurnAction::Economy {
        action: EconomyAction::InvestResearch {
            tech_track_id: slug("armor"),
            ic_spend: SafeI64::new(5).expect("safe"),
        },
    };
    let result = session
        .execute_action(&AllowAllValidator, &stage2_action, |world| {
            let deployed_unit_id = world.allocate_unit_id().map_err(sim_error)?;
            world
                .spawn_ground_unit(
                    deployed_unit_id,
                    GroundUnitState {
                        unit_type_id: slug("armor_div"),
                        owner_nation: major_nation("uk"),
                        command_node_id: slug("uk_theater_west"),
                        location: GroundUnitLocation::LandHex { hex: hex_id(6, 2) },
                        strength_bps: 10_000,
                        veterancy: VeterancyXp::ZERO,
                        entrenchment: 0,
                        movement_points_remaining: 4,
                        has_acted: false,
                        refit_tier: 0,
                    },
                )
                .map_err(sim_error)?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("Stage 2 action succeeds");
    assert!(!result.visibility_expanded);
    assert_eq!(
        session.active_fow_view().expect("frozen active"),
        &frozen_fow
    );
    assert_eq!(session.fow_view(&allies).expect("frozen fow"), frozen_fow);
    assert_eq!(
        session
            .theater_fow_slice(&allies, &slug("uk"), &slug("uk_theater_west"), None)
            .expect("frozen theater"),
        frozen_theater
    );
    assert_eq!(
        session
            .render_slice(&allies, full_viewport)
            .expect("frozen render"),
        frozen_render
    );
}

/// Verifies `Stage2ValidationView` syncs continuing, entering, and exiting own-active hexes
/// (visible exiting, unseen exiting to enemy with dynamic redaction, unseen exiting to `None`
/// sparsely elided), exposes `live_victor`/`DiplomaticStatusView`, and invalidates caches on
/// `finish_stage2()` (`INV-3 / G-3`).
#[test]
fn stage2_validation_view_syncs_continuing_entering_and_exiting_hexes_and_refreshes_on_finish() {
    let mut session = FowSession::new(baseline_world(205));
    session.begin_stage2().expect("enter Stage 2");

    let initial_stage2 = session.stage2_validation_view().expect("Stage 2 view");
    assert_eq!(initial_stage2.live_victor(), None);
    assert!(
        initial_stage2
            .nation_diplomatic_status(&major_nation("uk"))
            .expect("UK diplomatic status")
            .belligerent
    );

    let stage2_action = TurnAction::Economy {
        action: EconomyAction::InvestResearch {
            tech_track_id: slug("armor"),
            ic_spend: SafeI64::new(5).expect("safe"),
        },
    };
    let mut spawned_unit_id = None;
    session
        .execute_action(&AllowAllValidator, &stage2_action, |world| {
            let mut economy = world.economy().stockpiles["uk"].clone();
            economy.available_ic = 42;
            world
                .set_power_economy(&slug("uk"), economy)
                .map_err(sim_error)?;
            world
                .set_hex_supply_level(hex_id(1, 1), 99)
                .map_err(sim_error)?;
            for entering_hex in [hex_id(6, 4), hex_id(7, 4)] {
                world
                    .set_hex_owner(entering_hex, Some(major_nation("uk")))
                    .map_err(sim_error)?;
                world
                    .set_hex_supply_level(entering_hex, 55)
                    .map_err(sim_error)?;
                world
                    .set_hex_infra_damage(entering_hex, 11)
                    .map_err(sim_error)?;
            }
            world.set_hex_owner(hex_id(0, 3), None).map_err(sim_error)?;
            let unit_id = world.allocate_unit_id().map_err(sim_error)?;
            world
                .spawn_ground_unit(
                    unit_id.clone(),
                    GroundUnitState {
                        unit_type_id: slug("armor_div"),
                        owner_nation: major_nation("uk"),
                        command_node_id: slug("uk_theater_west"),
                        location: GroundUnitLocation::LandHex { hex: hex_id(6, 2) },
                        strength_bps: 10_000,
                        veterancy: VeterancyXp::ZERO,
                        entrenchment: 0,
                        movement_points_remaining: 4,
                        has_acted: false,
                        refit_tier: 0,
                    },
                )
                .map_err(sim_error)?;
            spawned_unit_id = Some(unit_id);
            Ok((Vec::new(), Vec::new()))
        })
        .expect("Stage 2 action 1 succeeds");
    let deployed_unit_id = spawned_unit_id.expect("spawned unit id captured");

    let stage2_view = session
        .stage2_validation_view()
        .expect("stage2 validation view")
        .as_fow_view();
    assert_eq!(stage2_view.economy.stockpiles["uk"].available_ic.get(), 42);
    assert!(
        stage2_view
            .friendly_ground_units
            .contains_key(&deployed_unit_id)
    );
    assert_eq!(
        stage2_view
            .hex_view(hex_id(1, 1))
            .expect("continuing")
            .supply_level,
        Some(99)
    );
    for entering_hex in [hex_id(6, 4), hex_id(7, 4)] {
        let hex_entry = stage2_view
            .hex_view(entering_hex)
            .expect("entering own hex inserted into Stage2ValidationView");
        assert_eq!(hex_entry.owner, Some(major_nation("uk")));
        assert_eq!(hex_entry.supply_level, Some(55));
        assert_eq!(hex_entry.infra_damage, Some(11));
        assert_eq!(hex_entry.visibility, HexVisibility::Unseen);
    }
    let visible_exiting_hex = stage2_view
        .hex_view(hex_id(0, 3))
        .expect("persistently visible exiting hex (0, 3) stays present");
    assert_eq!(visible_exiting_hex.owner, None);
    assert_eq!(visible_exiting_hex.supply_level, None);
    assert_eq!(visible_exiting_hex.visibility, HexVisibility::Persistent);
    assert!(
        !stage2_view
            .spotted_ground_units
            .contains_key("germany_reserve_1")
    );
    assert!(
        stage2_view
            .hexes
            .windows(2)
            .all(|pair| pair[0].hex_id < pair[1].hex_id)
    );

    // Stage 2 Action 2: exit Unseen (6, 4) to Germany (redacted dynamic fields) and (7, 4) to None (elided).
    session
        .execute_action(&AllowAllValidator, &stage2_action, |world| {
            world
                .set_hex_owner(hex_id(6, 4), Some(major_nation("germany")))
                .map_err(sim_error)?;
            world.set_hex_owner(hex_id(7, 4), None).map_err(sim_error)?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("Stage 2 action 2 succeeds");

    let after_exit_view = session
        .stage2_validation_view()
        .expect("updated stage2 view")
        .as_fow_view();
    let unseen_enemy_exiting = after_exit_view
        .hex_view(hex_id(6, 4))
        .expect("unseen hex transferred to enemy remains sparsely present for owner");
    assert_eq!(unseen_enemy_exiting.owner, Some(major_nation("germany")));
    assert_eq!(unseen_enemy_exiting.visibility, HexVisibility::Unseen);
    assert_eq!(unseen_enemy_exiting.supply_level, None);
    assert_eq!(unseen_enemy_exiting.infra_damage, None);
    assert!(
        after_exit_view.hex_view(hex_id(7, 4)).is_none(),
        "unseen hex transferred to None must be sparsely elided"
    );

    // Prime active_fow_view and validate_action before finish_stage2, then verify cache invalidation.
    let frozen_revision = session
        .active_fow_view()
        .expect("prime frozen")
        .state_revision;
    session
        .validate_action(
            &ParityValidator(|view| {
                assert!(!view.is_hex_visible(hex_id(7, 2)));
            }),
            &stage2_action,
        )
        .expect("prime Stage 2 validate_action");

    let post_stage2 = session.finish_stage2().expect("finish_stage2 succeeds");
    assert_eq!(session.stage(), TurnExecutionStage::LiveExecution);
    assert!(post_stage2.state_revision > frozen_revision);
    assert!(post_stage2.is_hex_visible(hex_id(7, 2)));
    assert!(
        post_stage2
            .spotted_ground_units
            .contains_key("germany_reserve_1")
    );
    assert_eq!(
        session
            .active_fow_view()
            .expect("post-Stage 2 active cache"),
        &post_stage2
    );
    let entrench_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    session
        .validate_action(
            &ParityValidator(|view| {
                assert!(view.is_hex_visible(hex_id(7, 2)));
                assert!(
                    view.spotted_ground_unit(&slug("germany_reserve_1"))
                        .is_some()
                );
            }),
            &entrench_action,
        )
        .expect("live validate_action sees refreshed post-Stage 2 visibility");
}

/// Verifies a Stage 2 action declaring victory drops Stage 2 state, auto-exits to `LiveExecution`,
/// returns `MatchEnded` on `stage2_validation_view()`, unlocks non-active/observer views, and
/// invalidates cached views (`INV-3 / G-3`).
#[test]
fn stage2_victory_auto_exits_to_live_execution_and_unlocks_post_victory_views() {
    let mut victory_session = FowSession::new(baseline_world(206));
    victory_session.begin_stage2().expect("enter Stage 2");
    let before_revision = victory_session
        .active_fow_view()
        .expect("prime active_fow_view")
        .state_revision;
    let declare_action = TurnAction::Campaign {
        action: CampaignAction::DeclareWar {
            target: major_nation("germany"),
        },
    };
    victory_session
        .validate_action(&AllowAllValidator, &declare_action)
        .expect("prime Stage 2 validate_action");

    victory_session
        .execute_action(&AllowAllValidator, &declare_action, |world| {
            world.set_victor(PlayableSide::Allies).map_err(sim_error)?;
            Ok((
                vec![AnnotatedDomainEvent {
                    event: DomainEvent::VictoryTriggered {
                        winner: PlayableSide::Allies,
                    },
                    attribution: EventAttribution {
                        former_facility_owner_side: None,
                        moving_entity_side: None,
                        contacted_entity_side: None,
                    },
                }],
                Vec::new(),
            ))
        })
        .expect("Stage 2 victory action succeeds");

    assert_eq!(victory_session.stage(), TurnExecutionStage::LiveExecution);
    assert_eq!(victory_session.victor(), Some(PlayableSide::Allies));
    assert_eq!(
        victory_session
            .stage2_validation_view()
            .expect_err("victory reports MatchEnded ahead of StageViolation")
            .code,
        FowErrorCode::MatchEnded
    );
    assert!(
        victory_session.fow_view(&slug("axis")).is_ok(),
        "Stage 2 non-active side lock must tear down after victory auto-exit"
    );
    assert!(victory_session.observer_view().is_ok());

    let post_victory_fow = victory_session
        .active_fow_view()
        .expect("refreshed post-victory active_fow_view");
    assert_eq!(post_victory_fow.victor, Some(PlayableSide::Allies));
    assert!(post_victory_fow.state_revision > before_revision);
    assert_eq!(
        victory_session
            .validate_action(&AllowAllValidator, &declare_action)
            .expect_err("post-victory validate_action returns MatchEnded")
            .code(),
        ValidationErrorCode::MatchEnded
    );
}

/// Verifies live Stage 3 forward-only `visibility_expanded` across isolated quiet, enemy-only
/// event, active-side event, active-side combat report, newly spotted enemy on an already-visible
/// hex, and new hex reveal actions (`INV-3 / G-3`).
#[test]
fn live_stage3_visibility_expanded_tracks_reveals_newly_spotted_enemies_and_active_outputs() {
    let mut session = FowSession::new(baseline_world(207));
    let allies: SideId = slug("allies");
    let axis: SideId = slug("axis");
    let entrench_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };

    // 1. Quiet action -> false.
    let quiet_result = session
        .execute_action(&AllowAllValidator, &entrench_action, |world| {
            world
                .entrench_ground_unit(&slug("uk_infantry_1"), 1, true)
                .map_err(sim_error)?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("quiet action");
    assert!(!quiet_result.visibility_expanded);

    // 2. Enemy-only event (filtered out for Allies) -> false.
    let enemy_only_event = AnnotatedDomainEvent {
        event: DomainEvent::NonCombatSeaContact {
            task_force_id: slug("germany_task_force_1"),
            halted_hex: HexCoord::new(3, 0),
            neutral_hex: HexCoord::new(2, 0),
        },
        attribution: EventAttribution {
            former_facility_owner_side: None,
            moving_entity_side: Some(axis.clone()),
            contacted_entity_side: None,
        },
    };
    let enemy_event_result = session
        .execute_action(&AllowAllValidator, &entrench_action, move |_| {
            Ok((vec![enemy_only_event], Vec::new()))
        })
        .expect("enemy-only event action");
    assert!(enemy_event_result.events.is_empty());
    assert!(!enemy_event_result.visibility_expanded);

    // 3. Active-side event -> true.
    let active_event = AnnotatedDomainEvent {
        event: DomainEvent::ZocContact {
            moving_unit_id: slug("uk_infantry_1"),
            halted_hex: HexCoord::new(1, 1),
            contact_hexes: vec![HexCoord::new(4, 1)],
        },
        attribution: EventAttribution {
            former_facility_owner_side: None,
            moving_entity_side: Some(allies.clone()),
            contacted_entity_side: None,
        },
    };
    let active_event_result = session
        .execute_action(&AllowAllValidator, &entrench_action, move |_| {
            Ok((vec![active_event], Vec::new()))
        })
        .expect("active-side event action");
    assert_eq!(active_event_result.events.len(), 1);
    assert!(active_event_result.visibility_expanded);

    // 4. Active-side combat report -> true.
    let active_report = RawCombatReport {
        turn: 1,
        domain: CombatDomain::Naval,
        hex: HexCoord::new(3, 0),
        attacker_side: allies.clone(),
        defender_side: axis,
        attacker_nations: BTreeSet::from([major_nation("uk")]),
        defender_nations: BTreeSet::from([major_nation("germany")]),
        attacker_participants: Vec::new(),
        defender_participants: Vec::new(),
        attacker_losses_bps: 50,
        defender_losses_bps: 50,
        attacker_destroyed: Vec::new(),
        defender_destroyed: Vec::new(),
        hex_captured: false,
        cas_applied: false,
        shore_bombardment_applied: false,
        own_combat_support_summary: None,
        infra_damage_delta: 0,
    };
    let report_result = session
        .execute_action(&AllowAllValidator, &entrench_action, move |_| {
            Ok((Vec::new(), vec![active_report]))
        })
        .expect("active-side combat report action");
    assert_eq!(report_result.combat_reports.len(), 1);
    assert!(report_result.visibility_expanded);

    // 5. Newly spotted enemy moving onto an ALREADY-visible hex (zero mask change, zero events) -> true.
    let mut spotted_session = FowSession::new(baseline_world(208));
    spotted_session
        .apply_recon_sweep(&allies, &[hex_id(5, 3)])
        .expect("pre-reveal unoccupied (5, 3)");
    let spotted_result = spotted_session
        .execute_action(&AllowAllValidator, &entrench_action, |world| {
            world
                .move_ground_unit(&slug("germany_reserve_1"), hex_id(5, 3), 2, false)
                .map_err(sim_error)?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("newly spotted enemy on already-visible hex");
    assert!(spotted_result.visibility_expanded);

    // 6. New hex reveal via unit move into unseen territory -> true.
    let scout_move = TurnAction::Ground {
        action: GroundAction::MoveUnit {
            unit_id: slug("uk_infantry_1"),
            path: vec![HexCoord::new(6, 2)],
        },
    };
    let reveal_result = session
        .execute_action(&AllowAllValidator, &scout_move, |world| {
            world
                .move_ground_unit(&slug("uk_infantry_1"), hex_id(6, 2), 1, false)
                .map_err(sim_error)?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("scouting live move");
    assert!(reveal_result.visibility_expanded);
}

/// Regression test (`CODE-007`): verifies `ValidationView::from_live` (via `FowSession::validate_action`)
/// matches `ValidationView::from_fow_view` across enemy/neutral private-field redactions, non-own
/// `convoy_interdiction_bps`, unseen/spotted/unowned/OOB `hex_view`, embarked enemy and cross-side
/// entity redactions/counts, and negative `is_hex_in_spotted_enemy_zoc` controls (`INV-2`, `INV-3`).
#[test]
fn validation_view_live_and_fow_view_match_across_redaction_and_negative_paths() {
    /// Closure-backed validator executing redaction parity checks against live `ValidationView`.
    struct RedactionParityValidator<F: Fn(&ValidationView<'_>)>(F);

    impl<F: Fn(&ValidationView<'_>)> DomainActionValidator for RedactionParityValidator<F> {
        fn validate(
            &self,
            view: &ValidationView<'_>,
            _scenario: &StaticScenario,
            _action: &TurnAction,
        ) -> Result<(), ValidationError> {
            (self.0)(view);
            Ok(())
        }
    }

    let mut allies_world = baseline_world(209);
    let allies: SideId = slug("allies");
    let axis: SideId = slug("axis");
    allies_world
        .set_hex_supply_level(hex_id(7, 0), 75)
        .expect("seed unseen Berlin supply");
    allies_world
        .set_hex_infra_damage(hex_id(7, 0), 11)
        .expect("seed unseen Berlin infra damage");
    allies_world
        .set_hex_supply_level(hex_id(4, 1), 65)
        .expect("seed spotted enemy front supply");
    allies_world
        .set_hex_infra_damage(hex_id(4, 1), 8)
        .expect("seed spotted enemy front infra damage");
    let embarked_enemy_id = allies_world
        .allocate_unit_id()
        .expect("allocate German unit to embark");
    allies_world
        .spawn_ground_unit(
            embarked_enemy_id.clone(),
            GroundUnitState {
                unit_type_id: slug("infantry_div"),
                owner_nation: major_nation("germany"),
                command_node_id: slug("germany_theater_west"),
                location: GroundUnitLocation::LandHex { hex: hex_id(5, 3) },
                strength_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: 3,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn extra German unit at (5, 3)");
    allies_world
        .embark_ground_unit(&embarked_enemy_id, &slug("germany_task_force_1"))
        .expect("embark extra German unit aboard spotted task force");
    apply_recon_sweep(&mut allies_world, &allies, &[hex_id(4, 1)])
        .expect("spot Germany front hex (4, 1)");

    let mut allies_tracker = FowTracker::new(allies_world.static_scenario().bundle_hash());
    let allies_fow = allies_tracker
        .project_fow_view(&allies_world, &allies)
        .expect("project Allies FowView");
    let scenario = allies_world.static_scenario().clone();

    let assert_allies_redactions = |view: &ValidationView<'_>| {
        // Enemy major power & neutral minor private-field redactions.
        let enemy_power = view
            .major_power_view(&slug("germany"))
            .expect("Germany public view exists");
        assert_eq!(enemy_power.morale_bps, None);
        assert_eq!(enemy_power.mobilization_bps, None);
        assert_eq!(
            Some(enemy_power),
            allies_fow.diplomacy.major_powers.get("germany").cloned()
        );
        let neutral_minor = view
            .minor_nation_view(&slug("norway"))
            .expect("Norway public view exists");
        assert_eq!(neutral_minor.morale_bps, None);
        assert_eq!(neutral_minor.mobilization_bps, None);
        assert_eq!(neutral_minor.default_command_node_id, None);
        assert_eq!(
            Some(neutral_minor),
            allies_fow.diplomacy.minor_nations.get("norway").cloned()
        );

        // hex_view across unseen enemy (7, 0), unseen unowned (7, 4), spotted enemy (4, 1), and OOB.
        let unseen_enemy_hex = view
            .hex_view(hex_id(7, 0))
            .expect("unseen owned Berlin retains public owner");
        assert_eq!(unseen_enemy_hex.visibility, HexVisibility::Unseen);
        assert_eq!(unseen_enemy_hex.owner, Some(major_nation("germany")));
        assert_eq!(unseen_enemy_hex.supply_level, None);
        assert_eq!(unseen_enemy_hex.infra_damage, None);
        assert_eq!(unseen_enemy_hex.fort_level, None);
        assert_eq!(
            Some(unseen_enemy_hex),
            allies_fow.hex_view(hex_id(7, 0)).cloned()
        );
        assert_eq!(view.hex_view(hex_id(7, 4)), None);
        assert_eq!(allies_fow.hex_view(hex_id(7, 4)), None);

        let spotted_enemy_hex = view
            .hex_view(hex_id(4, 1))
            .expect("spotted enemy front hex present");
        assert_eq!(spotted_enemy_hex.visibility, HexVisibility::Transient);
        assert_eq!(spotted_enemy_hex.supply_level, None);
        assert_eq!(spotted_enemy_hex.infra_damage, Some(8));
        assert_eq!(
            Some(spotted_enemy_hex),
            allies_fow.hex_view(hex_id(4, 1)).cloned()
        );
        assert_eq!(view.hex_view(HexId(9_999)), None);

        // Embarked enemy redaction, cross-side lookups, and enemy/OOB counts.
        assert_eq!(view.spotted_ground_unit(&embarked_enemy_id), None);
        assert_eq!(view.friendly_ground_unit_at(hex_id(4, 1)), None);
        assert_eq!(view.spotted_ground_unit_at(hex_id(1, 1)), None);
        assert_eq!(view.friendly_port_ship_count(hex_id(4, 0)), 0);
        assert_eq!(view.friendly_port_ship_count(HexId(9_999)), 0);
        assert_eq!(view.friendly_air_wing_count(hex_id(7, 0)), 0);
        assert_eq!(view.friendly_air_wing_count(HexId(9_999)), 0);

        // Negative ZOC controls: unspotted enemy neighbor (6, 2) and non-belligerent USA at (5, 1).
        assert_eq!(
            view.is_hex_in_spotted_enemy_zoc(&scenario, hex_id(6, 2), &slug("uk")),
            Ok(false)
        );
        assert_eq!(
            view.is_hex_in_spotted_enemy_zoc(&scenario, hex_id(5, 1), &slug("usa")),
            Ok(false)
        );
    };

    assert_allies_redactions(&ValidationView::from_fow_view(&allies_fow));
    let allies_session = FowSession::new(allies_world);
    let probe_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    allies_session
        .validate_action(
            &RedactionParityValidator(assert_allies_redactions),
            &probe_action,
        )
        .expect("live ValidationView matches FowView across Allies redactions");

    // Non-own convoy_interdiction_bps returns None for Axis querying Allies' atlantic_lend_lease.
    let mut axis_world = baseline_world(210);
    axis_world
        .set_convoy_interdiction_bps(&slug("atlantic_lend_lease"), 1_500)
        .expect("seed Allies convoy interdiction");
    axis_world
        .advance_turn(1, PlayableSide::Axis, slug("germany"))
        .expect("switch active turn to Axis Germany");
    let mut axis_tracker = FowTracker::new(axis_world.static_scenario().bundle_hash());
    let axis_fow = axis_tracker
        .project_fow_view(&axis_world, &axis)
        .expect("project Axis FowView");

    let assert_axis_convoy_redaction = |view: &ValidationView<'_>| {
        assert_eq!(
            view.convoy_interdiction_bps(&slug("atlantic_lend_lease")),
            None
        );
        assert_eq!(
            axis_fow
                .economy
                .convoy_interdiction_bps
                .get("atlantic_lend_lease"),
            None
        );
    };
    assert_axis_convoy_redaction(&ValidationView::from_fow_view(&axis_fow));
    let axis_session = FowSession::new(axis_world);
    let axis_probe = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("germany_armor_1"),
        },
    };
    axis_session
        .validate_action(
            &RedactionParityValidator(assert_axis_convoy_redaction),
            &axis_probe,
        )
        .expect("live Axis ValidationView redacts Allies convoy_interdiction_bps");
}
