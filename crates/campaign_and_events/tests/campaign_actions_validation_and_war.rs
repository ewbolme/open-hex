//! Integration tests for `CampaignActionValidator`, `ValidationErrorCode` precedence, direct
//! trait guards, `execute_campaign_action` parity, and `CampaignAction::DeclareWar` war-entry
//! propagation, neutral-minor alignment, theater-cap fallback, and `next_entity_seq` headroom
//! (`G-2`, `G-3`, `INV-2`, `INV-3`, `INV-4`).

mod common;

use std::collections::BTreeMap;

use campaign_and_events::{CampaignActionValidator, CampaignErrorCode, execute_campaign_action};
use common::{
    add_axis_italy, add_axis_minor_hungary, add_italy_minor_albania, add_usa_minor_philippines,
    assert_campaign_action_accepted_and_execute, assert_campaign_action_rejected_atomically,
    campaign_sandbox_bundle, campaign_sandbox_world, live_entity_count, major_nation, minor_nation,
    safe_i64, set_power_available_ic, slug, with_checkpoint_override, world_with_active_power,
    world_with_uk_active,
};
use fog_of_war::{DomainActionValidator, FowSession, ValidationErrorCode, ValidationView};
use scenario_schema::{
    CommandNodeDef, DecisionOptionDef, DecisionSpec, DeclarativeEventDef, EventEffect,
    MobilizationUnitDef, RoleBindingDef,
};
use sim_core::{
    CampaignAction, CommandNodeKind, ConditionExpr, DomainEvent, GroundAction, HexCoord,
    MAX_THEATERS_PER_POWER, PlayableSide, RoleArchetype, TurnAction,
};

/// Populates `germany` to exactly `MAX_THEATERS_PER_POWER` theater nodes and matching roles.
fn fill_germany_theaters_to_cap(bundle: &mut sim_core::ScenarioBundle) {
    let germany_roles = bundle
        .roles
        .power_roles
        .get_mut("germany")
        .expect("germany roles");
    // Baseline bundle already declares 1 German theater (`germany_theater_west`).
    for theater_index in 1..MAX_THEATERS_PER_POWER {
        let node_slug = format!("germany_theater_{theater_index:02}");
        let role_slug = format!("germany_theater_role_{theater_index:02}");
        bundle.oob.command_nodes.insert(
            slug(&node_slug),
            CommandNodeDef {
                major_power_id: slug("germany"),
                parent: Some(slug("germany_high_command")),
                kind: CommandNodeKind::TheaterBranchCommand,
            },
        );
        germany_roles.insert(
            slug(&role_slug),
            RoleBindingDef {
                archetype: RoleArchetype::TheaterBranchCommander,
                command_node_id: slug(&node_slug),
            },
        );
    }
}

/// Verifies direct `DomainActionValidator::validate` calls on [`CampaignActionValidator`] enforce
/// `MatchEnded -> NotActivePower -> DomainNotSupported` guard precedence (`G-2`, `INV-2`, `INV-3`).
#[test]
fn direct_validator_trait_enforces_match_ended_not_active_power_and_domain_guards() {
    let mut world = campaign_sandbox_world(201);
    let session = FowSession::new(world.clone());

    let non_campaign_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    let valid_campaign_action = TurnAction::Campaign {
        action: CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
    };

    // 1. Active Allies view + non-campaign action -> DomainNotSupported.
    let allies_view = session.fow_view(&slug("allies")).expect("allies FowView");
    let domain_error = CampaignActionValidator
        .validate(
            &ValidationView::from_fow_view(&allies_view),
            world.static_scenario(),
            &non_campaign_action,
        )
        .expect_err("non-campaign action must return DomainNotSupported");
    assert_eq!(domain_error.code(), ValidationErrorCode::DomainNotSupported);

    // 2. Axis viewing side while Allies UK is active -> NotActivePower (beats DomainNotSupported).
    let axis_view = session.fow_view(&slug("axis")).expect("axis FowView");
    let wrong_side_error = CampaignActionValidator
        .validate(
            &ValidationView::from_fow_view(&axis_view),
            world.static_scenario(),
            &non_campaign_action,
        )
        .expect_err("non-active viewing side must return NotActivePower");
    assert_eq!(wrong_side_error.code(), ValidationErrorCode::NotActivePower);

    // 3. Capitulated active power -> NotActivePower on validator and InactivePower on executor.
    let mut capitulated_active_world = with_checkpoint_override(&world, |dynamic_state| {
        dynamic_state
            .diplomacy_weather
            .major_powers
            .get_mut("uk")
            .expect("uk power")
            .capitulated = true;
    });
    let capitulated_session = FowSession::new(capitulated_active_world.clone());
    let capitulated_view = capitulated_session
        .fow_view(&slug("allies"))
        .expect("allies view with capitulated UK");
    let capitulated_validation_error = CampaignActionValidator
        .validate(
            &ValidationView::from_fow_view(&capitulated_view),
            capitulated_active_world.static_scenario(),
            &valid_campaign_action,
        )
        .expect_err("capitulated active power must return NotActivePower");
    assert_eq!(
        capitulated_validation_error.code(),
        ValidationErrorCode::NotActivePower
    );
    let capitulated_executor_error = execute_campaign_action(
        &mut capitulated_active_world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
    )
    .expect_err("capitulated active power must fail with InactivePower");
    assert_eq!(
        capitulated_executor_error.code,
        CampaignErrorCode::InactivePower
    );

    // 4. Victor declared -> MatchEnded beats NotActivePower and DomainNotSupported.
    world
        .set_victor(PlayableSide::Allies)
        .expect("set campaign victor");
    let ended_session = FowSession::new(world.clone());
    let ended_axis_view = ended_session
        .fow_view(&slug("axis"))
        .expect("post-victory axis view");
    let ended_error = CampaignActionValidator
        .validate(
            &ValidationView::from_fow_view(&ended_axis_view),
            world.static_scenario(),
            &non_campaign_action,
        )
        .expect_err("MatchEnded must take precedence over NotActivePower and DomainNotSupported");
    assert_eq!(ended_error.code(), ValidationErrorCode::MatchEnded);
}

/// Verifies exact `ValidationErrorCode` precedence (`MatchEnded -> InvalidTarget -> RuleViolation
/// -> NotOwnedByActivePower -> InsufficientResources`) and 1:1 `execute_campaign_action` parity
/// with zero mutation (`G-2`, `INV-3`).
#[test]
fn campaign_action_validator_and_executor_enforce_error_precedence_table() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_usa_prompt"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: Some(DecisionSpec {
                target_major_power: slug("usa"),
                prompt_key: "usa_prompt".to_owned(),
                default_option_id: slug("opt_accept"),
                options: BTreeMap::from([(
                    slug("opt_accept"),
                    DecisionOptionDef {
                        label_key: "accept".to_owned(),
                        effects: vec![EventEffect::SetDecisionFlag {
                            flag: "usa_accepted".to_owned(),
                            value: true,
                        }],
                    },
                )]),
            }),
            effects: Vec::new(),
        },
    );
    let mut world = world_with_uk_active(bundle, 202);
    set_power_available_ic(&mut world, "uk", 5);
    world
        .set_pending_decision(slug("ev_usa_prompt"), slug("usa"))
        .expect("register USA pending decision");

    // Pre-victory precedence checks across InvalidTarget, RuleViolation, NotOwnedByActivePower,
    // and InsufficientResources.
    let cases = [
        (
            "InvalidTarget unknown minor beats InsufficientResources",
            CampaignAction::InfluenceMinor {
                minor_nation_id: slug("unknown_minor"),
                ic_spend: safe_i64(500),
            },
            ValidationErrorCode::InvalidTarget,
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "RuleViolation zero IC beats InsufficientResources",
            CampaignAction::InfluenceMinor {
                minor_nation_id: slug("norway"),
                ic_spend: safe_i64(0),
            },
            ValidationErrorCode::RuleViolation,
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "NotOwnedByActivePower on same-side USA pending decision",
            CampaignAction::RespondDecision {
                event_id: slug("ev_usa_prompt"),
                option_id: slug("opt_accept"),
            },
            ValidationErrorCode::NotOwnedByActivePower,
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "InsufficientResources when IC spend exceeds available_ic",
            CampaignAction::InfluenceMinor {
                minor_nation_id: slug("norway"),
                ic_spend: safe_i64(10),
            },
            ValidationErrorCode::InsufficientResources,
            CampaignErrorCode::PreconditionFailed,
        ),
    ];

    for (label, action, expected_validation, expected_campaign) in cases {
        assert_campaign_action_rejected_atomically(
            &mut world,
            &action,
            expected_validation,
            expected_campaign,
            label,
        );
    }

    // Post-victory MatchEnded takes precedence over InvalidTarget.
    world
        .set_victor(PlayableSide::Axis)
        .expect("declare victor");
    assert_campaign_action_rejected_atomically(
        &mut world,
        &CampaignAction::DeclareWar {
            target: major_nation("unknown_power"),
        },
        ValidationErrorCode::MatchEnded,
        CampaignErrorCode::MatchEnded,
        "MatchEnded beats InvalidTarget",
    );
}

/// Verifies all `CampaignAction::DeclareWar` illegal-target and rule-violation rejections maintain
/// exact 1:1 validator/executor parity and zero state mutation (`G-2`, `INV-3`).
#[test]
fn declare_war_rejections_preserve_validator_executor_parity_and_world_hash() {
    let mut bundle = campaign_sandbox_bundle();
    add_axis_italy(&mut bundle, true);
    add_italy_minor_albania(&mut bundle, true);
    let mut world = world_with_uk_active(bundle, 203);
    world
        .capitulate_nation(&major_nation("italy"))
        .expect("capitulate Italy while Albania remains uncapitulated for guard test");

    let cases = [
        (
            "unknown major power target",
            major_nation("unknown_power"),
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "unknown minor nation target",
            minor_nation("unknown_minor"),
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "same-side major power target (USA)",
            major_nation("usa"),
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "same-side aligned minor target (Canada)",
            minor_nation("canada"),
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "unspawned spawnable_midgame minor target (Poland)",
            minor_nation("poland"),
            ValidationErrorCode::RuleViolation,
        ),
        (
            "capitulated opposing major target (Italy)",
            major_nation("italy"),
            ValidationErrorCode::RuleViolation,
        ),
        (
            "aligned minor whose controlling major has capitulated (Albania)",
            minor_nation("albania"),
            ValidationErrorCode::RuleViolation,
        ),
        (
            "already mutually belligerent opposing major (Germany)",
            major_nation("germany"),
            ValidationErrorCode::RuleViolation,
        ),
    ];

    for (label, target, expected_validation) in cases {
        assert_campaign_action_rejected_atomically(
            &mut world,
            &CampaignAction::DeclareWar { target },
            expected_validation,
            CampaignErrorCode::PreconditionFailed,
            label,
        );
    }

    // Capitulate remaining Axis major Germany -> neutral minor Norway has zero active opposing majors.
    world
        .capitulate_nation(&major_nation("germany"))
        .expect("capitulate Germany");
    assert_campaign_action_rejected_atomically(
        &mut world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
        ValidationErrorCode::RuleViolation,
        CampaignErrorCode::PreconditionFailed,
        "neutral minor rejected when zero active opposing majors exist",
    );
}

/// Verifies a non-belligerent major power (`usa`) declaring war on an already-belligerent opposing
/// major (`germany`) or aligned minor (`hungary`) flips `usa` and its aligned minors without
/// attempting a duplicate target flip (`G-2`, `G-3`, `INV-2`, `INV-5`).
#[test]
fn non_belligerent_major_declaring_war_on_already_belligerent_opponents_skips_target_flip() {
    for (label, target) in [
        (
            "already-belligerent opposing major Germany",
            major_nation("germany"),
        ),
        (
            "already-belligerent opposing aligned minor Hungary",
            minor_nation("hungary"),
        ),
    ] {
        let mut bundle = campaign_sandbox_bundle();
        add_usa_minor_philippines(&mut bundle);
        add_axis_minor_hungary(&mut bundle);
        let mut world = world_with_active_power(bundle, 204, PlayableSide::Allies, "usa");

        let outcome = assert_campaign_action_accepted_and_execute(
            &mut world,
            &CampaignAction::DeclareWar { target },
            label,
        );

        assert_eq!(outcome.ic_spent, 0, "{label}");
        assert_eq!(
            outcome.events,
            vec![
                DomainEvent::WarEntered {
                    nation: major_nation("usa"),
                    side_id: slug("allies"),
                },
                DomainEvent::WarEntered {
                    nation: minor_nation("philippines"),
                    side_id: slug("allies"),
                },
            ],
            "{label}"
        );
        assert!(world.diplomacy_weather().major_powers["usa"].belligerent);
        assert!(world.diplomacy_weather().minor_nations["philippines"].belligerent);
        assert_eq!(
            world.diplomacy_weather().major_powers["usa"].side_id,
            slug("allies")
        );
        assert_eq!(
            world.diplomacy_weather().major_powers["germany"].side_id,
            slug("axis")
        );
    }
}

/// Verifies declaring war on a non-belligerent opposing aligned minor flips its controlling major
/// power and propagates atomically to all aligned active siblings in ascending order (`G-3`).
#[test]
fn declare_war_on_non_belligerent_opposing_aligned_minor_flips_controller_and_siblings() {
    let mut bundle = campaign_sandbox_bundle();
    add_usa_minor_philippines(&mut bundle);
    add_axis_italy(&mut bundle, false);
    add_italy_minor_albania(&mut bundle, false);
    let mut world = world_with_active_power(bundle, 205, PlayableSide::Allies, "usa");

    let outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::DeclareWar {
            target: minor_nation("albania"),
        },
        "pre-war USA declares war on pre-war Albania under Italy",
    );

    assert_eq!(outcome.ic_spent, 0);
    assert_eq!(
        outcome.events,
        vec![
            DomainEvent::WarEntered {
                nation: major_nation("usa"),
                side_id: slug("allies"),
            },
            DomainEvent::WarEntered {
                nation: minor_nation("philippines"),
                side_id: slug("allies"),
            },
            DomainEvent::WarEntered {
                nation: major_nation("italy"),
                side_id: slug("axis"),
            },
            DomainEvent::WarEntered {
                nation: minor_nation("albania"),
                side_id: slug("axis"),
            },
        ]
    );
    assert!(world.diplomacy_weather().major_powers["italy"].belligerent);
    assert!(world.diplomacy_weather().minor_nations["albania"].belligerent);
}

/// Verifies `DeclareWar` against an unaligned neutral minor picks the preferred opposing
/// controller (belligerent before non-belligerent, tiebreak ascending `MajorPowerId`), creates
/// `minor_theater_<slug>`, mobilizes dormant forces, and emits exact event ordering (`G-3`, `INV-4`).
#[test]
fn declare_war_on_neutral_minor_selects_belligerent_controller_mobilizes_and_emits_exact_events() {
    let mut bundle = campaign_sandbox_bundle();
    add_usa_minor_philippines(&mut bundle);
    // Add non-belligerent Axis major `italy` alongside belligerent `germany`.
    add_axis_italy(&mut bundle, false);
    // Give Norway both a ground division at (0, 4) and a naval destroyer at port (1, 4).
    bundle.oob.minor_mobilization_forces.insert(
        slug("norway"),
        vec![
            MobilizationUnitDef {
                unit_type_id: slug("infantry_div"),
                hex: HexCoord::new(0, 4),
            },
            MobilizationUnitDef {
                unit_type_id: slug("destroyer"),
                hex: HexCoord::new(1, 4),
            },
        ],
    );
    let mut world = world_with_active_power(bundle, 206, PlayableSide::Allies, "usa");

    let outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
        "pre-war USA declares war on neutral Norway",
    );

    assert_eq!(outcome.ic_spent, 0);
    assert_eq!(
        outcome.events,
        vec![
            DomainEvent::WarEntered {
                nation: major_nation("usa"),
                side_id: slug("allies"),
            },
            DomainEvent::WarEntered {
                nation: minor_nation("philippines"),
                side_id: slug("allies"),
            },
            DomainEvent::MinorAligned {
                minor_nation_id: slug("norway"),
                controlling_major_power: slug("germany"),
                command_node_id: slug("minor_theater_norway"),
            },
            DomainEvent::WarEntered {
                nation: minor_nation("norway"),
                side_id: slug("axis"),
            },
        ]
    );

    let norway_state = &world.diplomacy_weather().minor_nations["norway"];
    assert_eq!(norway_state.controlling_major_power, Some(slug("germany")));
    assert_eq!(
        norway_state.default_command_node_id,
        Some(slug("minor_theater_norway"))
    );
    assert_eq!(norway_state.side_id, slug("axis"));
    assert!(norway_state.belligerent);
    assert_eq!(norway_state.alignment, None);
    assert!(
        world.role_topology().major_powers["germany"]
            .command_tree
            .contains_key("minor_theater_norway")
    );
    assert!(
        world
            .entities()
            .ground_units
            .values()
            .any(|unit| unit.owner_nation == minor_nation("norway")
                && unit.command_node_id == slug("minor_theater_norway"))
    );
    assert!(
        world
            .entities()
            .port_ships
            .values()
            .any(|ship| ship.owner_nation == minor_nation("norway")
                && ship.command_node_id == slug("minor_theater_norway"))
    );
}

/// Verifies neutral-minor alignment at `MAX_THEATERS_PER_POWER` falls back deterministically to
/// the lowest existing `TheaterBranchCommand` without deadlocking (`G-3`, `INV-4`).
#[test]
fn declare_war_on_neutral_minor_falls_back_to_lowest_theater_at_max_theaters_per_power() {
    let mut bundle = campaign_sandbox_bundle();
    fill_germany_theaters_to_cap(&mut bundle);
    bundle.oob.minor_mobilization_forces.insert(
        slug("norway"),
        vec![MobilizationUnitDef {
            unit_type_id: slug("infantry_div"),
            hex: HexCoord::new(0, 4),
        }],
    );
    let mut world = world_with_uk_active(bundle, 207);

    let outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
        "DeclareWar on Norway at MAX_THEATERS_PER_POWER",
    );

    let lowest_german_theater: sim_core::CommandNodeId = slug("germany_theater_01");
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].default_command_node_id,
        Some(lowest_german_theater.clone())
    );
    assert!(
        !world
            .entities()
            .command_nodes
            .contains_key("minor_theater_norway")
    );
    assert!(outcome.events.contains(&DomainEvent::MinorAligned {
        minor_nation_id: slug("norway"),
        controlling_major_power: slug("germany"),
        command_node_id: lowest_german_theater,
    }));
}

/// Verifies conservative O(1) `next_entity_seq` headroom aborts `DeclareWar` pre-mutation near
/// `u64::MAX` when `max_new_spawns > 0` (`G-2`, `INV-3`).
#[test]
fn declare_war_near_u64_max_next_entity_seq_aborts_atomically_when_spawns_exist() {
    let mut bundle_with_spawns = campaign_sandbox_bundle();
    bundle_with_spawns.oob.minor_mobilization_forces.insert(
        slug("norway"),
        vec![
            MobilizationUnitDef {
                unit_type_id: slug("infantry_div"),
                hex: HexCoord::new(0, 4),
            },
            MobilizationUnitDef {
                unit_type_id: slug("destroyer"),
                hex: HexCoord::new(1, 4),
            },
        ],
    );
    let base_spawn_world = world_with_uk_active(bundle_with_spawns, 208);
    let existing_entities = live_entity_count(&base_spawn_world);
    let mut tight_world = with_checkpoint_override(&base_spawn_world, |dynamic_state| {
        // next_entity_seq + existing_entities + 2 == u64::MAX -> violates `< u64::MAX`.
        dynamic_state.turn_meta.next_entity_seq = u64::MAX - existing_entities - 2;
    });
    let hash_before = tight_world.compute_hash();
    let overflow_error = execute_campaign_action(
        &mut tight_world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
    )
    .expect_err("next_entity_seq headroom overflow must abort pre-mutation");
    assert_eq!(overflow_error.code, CampaignErrorCode::IntegerOverflow);
    assert_eq!(tight_world.compute_hash(), hash_before);
}

/// Verifies `DeclareWar` with `max_new_spawns == 0` bypasses the `next_entity_seq` headroom check
/// even when `next_entity_seq == u64::MAX` (`G-2`, `INV-3`).
#[test]
fn declare_war_at_u64_max_next_entity_seq_bypasses_headroom_check_when_zero_spawns() {
    let base_zero_spawn_world = campaign_sandbox_world(209);
    let mut max_seq_world = with_checkpoint_override(&base_zero_spawn_world, |dynamic_state| {
        dynamic_state.turn_meta.next_entity_seq = u64::MAX;
    });
    let outcome = assert_campaign_action_accepted_and_execute(
        &mut max_seq_world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
        "zero-spawn DeclareWar bypasses next_entity_seq headroom check at u64::MAX",
    );
    assert!(outcome.events.iter().any(|event| matches!(
        event,
        DomainEvent::MinorAligned {
            minor_nation_id,
            ..
        } if minor_nation_id == &slug("norway")
    )));
}
