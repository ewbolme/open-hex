//! `TurnEngine` initialization preconditions, `fog_of_war::testkit` 4-domain conformance,
//! checkpoint wrapping, observer gating, `victory_points()` gating, `action_seq` overflow guard,
//! and non-reflecting static error checks (`G-1`, `G-7`, `INV-2`, `INV-3`, `INV-5`, `INV-7`).

mod common;

use common::{
    build_conformance_fixture, sandbox_bundle, sandbox_hex_id, sandbox_viewport, sandbox_world,
    slug, with_checkpoint_override,
};
use fog_of_war::testkit::run_simulation_engine_conformance_suite;
use fog_of_war::{ApplyActionError, FowErrorCode, SimulationEngine};
use sim_core::{GroundAction, PlayableSide, StaticScenario, TurnAction, WeatherState};
use turn_engine::{ReplayStep, TurnEngine, TurnEngineErrorCode, replay_steps};

/// Verifies `TurnEngine` passes the shared `fog_of_war::testkit` conformance suite with all four
/// simulation domains mounted (`G-1`, `INV-2`, `INV-3`, `INV-5`).
#[test]
fn turn_engine_passes_four_domain_fog_of_war_conformance_suite() {
    let fixture = build_conformance_fixture(101);
    run_simulation_engine_conformance_suite(
        |current_fixture| {
            TurnEngine::new(current_fixture.initial_world.clone())
                .expect("TurnEngine::new must succeed for canonical conformance fixture")
        },
        &fixture,
    )
    .expect("TurnEngine must pass fog_of_war 4-domain SimulationEngine conformance suite");
}

/// Verifies `from_scenario`, `from_static_scenario`, and `new` produce bit-identical Turn-1 state
/// hashes with initial land supply and opening power Military IC populated (`G-1`, `G-2`).
#[test]
fn turn_engine_constructors_initialize_turn_one_identically() {
    let bundle = sandbox_bundle();
    let static_scenario =
        StaticScenario::from_bundle(bundle.clone()).expect("canonical static scenario");

    let from_bundle =
        TurnEngine::from_scenario(bundle, 102).expect("from_scenario must initialize Turn 1");
    let from_static = TurnEngine::from_static_scenario(static_scenario, 102)
        .expect("from_static_scenario must initialize Turn 1");
    let from_new = TurnEngine::new(sandbox_world(102)).expect("new must initialize Turn 1");

    assert_eq!(from_bundle.state_hash(), from_static.state_hash());
    assert_eq!(from_bundle.state_hash(), from_new.state_hash());
    assert!(!from_bundle.is_poisoned());

    let world = from_bundle.world().expect("unpoisoned world borrow");
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(0, 0))
            .expect("uk capital")
            .supply_level,
        100
    );
    assert_eq!(world.economy().stockpiles["uk"].available_ic, 30);
}

/// Verifies `TurnEngine::new` checks `MatchEnded` ahead of `PreconditionFailed` and rejects
/// non-fresh Turn-1 initial worlds (`G-1`, `G-7`, `INV-3`).
#[test]
fn turn_engine_new_rejects_invalid_turn_one_preconditions() {
    let base_world = sandbox_world(103);

    let cases = [
        (
            "victor_declared_takes_precedence_over_turn_check",
            with_checkpoint_override(&base_world, |dynamic| {
                dynamic.turn_meta.turn = 3;
                dynamic.turn_meta.victor = Some(PlayableSide::Allies);
            }),
            TurnEngineErrorCode::MatchEnded,
        ),
        (
            "turn_not_one_rejected",
            with_checkpoint_override(&base_world, |dynamic| {
                dynamic.turn_meta.turn = 2;
            }),
            TurnEngineErrorCode::PreconditionFailed,
        ),
        (
            "action_seq_nonzero_rejected",
            with_checkpoint_override(&base_world, |dynamic| {
                dynamic.turn_meta.action_seq = 1;
            }),
            TurnEngineErrorCode::PreconditionFailed,
        ),
        (
            "non_allies_active_side_rejected",
            with_checkpoint_override(&base_world, |dynamic| {
                dynamic.turn_meta.active_side = PlayableSide::Axis;
                dynamic.turn_meta.active_power = slug("germany");
            }),
            TurnEngineErrorCode::PreconditionFailed,
        ),
        (
            "non_first_active_allies_power_rejected",
            with_checkpoint_override(&base_world, |dynamic| {
                dynamic.turn_meta.active_power = slug("usa");
            }),
            TurnEngineErrorCode::PreconditionFailed,
        ),
    ];

    for (case_label, invalid_world, expected_code) in cases {
        let error = TurnEngine::new(invalid_world).expect_err(case_label);
        assert_eq!(error.code, expected_code, "{case_label}");
    }
}

/// Verifies `TurnEngine::from_scenario` rejects `calendar.max_rounds == 0` with `SimCoreError`,
/// and `TurnEngine::new` accepts the second `Allies` power when the first is already capitulated
/// (`G-1`, `G-7`).
#[test]
fn turn_engine_handles_zero_max_rounds_and_first_allied_power_capitulated() {
    let mut zero_rounds_bundle = sandbox_bundle();
    zero_rounds_bundle.meta.calendar.max_rounds = 0;
    let zero_rounds_error = TurnEngine::from_scenario(zero_rounds_bundle, 104)
        .expect_err("max_rounds == 0 must be rejected");
    assert_eq!(zero_rounds_error.code, TurnEngineErrorCode::SimCoreError);

    let uk_capitulated_world = with_checkpoint_override(&sandbox_world(104), |dynamic| {
        dynamic
            .diplomacy_weather
            .major_powers
            .get_mut("uk")
            .expect("uk major power")
            .capitulated = true;
        dynamic.turn_meta.active_power = slug("usa");
    });
    let engine = TurnEngine::new(uk_capitulated_world)
        .expect("usa is the smallest non-capitulated Allies power when uk is capitulated");
    assert_eq!(engine.active_power(), &slug("usa"));
}

/// Verifies `TurnEngine::from_world_unmodified` wraps an arbitrary mid-round checkpoint with zero
/// mutation and empty per-side event and combat report logs (`G-1`, `INV-2`).
#[test]
fn from_world_unmodified_preserves_checkpoint_state_and_empty_logs() {
    let mut checkpoint_world = sandbox_world(105);
    checkpoint_world
        .set_hex_supply_level(sandbox_hex_id(0, 0), 42)
        .expect("set sentinel supply");
    checkpoint_world
        .set_weather_zone_state(&slug("temperate"), WeatherState::MudRain)
        .expect("set sentinel weather");
    let checkpoint_world = with_checkpoint_override(&checkpoint_world, |dynamic| {
        dynamic.turn_meta.turn = 2;
        dynamic.turn_meta.action_seq = 7;
        dynamic.turn_meta.active_side = PlayableSide::Axis;
        dynamic.turn_meta.active_power = slug("germany");
    });
    let checkpoint_hash = checkpoint_world.compute_hash();

    let engine = TurnEngine::from_world_unmodified(checkpoint_world);
    assert!(!engine.is_poisoned());
    assert_eq!(engine.state_hash(), checkpoint_hash);
    assert_eq!(engine.turn(), 2);
    assert_eq!(engine.active_power(), &slug("germany"));
    assert_eq!(
        engine
            .world()
            .expect("unpoisoned world")
            .hex_dynamic(sandbox_hex_id(0, 0))
            .expect("uk capital")
            .supply_level,
        42
    );
    assert!(
        engine
            .turn_event_log(&slug("allies"))
            .expect("allies event log")
            .entries
            .is_empty()
    );
    assert!(
        engine
            .combat_reports(&slug("axis"))
            .expect("axis combat reports")
            .reports
            .is_empty()
    );
}

/// Verifies `observer_view` and `observer_render_slice` fail with `ObserverNotAllowed` pre-victory
/// and unlock once `victor().is_some()`, preserving `render_slice` revision tracking (`INV-2`,
/// `INV-5`).
#[test]
fn observer_views_gate_pre_victory_and_unlock_after_victory() {
    let viewport = sandbox_viewport();
    let pre_victory_engine = TurnEngine::new(sandbox_world(106)).expect("init pre-victory engine");

    assert_eq!(
        pre_victory_engine
            .observer_view()
            .expect_err("observer_view must fail pre-victory")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    assert_eq!(
        pre_victory_engine
            .observer_render_slice(viewport)
            .expect_err("observer_render_slice must fail pre-victory")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    let initial_slice = pre_victory_engine
        .render_slice(&slug("allies"), viewport)
        .expect("render_slice must forward through FowSession");
    assert!(!initial_slice.chunks().is_empty());

    let mut victorious_world = sandbox_world(106);
    victorious_world
        .set_victor(PlayableSide::Allies)
        .expect("declare Allies victor");
    let post_victory_engine = TurnEngine::from_world_unmodified(victorious_world);

    let observer_view = post_victory_engine
        .observer_view()
        .expect("observer_view unlocks after victory");
    assert_eq!(observer_view.victor, Some(PlayableSide::Allies));
    let observer_slice = post_victory_engine
        .observer_render_slice(viewport)
        .expect("observer_render_slice unlocks after victory");
    assert!(!observer_slice.chunks().is_empty());
}

/// Verifies `victory_points()` reports `(allies_vp, axis_vp)` in `TurnStart`, `LiveExecution`,
/// and post-victory while rejecting `Stage2Strategic` with `Fow(StageViolation)` (`G-1`, `INV-3`).
#[test]
fn victory_points_enforces_stage2_gate_and_reports_scores_mid_and_post_campaign() {
    let mut engine = TurnEngine::new(sandbox_world(107)).expect("init engine");

    // Allies: UK London (10) + USA Washington (10) + Canada Ottawa (2) + Belgium Brussels (3) = 25.
    // Axis: Germany Berlin (12).
    assert_eq!(
        engine.victory_points().expect("TurnStart victory_points"),
        (25, 12)
    );

    engine.begin_stage2().expect("enter Stage 2");
    let stage2_error = engine
        .victory_points()
        .expect_err("Stage2Strategic victory_points must fail closed");
    assert_eq!(
        stage2_error.code,
        TurnEngineErrorCode::Fow(FowErrorCode::StageViolation)
    );

    engine.finish_stage2().expect("exit Stage 2");
    assert_eq!(
        engine
            .victory_points()
            .expect("LiveExecution victory_points"),
        (25, 12)
    );

    let mut victorious_world = engine.world().expect("unpoisoned world").clone();
    victorious_world
        .set_victor(PlayableSide::Allies)
        .expect("set victor");
    let post_victory_engine = TurnEngine::from_world_unmodified(victorious_world);
    assert_eq!(
        post_victory_engine
            .victory_points()
            .expect("post-victory victory_points"),
        (25, 12)
    );
}

/// Verifies `apply_action` fails closed with `FowErrorCode::IntegerOverflow` at
/// `action_seq == u64::MAX` with zero mutation and `is_poisoned() == false` (`G-7`, `INV-3`).
#[test]
fn action_seq_at_u64_max_rejects_atomically_without_poisoning() {
    let overflow_world = with_checkpoint_override(&sandbox_world(108), |dynamic| {
        dynamic.turn_meta.action_seq = u64::MAX;
    });
    let mut engine = TurnEngine::from_world_unmodified(overflow_world);
    let hash_before = engine.state_hash();

    let error = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            },
        })
        .expect_err("action_seq == u64::MAX must fail");
    assert!(matches!(
        error,
        ApplyActionError::Engine(ref fow_error) if fow_error.code == FowErrorCode::IntegerOverflow
    ));
    assert_eq!(engine.state_hash(), hash_before);
    assert!(!engine.is_poisoned());
}

/// Verifies `TurnEngineError`, `ReplayError`, and `FowError` diagnostic templates never reflect
/// power slugs, unit identifiers, or coordinates (`CINV-3`, `G-7`, `INV-7`).
#[test]
fn engine_and_replay_errors_never_reflect_entity_or_side_strings() {
    let forbidden_tokens = ["uk_infantry_1", "germany", "allies", "usa", "london"];

    let bad_turn_world = with_checkpoint_override(&sandbox_world(109), |dynamic| {
        dynamic.turn_meta.active_side = PlayableSide::Axis;
        dynamic.turn_meta.active_power = slug("germany");
    });
    let init_error = TurnEngine::new(bad_turn_world).expect_err("must reject Axis Turn-1 init");
    let init_text = init_error.to_string().to_ascii_lowercase();

    let mut engine = TurnEngine::new(sandbox_world(109)).expect("init engine");
    let replay_error = replay_steps(
        &mut engine,
        &[ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::AttackHex {
                attacker_id: slug("uk_infantry_1"),
                target_hex: sim_core::HexCoord::new(11, 0),
            },
        })],
    )
    .expect_err("out-of-range attack must fail replay");
    let replay_text = replay_error.to_string().to_ascii_lowercase();

    let observer_error = engine
        .observer_view()
        .expect_err("observer_view must fail pre-victory");
    let observer_text = observer_error.to_string().to_ascii_lowercase();

    for token in forbidden_tokens {
        assert!(!init_text.contains(token), "init_error reflected {token}");
        assert!(
            !replay_text.contains(token),
            "replay_error reflected {token}"
        );
        assert!(
            !observer_text.contains(token),
            "observer_error reflected {token}"
        );
    }
}
