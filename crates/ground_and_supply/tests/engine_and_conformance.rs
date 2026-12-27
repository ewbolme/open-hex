//! `GroundSliceEngine` lifecycle, lossless `GroundError -> FowError` conversion, `testkit`
//! `SimulationEngine` conformance suite, `action_seq` commit discipline, multi-power multi-round
//! land playthrough, same-round weather stability, and `PHASE_SIDE_HALF_TRANSIENT_CLEAR`
//! end-of-side-half clearing tests (`G-6`, `INV-3`, `INV-6`).

mod common;

use common::{
    major_nation, predict_weather_state, sandbox_bundle, sandbox_hex_id, sandbox_world, slug,
    with_action_seq,
};
use fog_of_war::testkit::{
    ConformanceFixture, EngineCapabilities, run_simulation_engine_conformance_suite,
};
use fog_of_war::{ApplyActionError, FowError, FowErrorCode, SimulationEngine};
use ground_and_supply::{GroundError, GroundErrorCode, GroundSliceEngine};
use sim_core::{
    CommandableEntityRef, GroundAction, HexCoord, HexRect, PlayableSide, StaticScenario,
    TurnAction, WeatherState, WorldState,
};

/// Verifies lossless `GroundError -> FowError` mapping across every `GroundErrorCode` variant
/// (`G-6`).
#[test]
fn ground_error_converts_losslessly_into_fow_error() {
    let cases = [
        (
            "max_rounds_to_match_ended",
            GroundErrorCode::MaxRoundsReached,
            FowErrorCode::MatchEnded,
        ),
        (
            "no_active_powers_to_match_ended",
            GroundErrorCode::NoActivePowers,
            FowErrorCode::MatchEnded,
        ),
        (
            "integer_overflow_preserved",
            GroundErrorCode::IntegerOverflow,
            FowErrorCode::IntegerOverflow,
        ),
        (
            "fow_unknown_side_preserved",
            GroundErrorCode::Fow(FowErrorCode::UnknownSide),
            FowErrorCode::UnknownSide,
        ),
        (
            "fow_stage_violation_preserved",
            GroundErrorCode::Fow(FowErrorCode::StageViolation),
            FowErrorCode::StageViolation,
        ),
        (
            "fow_serialization_preserved",
            GroundErrorCode::Fow(FowErrorCode::SerializationError),
            FowErrorCode::SerializationError,
        ),
        (
            "invalid_turn_to_sim_core_error",
            GroundErrorCode::InvalidTurn,
            FowErrorCode::SimCoreError,
        ),
        (
            "sim_core_error_preserved",
            GroundErrorCode::SimCoreError,
            FowErrorCode::SimCoreError,
        ),
        (
            "precondition_failed_to_sim_core_error",
            GroundErrorCode::PreconditionFailed,
            FowErrorCode::SimCoreError,
        ),
    ];

    for (label, ground_code, expected_fow_code) in cases {
        let converted = FowError::from(GroundError::new(ground_code, "test ground error"));
        assert_eq!(converted.code, expected_fow_code, "{label}");
    }
}

/// Verifies all four `GroundSliceEngine` constructors (`new`, `from_scenario`,
/// `from_static_scenario`, `from_world_unmodified`) honor Turn-1 supply vs zero-mutation restore
/// contracts and align `engine.session()` with `engine.world()` (`G-6`).
#[test]
fn ground_slice_engine_constructors_initialize_or_preserve_world_state() {
    let bundle = sandbox_bundle();
    let static_scenario = StaticScenario::from_bundle(bundle.clone()).expect("static scenario");

    let engine_from_bundle =
        GroundSliceEngine::from_scenario(bundle, 70).expect("from_scenario must succeed");
    let engine_from_static = GroundSliceEngine::from_static_scenario(static_scenario, 70)
        .expect("from_static_scenario must succeed");
    let engine_from_new =
        GroundSliceEngine::new(sandbox_world(70)).expect("GroundSliceEngine::new must succeed");

    assert_eq!(
        engine_from_bundle.state_hash(),
        engine_from_static.state_hash()
    );
    assert_eq!(
        engine_from_bundle.state_hash(),
        engine_from_new.state_hash()
    );
    assert_eq!(
        engine_from_bundle.session().turn(),
        engine_from_bundle.world().turn_meta().turn
    );
    assert_eq!(
        engine_from_bundle.session().active_power(),
        &engine_from_bundle.world().turn_meta().active_power
    );
    assert_eq!(
        engine_from_bundle.session().world().compute_hash(),
        engine_from_bundle.state_hash()
    );
    assert_eq!(
        engine_from_bundle
            .world()
            .hex_dynamic(sandbox_hex_id(0, 0))
            .expect("uk capital")
            .supply_level,
        100,
        "initialized engine must populate Turn-1 supply"
    );

    let mut checkpoint_world = sandbox_world(71);
    checkpoint_world
        .set_hex_supply_level(sandbox_hex_id(0, 0), 42)
        .expect("set sentinel supply 42");
    checkpoint_world
        .set_weather_zone_state(&slug("temperate"), WeatherState::MudRain)
        .expect("set sentinel MudRain");
    let checkpoint_hash = checkpoint_world.compute_hash();

    let unmodified_engine = GroundSliceEngine::from_world_unmodified(checkpoint_world);
    assert_eq!(unmodified_engine.state_hash(), checkpoint_hash);
    assert_eq!(
        unmodified_engine
            .world()
            .hex_dynamic(sandbox_hex_id(0, 0))
            .expect("uk capital")
            .supply_level,
        42
    );
    assert_eq!(
        unmodified_engine.session().world().compute_hash(),
        checkpoint_hash
    );
    unmodified_engine
        .validate_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            },
        })
        .expect("from_world_unmodified must mount live GroundActionValidator");
}

/// Verifies `GroundSliceEngine` passes the shared `fog_of_war::testkit` `SimulationEngine`
/// conformance suite (`G-6`, `INV-6`).
#[test]
fn ground_slice_engine_passes_fog_of_war_conformance_suite() {
    let fixture = ConformanceFixture {
        initial_world: sandbox_world(72),
        capabilities: EngineCapabilities {
            supports_economy: false,
            supports_campaign: false,
            supports_naval_air: false,
        },
        stage2_reassign_action: TurnAction::Ground {
            action: GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
            },
        },
        stage2_economy_action: None,
        stage2_campaign_action: None,
        live_move_action: TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
        },
        live_naval_air_action: None,
        viewport: HexRect {
            min_x: 0,
            min_y: 0,
            max_x: 11,
            max_y: 5,
        },
    };

    run_simulation_engine_conformance_suite(
        |current_fixture| {
            GroundSliceEngine::new(current_fixture.initial_world.clone())
                .expect("GroundSliceEngine::new must succeed for conformance fixture")
        },
        &fixture,
    )
    .expect("GroundSliceEngine must pass fog_of_war SimulationEngine conformance suite");
}

/// Verifies `apply_action` advances `action_seq` strictly on committed actions, leaves state and
/// `action_seq` untouched on validation failure, and fails closed with `IntegerOverflow` when
/// `action_seq == u64::MAX` (`G-6`, `INV-3`).
#[test]
fn ground_slice_engine_enforces_action_seq_commit_and_overflow_guards() {
    let mut engine = GroundSliceEngine::new(sandbox_world(73)).expect("init engine");
    assert_eq!(engine.world().turn_meta().action_seq, 0);

    let pre_reject_hash = engine.state_hash();
    let reject_result = engine.apply_action(&TurnAction::Ground {
        action: GroundAction::MoveUnit {
            unit_id: slug("uk_infantry_1"),
            path: vec![],
        },
    });
    assert!(matches!(
        reject_result,
        Err(ApplyActionError::Validation(_))
    ));
    assert_eq!(engine.world().turn_meta().action_seq, 0);
    assert_eq!(engine.state_hash(), pre_reject_hash);

    engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            },
        })
        .expect("committed EntrenchUnit");
    assert_eq!(engine.world().turn_meta().action_seq, 1);

    let max_seq_world = with_action_seq(engine.world(), u64::MAX);
    let mut overflow_engine = GroundSliceEngine::from_world_unmodified(max_seq_world);
    let overflow_hash = overflow_engine.state_hash();
    let overflow_error = overflow_engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("uk_armor_1"),
            },
        })
        .expect_err("u64::MAX action_seq must fail");
    assert!(matches!(
        overflow_error,
        ApplyActionError::Engine(ref fow_error) if fow_error.code == FowErrorCode::IntegerOverflow
    ));
    assert_eq!(overflow_engine.state_hash(), overflow_hash);
}

/// Verifies multi-power sequential turn progression (`uk -> usa -> germany -> Turn 2 uk`),
/// preservation of non-`Clear` Turn-1 weather across same-round transitions before rolling at
/// Turn 2, full readiness and MP restoration, normal end-of-side-half transient reveal clearing,
/// and `MaxRoundsReached -> MatchEnded` with zero mutation (`G-6`, `INV-6`).
#[test]
fn ground_slice_engine_runs_multi_power_round_cadence_preserving_same_round_weather() {
    let mut bundle = sandbox_bundle();
    bundle.meta.calendar.max_rounds = 2;
    bundle
        .weather
        .zones
        .get_mut("temperate")
        .expect("temperate")
        .initial_weather = WeatherState::MudRain;
    bundle
        .weather
        .zones
        .get_mut("continental")
        .expect("continental")
        .initial_weather = WeatherState::SnowBlizzard;
    let mut world = WorldState::from_scenario(bundle, 74).expect("world");
    world
        .apply_transient_reveals(&slug("allies"), &[sandbox_hex_id(10, 3)])
        .expect("seed Allies transient reveal");
    let mut engine = GroundSliceEngine::new(world).expect("init engine");

    engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            },
        })
        .expect("UK acts");
    assert_eq!(
        engine.world().entities().ground_units["uk_infantry_1"].movement_points_remaining,
        0
    );

    // Same-round UK -> USA preserves Turn-1 weather and Allies transient reveals.
    let after_uk = engine.end_turn().expect("UK end_turn -> USA");
    assert_eq!(after_uk.completed_turn, 1);
    assert_eq!(after_uk.completed_power, slug("uk"));
    assert_eq!(after_uk.next_turn, 1);
    assert_eq!(after_uk.next_active_side, PlayableSide::Allies);
    assert_eq!(after_uk.next_active_power, slug("usa"));
    assert!(!after_uk.transient_reveals_cleared);
    assert_eq!(
        engine.world().diplomacy_weather().weather_zones["temperate"],
        WeatherState::MudRain
    );
    assert_eq!(
        engine.world().diplomacy_weather().weather_zones["continental"],
        WeatherState::SnowBlizzard
    );
    assert!(
        engine
            .world()
            .transient_reveals()
            .get("allies")
            .is_some_and(|hexes| hexes.contains(&sandbox_hex_id(10, 3)))
    );

    // Same-round USA -> Germany clears Allies transient reveals while preserving Turn-1 weather.
    let after_usa = engine.end_turn().expect("USA end_turn -> Germany");
    assert_eq!(after_usa.next_turn, 1);
    assert_eq!(after_usa.next_active_side, PlayableSide::Axis);
    assert_eq!(after_usa.next_active_power, slug("germany"));
    assert!(after_usa.transient_reveals_cleared);
    assert!(!engine.world().transient_reveals().contains_key("allies"));
    assert_eq!(
        engine.world().diplomacy_weather().weather_zones["temperate"],
        WeatherState::MudRain
    );
    assert_eq!(
        engine.world().diplomacy_weather().weather_zones["continental"],
        WeatherState::SnowBlizzard
    );

    // Round rollover Germany -> Turn 2 UK rolls weather and restores full MP + readiness.
    let after_germany = engine.end_turn().expect("Germany end_turn -> Turn 2 UK");
    assert_eq!(after_germany.next_turn, 2);
    assert_eq!(after_germany.next_active_side, PlayableSide::Allies);
    assert_eq!(after_germany.next_active_power, slug("uk"));
    assert!(after_germany.transient_reveals_cleared);
    let refreshed_infantry = &engine.world().entities().ground_units["uk_infantry_1"];
    assert!(!refreshed_infantry.has_acted);
    assert_eq!(refreshed_infantry.movement_points_remaining, 4);
    assert_eq!(
        engine.world().diplomacy_weather().weather_zones["temperate"],
        predict_weather_state(74, 2, "temperate", [4_000, 4_000, 1_000, 1_000])
    );

    let _ = engine.end_turn().expect("Turn 2 UK -> USA");
    let _ = engine.end_turn().expect("Turn 2 USA -> Germany");
    let pre_max_hash = engine.state_hash();
    let max_rounds_error = engine
        .end_turn()
        .expect_err("exceeding max_rounds must return MatchEnded");
    assert_eq!(max_rounds_error.code, FowErrorCode::MatchEnded);
    assert_eq!(engine.state_hash(), pre_max_hash);
    engine.world().verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `PHASE_SIDE_HALF_TRANSIENT_CLEAR` clears the side's transient reveals immediately when
/// all later same-side major powers have capitulated (`G-6`, `INV-6`).
#[test]
fn ground_slice_engine_clears_transient_reveals_early_when_later_same_side_power_capitulated() {
    let mut capitulated_world = sandbox_world(75);
    capitulated_world
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate usa");
    capitulated_world
        .apply_transient_reveals(&slug("allies"), &[sandbox_hex_id(10, 3)])
        .expect("seed Allies transient reveal");
    let mut capitulated_engine =
        GroundSliceEngine::new(capitulated_world).expect("init capitulated_engine");
    let capitulated_end_turn = capitulated_engine
        .end_turn()
        .expect("UK end_turn skips capitulated USA");
    assert_eq!(capitulated_end_turn.next_active_power, slug("germany"));
    assert!(capitulated_end_turn.transient_reveals_cleared);
    assert!(
        !capitulated_engine
            .world()
            .transient_reveals()
            .contains_key("allies")
    );
}

/// Verifies `GroundSliceEngine::end_turn` returns `FowErrorCode::MatchEnded` with zero mutation
/// when all playable major powers have capitulated (`G-6`, `INV-3`).
#[test]
fn ground_slice_engine_returns_match_ended_when_no_active_powers_remain() {
    let mut no_powers_world = sandbox_world(76);
    for power_slug in ["uk", "usa", "germany"] {
        no_powers_world
            .capitulate_nation(&major_nation(power_slug))
            .expect("capitulate playable major power");
    }
    let mut no_powers_engine = GroundSliceEngine::from_world_unmodified(no_powers_world);
    let no_powers_hash = no_powers_engine.state_hash();
    let no_powers_error = no_powers_engine
        .end_turn()
        .expect_err("zero active powers must return MatchEnded");
    assert_eq!(no_powers_error.code, FowErrorCode::MatchEnded);
    assert_eq!(no_powers_engine.state_hash(), no_powers_hash);
}
