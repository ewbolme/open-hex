//! Proleptic Gregorian calendar arithmetic, seasonal mapping, Turn-1 weather preservation,
//! seeded round-start weather progression, turn cursor ordering, and two-phase turn-transition
//! zero-mutation tests (`G-1`, `G-6`, `INV-1`, `INV-3`).

mod common;

use common::{
    add_prewar_italy, major_nation, predict_weather_state, sandbox_bundle, sandbox_hex_id,
    sandbox_world, slug,
};
use ground_and_supply::{
    CalendarDate, GroundErrorCode, PHASE_WEATHER_ROLL, TurnCursor, calendar_date_for_turn,
    compute_next_turn_cursor, initialize_land_state, roll_round_weather, run_land_turn_transition,
    season_for_turn,
};
use sim_core::{
    CalendarSpec, EntityRngKey, PlayableSide, Season, SimDomainId, SimRngKey, WeatherState,
    WorldState,
};

/// Verifies proleptic Gregorian date progression across standard rounds, leap years, century
/// non-leap years (`1900`), quadricentennial leap years (`2000`), and year rollovers (`G-1`).
#[test]
fn calendar_date_for_turn_handles_gregorian_and_leap_year_boundaries() {
    let cases = [
        (
            "turn_1_returns_exact_start_date",
            CalendarSpec {
                start_year: 1939,
                start_month: 9,
                start_day: 1,
                days_per_round: 14,
                max_rounds: 52,
            },
            1,
            CalendarDate {
                year: 1939,
                month: 9,
                day: 1,
            },
        ),
        (
            "turn_4_crosses_30_day_september",
            CalendarSpec {
                start_year: 1939,
                start_month: 9,
                start_day: 1,
                days_per_round: 14,
                max_rounds: 52,
            },
            4,
            CalendarDate {
                year: 1939,
                month: 10,
                day: 13,
            },
        ),
        (
            "turn_10_crosses_new_year_into_1940",
            CalendarSpec {
                start_year: 1939,
                start_month: 9,
                start_day: 1,
                days_per_round: 14,
                max_rounds: 52,
            },
            10,
            CalendarDate {
                year: 1940,
                month: 1,
                day: 5,
            },
        ),
        (
            "leap_year_1940_includes_february_29",
            CalendarSpec {
                start_year: 1940,
                start_month: 2,
                start_day: 28,
                days_per_round: 1,
                max_rounds: 10,
            },
            2,
            CalendarDate {
                year: 1940,
                month: 2,
                day: 29,
            },
        ),
        (
            "non_leap_year_1939_skips_february_29",
            CalendarSpec {
                start_year: 1939,
                start_month: 2,
                start_day: 28,
                days_per_round: 1,
                max_rounds: 10,
            },
            2,
            CalendarDate {
                year: 1939,
                month: 3,
                day: 1,
            },
        ),
        (
            "century_non_leap_1900_skips_february_29",
            CalendarSpec {
                start_year: 1900,
                start_month: 2,
                start_day: 28,
                days_per_round: 1,
                max_rounds: 10,
            },
            2,
            CalendarDate {
                year: 1900,
                month: 3,
                day: 1,
            },
        ),
        (
            "quadricentennial_leap_2000_includes_february_29",
            CalendarSpec {
                start_year: 2000,
                start_month: 2,
                start_day: 28,
                days_per_round: 1,
                max_rounds: 10,
            },
            2,
            CalendarDate {
                year: 2000,
                month: 2,
                day: 29,
            },
        ),
    ];

    for (label, calendar, turn, expected) in cases {
        let actual = calendar_date_for_turn(&calendar, turn)
            .unwrap_or_else(|error| panic!("{label}: unexpected error {error:?}"));
        assert_eq!(actual, expected, "{label}");
    }
}

/// Verifies invalid turn numbers, zero `days_per_round`, illegal Gregorian start dates, and
/// integer overflow fail closed cleanly (`G-1`).
#[test]
fn calendar_date_for_turn_rejects_invalid_inputs_and_overflow() {
    let invalid_turn_cases = [
        ("turn_zero", (1939, 9, 1, 14), 0),
        ("days_per_round_zero", (1939, 9, 1, 0), 1),
        ("month_zero", (1939, 0, 1, 7), 1),
        ("month_thirteen", (1939, 13, 1, 7), 1),
        ("day_zero", (1939, 5, 0, 7), 1),
        ("non_leap_feb_29", (1939, 2, 29, 7), 1),
        ("century_non_leap_feb_29", (1900, 2, 29, 7), 1),
        ("april_31_invalid", (1939, 4, 31, 7), 1),
    ];

    for (label, (start_year, start_month, start_day, days_per_round), turn) in invalid_turn_cases {
        let calendar = CalendarSpec {
            start_year,
            start_month,
            start_day,
            days_per_round,
            max_rounds: 52,
        };
        let error = calendar_date_for_turn(&calendar, turn)
            .expect_err(&format!("{label}: must fail validation"));
        assert_eq!(error.code, GroundErrorCode::InvalidTurn, "{label}");
        let season_error =
            season_for_turn(&calendar, turn).expect_err(&format!("{label}: season must fail"));
        assert_eq!(season_error.code, GroundErrorCode::InvalidTurn, "{label}");
    }

    let overflow_calendar = CalendarSpec {
        start_year: i32::MAX,
        start_month: 12,
        start_day: 31,
        days_per_round: u16::MAX,
        max_rounds: u32::MAX,
    };
    let overflow_error = calendar_date_for_turn(&overflow_calendar, u32::MAX)
        .expect_err("year/day arithmetic overflow must fail");
    assert!(
        matches!(
            overflow_error.code,
            GroundErrorCode::InvalidTurn | GroundErrorCode::IntegerOverflow
        ),
        "unexpected overflow error code: {:?}",
        overflow_error.code
    );
}

/// Verifies every calendar month `1..=12` maps strictly to its normative `Season` bucket (`G-1`).
#[test]
fn season_for_turn_maps_all_twelve_months() {
    let cases = [
        (1, Season::Winter),
        (2, Season::Winter),
        (3, Season::Spring),
        (4, Season::Spring),
        (5, Season::Spring),
        (6, Season::Summer),
        (7, Season::Summer),
        (8, Season::Summer),
        (9, Season::Autumn),
        (10, Season::Autumn),
        (11, Season::Autumn),
        (12, Season::Winter),
    ];

    for (month, expected_season) in cases {
        let calendar = CalendarSpec {
            start_year: 1940,
            start_month: month,
            start_day: 15,
            days_per_round: 14,
            max_rounds: 52,
        };
        let actual = season_for_turn(&calendar, 1)
            .unwrap_or_else(|error| panic!("month {month}: unexpected error {error:?}"));
        assert_eq!(actual, expected_season, "month {month}");
    }
}

/// Verifies `initialize_land_state` computes Turn-1 supply while preserving authored Turn-1
/// `WeatherZoneDef::initial_weather` without rolling weather (`G-1`, `G-2`).
#[test]
fn initialize_land_state_preserves_turn_one_weather_and_populates_supply() {
    let mut bundle = sandbox_bundle();
    bundle
        .weather
        .zones
        .get_mut("temperate")
        .expect("temperate zone")
        .initial_weather = WeatherState::MudRain;
    bundle
        .weather
        .zones
        .get_mut("continental")
        .expect("continental zone")
        .initial_weather = WeatherState::SnowBlizzard;

    let mut world = WorldState::from_scenario(bundle, 77).expect("initialize world");
    initialize_land_state(&mut world).expect("initialize_land_state must succeed");

    assert_eq!(
        world.diplomacy_weather().weather_zones["temperate"],
        WeatherState::MudRain
    );
    assert_eq!(
        world.diplomacy_weather().weather_zones["continental"],
        WeatherState::SnowBlizzard
    );
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(0, 0))
            .expect("uk capital")
            .supply_level,
        100
    );
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `roll_round_weather` enforces strict `<` cumulative bucket thresholds and never
/// selects zero-weight weather states (`G-1`, `INV-1`).
#[test]
fn roll_round_weather_uses_strict_less_than_and_skips_zero_weights() {
    let match_seed = 404_u64;
    let target_turn = 2_u32;
    let key = SimRngKey {
        match_seed,
        turn: target_turn,
        phase_id: PHASE_WEATHER_ROLL,
        domain_id: SimDomainId::Ground,
        entity_key: EntityRngKey::WeatherZone(slug("temperate")),
        action_seq: 0,
    };
    let mut draw_index = 0_u32;
    let exact_sample = key.draw_bps(&mut draw_index).expect("draw exact sample");
    assert!(exact_sample > 0 && exact_sample < 9_999);

    let mut boundary_bundle = sandbox_bundle();
    boundary_bundle
        .weather
        .zones
        .get_mut("temperate")
        .expect("temperate")
        .transitions
        .insert(Season::Autumn, [exact_sample, 0, 10_000 - exact_sample, 0]);
    boundary_bundle
        .weather
        .zones
        .get_mut("continental")
        .expect("continental")
        .transitions
        .insert(Season::Autumn, [0, 0, 0, 10_000]);

    let mut world_at_boundary =
        WorldState::from_scenario(boundary_bundle.clone(), match_seed).expect("world_at_boundary");
    world_at_boundary
        .advance_turn(target_turn, PlayableSide::Allies, slug("uk"))
        .expect("advance to turn 2");
    roll_round_weather(&mut world_at_boundary).expect("roll_round_weather at exact boundary");
    assert_eq!(
        world_at_boundary.diplomacy_weather().weather_zones["temperate"],
        WeatherState::SnowBlizzard,
        "strict `<` must skip Clear (weight == sample) and zero-weight MudRain"
    );
    assert_eq!(
        world_at_boundary.diplomacy_weather().weather_zones["continental"],
        WeatherState::RoughSeasStorm
    );

    boundary_bundle
        .weather
        .zones
        .get_mut("temperate")
        .expect("temperate")
        .transitions
        .insert(
            Season::Autumn,
            [exact_sample + 1, 0, 10_000 - exact_sample - 1, 0],
        );
    let mut world_above_boundary =
        WorldState::from_scenario(boundary_bundle, match_seed).expect("world_above_boundary");
    world_above_boundary
        .advance_turn(target_turn, PlayableSide::Allies, slug("uk"))
        .expect("advance to turn 2");
    roll_round_weather(&mut world_above_boundary).expect("roll_round_weather at boundary + 1");
    assert_eq!(
        world_above_boundary.diplomacy_weather().weather_zones["temperate"],
        WeatherState::Clear
    );
}

/// Verifies `roll_round_weather` pins `action_seq: 0` so weather progression is invariant across
/// differing prior-turn action counts (`G-1`, `INV-1`).
#[test]
fn roll_round_weather_is_invariant_to_action_seq() {
    let mut zero_actions_world = sandbox_world(909);
    let mut seven_actions_world = sandbox_world(909);
    for _ in 0..7 {
        seven_actions_world
            .advance_action_seq()
            .expect("advance action_seq");
    }
    zero_actions_world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance zero_actions_world");
    seven_actions_world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance seven_actions_world");

    roll_round_weather(&mut zero_actions_world).expect("roll zero_actions_world");
    roll_round_weather(&mut seven_actions_world).expect("roll seven_actions_world");

    let expected_temperate =
        predict_weather_state(909, 2, "temperate", [4_000, 4_000, 1_000, 1_000]);
    let expected_continental =
        predict_weather_state(909, 2, "continental", [4_000, 4_000, 1_000, 1_000]);
    assert_eq!(
        zero_actions_world.diplomacy_weather().weather_zones["temperate"],
        expected_temperate
    );
    assert_eq!(
        zero_actions_world.diplomacy_weather().weather_zones["continental"],
        expected_continental
    );
    assert_eq!(
        zero_actions_world.diplomacy_weather().weather_zones,
        seven_actions_world.diplomacy_weather().weather_zones
    );
}

/// Verifies `compute_next_turn_cursor` orders ascending active major powers on Allies then
/// multi-power Axis (`uk -> usa -> germany -> italy -> Turn 2 uk`) and rolls over cleanly when an
/// entire side has capitulated (`G-6`).
#[test]
fn compute_next_turn_cursor_orders_allies_and_multi_power_axis_and_single_side_rollover() {
    let mut bundle = sandbox_bundle();
    add_prewar_italy(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 52).expect("world");

    let expected_sequence = [
        (1, PlayableSide::Allies, "usa"),
        (1, PlayableSide::Axis, "germany"),
        (1, PlayableSide::Axis, "italy"),
        (2, PlayableSide::Allies, "uk"),
    ];
    for (expected_turn, expected_side, expected_power) in expected_sequence {
        let next_cursor = compute_next_turn_cursor(&world).expect("next cursor");
        assert_eq!(
            next_cursor,
            TurnCursor {
                turn: expected_turn,
                active_side: expected_side,
                active_power: slug(expected_power),
            }
        );
        world
            .advance_turn(
                next_cursor.turn,
                next_cursor.active_side,
                next_cursor.active_power,
            )
            .expect("advance cursor");
    }

    // Capitulate both Axis powers; from Turn 2 USA, cursor rolls directly to Turn 3 UK.
    world
        .capitulate_nation(&major_nation("germany"))
        .expect("capitulate germany");
    world
        .capitulate_nation(&major_nation("italy"))
        .expect("capitulate italy");
    world
        .advance_turn(2, PlayableSide::Allies, slug("usa"))
        .expect("advance to Turn 2 USA");
    let single_side_rollover = compute_next_turn_cursor(&world).expect("single-side rollover");
    assert_eq!(
        single_side_rollover,
        TurnCursor {
            turn: 3,
            active_side: PlayableSide::Allies,
            active_power: slug("uk"),
        }
    );
}

/// Verifies `compute_next_turn_cursor` discriminates exact `GroundErrorCode::MaxRoundsReached`
/// from `GroundErrorCode::NoActivePowers` (`G-6`).
#[test]
fn compute_next_turn_cursor_discriminates_max_rounds_reached_and_no_active_powers() {
    let mut bundle = sandbox_bundle();
    bundle.meta.calendar.max_rounds = 1;
    let mut max_rounds_world = WorldState::from_scenario(bundle, 53).expect("world");
    max_rounds_world
        .advance_turn(1, PlayableSide::Axis, slug("germany"))
        .expect("advance to final power of max_rounds");
    let max_rounds_error = compute_next_turn_cursor(&max_rounds_world)
        .expect_err("rollover past max_rounds must fail");
    assert_eq!(max_rounds_error.code, GroundErrorCode::MaxRoundsReached);

    let mut no_powers_world = sandbox_world(54);
    for power_slug in ["uk", "usa", "germany"] {
        no_powers_world
            .capitulate_nation(&major_nation(power_slug))
            .expect("capitulate playable major power");
    }
    let no_powers_error = compute_next_turn_cursor(&no_powers_world)
        .expect_err("zero active playable powers must fail");
    assert_eq!(no_powers_error.code, GroundErrorCode::NoActivePowers);
}

/// Verifies `run_land_turn_transition` returns exact domain error codes and leaves `WorldState`
/// completely unmodified on Phase 1 precondition failures (`INV-3`).
#[test]
fn run_land_turn_transition_leaves_world_unmodified_on_invalid_cursor() {
    let mut bundle = sandbox_bundle();
    bundle.meta.calendar.max_rounds = 2;
    let mut world = WorldState::from_scenario(bundle, 55).expect("init world");
    world
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate usa");
    let baseline_hash = world.compute_hash();

    let turn_zero_error = run_land_turn_transition(
        &mut world,
        &TurnCursor {
            turn: 0,
            active_side: PlayableSide::Allies,
            active_power: slug("uk"),
        },
    )
    .expect_err("turn zero must fail");
    assert_eq!(turn_zero_error.code, GroundErrorCode::InvalidTurn);
    assert_eq!(world.compute_hash(), baseline_hash);

    let max_rounds_error = run_land_turn_transition(
        &mut world,
        &TurnCursor {
            turn: 3,
            active_side: PlayableSide::Allies,
            active_power: slug("uk"),
        },
    )
    .expect_err("exceeding max_rounds must fail");
    assert_eq!(max_rounds_error.code, GroundErrorCode::MaxRoundsReached);
    assert_eq!(world.compute_hash(), baseline_hash);

    for (label, cursor) in [
        (
            "capitulated_power",
            TurnCursor {
                turn: 1,
                active_side: PlayableSide::Allies,
                active_power: slug("usa"),
            },
        ),
        (
            "mismatched_side",
            TurnCursor {
                turn: 1,
                active_side: PlayableSide::Axis,
                active_power: slug("uk"),
            },
        ),
    ] {
        let error = run_land_turn_transition(&mut world, &cursor)
            .expect_err(&format!("{label}: must fail"));
        assert!(
            matches!(
                error.code,
                GroundErrorCode::PreconditionFailed | GroundErrorCode::SimCoreError
            ),
            "{label}: unexpected error code {:?}",
            error.code
        );
        assert_eq!(world.compute_hash(), baseline_hash, "{label}");
    }
}

/// Regression test (`CODE-004`): `run_land_turn_transition` rejects post-victory states, skipped
/// rounds, backward rounds, and unknown major powers with `PreconditionFailed` and zero state
/// mutation (`G-6`, `INV-3`).
#[test]
fn run_land_turn_transition_rejects_post_victory_skipped_backward_and_unknown_power_cursors() {
    let mut post_victory_world = sandbox_world(67);
    post_victory_world
        .set_victor(PlayableSide::Allies)
        .expect("declare Allies victor");

    let skipped_round_world = sandbox_world(68);
    assert!(
        skipped_round_world
            .static_scenario()
            .meta()
            .calendar
            .max_rounds
            >= 5
    );

    let mut backward_round_world = sandbox_world(69);
    backward_round_world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance world to turn 2");

    let unknown_power_world = sandbox_world(70);

    let rejection_cases = [
        (
            "post_victory_world",
            post_victory_world,
            TurnCursor {
                turn: 1,
                active_side: PlayableSide::Allies,
                active_power: slug("usa"),
            },
        ),
        (
            "skipped_round_one_to_three",
            skipped_round_world,
            TurnCursor {
                turn: 3,
                active_side: PlayableSide::Allies,
                active_power: slug("uk"),
            },
        ),
        (
            "backward_round_two_to_one",
            backward_round_world,
            TurnCursor {
                turn: 1,
                active_side: PlayableSide::Allies,
                active_power: slug("uk"),
            },
        ),
        (
            "unknown_major_power_id",
            unknown_power_world,
            TurnCursor {
                turn: 1,
                active_side: PlayableSide::Allies,
                active_power: slug("missing_power"),
            },
        ),
    ];

    for (label, mut world, invalid_cursor) in rejection_cases {
        let baseline_hash = world.compute_hash();
        let error = run_land_turn_transition(&mut world, &invalid_cursor)
            .expect_err(&format!("{label}: must fail closed"));
        assert_eq!(error.code, GroundErrorCode::PreconditionFailed, "{label}");
        assert_eq!(world.compute_hash(), baseline_hash, "{label}");
    }
}
