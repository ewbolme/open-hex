//! Read-only `GroundActionValidator`, `step_movement_cost_visible`, `move_fuel_cost`,
//! `attack_fuel_cost`, stage gating, diplomatic precedence, and zero-oracle Fog-of-War validation
//! tests (`G-3`, `INV-2`).

mod common;

use std::collections::BTreeSet;

use common::{
    add_prewar_italy, major_nation, minor_nation, sandbox_bundle, sandbox_hex_id, sandbox_world,
    slug, spawn_land_unit,
};
use fog_of_war::{
    FowSession, ValidationErrorCode, ValidationView, validate_live_action, validate_stage2_action,
};
use ground_and_supply::{
    GroundActionValidator, MAX_ENTRENCHMENT, attack_fuel_cost, move_fuel_cost,
    step_movement_cost_visible,
};
use scenario_schema::CanonicalHexOverride;
use sim_core::{
    CampaignAction, CommandableEntityRef, EconomyAction, GroundAction, HexCoord, HexDir, HexId,
    NavalAirAction, PlayableSide, PowerEconomyState, TerrainType, TurnAction, WeatherState,
    WorldState,
};

/// Wraps a [`GroundAction`] inside a [`TurnAction::Ground`].
fn ground_turn_action(action: GroundAction) -> TurnAction {
    TurnAction::Ground { action }
}

/// Validates `action` against `world`'s active side live [`FowView`].
fn validate_live(
    world: &WorldState,
    action: &TurnAction,
) -> Result<(), fog_of_war::ValidationError> {
    let session = FowSession::new(world.clone());
    let active_view = session.active_fow_view().expect("active fow view");
    validate_live_action(
        &GroundActionValidator,
        active_view,
        world.static_scenario(),
        action,
    )
}

/// Evaluates `step_movement_cost_visible` on `world` from `from_hex` to `to_hex`.
fn visible_step_cost(
    world: &WorldState,
    from_hex: HexId,
    to_hex: HexId,
) -> Result<u8, fog_of_war::ValidationError> {
    let session = FowSession::new(world.clone());
    let active_view = session.active_fow_view().expect("active fow view");
    let validation_view = ValidationView::from_fow_view(active_view);
    step_movement_cost_visible(&validation_view, world.static_scenario(), from_hex, to_hex)
}

/// Verifies `move_fuel_cost` and `attack_fuel_cost` across zero, ceiling rounding, full-move
/// parity, and degenerate `max_mp == 0` inputs (`G-3`).
#[test]
fn move_and_attack_fuel_cost_match_exact_integer_formulas() {
    let move_cases = [
        ("zero_fuel_use", 0_u16, 3_u8, 4_u8, 0_i64),
        ("zero_mp_spent", 4, 0, 5, 0),
        ("zero_max_mp_total_safe", 4, 2, 0, 4),
        ("single_step_ceiling_one", 1, 1, 5, 1),
        ("fractional_ceiling_two", 4, 2, 5, 2),
        ("fractional_ceiling_three", 4, 3, 5, 3),
        ("full_move_parity", 4, 5, 5, 4),
        ("over_max_mp_scales_cleanly", 3, 6, 4, 5),
    ];
    for (label, fuel_use, mp_spent, max_mp, expected) in move_cases {
        assert_eq!(
            move_fuel_cost(fuel_use, mp_spent, max_mp),
            expected,
            "{label}"
        );
    }

    let attack_cases = [(0_u16, 0_i64), (1, 1), (2, 1), (3, 2), (4, 2), (5, 3)];
    for (fuel_use, expected) in attack_cases {
        assert_eq!(
            attack_fuel_cost(fuel_use),
            expected,
            "attack_fuel_cost({fuel_use})"
        );
    }
}

/// Verifies `step_movement_cost_visible` rejects out-of-bounds, non-adjacent, same-hex, and sea
/// steps with exact `ValidationErrorCode`s (`G-3`).
#[test]
fn step_movement_cost_visible_rejects_invalid_geometry_and_sea_hexes() {
    let world = sandbox_world(20);
    let error_cases = [
        (
            "out_of_bounds_from",
            HexId(9_999),
            sandbox_hex_id(1, 1),
            ValidationErrorCode::OutOfBounds,
        ),
        (
            "out_of_bounds_to",
            sandbox_hex_id(1, 1),
            HexId(9_999),
            ValidationErrorCode::OutOfBounds,
        ),
        (
            "non_adjacent",
            sandbox_hex_id(0, 0),
            sandbox_hex_id(2, 0),
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "same_hex",
            sandbox_hex_id(1, 1),
            sandbox_hex_id(1, 1),
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "sea_destination",
            sandbox_hex_id(3, 5),
            sandbox_hex_id(4, 5),
            ValidationErrorCode::InvalidTerrain,
        ),
        (
            "sea_origin",
            sandbox_hex_id(4, 5),
            sandbox_hex_id(3, 5),
            ValidationErrorCode::InvalidTerrain,
        ),
    ];
    for (label, from_hex, to_hex, expected_code) in error_cases {
        let error =
            visible_step_cost(&world, from_hex, to_hex).expect_err(&format!("{label}: must fail"));
        assert_eq!(error.code(), expected_code, "{label}");
    }
}

/// Verifies `step_movement_cost_visible` across terrain costs, road/rail discount floor,
/// off-road-to-road non-discount, river and strait surcharges, all four weather states, and
/// visible `49`/`50` vs unseen `90` `air_interdiction` non-leakage (`G-3`, `INV-2`).
#[test]
fn step_movement_cost_visible_applies_terrain_road_edges_weather_and_fow_interdiction() {
    let mut bundle = sandbox_bundle();
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(0, 1),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("uk")),
            road: true,
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(1, 1),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("uk")),
            road: true,
            river_edges: BTreeSet::from([HexDir::NE]),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(2, 1),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Mountain),
            initial_owner: Some(major_nation("uk")),
            road: true,
            river_edges: BTreeSet::from([HexDir::SW]),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(2, 0),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Marsh),
            initial_owner: Some(major_nation("uk")),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(3, 1),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Forest),
            initial_owner: Some(major_nation("uk")),
            strait_edges: BTreeSet::from([HexDir::NE]),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(4, 1),
        CanonicalHexOverride {
            strait_edges: BTreeSet::from([HexDir::SW]),
            ..CanonicalHexOverride::default()
        },
    );

    let mut world = WorldState::from_scenario(bundle, 21).expect("world");
    world
        .set_hex_air_interdiction(sandbox_hex_id(3, 1), 49)
        .expect("set visible interdiction 49");
    world
        .set_hex_air_interdiction(sandbox_hex_id(8, 3), 90)
        .expect("set unseen interdiction 90");

    // Clear weather baseline checks (all pairs verified odd-q adjacent distance == 1).
    let clear_cases = [
        ("plains_road_to_road_min_one", (0, 1), (1, 1), 1_u8),
        ("mountain_road_to_road_river", (1, 1), (2, 1), 3),
        ("off_road_to_road_no_discount", (1, 0), (2, 1), 3),
        ("marsh_adjacent_north", (2, 1), (2, 0), 3),
        ("strait_crossing_adds_one", (3, 1), (4, 1), 2),
        ("visible_interdiction_49_adds_zero", (2, 1), (3, 1), 2),
        ("unseen_interdiction_90_adds_zero", (7, 3), (8, 3), 1),
    ];
    for (label, from_coordinate, to_coordinate, expected_cost) in clear_cases {
        assert_eq!(
            visible_step_cost(
                &world,
                sandbox_hex_id(from_coordinate.0, from_coordinate.1),
                sandbox_hex_id(to_coordinate.0, to_coordinate.1),
            )
            .expect(label),
            expected_cost,
            "{label}"
        );
    }

    // Confirm (8, 3) is genuinely unseen and visible threshold 50 adds +1.
    let session = FowSession::new(world.clone());
    assert!(
        !session
            .active_fow_view()
            .expect("active view")
            .is_hex_visible(sandbox_hex_id(8, 3))
    );
    world
        .set_hex_air_interdiction(sandbox_hex_id(3, 1), 50)
        .expect("set visible interdiction 50");
    assert_eq!(
        visible_step_cost(&world, sandbox_hex_id(2, 1), sandbox_hex_id(3, 1))
            .expect("visible interdiction 50"),
        3,
        "Forest (2) + visible air_interdiction 50 (+1)"
    );

    // Verify all four weather surcharges on Plains road-to-road (0, 1) -> (1, 1).
    let weather_cases = [
        (WeatherState::Clear, 1_u8),
        (WeatherState::RoughSeasStorm, 1),
        (WeatherState::MudRain, 2),
        (WeatherState::SnowBlizzard, 2),
    ];
    for (weather_state, expected_cost) in weather_cases {
        world
            .set_weather_zone_state(&slug("temperate"), weather_state)
            .expect("set weather");
        assert_eq!(
            visible_step_cost(&world, sandbox_hex_id(0, 1), sandbox_hex_id(1, 1))
                .expect("weather cost"),
            expected_cost,
            "weather {weather_state:?}"
        );
    }
}

/// Verifies `GroundActionValidator` rejects non-ground domains with `DomainNotSupported` and
/// enforces Stage 2 gating (`WrongTurnPhase` on all four operational ground actions vs
/// `ReassignCommand` allowed in all three stages) (`G-3`).
#[test]
fn validator_enforces_domain_isolation_and_stage_gating() {
    let mut world = sandbox_world(22);
    // Position a spotted belligerent German defender at (3, 1) so AttackHex is valid in TurnStart
    // and LiveExecution and fails strictly with WrongTurnPhase in Stage 2.
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place spotted German unit at (3, 1)");
    let mut session = FowSession::new(world.clone());

    let non_ground_actions = [
        TurnAction::Economy {
            action: EconomyAction::DevelopMine {
                hex: HexCoord::new(0, 0),
            },
        },
        TurnAction::Campaign {
            action: CampaignAction::DeclareWar {
                target: major_nation("germany"),
            },
        },
        TurnAction::NavalAir {
            action: NavalAirAction::MoveTaskForce {
                task_force_id: slug("probe_tf"),
                path: vec![HexCoord::new(4, 5)],
            },
        },
    ];
    for action in non_ground_actions {
        let error = validate_live(&world, &action).expect_err("non-ground action must fail");
        assert_eq!(error.code(), ValidationErrorCode::DomainNotSupported);
    }

    let reassign = ground_turn_action(GroundAction::ReassignCommand {
        target: CommandableEntityRef::GroundUnit {
            id: slug("uk_infantry_1"),
        },
        new_command_node_id: slug("uk_theater_reserve"),
    });
    let operational_actions = [
        ground_turn_action(GroundAction::MoveUnit {
            unit_id: slug("uk_armor_1"),
            path: vec![HexCoord::new(3, 2)],
        }),
        ground_turn_action(GroundAction::AttackHex {
            attacker_id: slug("uk_infantry_1"),
            target_hex: HexCoord::new(3, 1),
        }),
        ground_turn_action(GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        }),
        ground_turn_action(GroundAction::MoveFieldHq {
            command_node_id: slug("uk_hq_west"),
            target_hex: HexCoord::new(2, 0),
        }),
    ];

    assert!(
        session
            .validate_action(&GroundActionValidator, &reassign)
            .is_ok()
    );
    for action in &operational_actions {
        assert!(
            session
                .validate_action(&GroundActionValidator, action)
                .is_ok()
        );
    }

    session.begin_stage2().expect("enter Stage 2");
    let stage2_view = session.stage2_validation_view().expect("stage2 view");
    assert!(
        validate_stage2_action(
            &GroundActionValidator,
            stage2_view,
            world.static_scenario(),
            &reassign
        )
        .is_ok()
    );
    for action in &operational_actions {
        let error = validate_stage2_action(
            &GroundActionValidator,
            stage2_view,
            world.static_scenario(),
            action,
        )
        .expect_err("operational ground action must fail in Stage 2");
        assert_eq!(error.code(), ValidationErrorCode::WrongTurnPhase);
    }

    session.finish_stage2().expect("finish Stage 2");
    assert!(
        session
            .validate_action(&GroundActionValidator, &reassign)
            .is_ok()
    );
    for action in &operational_actions {
        assert!(
            session
                .validate_action(&GroundActionValidator, action)
                .is_ok()
        );
    }
}

/// Verifies `MoveUnit`, `AttackHex`, and `EntrenchUnit` reject units that have `has_acted == true`
/// with `AlreadyActed` and `Embarked` units with `RuleViolation` (`G-3`).
#[test]
fn validator_rejects_already_acted_and_embarked_ground_units() {
    let mut world = sandbox_world(23);
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place spotted German unit at (3, 1)");
    world
        .set_ground_unit_mp_and_acted(&slug("uk_infantry_1"), 4, true)
        .expect("mark uk_infantry_1 acted");
    world
        .assemble_task_force(
            slug("uk_transport_tf"),
            major_nation("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 5),
            &[slug("uk_transport_1")],
        )
        .expect("assemble UK transport task force");
    world
        .embark_ground_unit(&slug("canada_infantry_1"), &slug("uk_transport_tf"))
        .expect("embark canada_infantry_1");

    let cases = [
        (
            "move_already_acted",
            GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(2, 0)],
            },
            ValidationErrorCode::AlreadyActed,
        ),
        (
            "attack_already_acted",
            GroundAction::AttackHex {
                attacker_id: slug("uk_infantry_1"),
                target_hex: HexCoord::new(3, 1),
            },
            ValidationErrorCode::AlreadyActed,
        ),
        (
            "entrench_already_acted",
            GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            },
            ValidationErrorCode::AlreadyActed,
        ),
        (
            "move_embarked",
            GroundAction::MoveUnit {
                unit_id: slug("canada_infantry_1"),
                path: vec![HexCoord::new(3, 5)],
            },
            ValidationErrorCode::RuleViolation,
        ),
        (
            "attack_embarked",
            GroundAction::AttackHex {
                attacker_id: slug("canada_infantry_1"),
                target_hex: HexCoord::new(3, 5),
            },
            ValidationErrorCode::RuleViolation,
        ),
        (
            "entrench_embarked",
            GroundAction::EntrenchUnit {
                unit_id: slug("canada_infantry_1"),
            },
            ValidationErrorCode::RuleViolation,
        ),
    ];
    for (label, ground_action, expected_code) in cases {
        let error = validate_live(&world, &ground_turn_action(ground_action))
            .expect_err(&format!("{label}: must fail"));
        assert_eq!(error.code(), expected_code, "{label}");
    }
}

/// Verifies `MoveUnit` geometry, sea-hex rejection, unit ownership, friendly intermediate transit
/// vs terminal occupancy, spotted hostile/non-belligerent occupancy, MP budget, and fuel shortage
/// (`G-3`).
#[test]
fn validator_move_unit_checks_geometry_terrain_occupancy_and_resources() {
    let mut bundle = sandbox_bundle();
    add_prewar_italy(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 24).expect("world");
    spawn_land_unit(
        &mut world,
        "uk_transit_ally",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(3, 1),
        10_000,
        0,
    );
    spawn_land_unit(
        &mut world,
        "uk_port_guard",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(3, 5),
        10_000,
        0,
    );
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(2, 0), 4, false)
        .expect("place spotted German occupant at (2, 0)");
    world
        .move_ground_unit(&slug("italy_infantry_1"), sandbox_hex_id(3, 2), 4, false)
        .expect("place spotted non-belligerent Italian occupant at (3, 2)");

    let cases = [
        (
            "empty_path",
            GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![],
            },
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "revisit_start_hex",
            GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1), HexCoord::new(2, 1)],
            },
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "duplicate_path_hex",
            GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![
                    HexCoord::new(3, 1),
                    HexCoord::new(4, 1),
                    HexCoord::new(3, 1),
                ],
            },
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "non_adjacent_step",
            GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(4, 1)],
            },
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "out_of_bounds_step",
            GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(99, 0)],
            },
            ValidationErrorCode::OutOfBounds,
        ),
        (
            "adjacent_sea_hex",
            GroundAction::MoveUnit {
                unit_id: slug("uk_port_guard"),
                path: vec![HexCoord::new(4, 5)],
            },
            ValidationErrorCode::InvalidTerrain,
        ),
        (
            "terminal_friendly_occupied",
            GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
            ValidationErrorCode::TargetOccupied,
        ),
        (
            "spotted_hostile_occupant",
            GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(2, 0)],
            },
            ValidationErrorCode::TargetOccupied,
        ),
        (
            "spotted_non_belligerent_occupant",
            GroundAction::MoveUnit {
                unit_id: slug("uk_armor_1"),
                path: vec![HexCoord::new(3, 2)],
            },
            ValidationErrorCode::TargetOccupied,
        ),
        (
            "unknown_unit",
            GroundAction::MoveUnit {
                unit_id: slug("nonexistent_unit"),
                path: vec![HexCoord::new(3, 1)],
            },
            ValidationErrorCode::UnknownVisibleEntity,
        ),
        (
            "other_power_same_side_unit",
            GroundAction::MoveUnit {
                unit_id: slug("usa_infantry_1"),
                path: vec![HexCoord::new(2, 5)],
            },
            ValidationErrorCode::NotOwnedByActivePower,
        ),
        (
            "exceeds_movement_points",
            GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![
                    HexCoord::new(3, 1),
                    HexCoord::new(4, 1),
                    HexCoord::new(5, 1),
                    HexCoord::new(6, 1),
                    HexCoord::new(7, 1),
                ],
            },
            ValidationErrorCode::InsufficientMovementPoints,
        ),
    ];
    for (label, ground_action, expected_code) in cases {
        let error = validate_live(&world, &ground_turn_action(ground_action))
            .expect_err(&format!("{label}: must fail"));
        assert_eq!(error.code(), expected_code, "{label}");
    }

    // Move German unit away from (2, 0) so (3, 1) is not in ZOC, verifying friendly transit succeeds.
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(9, 1), 4, false)
        .expect("park german unit");
    assert!(
        validate_live(
            &world,
            &ground_turn_action(GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1), HexCoord::new(4, 1)],
            })
        )
        .is_ok(),
        "friendly-occupied intermediate transit must be permitted"
    );

    // Mechanized fuel shortage returns InsufficientResources.
    world
        .set_power_economy(
            &slug("uk"),
            PowerEconomyState {
                materials: Default::default(),
                fuel: 0,
                manpower: 1_000,
                available_ic: 0,
                last_ic_headroom_bps: 0,
            },
        )
        .expect("zero UK fuel");
    let fuel_error = validate_live(
        &world,
        &ground_turn_action(GroundAction::MoveUnit {
            unit_id: slug("uk_armor_1"),
            path: vec![HexCoord::new(2, 3)],
        }),
    )
    .expect_err("zero fuel mechanized move must fail");
    assert_eq!(
        fuel_error.code(),
        ValidationErrorCode::InsufficientResources
    );
}

/// Verifies `MoveUnit` diplomatic rules: valid adjacent path into neutral Norway returns
/// `BelligerentRequired`, same-side non-belligerent occupant (`usa_infantry_1` on UK-owned
/// `(3, 2)`) returns `BelligerentRequired` on both terminal entry and intermediate transit, and
/// capitulated territory returns `RuleViolation` before `BelligerentRequired` (`G-3`).
#[test]
fn validator_move_unit_enforces_diplomatic_and_same_side_occupant_precedence() {
    let mut world = sandbox_world(25);
    // Place pre-war same-side usa_infantry_1 on UK-owned (3, 2) so territory access succeeds and
    // the occupant belligerency guard fires directly on both terminal and transit paths.
    world
        .move_ground_unit(&slug("usa_infantry_1"), sandbox_hex_id(3, 2), 4, false)
        .expect("place pre-war USA unit on UK-owned (3, 2)");

    let diplomatic_cases = [
        (
            "enter_unaligned_neutral_norway_adjacent_path",
            GroundAction::MoveUnit {
                unit_id: slug("uk_armor_1"),
                path: vec![
                    HexCoord::new(2, 3),
                    HexCoord::new(2, 4),
                    HexCoord::new(1, 4),
                ],
            },
            ValidationErrorCode::BelligerentRequired,
        ),
        (
            "terminal_same_side_non_belligerent_occupant",
            GroundAction::MoveUnit {
                unit_id: slug("uk_armor_1"),
                path: vec![HexCoord::new(3, 2)],
            },
            ValidationErrorCode::BelligerentRequired,
        ),
        (
            "intermediate_transit_same_side_non_belligerent_occupant",
            GroundAction::MoveUnit {
                unit_id: slug("uk_armor_1"),
                path: vec![HexCoord::new(3, 2), HexCoord::new(4, 2)],
            },
            ValidationErrorCode::BelligerentRequired,
        ),
    ];
    for (label, ground_action, expected_code) in diplomatic_cases {
        let error = validate_live(&world, &ground_turn_action(ground_action))
            .expect_err(&format!("{label}: must fail"));
        assert_eq!(error.code(), expected_code, "{label}");
    }

    // Capitulated territory must return RuleViolation BEFORE BelligerentRequired even for pre-war USA.
    let mut capitulated_world = sandbox_world(26);
    capitulated_world
        .capitulate_nation(&minor_nation("norway"))
        .expect("capitulate norway");
    capitulated_world
        .advance_turn(1, PlayableSide::Allies, slug("usa"))
        .expect("switch to non-belligerent USA");
    let precedence_error = validate_live(
        &capitulated_world,
        &ground_turn_action(GroundAction::MoveUnit {
            unit_id: slug("usa_infantry_1"),
            path: vec![HexCoord::new(1, 4)],
        }),
    )
    .expect_err("entering capitulated minor hex must fail");
    assert_eq!(
        precedence_error.code(),
        ValidationErrorCode::RuleViolation,
        "capitulated territory must return RuleViolation before BelligerentRequired"
    );
}

/// Verifies `MoveUnit` rejects intermediate spotted enemy ZOC, allows terminal spotted enemy ZOC,
/// and never leaks unseen enemy units, unseen ZOC, or unseen `air_interdiction` (`G-3`, `INV-2`).
#[test]
fn validator_move_unit_checks_spotted_zoc_and_fow_zero_oracle() {
    let mut zoc_world = sandbox_world(27);
    zoc_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(4, 1), 4, false)
        .expect("place spotted German unit at (4, 1)");
    assert!(
        FowSession::new(zoc_world.clone())
            .active_fow_view()
            .expect("active view")
            .is_hex_visible(sandbox_hex_id(4, 1))
    );
    let intermediate_zoc_error = validate_live(
        &zoc_world,
        &ground_turn_action(GroundAction::MoveUnit {
            unit_id: slug("uk_infantry_1"),
            path: vec![HexCoord::new(3, 1), HexCoord::new(3, 2)],
        }),
    )
    .expect_err("intermediate spotted enemy ZOC step must fail");
    assert_eq!(
        intermediate_zoc_error.code(),
        ValidationErrorCode::InsufficientMovementPoints
    );
    assert!(
        validate_live(
            &zoc_world,
            &ground_turn_action(GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            })
        )
        .is_ok(),
        "terminal spotted enemy ZOC step must be permitted"
    );

    let mut fow_world = sandbox_world(28);
    // Seed uk_armor_1 with exact 4 MP (matching the 4-step visible Plains cost with zero slack)
    // so leaking unseen air_interdiction (+1 MP -> 5 > 4) fails validation immediately.
    fow_world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(3, 2), 4, false)
        .expect("move uk_armor_1 to (3, 2) with exact 4 MP");
    fow_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(7, 2), 4, false)
        .expect("place unseen German unit at (7, 2)");
    fow_world
        .set_hex_air_interdiction(sandbox_hex_id(6, 2), 80)
        .expect("set unseen air interdiction on (6, 2)");
    let fow_session = FowSession::new(fow_world.clone());
    let fow_view = fow_session.active_fow_view().expect("active view");
    assert!(!fow_view.is_hex_visible(sandbox_hex_id(6, 2)));
    assert!(!fow_view.is_hex_visible(sandbox_hex_id(7, 2)));
    assert!(
        validate_live(
            &fow_world,
            &ground_turn_action(GroundAction::MoveUnit {
                unit_id: slug("uk_armor_1"),
                path: vec![
                    HexCoord::new(4, 2),
                    HexCoord::new(5, 2),
                    HexCoord::new(6, 2),
                    HexCoord::new(7, 2),
                ],
            })
        )
        .is_ok(),
        "validator must never leak unseen enemy, unseen ZOC, or unseen interdiction"
    );
}

/// Verifies `AttackHex` bounds, sea-hex, adjacency (against an already-spotted enemy), empty-hex,
/// friendly-target, belligerency, and mechanized fuel guards (`G-3`).
#[test]
fn validator_attack_hex_enforces_targeting_diplomacy_and_fuel_guards() {
    let mut bundle = sandbox_bundle();
    add_prewar_italy(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 29).expect("world");
    spawn_land_unit(
        &mut world,
        "uk_port_attacker",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(3, 5),
        10_000,
        0,
    );
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place spotted German unit at (3, 1)");
    world
        .move_ground_unit(&slug("italy_infantry_1"), sandbox_hex_id(3, 2), 4, false)
        .expect("place spotted non-belligerent Italian unit at (3, 2)");
    assert!(
        FowSession::new(world.clone())
            .active_fow_view()
            .expect("active view")
            .is_hex_visible(sandbox_hex_id(3, 1)),
        "(3, 1) must be spotted so non-adjacent AttackHex fails strictly on hex_distance != 1"
    );

    let attack_cases = [
        (
            "attack_out_of_bounds",
            GroundAction::AttackHex {
                attacker_id: slug("uk_infantry_1"),
                target_hex: HexCoord::new(50, 50),
            },
            ValidationErrorCode::OutOfBounds,
        ),
        (
            "attack_adjacent_sea_hex",
            GroundAction::AttackHex {
                attacker_id: slug("uk_port_attacker"),
                target_hex: HexCoord::new(4, 5),
            },
            ValidationErrorCode::InvalidTerrain,
        ),
        (
            "attack_non_adjacent_spotted_enemy",
            GroundAction::AttackHex {
                attacker_id: slug("uk_port_attacker"),
                target_hex: HexCoord::new(3, 1),
            },
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "attack_empty_hex",
            GroundAction::AttackHex {
                attacker_id: slug("uk_infantry_1"),
                target_hex: HexCoord::new(2, 0),
            },
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "attack_friendly_unit",
            GroundAction::AttackHex {
                attacker_id: slug("uk_infantry_1"),
                target_hex: HexCoord::new(2, 2),
            },
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "attack_non_belligerent_italy",
            GroundAction::AttackHex {
                attacker_id: slug("uk_armor_1"),
                target_hex: HexCoord::new(3, 2),
            },
            ValidationErrorCode::BelligerentRequired,
        ),
    ];
    for (label, ground_action, expected_code) in attack_cases {
        let error = validate_live(&world, &ground_turn_action(ground_action))
            .expect_err(&format!("{label}: must fail"));
        assert_eq!(error.code(), expected_code, "{label}");
    }
    assert!(
        validate_live(
            &world,
            &ground_turn_action(GroundAction::AttackHex {
                attacker_id: slug("uk_infantry_1"),
                target_hex: HexCoord::new(3, 1),
            })
        )
        .is_ok()
    );

    // Mechanized AttackHex requires attack_fuel_cost(4) == 2; fuel == 1 must fail.
    world
        .move_ground_unit(&slug("germany_armor_1"), sandbox_hex_id(2, 3), 5, false)
        .expect("place spotted German unit adjacent to uk_armor_1");
    let mut low_fuel_economy = world.economy().stockpiles["uk"].clone();
    low_fuel_economy.fuel = 1;
    world
        .set_power_economy(&slug("uk"), low_fuel_economy)
        .expect("set UK fuel = 1");
    assert_eq!(
        validate_live(
            &world,
            &ground_turn_action(GroundAction::AttackHex {
                attacker_id: slug("uk_armor_1"),
                target_hex: HexCoord::new(2, 3),
            })
        )
        .expect_err("low-fuel mechanized AttackHex must fail")
        .code(),
        ValidationErrorCode::InsufficientResources
    );
}

/// Verifies `EntrenchUnit` rejects units at `MAX_ENTRENCHMENT` with `RuleViolation` and units
/// with zero remaining MP with `InsufficientMovementPoints` (`G-3`).
#[test]
fn validator_entrench_unit_enforces_max_entrenchment_and_mp_guards() {
    let mut world = sandbox_world(29);
    world
        .entrench_ground_unit(&slug("uk_infantry_1"), MAX_ENTRENCHMENT, false)
        .expect("entrench to max");
    assert_eq!(
        validate_live(
            &world,
            &ground_turn_action(GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            })
        )
        .expect_err("max entrenchment must fail")
        .code(),
        ValidationErrorCode::RuleViolation
    );
    world
        .set_ground_unit_mp_and_acted(&slug("uk_armor_1"), 0, false)
        .expect("zero armor MP");
    assert_eq!(
        validate_live(
            &world,
            &ground_turn_action(GroundAction::EntrenchUnit {
                unit_id: slug("uk_armor_1"),
            })
        )
        .expect_err("zero MP entrench must fail")
        .code(),
        ValidationErrorCode::InsufficientMovementPoints
    );
}

/// Verifies `MoveFieldHq` ownership, geometry, territory, occupancy, spotted ZOC, and unseen ZOC
/// validation rules in an isolated fixture where every failing case hits its exact single guard
/// (`G-3`, `INV-2`).
#[test]
fn validator_move_field_hq_enforces_ownership_occupancy_and_zoc_precedence() {
    let mut bundle = sandbox_bundle();
    add_prewar_italy(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 30).expect("world");

    world
        .add_field_hq(
            slug("usa_hq_atlantic"),
            slug("usa"),
            slug("usa_theater_atlantic"),
            sandbox_hex_id(0, 5),
        )
        .expect("add USA FieldHq");
    // Vacate (2, 1) so spotted German unit at (3, 1) projects ZOC onto unoccupied (2, 1), while
    // keeping UK-owned (1, 2) and (0, 1) completely outside German ZOC!
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(1, 0), 4, false)
        .expect("vacate (2, 1)");
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place spotted German unit at (3, 1)");
    world
        .move_ground_unit(&slug("italy_infantry_1"), sandbox_hex_id(1, 2), 4, false)
        .expect(
            "place spotted cross-side non-belligerent Italian occupant at ZOC-free UK hex (1, 2)",
        );
    spawn_land_unit(
        &mut world,
        "germany_hq_occupant",
        "infantry_div",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(3, 4),
        10_000,
        0,
    );
    world
        .move_ground_unit(&slug("usa_infantry_1"), sandbox_hex_id(0, 1), 4, false)
        .expect("place same-side non-belligerent USA occupant at ZOC-free UK hex (0, 1)");
    world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate canada for capitulated-owner guard");

    world
        .set_hex_owner(sandbox_hex_id(5, 0), Some(major_nation("germany")))
        .expect("germany owns (5, 0)");
    world
        .set_hex_owner(sandbox_hex_id(7, 1), Some(major_nation("uk")))
        .expect("uk owns distance-6 (7, 1)");
    world
        .set_hex_owner(sandbox_hex_id(8, 0), Some(major_nation("uk")))
        .expect("uk owns distance-7 (8, 0)");
    world
        .set_hex_owner(sandbox_hex_id(8, 1), Some(major_nation("germany")))
        .expect("germany owns unseen (8, 1)");
    world
        .move_ground_unit(&slug("germany_armor_1"), sandbox_hex_id(8, 1), 5, false)
        .expect("place unseen German armor at (8, 1)");
    assert!(
        !FowSession::new(world.clone())
            .active_fow_view()
            .expect("active view")
            .is_hex_visible(sandbox_hex_id(8, 1))
    );

    let field_hq_cases = [
        (
            "unknown_hq",
            GroundAction::MoveFieldHq {
                command_node_id: slug("missing_hq"),
                target_hex: HexCoord::new(2, 0),
            },
            ValidationErrorCode::UnknownVisibleEntity,
        ),
        (
            "other_power_same_side_hq",
            GroundAction::MoveFieldHq {
                command_node_id: slug("usa_hq_atlantic"),
                target_hex: HexCoord::new(2, 0),
            },
            ValidationErrorCode::NotOwnedByActivePower,
        ),
        (
            "not_field_hq_kind",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_theater_west"),
                target_hex: HexCoord::new(2, 0),
            },
            ValidationErrorCode::InvalidCommandNode,
        ),
        (
            "out_of_bounds_target",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(50, 50),
            },
            ValidationErrorCode::OutOfBounds,
        ),
        (
            "sea_hex_target",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(4, 5),
            },
            ValidationErrorCode::InvalidTerrain,
        ),
        (
            "same_hex_target",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(1, 1),
            },
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "distance_seven_exceeds_six",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(8, 0),
            },
            ValidationErrorCode::InsufficientMovementPoints,
        ),
        (
            "unowned_destination",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(5, 1),
            },
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "capitulated_owner_destination",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(0, 2),
            },
            ValidationErrorCode::RuleViolation,
        ),
        (
            "hostile_owner_destination",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(5, 0),
            },
            ValidationErrorCode::RuleViolation,
        ),
        (
            "non_belligerent_same_side_owner",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(1, 5),
            },
            ValidationErrorCode::BelligerentRequired,
        ),
        (
            "same_side_non_belligerent_occupant_on_uk_hex",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(0, 1),
            },
            ValidationErrorCode::BelligerentRequired,
        ),
        (
            "spotted_cross_side_non_belligerent_occupant_outside_zoc",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(1, 2),
            },
            ValidationErrorCode::TargetOccupied,
        ),
        (
            "spotted_hostile_occupant_outside_zoc",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(3, 4),
            },
            ValidationErrorCode::TargetOccupied,
        ),
        (
            "spotted_enemy_zoc",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(2, 1),
            },
            ValidationErrorCode::RuleViolation,
        ),
    ];
    for (label, ground_action, expected_code) in field_hq_cases {
        let error = validate_live(&world, &ground_turn_action(ground_action))
            .expect_err(&format!("{label}: must fail"));
        assert_eq!(error.code(), expected_code, "{label}");
    }

    assert!(
        validate_live(
            &world,
            &ground_turn_action(GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(7, 1),
            })
        )
        .is_ok(),
        "distance-6 friendly-owned hex in unseen enemy ZOC must validate Ok"
    );
}

/// Verifies `ReassignCommand` enforces entity existence, active-power ownership, and operational
/// destination command-node rules (`G-3`).
#[test]
fn validator_reassign_command_enforces_ownership_and_operational_node_rules() {
    let world = sandbox_world(31);
    let cases = [
        (
            "unknown_target_entity",
            GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("missing_unit"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
            },
            ValidationErrorCode::UnknownVisibleEntity,
        ),
        (
            "other_power_same_side_target",
            GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("usa_infantry_1"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
            },
            ValidationErrorCode::NotOwnedByActivePower,
        ),
        (
            "national_high_command_destination",
            GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                },
                new_command_node_id: slug("uk_high_command"),
            },
            ValidationErrorCode::InvalidCommandNode,
        ),
        (
            "other_power_destination_command_node",
            GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                },
                new_command_node_id: slug("usa_theater_atlantic"),
            },
            ValidationErrorCode::InvalidCommandNode,
        ),
    ];
    for (label, ground_action, expected_code) in cases {
        let error = validate_live(&world, &ground_turn_action(ground_action))
            .expect_err(&format!("{label}: must fail"));
        assert_eq!(error.code(), expected_code, "{label}");
    }

    assert!(
        validate_live(
            &world,
            &ground_turn_action(GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
            })
        )
        .is_ok()
    );
}

/// Regression test (`CODE-002`): `AttackHex` validation rejects a spotted belligerent minor whose
/// controlling major power has capitulated with `RuleViolation` (preventing engine-layer failure
/// in `GroundSliceEngine::apply_action`), while allowing attacks when its controller is active
/// (`G-3`, `INV-3`).
#[test]
fn validator_attack_hex_rejects_spotted_minor_with_capitulated_controller_and_allows_active_controller()
 {
    let mut world = sandbox_world(64);
    world
        .align_or_spawn_minor_nation(
            &slug("poland"),
            &slug("germany"),
            Some(slug("germany_theater_west")),
        )
        .expect("align poland under germany");
    spawn_land_unit(
        &mut world,
        "poland_infantry_1",
        "infantry_div",
        minor_nation("poland"),
        "germany_theater_west",
        HexCoord::new(3, 1),
        10_000,
        0,
    );
    let attack_action = ground_turn_action(GroundAction::AttackHex {
        attacker_id: slug("uk_infantry_1"),
        target_hex: HexCoord::new(3, 1),
    });

    assert!(
        validate_live(&world, &attack_action).is_ok(),
        "AttackHex against spotted belligerent minor with active controller must validate Ok"
    );

    world
        .capitulate_nation(&major_nation("germany"))
        .expect("capitulate controlling major power germany");
    let poland_state = &world.diplomacy_weather().minor_nations["poland"];
    assert!(poland_state.spawned && !poland_state.capitulated && poland_state.belligerent);

    let validation_error = validate_live(&world, &attack_action)
        .expect_err("AttackHex against minor with capitulated controller must fail validation");
    assert_eq!(validation_error.code(), ValidationErrorCode::RuleViolation);

    let mut engine = ground_and_supply::GroundSliceEngine::new(world).expect("init engine");
    let apply_error = fog_of_war::SimulationEngine::apply_action(&mut engine, &attack_action)
        .expect_err("apply_action must reject via Validation(RuleViolation), not Engine");
    assert!(
        matches!(
            apply_error,
            fog_of_war::ApplyActionError::Validation(ref error)
                if error.code() == ValidationErrorCode::RuleViolation
        ),
        "expected ApplyActionError::Validation(RuleViolation), got {apply_error:?}"
    );
}

/// Regression test (`CODE-005`): `MoveFieldHq` validation accepts relocating onto a ZOC-free
/// UK-owned hex occupied by a friendly-access ground unit (`G-3`).
#[test]
fn validator_move_field_hq_accepts_friendly_access_occupied_hex() {
    let world = sandbox_world(65);
    assert_eq!(
        world.ground_unit_at(sandbox_hex_id(2, 1)),
        Some(&slug("uk_infantry_1"))
    );
    assert!(
        validate_live(
            &world,
            &ground_turn_action(GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(2, 1),
            })
        )
        .is_ok(),
        "MoveFieldHq onto ZOC-free UK-owned hex occupied by friendly uk_infantry_1 must pass"
    );
}

/// Regression test (`CODE-005`): `ReassignCommand` validation accepts all four
/// `CommandableEntityRef` variants targeting a same-power `FieldHq` and rejects an unknown
/// command node with `InvalidCommandNode` (`G-3`).
#[test]
fn validator_reassign_command_supports_all_entity_variants_field_hq_and_unknown_node() {
    let mut world = sandbox_world(66);
    world
        .assemble_task_force(
            slug("uk_task_force_1"),
            major_nation("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 5),
            &[slug("uk_transport_1")],
        )
        .expect("assemble UK task force for ReassignCommand validation");

    let valid_cases = [
        (
            "ground_unit_to_field_hq",
            CommandableEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
        ),
        (
            "port_ship_to_field_hq",
            CommandableEntityRef::PortShip {
                id: slug("uk_destroyer_1"),
            },
        ),
        (
            "task_force_to_field_hq",
            CommandableEntityRef::TaskForce {
                id: slug("uk_task_force_1"),
            },
        ),
        (
            "air_wing_to_field_hq",
            CommandableEntityRef::AirWing {
                id: slug("uk_air_wing_1"),
            },
        ),
    ];
    for (label, target) in valid_cases {
        assert!(
            validate_live(
                &world,
                &ground_turn_action(GroundAction::ReassignCommand {
                    target,
                    new_command_node_id: slug("uk_hq_west"),
                })
            )
            .is_ok(),
            "{label}: must validate Ok"
        );
    }

    let unknown_error = validate_live(
        &world,
        &ground_turn_action(GroundAction::ReassignCommand {
            target: CommandableEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
            new_command_node_id: slug("missing_command_node"),
        }),
    )
    .expect_err("unknown destination command node must fail validation");
    assert_eq!(
        unknown_error.code(),
        ValidationErrorCode::InvalidCommandNode
    );
}
