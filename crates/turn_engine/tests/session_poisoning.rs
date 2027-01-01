//! Fail-closed `SessionPoisoned` write-fence enforcement across `apply_action` and `end_turn`
//! (Phase A Steps 1, 2, and 3, Phase B Step 8, and `Stage2Strategic` guard precedence) (`G-7`,
//! `INV-3`).

mod common;

use common::{
    insert_task_force_via_checkpoint, major_nation, make_decision_event, minor_nation,
    sandbox_bundle, sandbox_hex_id, sandbox_viewport, sandbox_world, slug,
    with_checkpoint_override,
};
use fog_of_war::{ApplyActionError, FowErrorCode, SimulationEngine, ValidationErrorCode};
use scenario_schema::{DeclarativeEventDef, EventEffect, MobilizationUnitDef};
use sim_core::{
    CampaignAction, ConditionExpr, GroundAction, HexCoord, NavalAirAction, PlayableSide,
    ProductionQueueItem, TurnAction, WorldState,
};
use turn_engine::{TurnEngine, TurnEngineErrorCode};

/// Fault operation exercised by the table-driven `SessionPoisoned` write-fence test.
enum PoisonFaultTrigger {
    /// Invoke `apply_action` with the supplied [`TurnAction`].
    ApplyAction(TurnAction),
    /// Invoke `end_turn` to trigger a Phase A or Phase B closure fault.
    EndTurn,
}

/// Asserts that a poisoned `TurnEngine` reports `is_poisoned() == true`, rejects `world()` and
/// `victory_points()` with `SessionPoisoned`, returns `RuleViolation` from `validate_action`, and
/// fails closed with `FowErrorCode::SimCoreError` on every fallible `SimulationEngine` method.
fn assert_poisoned_engine_fails_closed(engine: &mut TurnEngine, case_label: &str) {
    assert!(
        engine.is_poisoned(),
        "{case_label}: is_poisoned must be true"
    );
    assert_eq!(
        engine.world().expect_err(case_label).code,
        TurnEngineErrorCode::SessionPoisoned,
        "{case_label}: world() must return SessionPoisoned"
    );
    assert_eq!(
        engine.victory_points().expect_err(case_label).code,
        TurnEngineErrorCode::SessionPoisoned,
        "{case_label}: victory_points() must return SessionPoisoned"
    );

    let probe_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    assert_eq!(
        engine
            .validate_action(&probe_action)
            .expect_err(case_label)
            .code(),
        ValidationErrorCode::RuleViolation,
        "{case_label}: validate_action must return RuleViolation when poisoned"
    );
    assert!(matches!(
        engine.apply_action(&probe_action),
        Err(ApplyActionError::Engine(ref fow_error))
            if fow_error.code == FowErrorCode::SimCoreError
    ));

    let allies_side = slug("allies");
    let viewport = sandbox_viewport();
    let fallible_codes = [
        engine.active_fow_view().expect_err(case_label).code,
        engine.fow_view(&allies_side).expect_err(case_label).code,
        engine
            .theater_fow_slice(&allies_side, &slug("uk"), &slug("uk_theater_west"), None)
            .expect_err(case_label)
            .code,
        engine
            .render_slice(&allies_side, viewport)
            .expect_err(case_label)
            .code,
        engine.stage2_validation_view().expect_err(case_label).code,
        engine.observer_view().expect_err(case_label).code,
        engine
            .observer_render_slice(viewport)
            .expect_err(case_label)
            .code,
        engine
            .turn_event_log(&allies_side)
            .expect_err(case_label)
            .code,
        engine
            .combat_reports(&allies_side)
            .expect_err(case_label)
            .code,
        engine.begin_stage2().expect_err(case_label).code,
        engine.finish_stage2().expect_err(case_label).code,
        engine.end_turn().expect_err(case_label).code,
    ];
    for error_code in fallible_codes {
        assert_eq!(
            error_code,
            FowErrorCode::SimCoreError,
            "{case_label}: fallible SimulationEngine method must return SimCoreError when poisoned"
        );
    }
}

/// Builds a world holding a pending UK spawn decision with `next_entity_seq == u64::MAX`.
fn build_pending_decision_overflow_world(match_seed: u64) -> WorldState {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_spawn_overflow"),
        make_decision_event(
            "uk",
            "opt_spawn",
            vec![(
                "opt_spawn",
                vec![EventEffect::SpawnUnit {
                    unit: MobilizationUnitDef {
                        unit_type_id: slug("infantry_div"),
                        hex: HexCoord::new(3, 1),
                    },
                    owner_nation: major_nation("uk"),
                    command_node_id: Some(slug("uk_theater_west")),
                }],
            )],
            1,
        ),
    );
    with_checkpoint_override(
        &WorldState::from_scenario(bundle, match_seed).expect("decision overflow world"),
        |dynamic| {
            dynamic.turn_meta.next_entity_seq = u64::MAX;
            dynamic
                .diplomacy_weather
                .pending_decisions
                .insert(slug("ev_spawn_overflow"), slug("uk"));
        },
    )
}

/// Builds a world whose UK production queue completes at `next_entity_seq == u64::MAX`.
fn build_production_queue_overflow_world(match_seed: u64) -> WorldState {
    with_checkpoint_override(&sandbox_world(match_seed), |dynamic| {
        dynamic.turn_meta.next_entity_seq = u64::MAX;
        dynamic
            .economy
            .stockpiles
            .get_mut("uk")
            .expect("uk")
            .available_ic = 40;
        dynamic
            .economy
            .production_queue
            .get_mut("uk")
            .expect("uk queue")
            .push(ProductionQueueItem {
                unit_type_id: slug("infantry_div"),
                target_hex: sandbox_hex_id(3, 1),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
                remaining_ic: 10,
                total_ic: 40,
            });
    })
}

/// Builds a world where UK capitulates in Step 3 and fails post-write minor custody transfer
/// because Canada's Task Force carries a Belgium ship while belligerent USA survives.
fn build_step_3_post_write_capitulation_fault_world(match_seed: u64) -> WorldState {
    let mut bundle = sandbox_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .initial_belligerent = true;
    let base_world = WorldState::from_scenario(bundle, match_seed).expect("step 3 base world");
    let mixed_fleet_world = insert_task_force_via_checkpoint(
        &base_world,
        "canada_mixed_minor_task_force",
        minor_nation("canada"),
        "uk_theater_west",
        HexCoord::new(6, 5),
        &[(
            "belgium_guest_destroyer",
            "destroyer",
            minor_nation("belgium"),
        )],
        None,
    );
    with_checkpoint_override(&mixed_fleet_world, |dynamic| {
        dynamic
            .diplomacy_weather
            .major_powers
            .get_mut("uk")
            .expect("uk")
            .morale_bps = 0;
    })
}

/// Builds a Turn-1 Germany world whose Round-2 Step 8 `SpawnUnit` fails in Phase B at
/// `next_entity_seq == u64::MAX` after Phase A already rolled the world into Turn 2.
fn build_phase_b_step_8_overflow_world(match_seed: u64) -> WorldState {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_turn_2_spawn_overflow"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 2 },
            decision_prompt: None,
            effects: vec![EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: slug("infantry_div"),
                    hex: HexCoord::new(3, 1),
                },
                owner_nation: major_nation("uk"),
                command_node_id: Some(slug("uk_theater_west")),
            }],
        },
    );
    with_checkpoint_override(
        &WorldState::from_scenario(bundle, match_seed).expect("phase B overflow world"),
        |dynamic| {
            dynamic.turn_meta.active_side = PlayableSide::Axis;
            dynamic.turn_meta.active_power = slug("germany");
            dynamic.turn_meta.next_entity_seq = u64::MAX;
        },
    )
}

/// Verifies post-write and executor faults across `apply_action` and `end_turn` (Phase A Steps
/// 1, 2, and 3, plus Phase B Step 8) latch `SessionPoisoned` and fail closed on every subsequent
/// fallible query and mutation (`G-7`, `INV-3`).
#[test]
fn apply_action_and_end_turn_faults_latch_session_poisoned_and_fail_closed() {
    let decision_overflow_world = build_pending_decision_overflow_world(410);
    let assemble_overflow_world = with_checkpoint_override(&sandbox_world(410), |dynamic| {
        dynamic.turn_meta.next_entity_seq = u64::MAX;
    });

    let fault_cases = [
        (
            "apply_action_respond_decision",
            decision_overflow_world.clone(),
            PoisonFaultTrigger::ApplyAction(TurnAction::Campaign {
                action: CampaignAction::RespondDecision {
                    event_id: slug("ev_spawn_overflow"),
                    option_id: slug("opt_spawn"),
                },
            }),
            FowErrorCode::IntegerOverflow,
        ),
        (
            "apply_action_assemble_task_force",
            assemble_overflow_world,
            PoisonFaultTrigger::ApplyAction(TurnAction::NavalAir {
                action: NavalAirAction::AssembleTaskForce {
                    port_hex: HexCoord::new(5, 5),
                    ship_ids: vec![slug("uk_destroyer_1")],
                    sea_hex: HexCoord::new(6, 5),
                    command_node_id: slug("uk_theater_west"),
                    owner_nation: major_nation("uk"),
                },
            }),
            FowErrorCode::IntegerOverflow,
        ),
        (
            "end_turn_step_1_expired_decision",
            decision_overflow_world,
            PoisonFaultTrigger::EndTurn,
            FowErrorCode::IntegerOverflow,
        ),
        (
            "end_turn_step_2_production_queue",
            build_production_queue_overflow_world(410),
            PoisonFaultTrigger::EndTurn,
            FowErrorCode::IntegerOverflow,
        ),
        (
            "end_turn_step_3_post_write_capitulation",
            build_step_3_post_write_capitulation_fault_world(410),
            PoisonFaultTrigger::EndTurn,
            FowErrorCode::SimCoreError,
        ),
        (
            "end_turn_phase_b_step_8_spawn_overflow",
            build_phase_b_step_8_overflow_world(410),
            PoisonFaultTrigger::EndTurn,
            FowErrorCode::IntegerOverflow,
        ),
    ];

    for (case_label, fault_world, trigger, expected_fow_code) in fault_cases {
        let mut engine = TurnEngine::from_world_unmodified(fault_world);
        let observed_fow_code = match trigger {
            PoisonFaultTrigger::ApplyAction(action) => match engine.apply_action(&action) {
                Err(ApplyActionError::Engine(fow_error)) => fow_error.code,
                other => panic!("{case_label}: expected Engine fault, got {other:?}"),
            },
            PoisonFaultTrigger::EndTurn => engine.end_turn().expect_err(case_label).code,
        };
        assert_eq!(observed_fow_code, expected_fow_code, "{case_label}");
        assert_poisoned_engine_fails_closed(&mut engine, case_label);
    }
}

/// Verifies poisoning latched during `Stage2Strategic` takes strict guard precedence over
/// `StageViolation` in both `victory_points()` (`SessionPoisoned`) and `end_turn()`
/// (`FowErrorCode::SimCoreError`) (`G-7`, `INV-3`).
#[test]
fn stage2_respond_decision_poison_takes_precedence_over_stage_violation() {
    let mut engine = TurnEngine::from_world_unmodified(build_pending_decision_overflow_world(414));
    engine.begin_stage2().expect("enter Stage2Strategic");

    let error = engine
        .apply_action(&TurnAction::Campaign {
            action: CampaignAction::RespondDecision {
                event_id: slug("ev_spawn_overflow"),
                option_id: slug("opt_spawn"),
            },
        })
        .expect_err("Stage 2 RespondDecision overflow must poison session");
    assert!(matches!(
        error,
        ApplyActionError::Engine(ref fow_error) if fow_error.code == FowErrorCode::IntegerOverflow
    ));

    assert_poisoned_engine_fails_closed(&mut engine, "stage2_poison_precedence");
}
