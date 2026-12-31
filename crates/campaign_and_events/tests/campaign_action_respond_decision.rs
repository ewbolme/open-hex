//! Integration tests for `CampaignAction::RespondDecision` covering multi-option non-default
//! selection, already-answered and un-triggered rejection parity, `CINV-2` enemy-prompt masking
//! without error-message oracles, `next_entity_seq` headroom atomicity, and runtime-removed
//! `FieldHq` `SpawnUnit` fallback (`G-2`, `G-4`, `INV-2`, `INV-3`, `INV-4`, `INV-6`).

mod common;

use campaign_and_events::{CampaignErrorCode, execute_campaign_action};
use common::{
    assert_campaign_action_accepted_and_execute, assert_campaign_action_rejected_atomically,
    assert_validation_rejected_across_views, campaign_sandbox_bundle, live_entity_count,
    major_nation, make_decision_event, make_multi_option_decision_event, slug,
    with_checkpoint_override, world_with_uk_active,
};
use fog_of_war::ValidationErrorCode;
use scenario_schema::{DeclarativeEventDef, EventEffect, MobilizationUnitDef};
use sim_core::{
    CampaignAction, CommandableEntityRef, ConditionExpr, DomainEvent, HexCoord, PlayableSide,
};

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

/// Verifies `RespondDecision` applies the selected non-default option (`opt_alpha`, not
/// `default_option_id = opt_beta`), clears `pending_decisions`, and rejects re-answering the same
/// event with `RuleViolation` / `PreconditionFailed` (`G-2`, `G-4`, `INV-3`).
#[test]
fn respond_decision_selects_non_default_option_and_rejects_reanswering() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_uk_choice"),
        make_multi_option_decision_event(
            "uk",
            "opt_beta",
            vec![
                (
                    "opt_alpha",
                    vec![EventEffect::SetDecisionFlag {
                        flag: "alpha_chosen".to_owned(),
                        value: true,
                    }],
                ),
                (
                    "opt_beta",
                    vec![EventEffect::SetDecisionFlag {
                        flag: "beta_default".to_owned(),
                        value: true,
                    }],
                ),
            ],
            99,
        ),
    );
    let mut world = world_with_uk_active(bundle, 310);
    world
        .set_pending_decision(slug("ev_uk_choice"), slug("uk"))
        .expect("register ev_uk_choice");

    let choose_alpha = CampaignAction::RespondDecision {
        event_id: slug("ev_uk_choice"),
        option_id: slug("opt_alpha"),
    };
    let outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &choose_alpha,
        "UK selects non-default opt_alpha",
    );
    assert_eq!(outcome.ic_spent, 0);
    assert!(
        !world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_uk_choice")
    );
    assert_eq!(
        world.diplomacy_weather().decision_flags.get("alpha_chosen"),
        Some(&true)
    );
    assert!(
        !world
            .diplomacy_weather()
            .decision_flags
            .contains_key("beta_default"),
        "default option effects must not run when non-default option is selected"
    );

    // Re-answering the already-cleared event fails closed with RuleViolation / PreconditionFailed.
    assert_campaign_action_rejected_atomically(
        &mut world,
        &choose_alpha,
        ValidationErrorCode::RuleViolation,
        CampaignErrorCode::PreconditionFailed,
        "re-answering cleared UK decision must fail with RuleViolation",
    );
}

/// Verifies `RespondDecision` rejects un-triggered own (`uk`) and un-triggered same-side (`usa`)
/// events with `RuleViolation` (never `NotOwnedByActivePower`) and bit-identical `CampaignError`
/// (`G-2`, `INV-2`, `INV-3`).
#[test]
fn respond_decision_rejects_untriggered_own_and_same_side_events_with_rule_violation() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_uk_untriggered"),
        make_decision_event("uk", "opt_uk", Vec::new()),
    );
    bundle.events.events.insert(
        slug("ev_usa_untriggered"),
        make_decision_event("usa", "opt_usa", Vec::new()),
    );
    let mut world = world_with_uk_active(bundle, 311);
    let hash_before = world.compute_hash();

    let uk_untriggered = CampaignAction::RespondDecision {
        event_id: slug("ev_uk_untriggered"),
        option_id: slug("opt_uk"),
    };
    let usa_untriggered = CampaignAction::RespondDecision {
        event_id: slug("ev_usa_untriggered"),
        option_id: slug("opt_usa"),
    };

    assert_validation_rejected_across_views(
        &world,
        &uk_untriggered,
        ValidationErrorCode::RuleViolation,
        "untriggered own UK decision returns RuleViolation",
    );
    assert_validation_rejected_across_views(
        &world,
        &usa_untriggered,
        ValidationErrorCode::RuleViolation,
        "untriggered same-side USA decision returns RuleViolation, not NotOwnedByActivePower",
    );

    let uk_error = execute_campaign_action(&mut world, &uk_untriggered)
        .expect_err("untriggered UK decision fails execution");
    let usa_error = execute_campaign_action(&mut world, &usa_untriggered)
        .expect_err("untriggered USA decision fails execution");
    assert_eq!(uk_error.code, CampaignErrorCode::PreconditionFailed);
    assert_eq!(uk_error, usa_error);
    assert_eq!(world.compute_hash(), hash_before);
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

    let mut world = world_with_uk_active(bundle, 312);
    world
        .set_pending_decision(slug("ev_axis_pending"), slug("germany"))
        .expect("register Germany pending decision");

    let untriggered_action = CampaignAction::RespondDecision {
        event_id: slug("ev_axis_untriggered"),
        option_id: slug("opt_a"),
    };
    let enemy_pending_action = CampaignAction::RespondDecision {
        event_id: slug("ev_axis_pending"),
        option_id: slug("opt_b"),
    };

    assert_validation_rejected_across_views(
        &world,
        &untriggered_action,
        ValidationErrorCode::RuleViolation,
        "untriggered opposing event returns RuleViolation",
    );
    assert_validation_rejected_across_views(
        &world,
        &enemy_pending_action,
        ValidationErrorCode::RuleViolation,
        "actively pending opposing event is masked as RuleViolation",
    );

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
}

/// Verifies `RespondDecision` rejects unknown events, events lacking a `decision_prompt`, and
/// unknown options with 1:1 validator/executor parity (`G-2`, `INV-3`).
#[test]
fn respond_decision_rejects_invalid_event_prompt_and_option_targets() {
    let mut world = world_with_uk_active(bundle_with_uk_spawn_decision(), 313);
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
    let mut base_world = world_with_uk_active(bundle_with_uk_spawn_decision(), 314);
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
    let mut world = world_with_uk_active(bundle_with_uk_spawn_decision(), 315);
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
