//! Native and `wasm32-unknown-unknown` cross-architecture determinism and panic-free parity
//! suite verifying bit-identical calendar/weather progression, two-pass supply maps, seeded
//! ground combat outcomes, and multi-turn `GroundSliceEngine` vs independent `sim_core` reference
//! `WorldStateHash` parity (`INV-1`, `G-1`, `G-2`, `G-5`, `G-6`).

mod common;

use std::collections::BTreeMap;

use common::{
    major_nation, predict_base_combat_losses, predict_weather_state, sandbox_bundle,
    sandbox_hex_id, sandbox_world, slug,
};
use fog_of_war::{CombatDomain, FowError, FowSession, SimulationEngine, ValidationErrorCode};
use ground_and_supply::{
    CalendarDate, GroundActionValidator, GroundCombatRequest, GroundErrorCode, GroundSliceEngine,
    PHASE_GROUND_COMBAT, calendar_date_for_turn, compute_next_turn_cursor, execute_ground_action,
    initialize_land_state, recompute_supply, resolve_ground_combat, roll_round_weather,
    run_land_turn_transition, season_for_turn,
};
use scenario_schema::{CanonicalHexOverride, GroundUnitPlacement, MapBundle};
use sim_core::{
    CalendarSpec, CommandNodeKind, CommandableEntityRef, GroundAction, GroundUnitLocation,
    HexCoord, HexId, PlayableSide, ScenarioBundle, Season, TerrainType, TurnAction, WeatherState,
    WorldState, WorldStateHash,
};

/// Width of the compact `6x2` playthrough map used for closed-form reference hash verification.
const PLAYTHROUGH_WIDTH: u16 = 6;
/// Height of the compact `6x2` playthrough map used for closed-form reference hash verification.
const PLAYTHROUGH_HEIGHT: u16 = 2;

/// Computes row-major [`HexId`] on the `6x2` playthrough map.
const fn playthrough_hex_id(column: u16, row: u16) -> HexId {
    HexId((row as u32) * (PLAYTHROUGH_WIDTH as u32) + (column as u32))
}

/// Builds the compact `6x2` land-only [`MapBundle`] for the analytical Turn-2 playthrough.
fn playthrough_map() -> MapBundle {
    let hex_overrides = BTreeMap::from([
        (
            playthrough_hex_id(0, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                city_name: Some("London".to_owned()),
                victory_points: 10,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            playthrough_hex_id(1, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            playthrough_hex_id(4, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            playthrough_hex_id(5, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                city_name: Some("Berlin".to_owned()),
                victory_points: 10,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            playthrough_hex_id(0, 1),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("usa")),
                city_name: Some("Washington".to_owned()),
                victory_points: 10,
                ..CanonicalHexOverride::default()
            },
        ),
    ]);
    MapBundle {
        width: PLAYTHROUGH_WIDTH,
        height: PLAYTHROUGH_HEIGHT,
        default_terrain: TerrainType::Plains,
        default_weather_zone: slug("temperate"),
        default_sea_zone_id: None,
        sea_zones: BTreeMap::new(),
        hex_overrides,
    }
}

/// Builds a compact `6x2` land-only [`ScenarioBundle`] (`uk`, pre-war `usa`, `germany`) by
/// trimming [`sandbox_bundle`] so Turn-2 state and supply have a closed-form `sim_core` reference.
fn playthrough_bundle() -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle.meta.scenario_id = "ground_wasm_playthrough".to_owned();
    bundle.meta.calendar.max_rounds = 12;
    bundle.map = playthrough_map();
    bundle
        .weather
        .zones
        .retain(|zone_id, _| zone_id.as_str() == "temperate");
    bundle
        .factions
        .sides
        .retain(|side_id, _| matches!(side_id.as_str(), "allies" | "axis"));
    bundle.factions.minor_nations.clear();
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .capital_hex = HexCoord::new(0, 1);
    bundle
        .factions
        .major_powers
        .get_mut("germany")
        .expect("germany")
        .capital_hex = HexCoord::new(5, 0);
    bundle
        .unit_types
        .ground
        .retain(|unit_type_id, _| unit_type_id.as_str() == "infantry_div");
    bundle.unit_types.naval.clear();
    bundle.unit_types.air.clear();
    bundle.tech.tracks.clear();

    bundle.oob.command_nodes.remove("germany_hq_front");
    bundle
        .oob
        .command_nodes
        .get_mut("uk_hq_west")
        .expect("uk_hq_west")
        .kind = CommandNodeKind::FieldHq {
        hex: HexCoord::new(0, 0),
    };
    bundle.oob.port_ships.clear();
    bundle.oob.air_wings.clear();
    bundle.oob.ground_units = BTreeMap::from([
        (
            slug("uk_infantry_1"),
            GroundUnitPlacement {
                unit_type_id: slug("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_hq_west"),
                hex: HexCoord::new(1, 0),
                strength_bps: 10_000,
                experience_bps: 0,
            },
        ),
        (
            slug("uk_garrison_1"),
            GroundUnitPlacement {
                unit_type_id: slug("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                hex: HexCoord::new(0, 0),
                strength_bps: 10_000,
                experience_bps: 0,
            },
        ),
        (
            slug("germany_infantry_1"),
            GroundUnitPlacement {
                unit_type_id: slug("infantry_div"),
                owner_nation: major_nation("germany"),
                command_node_id: slug("germany_theater_west"),
                hex: HexCoord::new(4, 0),
                strength_bps: 10_000,
                experience_bps: 0,
            },
        ),
    ]);
    bundle
}

/// Executes the scripted 2-round playthrough through `GroundSliceEngine`, returning the final
/// `WorldState` and per-checkpoint `WorldStateHash` sequence.
fn run_engine_playthrough(match_seed: u64) -> (WorldState, Vec<WorldStateHash>) {
    let mut engine = GroundSliceEngine::from_scenario(playthrough_bundle(), match_seed)
        .expect("init GroundSliceEngine");
    let mut hashes = vec![engine.state_hash()];

    engine.begin_stage2().expect("begin stage 2");
    engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_garrison_1"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
            },
        })
        .expect("stage 2 reassign");
    engine.finish_stage2().expect("finish stage 2");
    engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(2, 0)],
            },
        })
        .expect("uk move");
    engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("uk_garrison_1"),
            },
        })
        .expect("uk entrench");
    engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(1, 0),
            },
        })
        .expect("uk move hq");
    hashes.push(engine.state_hash());

    engine.end_turn().expect("UK -> USA");
    hashes.push(engine.state_hash());
    engine.end_turn().expect("USA -> Germany");
    hashes.push(engine.state_hash());
    engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("germany_infantry_1"),
                path: vec![HexCoord::new(3, 0)],
            },
        })
        .expect("germany move");
    engine.end_turn().expect("Germany -> Turn 2 UK");
    hashes.push(engine.state_hash());
    engine.world().verify_cinv6().expect("CINV-6 holds");
    (engine.world().clone(), hashes)
}

/// Executes the identical 2-round playthrough via standalone `FowSession` and shared tick-cadence
/// entry points, proving `GroundSliceEngine` matches Cut 11 `turn_engine` bit-for-bit.
fn run_manual_cadence(match_seed: u64) -> Vec<WorldStateHash> {
    let mut world = WorldState::from_scenario(playthrough_bundle(), match_seed).expect("world");
    initialize_land_state(&mut world).expect("init land state");
    let mut session = FowSession::new(world);
    let validator = GroundActionValidator;
    let mut hashes = vec![session.state_hash()];

    let commit = |current_session: &mut FowSession, ground_action: GroundAction| {
        let turn_action = TurnAction::Ground {
            action: ground_action.clone(),
        };
        current_session
            .execute_action(&validator, &turn_action, |world_ref| {
                let outcome =
                    execute_ground_action(world_ref, &ground_action).map_err(FowError::from)?;
                world_ref.advance_action_seq().map_err(|_| FowError {
                    code: fog_of_war::FowErrorCode::IntegerOverflow,
                    message: "action_seq overflow",
                })?;
                Ok((outcome.events, outcome.combat_reports))
            })
            .expect("manual cadence action");
    };
    let end_power_turn = |current_session: &mut FowSession| {
        current_session
            .complete_turn(|world_ref| {
                let cursor = compute_next_turn_cursor(world_ref).map_err(FowError::from)?;
                run_land_turn_transition(world_ref, &cursor).map_err(FowError::from)?;
                Ok((Vec::new(), Vec::new()))
            })
            .expect("manual cadence complete_turn");
    };

    session.begin_stage2().expect("stage 2");
    commit(
        &mut session,
        GroundAction::ReassignCommand {
            target: CommandableEntityRef::GroundUnit {
                id: slug("uk_garrison_1"),
            },
            new_command_node_id: slug("uk_theater_reserve"),
        },
    );
    session.finish_stage2().expect("finish stage 2");
    commit(
        &mut session,
        GroundAction::MoveUnit {
            unit_id: slug("uk_infantry_1"),
            path: vec![HexCoord::new(2, 0)],
        },
    );
    commit(
        &mut session,
        GroundAction::EntrenchUnit {
            unit_id: slug("uk_garrison_1"),
        },
    );
    commit(
        &mut session,
        GroundAction::MoveFieldHq {
            command_node_id: slug("uk_hq_west"),
            target_hex: HexCoord::new(1, 0),
        },
    );
    hashes.push(session.state_hash());

    end_power_turn(&mut session);
    hashes.push(session.state_hash());
    end_power_turn(&mut session);
    hashes.push(session.state_hash());
    commit(
        &mut session,
        GroundAction::MoveUnit {
            unit_id: slug("germany_infantry_1"),
            path: vec![HexCoord::new(3, 0)],
        },
    );
    end_power_turn(&mut session);
    hashes.push(session.state_hash());
    hashes
}

/// Independently constructs the exact expected Turn-2 `WorldState` of [`run_engine_playthrough`]
/// using solely `sim_core` mutators and analytical weather/supply formulas (`TEST-015`).
fn build_expected_playthrough_world(match_seed: u64) -> WorldState {
    let mut expected =
        WorldState::from_scenario(playthrough_bundle(), match_seed).expect("expected world");
    expected
        .reassign_command(
            CommandableEntityRef::GroundUnit {
                id: slug("uk_garrison_1"),
            },
            slug("uk_theater_reserve"),
        )
        .expect("reassign uk_garrison_1");
    expected
        .move_ground_unit(&slug("uk_infantry_1"), playthrough_hex_id(2, 0), 3, false)
        .expect("move uk_infantry_1");
    expected
        .set_hex_owner(playthrough_hex_id(2, 0), Some(major_nation("uk")))
        .expect("uk captures (2, 0)");
    expected
        .entrench_ground_unit(&slug("uk_garrison_1"), 1, true)
        .expect("entrench uk_garrison_1");
    expected
        .move_field_hq(&slug("uk_hq_west"), playthrough_hex_id(1, 0))
        .expect("move uk_hq_west");
    expected
        .move_ground_unit(
            &slug("germany_infantry_1"),
            playthrough_hex_id(3, 0),
            0,
            true,
        )
        .expect("move germany_infantry_1 into unseen ZOC of uk_infantry_1 at (2, 0)");
    expected
        .set_hex_owner(playthrough_hex_id(3, 0), Some(major_nation("germany")))
        .expect("germany captures (3, 0)");
    for _ in 0..5 {
        expected.advance_action_seq().expect("advance action_seq");
    }
    expected
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance to Turn 2 UK");
    expected
        .refresh_power_turn_readiness(&slug("uk"))
        .expect("refresh UK Turn 2 readiness");

    let expected_weather =
        predict_weather_state(match_seed, 2, "temperate", [4_000, 4_000, 1_000, 1_000]);
    expected
        .set_weather_zone_state(&slug("temperate"), expected_weather)
        .expect("set Turn 2 weather");
    let weather_cost: u16 = match expected_weather {
        WeatherState::Clear => 0,
        WeatherState::RoughSeasStorm => 2,
        WeatherState::MudRain => 6,
        WeatherState::SnowBlizzard => 8,
    };
    let step_cost = 15 + weather_cost;
    let hq_cap = (100 - step_cost + 20).min(100);
    let expected_supply = [
        (playthrough_hex_id(0, 0), 100),
        (playthrough_hex_id(1, 0), hq_cap),
        (playthrough_hex_id(2, 0), hq_cap - step_cost),
        (playthrough_hex_id(3, 0), 100 - 2 * step_cost),
        (playthrough_hex_id(4, 0), 100 - step_cost),
        (playthrough_hex_id(5, 0), 100),
        (playthrough_hex_id(0, 1), 100),
    ];
    for (hex_id, supply_level) in expected_supply {
        expected
            .set_hex_supply_level(hex_id, supply_level)
            .expect("set expected Turn 2 supply");
    }
    expected
}

/// Verifies proleptic Gregorian dates, seasons, and seeded round-start weather rolls produce
/// bit-identical architecture-independent results on native and `wasm32` (`INV-1`, `G-1`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_calendar_season_and_weather_rolls_match_pinned_expectations() {
    let calendar = CalendarSpec {
        start_year: 1940,
        start_month: 2,
        start_day: 28,
        days_per_round: 1,
        max_rounds: 10,
    };
    assert_eq!(
        calendar_date_for_turn(&calendar, 2).expect("leap day"),
        CalendarDate {
            year: 1940,
            month: 2,
            day: 29
        }
    );
    assert_eq!(
        season_for_turn(&calendar, 3).expect("march 1 spring"),
        Season::Spring
    );

    let mut world = sandbox_world(801);
    world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance to turn 2");
    roll_round_weather(&mut world).expect("roll Turn 2 weather");

    assert_eq!(
        world.diplomacy_weather().weather_zones["temperate"],
        predict_weather_state(801, 2, "temperate", [4_000, 4_000, 1_000, 1_000])
    );
    assert_eq!(
        world.diplomacy_weather().weather_zones["continental"],
        predict_weather_state(801, 2, "continental", [4_000, 4_000, 1_000, 1_000])
    );
}

/// Verifies full-map two-pass Dijkstra supply and seeded ground combat match exact deterministic
/// integer formulas across native and `wasm32` (`INV-1`, `G-2`, `G-5`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_supply_and_seeded_combat_produce_exact_deterministic_results() {
    let mut world = sandbox_world(802);
    recompute_supply(&mut world).expect("recompute supply");

    // UK capital (0, 0) = 100; (1, 1) receives Pass 1 = 85 from adjacent Allied Canada capital
    // (0, 2) (odd-q distance 1), and Pass 2 uk_hq_west at (1, 1) boosts (1, 1) to min(100, 85+20)
    // = 100 and (2, 1) to 85.
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(0, 0))
            .expect("(0,0)")
            .supply_level,
        100
    );
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(1, 1))
            .expect("(1,1)")
            .supply_level,
        100
    );
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(2, 1))
            .expect("(2,1)")
            .supply_level,
        85
    );
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(5, 2))
            .expect("unowned (5,2)")
            .supply_level,
        0
    );

    world
        .set_hex_owner(sandbox_hex_id(3, 1), Some(major_nation("germany")))
        .expect("germany owns (3, 1)");
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place defender at (3, 1)");
    recompute_supply(&mut world).expect("recompute supply before combat");

    let stats = world
        .static_scenario()
        .effective_ground_stats(&slug("infantry_div"), 0)
        .expect("infantry stats");
    let (expected_attacker_loss, expected_defender_loss) = predict_base_combat_losses(
        802,
        1,
        PHASE_GROUND_COMBAT,
        0,
        "uk_infantry_1",
        "germany_infantry_1",
        stats,
        stats,
        10_000,
        10_000,
        1_500,
        -5_000,
    );

    let request = GroundCombatRequest {
        domain: CombatDomain::Ground,
        phase_id: PHASE_GROUND_COMBAT,
        attacker_id: slug("uk_infantry_1"),
        attacker_hex: sandbox_hex_id(2, 1),
        defender_id: slug("germany_infantry_1"),
        target_hex: sandbox_hex_id(3, 1),
        allow_combat_support: false,
        allow_retreat: false,
        allow_advance_and_capture: false,
        extra_attacker_bps: 0,
        extra_defender_bps: 0,
    };
    let outcome = resolve_ground_combat(&mut world, &request).expect("resolve combat");
    assert_eq!(
        outcome.combat_reports[0].attacker_losses_bps,
        u32::from(expected_attacker_loss)
    );
    assert_eq!(
        outcome.combat_reports[0].defender_losses_bps,
        u32::from(expected_defender_loss)
    );
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies a multi-power, multi-round `GroundSliceEngine` playthrough matches concrete Turn-2
/// state assertions, an independently constructed `sim_core` reference `WorldStateHash`, repeated
/// runs, and the shared tick-cadence driver bit-for-bit on native and `wasm32` (`INV-1`, `INV-6`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_multi_turn_playthrough_hashes_match_independent_reference_and_cadence() {
    let expected_reference_world = build_expected_playthrough_world(803);
    expected_reference_world
        .verify_cinv6()
        .expect("reference world satisfies CINV-6");
    let (final_world, first_engine_hashes) = run_engine_playthrough(803);
    let (_, second_engine_hashes) = run_engine_playthrough(803);
    let manual_cadence_hashes = run_manual_cadence(803);

    assert_eq!(final_world.turn_meta().turn, 2);
    assert_eq!(final_world.turn_meta().action_seq, 5);
    assert_eq!(
        final_world.entities().ground_units["uk_infantry_1"].location,
        GroundUnitLocation::LandHex {
            hex: playthrough_hex_id(2, 0)
        }
    );
    assert_eq!(
        final_world.entities().ground_units["uk_garrison_1"].entrenchment,
        1
    );
    assert_eq!(
        final_world.entities().command_nodes["uk_hq_west"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(1, 0)
        }
    );
    assert_eq!(
        final_world.diplomacy_weather().weather_zones["temperate"],
        expected_reference_world.diplomacy_weather().weather_zones["temperate"]
    );
    assert_eq!(
        final_world.compute_hash(),
        expected_reference_world.compute_hash(),
        "playthrough must match independent sim_core reference WorldStateHash bit-for-bit"
    );
    assert_eq!(first_engine_hashes, second_engine_hashes);
    assert_eq!(first_engine_hashes, manual_cadence_hashes);
}

/// Verifies invalid calendar and validation inputs fail closed cleanly without panicking on
/// `wasm32` (`INV-1`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_invalid_ground_inputs_fail_closed_without_panicking() {
    let invalid_calendar = CalendarSpec {
        start_year: 1939,
        start_month: 9,
        start_day: 1,
        days_per_round: 14,
        max_rounds: 52,
    };
    assert_eq!(
        calendar_date_for_turn(&invalid_calendar, 0)
            .expect_err("turn 0 must fail")
            .code,
        GroundErrorCode::InvalidTurn
    );

    let engine = GroundSliceEngine::new(sandbox_world(804)).expect("init engine");
    let validation_error = engine
        .validate_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(99, 99)],
            },
        })
        .expect_err("out-of-bounds move must fail");
    assert_eq!(validation_error.code(), ValidationErrorCode::OutOfBounds);
}
