//! Integration tests for `CampaignAction::InfluenceMinor` and `CampaignAction::RespondDecision`
//! covering validation/execution parity, signed alignment math, threshold joining, `CINV-2`
//! enemy-prompt masking without error-message oracles, and `next_entity_seq` headroom
//! (`G-2`, `G-3`, `INV-2`, `INV-3`, `INV-4`).

mod common;

use std::collections::BTreeMap;

use campaign_and_events::{
    CampaignErrorCode, INFLUENCE_BPS_PER_IC, MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS,
    execute_campaign_action,
};
use common::{
    assert_campaign_action_accepted_and_execute, assert_campaign_action_rejected_atomically,
    campaign_sandbox_bundle, campaign_sandbox_world, composite_with_campaign, live_entity_count,
    major_nation, minor_nation, safe_i64, set_power_available_ic, slug, with_checkpoint_override,
    world_with_active_power, world_with_uk_active,
};
use fog_of_war::{FowSession, ValidationErrorCode, validate_live_action, validate_stage2_action};
use scenario_schema::{
    DecisionOptionDef, DecisionSpec, DeclarativeEventDef, EventEffect, MobilizationUnitDef,
};
use sim_core::{
    CampaignAction, CommandableEntityRef, ConditionExpr, DomainEvent, HexCoord, InitialAlignment,
    MAX_JS_SAFE_INT, PlayableSide, TurnAction,
};

/// Builds a simple one-option [`DeclarativeEventDef`] decision prompt targeting `target_power_slug`.
fn make_decision_event(
    target_power_slug: &str,
    option_slug: &str,
    effects: Vec<EventEffect>,
) -> DeclarativeEventDef {
    DeclarativeEventDef {
        one_shot: true,
        condition: ConditionExpr::TurnAtLeast { turn: 1 },
        decision_prompt: Some(DecisionSpec {
            target_major_power: slug(target_power_slug),
            prompt_key: format!("prompt_{target_power_slug}"),
            default_option_id: slug(option_slug),
            options: BTreeMap::from([(
                slug(option_slug),
                DecisionOptionDef {
                    label_key: format!("label_{option_slug}"),
                    effects,
                },
            )]),
        }),
        effects: Vec::new(),
    }
}

/// Builds a sandbox bundle giving neutral `norway` one dormant ground division at `(0, 4)`.
fn bundle_with_norway_mobilization() -> sim_core::ScenarioBundle {
    let mut bundle = campaign_sandbox_bundle();
    bundle.oob.minor_mobilization_forces.insert(
        slug("norway"),
        vec![MobilizationUnitDef {
            unit_type_id: slug("infantry_div"),
            hex: HexCoord::new(0, 4),
        }],
    );
    bundle
}

/// Builds a sandbox bundle containing `ev_no_prompt` and `ev_spawn_and_win` targeting `uk`.
fn bundle_with_uk_spawn_decision() -> sim_core::ScenarioBundle {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_no_prompt"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: Vec::new(),
        },
    );
    bundle.events.events.insert(
        slug("ev_spawn_and_win"),
        make_decision_event(
            "uk",
            "opt_launch",
            vec![
                EventEffect::SpawnUnit {
                    unit: MobilizationUnitDef {
                        unit_type_id: slug("infantry_div"),
                        hex: HexCoord::new(1, 0),
                    },
                    owner_nation: major_nation("uk"),
                    command_node_id: Some(slug("uk_hq_west")),
                },
                EventEffect::TriggerVictory {
                    winner: PlayableSide::Allies,
                },
                EventEffect::SetDecisionFlag {
                    flag: "must_not_run_after_victory".to_owned(),
                    value: true,
                },
            ],
        ),
    );
    bundle
}

/// Verifies `InfluenceMinor` rejections across unknown, aligned, spawnable, capitulated,
/// non-positive IC, and insufficient IC inputs maintain 1:1 parity and zero mutation (`G-2`, `INV-3`).
#[test]
fn influence_minor_rejections_preserve_validator_executor_parity_and_world_hash() {
    let mut world = campaign_sandbox_world(301);
    set_power_available_ic(&mut world, "uk", 20);

    let cases = [
        (
            "unknown minor nation",
            "unknown_minor",
            5,
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "already aligned minor (Canada)",
            "canada",
            5,
            ValidationErrorCode::RuleViolation,
        ),
        (
            "spawnable_midgame minor (Poland)",
            "poland",
            5,
            ValidationErrorCode::RuleViolation,
        ),
        (
            "zero IC spend rejected",
            "norway",
            0,
            ValidationErrorCode::RuleViolation,
        ),
        (
            "negative IC spend rejected",
            "norway",
            -10,
            ValidationErrorCode::RuleViolation,
        ),
        (
            "IC spend exceeding available_ic rejected",
            "norway",
            21,
            ValidationErrorCode::InsufficientResources,
        ),
    ];

    for (label, minor_slug, ic_amount, expected_validation) in cases {
        assert_campaign_action_rejected_atomically(
            &mut world,
            &CampaignAction::InfluenceMinor {
                minor_nation_id: slug(minor_slug),
                ic_spend: safe_i64(ic_amount),
            },
            expected_validation,
            CampaignErrorCode::PreconditionFailed,
            label,
        );
    }

    world
        .capitulate_nation(&minor_nation("norway"))
        .expect("capitulate Norway");
    assert_campaign_action_rejected_atomically(
        &mut world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(5),
        },
        ValidationErrorCode::RuleViolation,
        CampaignErrorCode::PreconditionFailed,
        "capitulated unaligned minor rejected",
    );
}

/// Verifies `InfluenceMinor` shifts alignment by `INFLUENCE_BPS_PER_IC`, normalizes exact `0` to
/// `None`, crosses sides cleanly, and preserves unrelated stockpile fields (`G-2`, `G-3`, `INV-1`).
#[test]
fn influence_minor_shifts_alignment_normalizes_zero_and_preserves_unrelated_economy() {
    let mut world = campaign_sandbox_world(302);
    set_power_available_ic(&mut world, "uk", 100);
    set_power_available_ic(&mut world, "germany", 100);

    let uk_stockpile_before = world.economy().stockpiles["uk"].clone();
    let allies_outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(10),
        },
        "UK shifts Norway +500 bps toward Allies",
    );
    assert_eq!(allies_outcome.ic_spent, 10);
    assert!(allies_outcome.events.is_empty());
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].alignment,
        Some(InitialAlignment {
            side: PlayableSide::Allies,
            bps: 2_500 + 10 * INFLUENCE_BPS_PER_IC,
        })
    );
    let uk_stockpile_after = &world.economy().stockpiles["uk"];
    assert_eq!(uk_stockpile_after.available_ic, 90);
    assert_eq!(uk_stockpile_after.materials, uk_stockpile_before.materials);
    assert_eq!(uk_stockpile_after.fuel, uk_stockpile_before.fuel);
    assert_eq!(uk_stockpile_after.manpower, uk_stockpile_before.manpower);
    assert_eq!(
        uk_stockpile_after.last_ic_headroom_bps,
        uk_stockpile_before.last_ic_headroom_bps
    );

    // Switch to Axis Germany: 60 IC = -3_000 bps brings Allies 3_000 to exact 0 -> None.
    world
        .advance_turn(1, PlayableSide::Axis, slug("germany"))
        .expect("activate Germany");
    let zero_outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(60),
        },
        "Germany neutralizes Norway alignment to exact zero",
    );
    assert_eq!(zero_outcome.ic_spent, 60);
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].alignment,
        None
    );

    // 10 more IC by Germany shifts None -> Axis 500.
    let axis_outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(10),
        },
        "Germany shifts Norway from None to Axis 500",
    );
    assert_eq!(axis_outcome.ic_spent, 10);
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].alignment,
        Some(InitialAlignment {
            side: PlayableSide::Axis,
            bps: 500,
        })
    );
}

/// Verifies belligerent `InfluenceMinor` reaching `MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS` consumes
/// excess IC without refund (even at `MAX_JS_SAFE_INT`), aligns the minor, emits `MinorAligned`
/// and `WarEntered`, and mobilizes dormant forces (`G-2`, `G-3`, `INV-1`, `INV-4`).
#[test]
fn influence_minor_reaching_threshold_aligns_belligerent_minor_and_consumes_excess_ic() {
    assert_eq!(MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS, 10_000);
    let mut uk_world = world_with_uk_active(bundle_with_norway_mobilization(), 303);
    uk_world
        .set_minor_alignment(
            &slug("norway"),
            Some(InitialAlignment {
                side: PlayableSide::Axis,
                bps: 10_000,
            }),
        )
        .expect("seed Norway at Axis 10_000");
    set_power_available_ic(&mut uk_world, "uk", MAX_JS_SAFE_INT);

    let outcome = assert_campaign_action_accepted_and_execute(
        &mut uk_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(MAX_JS_SAFE_INT),
        },
        "UK swings Norway across full 20_000 bps range with MAX_JS_SAFE_INT spend",
    );
    assert_eq!(outcome.ic_spent, MAX_JS_SAFE_INT);
    assert_eq!(uk_world.economy().stockpiles["uk"].available_ic, 0);
    assert_eq!(
        outcome.events,
        vec![
            DomainEvent::MinorAligned {
                minor_nation_id: slug("norway"),
                controlling_major_power: slug("uk"),
                command_node_id: slug("minor_theater_norway"),
            },
            DomainEvent::WarEntered {
                nation: minor_nation("norway"),
                side_id: slug("allies"),
            },
        ]
    );
    assert!(
        uk_world
            .entities()
            .ground_units
            .values()
            .any(|unit| unit.owner_nation == minor_nation("norway"))
    );
}

/// Verifies pre-war `InfluenceMinor` reaching `MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS` aligns and
/// mobilizes the minor with `belligerent == false`, emitting `MinorAligned` without `WarEntered`
/// (`G-3`, `INV-4`).
#[test]
fn influence_minor_by_non_belligerent_power_aligns_without_emitting_war_entered() {
    let mut usa_world = world_with_active_power(
        bundle_with_norway_mobilization(),
        304,
        PlayableSide::Allies,
        "usa",
    );
    set_power_available_ic(&mut usa_world, "usa", 200);

    let outcome = assert_campaign_action_accepted_and_execute(
        &mut usa_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(150),
        },
        "pre-war USA aligns Norway at 10_000 bps without WarEntered",
    );
    assert_eq!(outcome.ic_spent, 150);
    assert_eq!(
        outcome.events,
        vec![DomainEvent::MinorAligned {
            minor_nation_id: slug("norway"),
            controlling_major_power: slug("usa"),
            command_node_id: slug("minor_theater_norway"),
        }]
    );
    assert!(!usa_world.diplomacy_weather().minor_nations["norway"].belligerent);
    assert!(
        usa_world
            .entities()
            .ground_units
            .values()
            .any(|unit| unit.owner_nation == minor_nation("norway"))
    );
}

/// Verifies `InfluenceMinor` bypasses the `next_entity_seq` headroom check below the join
/// threshold even at `u64::MAX`, and aborts atomically with `IntegerOverflow` upon reaching the
/// join threshold with dormant spawns (`G-2`, `INV-3`).
#[test]
fn influence_minor_headroom_check_runs_only_on_threshold_join_with_spawns() {
    let mut base_world = world_with_uk_active(bundle_with_norway_mobilization(), 305);
    set_power_available_ic(&mut base_world, "uk", 500);

    // Below threshold: bypasses headroom check even at next_entity_seq == u64::MAX.
    let mut sub_threshold_world = with_checkpoint_override(&base_world, |dynamic_state| {
        dynamic_state.turn_meta.next_entity_seq = u64::MAX;
    });
    let sub_outcome = assert_campaign_action_accepted_and_execute(
        &mut sub_threshold_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(10),
        },
        "sub-threshold InfluenceMinor bypasses next_entity_seq headroom check",
    );
    assert_eq!(sub_outcome.ic_spent, 10);

    // Reaching threshold (+7_500 bps via 150 IC) near u64::MAX aborts with zero IC deduction.
    let live_count = live_entity_count(&base_world);
    let mut tight_world = with_checkpoint_override(&base_world, |dynamic_state| {
        dynamic_state.turn_meta.next_entity_seq = u64::MAX - live_count - 1;
    });
    let hash_before = tight_world.compute_hash();
    let overflow_error = execute_campaign_action(
        &mut tight_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(150),
        },
    )
    .expect_err("threshold InfluenceMinor with spawns must abort near u64::MAX");
    assert_eq!(overflow_error.code, CampaignErrorCode::IntegerOverflow);
    assert_eq!(tight_world.compute_hash(), hash_before);
}

/// Verifies `ValidationView` masks opposing-side `pending_decisions` as `RuleViolation` and
/// `execute_campaign_action` returns bit-identical `CampaignError` (`code` and `message`) across
/// un-triggered vs. actively pending enemy events (`CINV-2`, `G-2`, `INV-2`).
#[test]
fn respond_decision_masks_enemy_prompts_without_cinv2_error_oracle() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_axis_untriggered"),
        make_decision_event(
            "germany",
            "opt_a",
            vec![EventEffect::SetDecisionFlag {
                flag: "axis_a".to_owned(),
                value: true,
            }],
        ),
    );
    bundle.events.events.insert(
        slug("ev_axis_pending"),
        make_decision_event(
            "germany",
            "opt_b",
            vec![EventEffect::SetDecisionFlag {
                flag: "axis_b".to_owned(),
                value: true,
            }],
        ),
    );
    bundle.events.events.insert(
        slug("ev_uk_pending"),
        make_decision_event(
            "uk",
            "opt_uk",
            vec![EventEffect::SetDecisionFlag {
                flag: "uk_decided".to_owned(),
                value: true,
            }],
        ),
    );

    let mut world = world_with_uk_active(bundle, 306);
    world
        .set_pending_decision(slug("ev_axis_pending"), slug("germany"))
        .expect("register Germany pending decision");
    world
        .set_pending_decision(slug("ev_uk_pending"), slug("uk"))
        .expect("register UK pending decision");

    let untriggered_action = CampaignAction::RespondDecision {
        event_id: slug("ev_axis_untriggered"),
        option_id: slug("opt_a"),
    };
    let enemy_pending_action = CampaignAction::RespondDecision {
        event_id: slug("ev_axis_pending"),
        option_id: slug("opt_b"),
    };

    let validator = composite_with_campaign();
    for (label, action) in [
        ("untriggered opposing event", &untriggered_action),
        ("actively pending opposing event", &enemy_pending_action),
    ] {
        let turn_action = TurnAction::Campaign {
            action: action.clone(),
        };
        let mut session = FowSession::new(world.clone());
        assert_eq!(
            session
                .validate_action(&validator, &turn_action)
                .expect_err(label)
                .code(),
            ValidationErrorCode::RuleViolation,
            "{label}"
        );
        let fow_view = session.fow_view(&slug("allies")).expect("allies view");
        assert_eq!(
            validate_live_action(&validator, &fow_view, world.static_scenario(), &turn_action)
                .expect_err(label)
                .code(),
            ValidationErrorCode::RuleViolation,
            "{label}"
        );
        session.begin_stage2().expect("enter Stage 2");
        assert_eq!(
            validate_stage2_action(
                &validator,
                session.stage2_validation_view().expect("Stage 2 view"),
                session.static_scenario(),
                &turn_action,
            )
            .expect_err(label)
            .code(),
            ValidationErrorCode::RuleViolation,
            "{label}"
        );
    }

    let hash_before = world.compute_hash();
    let untriggered_error = execute_campaign_action(&mut world, &untriggered_action)
        .expect_err("untriggered enemy prompt must fail");
    let enemy_pending_error = execute_campaign_action(&mut world, &enemy_pending_action)
        .expect_err("pending enemy prompt must fail");
    assert_eq!(
        untriggered_error.code,
        CampaignErrorCode::PreconditionFailed
    );
    assert_eq!(
        untriggered_error, enemy_pending_error,
        "execute_campaign_action must return bit-identical code and message across untriggered vs pending enemy decisions"
    );
    assert_eq!(world.compute_hash(), hash_before);

    let uk_outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::RespondDecision {
            event_id: slug("ev_uk_pending"),
            option_id: slug("opt_uk"),
        },
        "UK responds to its own pending decision",
    );
    assert_eq!(uk_outcome.ic_spent, 0);
    assert!(
        !world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_uk_pending")
    );
    assert_eq!(
        world.diplomacy_weather().decision_flags.get("uk_decided"),
        Some(&true)
    );
}

/// Verifies `RespondDecision` rejects unknown events, events lacking a `decision_prompt`, and
/// unknown options with 1:1 validator/executor parity (`G-2`, `INV-3`).
#[test]
fn respond_decision_rejects_invalid_event_prompt_and_option_targets() {
    let mut world = world_with_uk_active(bundle_with_uk_spawn_decision(), 307);
    world
        .set_pending_decision(slug("ev_spawn_and_win"), slug("uk"))
        .expect("register ev_spawn_and_win");

    for (label, event_slug, option_slug) in [
        ("unknown event_id", "unknown_event", "opt_launch"),
        (
            "event without decision_prompt",
            "ev_no_prompt",
            "opt_launch",
        ),
        ("unknown option_id", "ev_spawn_and_win", "unknown_option"),
    ] {
        assert_campaign_action_rejected_atomically(
            &mut world,
            &CampaignAction::RespondDecision {
                event_id: slug(event_slug),
                option_id: slug(option_slug),
            },
            ValidationErrorCode::InvalidTarget,
            CampaignErrorCode::PreconditionFailed,
            label,
        );
    }
}

/// Verifies `RespondDecision` aborts atomically with `IntegerOverflow` without clearing
/// `pending_decisions` when `option.effects` exceeds `next_entity_seq` headroom (`G-2`, `INV-3`).
#[test]
fn respond_decision_aborts_atomically_without_clearing_pending_on_headroom_overflow() {
    let mut base_world = world_with_uk_active(bundle_with_uk_spawn_decision(), 308);
    base_world
        .set_pending_decision(slug("ev_spawn_and_win"), slug("uk"))
        .expect("register ev_spawn_and_win");
    let live_count = live_entity_count(&base_world);
    let mut overflow_world = with_checkpoint_override(&base_world, |dynamic_state| {
        dynamic_state.turn_meta.next_entity_seq = u64::MAX - live_count - 1;
    });
    let hash_before = overflow_world.compute_hash();

    let overflow_error = execute_campaign_action(
        &mut overflow_world,
        &CampaignAction::RespondDecision {
            event_id: slug("ev_spawn_and_win"),
            option_id: slug("opt_launch"),
        },
    )
    .expect_err("RespondDecision spawning near u64::MAX must abort with IntegerOverflow");
    assert_eq!(overflow_error.code, CampaignErrorCode::IntegerOverflow);
    assert!(
        overflow_world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_spawn_and_win")
    );
    assert_eq!(overflow_world.compute_hash(), hash_before);
}

/// Verifies `RespondDecision` resolves a runtime-removed `FieldHq` via lowest
/// `TheaterBranchCommand`, sets `victor` on `TriggerVictory`, and halts trailing effects (`G-2`,
/// `G-4`, `INV-4`, `INV-6`).
#[test]
fn respond_decision_executes_effects_with_removed_field_hq_fallback_and_halts_on_victory() {
    let mut world = world_with_uk_active(bundle_with_uk_spawn_decision(), 309);
    world
        .set_pending_decision(slug("ev_spawn_and_win"), slug("uk"))
        .expect("register ev_spawn_and_win");
    world
        .reassign_command(
            CommandableEntityRef::GroundUnit {
                id: slug("uk_infantry_1"),
            },
            slug("uk_theater_west"),
        )
        .expect("detach uk_infantry_1 from uk_hq_west");
    world
        .remove_field_hq(&slug("uk_hq_west"))
        .expect("remove uk_hq_west at runtime");

    let outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::RespondDecision {
            event_id: slug("ev_spawn_and_win"),
            option_id: slug("opt_launch"),
        },
        "RespondDecision spawns with removed FieldHq fallback and halts after TriggerVictory",
    );
    assert_eq!(outcome.ic_spent, 0);
    assert_eq!(
        outcome.events,
        vec![DomainEvent::VictoryTriggered {
            winner: PlayableSide::Allies,
        }]
    );
    assert!(
        !world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_spawn_and_win")
    );
    assert_eq!(world.turn_meta().victor, Some(PlayableSide::Allies));
    assert!(
        !world
            .diplomacy_weather()
            .decision_flags
            .contains_key("must_not_run_after_victory")
    );
    let spawned_unit_id = world
        .ground_unit_at_coord(HexCoord::new(1, 0))
        .expect("spawned UK infantry at (1, 0)");
    assert_eq!(
        world.entities().ground_units[spawned_unit_id].command_node_id,
        slug("uk_theater_reserve")
    );
}
