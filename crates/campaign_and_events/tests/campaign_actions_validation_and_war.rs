//! Integration tests for `CampaignAction::DeclareWar` covering rejection parity, belligerent and
//! non-belligerent war-entry propagation, neutral-minor controller selection and mobilization,
//! `MAX_THEATERS_PER_POWER` theater fallback, and `next_entity_seq` headroom (`G-2`, `G-3`,
//! `INV-2`, `INV-3`, `INV-4`).

mod common;

use campaign_and_events::{CampaignErrorCode, execute_campaign_action};
use common::{
    AlignedMinorParameters, add_aligned_minor, add_allied_france, add_axis_italy,
    add_axis_minor_hungary, add_italy_minor_albania, add_usa_minor_philippines,
    assert_campaign_action_accepted_and_execute, assert_campaign_action_rejected_atomically,
    campaign_sandbox_bundle, campaign_sandbox_world, live_entity_count, major_nation, minor_nation,
    slug, with_checkpoint_override, world_with_active_power, world_with_uk_active,
};
use fog_of_war::ValidationErrorCode;
use scenario_schema::{CommandNodeDef, MobilizationUnitDef, RoleBindingDef};
use sim_core::{
    CampaignAction, CommandNodeId, CommandNodeKind, DomainEvent, HexCoord, MAX_THEATERS_PER_POWER,
    PlayableSide, RoleArchetype,
};

/// Populates `germany` to exactly `MAX_THEATERS_PER_POWER` theater nodes and matching roles.
fn fill_germany_theaters_to_cap(bundle: &mut sim_core::ScenarioBundle) {
    let germany_roles = bundle
        .roles
        .power_roles
        .get_mut("germany")
        .expect("germany roles");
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

/// Adds a second non-belligerent aligned minor `croatia` under `italy` owning `(9, 2)`.
fn add_italy_minor_croatia(bundle: &mut sim_core::ScenarioBundle, initial_belligerent: bool) {
    add_aligned_minor(
        bundle,
        AlignedMinorParameters {
            minor_slug: "croatia",
            side_slug: "axis",
            controller_slug: "italy",
            default_command_node_slug: "italy_theater_med",
            initial_belligerent,
            capital_coord: HexCoord::new(9, 2),
            city_name: "Zagreb",
            victory_points: 1,
            weather_zone_slug: Some("continental"),
        },
    );
}

/// Verifies all `CampaignAction::DeclareWar` illegal-target and rule-violation rejections maintain
/// exact 1:1 validator/executor parity with isolated single-guard failure causes (`G-2`, `INV-3`).
#[test]
fn declare_war_rejections_preserve_validator_executor_parity_and_world_hash() {
    let mut bundle = campaign_sandbox_bundle();
    // Keep Italy, Albania, and Croatia non-belligerent so capitulation guards are the SOLE failure.
    add_axis_italy(&mut bundle, false);
    add_italy_minor_albania(&mut bundle, false);
    add_italy_minor_croatia(&mut bundle, false);
    add_axis_minor_hungary(&mut bundle);

    let mut world = world_with_uk_active(bundle, 203);
    // Capitulate Albania while Italy is active -> isolates `!target.capitulated` for a minor.
    world
        .capitulate_nation(&minor_nation("albania"))
        .expect("capitulate Albania while Italy remains active");

    assert_campaign_action_rejected_atomically(
        &mut world,
        &CampaignAction::DeclareWar {
            target: minor_nation("albania"),
        },
        ValidationErrorCode::RuleViolation,
        CampaignErrorCode::PreconditionFailed,
        "capitulated opposing non-belligerent minor with active controller rejected",
    );

    // Now capitulate Italy while Croatia stays uncapitulated -> isolates `!target.capitulated` on
    // major Italy AND `!target_controller.capitulated` on minor Croatia.
    world
        .capitulate_nation(&major_nation("italy"))
        .expect("capitulate Italy while Croatia remains active");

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
            "capitulated non-belligerent opposing major target (Italy)",
            major_nation("italy"),
            ValidationErrorCode::RuleViolation,
        ),
        (
            "non-belligerent aligned minor whose controlling major capitulated (Croatia)",
            minor_nation("croatia"),
            ValidationErrorCode::RuleViolation,
        ),
        (
            "already mutually belligerent opposing major (Germany)",
            major_nation("germany"),
            ValidationErrorCode::RuleViolation,
        ),
        (
            "already mutually belligerent opposing aligned minor (Hungary)",
            minor_nation("hungary"),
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

    world
        .capitulate_nation(&major_nation("germany"))
        .expect("capitulate remaining Axis major Germany");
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

/// Verifies a belligerent major power (`uk`) declaring war on a non-belligerent opposing major
/// (`italy`) or its aligned minor (`albania`) emits zero duplicate `WarEntered` for `uk` while
/// flipping `italy` and its aligned siblings in ascending `MinorNationId` order (`G-3`, `INV-5`).
#[test]
fn belligerent_major_declaring_war_on_non_belligerent_opponents_emits_no_duplicate_actor_event() {
    for (label, target) in [
        (
            "belligerent UK vs non-belligerent major Italy",
            major_nation("italy"),
        ),
        (
            "belligerent UK vs non-belligerent minor Albania",
            minor_nation("albania"),
        ),
    ] {
        let mut bundle = campaign_sandbox_bundle();
        add_axis_italy(&mut bundle, false);
        add_italy_minor_albania(&mut bundle, false);
        add_italy_minor_croatia(&mut bundle, false);
        let mut world = world_with_uk_active(bundle, 204);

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
                    nation: major_nation("italy"),
                    side_id: slug("axis"),
                },
                DomainEvent::WarEntered {
                    nation: minor_nation("albania"),
                    side_id: slug("axis"),
                },
                DomainEvent::WarEntered {
                    nation: minor_nation("croatia"),
                    side_id: slug("axis"),
                },
            ],
            "{label}"
        );
        assert!(world.diplomacy_weather().major_powers["italy"].belligerent);
        assert!(world.diplomacy_weather().minor_nations["albania"].belligerent);
        assert!(world.diplomacy_weather().minor_nations["croatia"].belligerent);
    }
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
        let mut world = world_with_active_power(bundle, 205, PlayableSide::Allies, "usa");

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
    add_italy_minor_croatia(&mut bundle, false);
    let mut world = world_with_active_power(bundle, 206, PlayableSide::Allies, "usa");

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
            DomainEvent::WarEntered {
                nation: minor_nation("croatia"),
                side_id: slug("axis"),
            },
        ]
    );
    assert!(world.diplomacy_weather().major_powers["italy"].belligerent);
    assert!(world.diplomacy_weather().minor_nations["albania"].belligerent);
    assert!(world.diplomacy_weather().minor_nations["croatia"].belligerent);
}

/// Verifies neutral `DeclareWar` prefers a belligerent opposing major (`italy`) even over a
/// lexicographically earlier non-belligerent opposing major (`germany`), creates
/// `minor_theater_<slug>`, and mobilizes dormant ground and naval forces (`G-3`, `INV-4`).
#[test]
fn declare_war_on_neutral_minor_prefers_belligerent_italy_over_non_belligerent_germany() {
    let mut bundle = campaign_sandbox_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("germany")
        .expect("germany def")
        .initial_belligerent = false;
    add_axis_italy(&mut bundle, true);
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
    let mut world = world_with_uk_active(bundle, 207);

    let outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
        "UK declares war on Norway with belligerent Italy vs non-belligerent Germany",
    );

    assert_eq!(outcome.ic_spent, 0);
    assert_eq!(
        outcome.events,
        vec![
            DomainEvent::MinorAligned {
                minor_nation_id: slug("norway"),
                controlling_major_power: slug("italy"),
                command_node_id: slug("minor_theater_norway"),
            },
            DomainEvent::WarEntered {
                nation: minor_nation("norway"),
                side_id: slug("axis"),
            },
        ]
    );
    let norway_state = &world.diplomacy_weather().minor_nations["norway"];
    assert_eq!(norway_state.controlling_major_power, Some(slug("italy")));
    assert_eq!(
        norway_state.default_command_node_id,
        Some(slug("minor_theater_norway"))
    );
    assert_eq!(norway_state.side_id, slug("axis"));
    assert!(norway_state.belligerent);
    assert_eq!(norway_state.alignment, None);
    assert!(!world.diplomacy_weather().major_powers["germany"].belligerent);
    assert!(
        world.role_topology().major_powers["italy"]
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

/// Verifies neutral `DeclareWar` when all opposing major powers are non-belligerent selects the
/// lowest `MajorPowerId`, flips it and its existing aligned minors first, and then emits neutral
/// `MinorAligned -> WarEntered` in exact order (`G-3`, `INV-4`).
#[test]
fn declare_war_on_neutral_minor_flips_non_belligerent_opposing_controller_and_siblings_first() {
    let mut bundle = campaign_sandbox_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("germany")
        .expect("germany def")
        .initial_belligerent = false;
    add_aligned_minor(
        &mut bundle,
        AlignedMinorParameters {
            minor_slug: "hungary",
            side_slug: "axis",
            controller_slug: "germany",
            default_command_node_slug: "germany_theater_west",
            initial_belligerent: false,
            capital_coord: HexCoord::new(8, 2),
            city_name: "Budapest",
            victory_points: 2,
            weather_zone_slug: Some("continental"),
        },
    );
    add_axis_italy(&mut bundle, false);
    add_usa_minor_philippines(&mut bundle);
    let mut world = world_with_active_power(bundle, 208, PlayableSide::Allies, "usa");

    let outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
        "pre-war USA declares war on Norway with all Axis majors non-belligerent",
    );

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
                nation: major_nation("germany"),
                side_id: slug("axis"),
            },
            DomainEvent::WarEntered {
                nation: minor_nation("hungary"),
                side_id: slug("axis"),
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
    assert!(world.diplomacy_weather().major_powers["germany"].belligerent);
    assert!(world.diplomacy_weather().minor_nations["hungary"].belligerent);
    assert!(!world.diplomacy_weather().major_powers["italy"].belligerent);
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
    let mut world = world_with_uk_active(bundle, 209);

    let outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
        "DeclareWar on Norway at MAX_THEATERS_PER_POWER",
    );

    let lowest_german_theater: CommandNodeId = slug("germany_theater_01");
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
    let base_spawn_world = world_with_uk_active(bundle_with_spawns, 210);
    let existing_entities = live_entity_count(&base_spawn_world);
    let mut tight_world = with_checkpoint_override(&base_spawn_world, |dynamic_state| {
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
    let base_zero_spawn_world = campaign_sandbox_world(211);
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

/// Verifies `DeclareWar` on an unaligned neutral selects the belligerent opposing major by
/// highest controlled victory points first, then nearest capital distance, and finally lowest
/// `MajorPowerId` (`G-3`, `INV-4`).
#[test]
fn declare_war_on_neutral_minor_ranks_opposing_controller_by_vp_then_distance_then_id() {
    // Case 1: Higher controlled VP wins even though "france" < "uk" alphabetically.
    let mut vp_bundle = campaign_sandbox_bundle();
    add_allied_france(&mut vp_bundle);
    let mut vp_world = world_with_active_power(vp_bundle, 212, PlayableSide::Axis, "germany");
    let vp_outcome = assert_campaign_action_accepted_and_execute(
        &mut vp_world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
        "Germany declares war on Norway; UK beats France on controlled VPs",
    );
    assert!(vp_outcome.events.contains(&DomainEvent::MinorAligned {
        minor_nation_id: slug("norway"),
        controlling_major_power: slug("uk"),
        command_node_id: slug("minor_theater_norway"),
    }));

    // Case 2: Equal VPs -> nearer capital wins (France at (4, 3) is closer to Norway moved to
    // (4, 2) than UK at (0, 0)).
    let mut distance_bundle = campaign_sandbox_bundle();
    add_allied_france(&mut distance_bundle);
    distance_bundle
        .factions
        .minor_nations
        .get_mut("norway")
        .expect("norway def")
        .capital_hex = HexCoord::new(4, 2);
    distance_bundle
        .map
        .hex_overrides
        .entry(common::sandbox_hex_id(4, 2))
        .or_default()
        .initial_owner = Some(minor_nation("norway"));
    distance_bundle
        .map
        .hex_overrides
        .get_mut(&common::sandbox_hex_id(4, 3))
        .expect("paris hex")
        .victory_points = 15;
    distance_bundle
        .map
        .hex_overrides
        .get_mut(&common::sandbox_hex_id(0, 0))
        .expect("london hex")
        .victory_points = 10;
    let mut distance_world =
        world_with_active_power(distance_bundle, 213, PlayableSide::Axis, "germany");
    let distance_outcome = assert_campaign_action_accepted_and_execute(
        &mut distance_world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
        "Germany declares war on Norway; tied VPs break by nearest capital",
    );
    assert!(
        distance_outcome
            .events
            .contains(&DomainEvent::MinorAligned {
                minor_nation_id: slug("norway"),
                controlling_major_power: slug("france"),
                command_node_id: slug("minor_theater_norway"),
            })
    );
}
