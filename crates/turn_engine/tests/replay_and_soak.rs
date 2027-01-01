//! Generic action-only replay (`replay_steps<E: SimulationEngine>`, `replay_from_static_scenario`),
//! empty-slice and victory outcomes, step-zero initialization error mapping, all engine error
//! arms, forward-only partial-commit failure indexing, and deterministic multi-domain soak
//! execution driving `TurnEngine` with `tactical_executor::DeterministicTacticalExecutor` (`G-5`,
//! `G-6`, `INV-1`, `INV-4`).

mod common;

use common::{
    apply_replay_steps_manually, land_only_parity_bundle, major_nation, make_decision_event,
    multi_domain_bundle, multi_domain_replay_steps, safe_i64, sandbox_bundle, sandbox_world, slug,
    with_checkpoint_override,
};
use fog_of_war::{FowErrorCode, SimulationEngine, ValidationErrorCode};
use ground_and_supply::GroundSliceEngine;
use scenario_schema::{DeclarativeEventDef, EventEffect, GroundUnitPlacement, MobilizationUnitDef};
use sim_core::{
    AirDirectiveKind, BPS_SCALE, CampaignAction, CommandableEntityRef, ConditionExpr,
    EconomyAction, GroundAction, HexCoord, PlayableSide, StaticScenario, TurnAction,
};
use tactical_executor::{
    AirDirectivePlan, AirWingObjective, DeterministicTacticalExecutor, FallbackPolicyMode,
    GroundObjective, MatchSeedHex, NavalMissionPlan, NavalObjective, OperationalPlan,
    OperationalPosture, TacticalExecuteRequest, TacticalExecutor, TheaterPlanBundle,
};
use turn_engine::{
    ReplayStep, ReplayStepError, TurnEngine, TurnEngineErrorCode, replay_from_static_scenario,
    replay_steps,
};

/// Verifies `replay_steps` and `replay_from_static_scenario` reproduce exact per-turn and final
/// `WorldStateHash` across Stage-2-framed and direct multi-domain turns (`G-5`, `INV-1`).
#[test]
fn replay_steps_and_from_static_scenario_reproduce_exact_multi_domain_hashes() {
    let scenario = StaticScenario::from_bundle(multi_domain_bundle()).expect("static scenario");
    let steps = multi_domain_replay_steps();

    let mut manual_engine =
        TurnEngine::from_static_scenario(scenario.clone(), 501).expect("init manual engine");
    apply_replay_steps_manually(&mut manual_engine, &steps);

    let (replayed_engine, from_static_outcome) =
        replay_from_static_scenario(scenario.clone(), 501, &steps)
            .expect("replay_from_static_scenario must succeed");

    let mut fresh_engine =
        TurnEngine::from_static_scenario(scenario, 501).expect("init fresh engine");
    let steps_outcome = replay_steps(&mut fresh_engine, &steps).expect("replay_steps must succeed");

    assert_eq!(from_static_outcome, steps_outcome);
    assert_eq!(from_static_outcome.steps_applied, steps.len());
    assert_eq!(from_static_outcome.final_turn, 2);
    assert_eq!(from_static_outcome.final_active_side, PlayableSide::Allies);
    assert_eq!(from_static_outcome.final_active_power, slug("uk"));
    assert_eq!(from_static_outcome.victor, None);
    assert_eq!(
        from_static_outcome.final_state_hash,
        manual_engine.state_hash()
    );
    assert_eq!(
        replayed_engine.world().expect("world").compute_hash(),
        from_static_outcome.final_state_hash
    );
}

/// Verifies `replay_steps` on an empty `&[]` slice performs zero mutations and returns
/// `steps_applied == 0` with the initial cursor and state hash (`G-5`, `INV-1`).
#[test]
fn replay_steps_empty_slice_returns_zero_steps_applied() {
    let mut engine = TurnEngine::new(sandbox_world(505)).expect("init engine");
    let expected_hash = engine.state_hash();

    let outcome = replay_steps(&mut engine, &[]).expect("empty replay must succeed");
    assert_eq!(outcome.steps_applied, 0);
    assert_eq!(outcome.final_turn, 1);
    assert_eq!(outcome.final_active_side, PlayableSide::Allies);
    assert_eq!(outcome.final_active_power, slug("uk"));
    assert_eq!(outcome.victor, None);
    assert_eq!(outcome.final_state_hash, expected_hash);
}

/// Verifies `replay_from_static_scenario` populates `ReplayOutcome.victor == Some(_)` and exact
/// `steps_applied` when replayed steps reach campaign victory (`G-5`, `INV-1`).
#[test]
fn replay_from_static_scenario_reports_victor_when_replay_reaches_victory() {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_replay_victory"),
        make_decision_event(
            "uk",
            "opt_win",
            vec![(
                "opt_win",
                vec![EventEffect::TriggerVictory {
                    winner: PlayableSide::Allies,
                }],
            )],
            1,
        ),
    );
    let scenario = StaticScenario::from_bundle(bundle).expect("victory static scenario");
    let steps = vec![
        ReplayStep::BeginStage2,
        ReplayStep::Action(TurnAction::Campaign {
            action: CampaignAction::RespondDecision {
                event_id: slug("ev_replay_victory"),
                option_id: slug("opt_win"),
            },
        }),
    ];

    let (engine, outcome) =
        replay_from_static_scenario(scenario, 506, &steps).expect("victory replay must succeed");
    assert_eq!(outcome.steps_applied, 2);
    assert_eq!(outcome.victor, Some(PlayableSide::Allies));
    assert_eq!(engine.victor(), Some(PlayableSide::Allies));
    assert_eq!(outcome.final_state_hash, engine.state_hash());
}

/// Verifies `replay_from_static_scenario` surfaces Turn-1 `TurnEngine::new` closure faults at
/// `step_index == 0` under `ReplayStepError::Initialization` (`G-5`, `G-7`).
#[test]
fn replay_from_static_scenario_reports_step_zero_initialization_error() {
    let mut bundle = sandbox_bundle();
    // Suffix u64::MAX - 1 sets StaticScenario::initial_next_entity_seq == u64::MAX, causing the
    // Round-1 SpawnUnit inside TurnEngine::new to fail with IntegerOverflow.
    bundle.oob.ground_units.insert(
        slug("dyn_u_18446744073709551614"),
        GroundUnitPlacement {
            unit_type_id: slug("infantry_div"),
            owner_nation: major_nation("uk"),
            command_node_id: slug("uk_theater_west"),
            hex: HexCoord::new(1, 0),
            strength_bps: BPS_SCALE,
            experience_bps: 0,
        },
    );
    bundle.events.events.insert(
        slug("ev_turn_1_spawn_overflow"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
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
    let scenario = StaticScenario::from_bundle(bundle).expect("overflow static scenario");

    let error = replay_from_static_scenario(scenario, 507, &[ReplayStep::EndTurn])
        .expect_err("Turn-1 SpawnUnit overflow must fail initialization at step_index 0");
    assert_eq!(error.step_index, 0);
    assert!(matches!(
        error.cause,
        ReplayStepError::Initialization(ref init_error)
            if init_error.code == TurnEngineErrorCode::Fow(FowErrorCode::IntegerOverflow)
    ));
}

/// Verifies `replay_steps<E: SimulationEngine>` works generically over `GroundSliceEngine` and
/// matches `TurnEngine` bit-for-bit on a land-only scenario (`G-4`, `G-5`, `INV-1`).
#[test]
fn replay_steps_runs_generically_on_ground_slice_engine_with_turn_engine_parity() {
    let scenario =
        StaticScenario::from_bundle(land_only_parity_bundle()).expect("land parity scenario");
    let land_steps = vec![
        ReplayStep::BeginStage2,
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("canada_infantry_1"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
            },
        }),
        ReplayStep::FinishStage2,
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
        }),
        ReplayStep::EndTurn,
        ReplayStep::EndTurn,
        ReplayStep::EndTurn,
    ];

    let mut ground_engine =
        GroundSliceEngine::from_static_scenario(scenario.clone(), 502).expect("GroundSliceEngine");
    let ground_outcome =
        replay_steps(&mut ground_engine, &land_steps).expect("replay on GroundSliceEngine");

    let (_, turn_engine_outcome) =
        replay_from_static_scenario(scenario, 502, &land_steps).expect("replay on TurnEngine");

    assert_eq!(ground_outcome, turn_engine_outcome);
}

/// Verifies `replay_steps` stops on the first failing step with its exact 0-based `step_index`,
/// leaves committed prefix steps intact (forward-only frame condition), and leaves the failing
/// step unapplied (`G-5`, `INV-3`).
#[test]
fn replay_steps_preserves_forward_only_prefix_and_reports_exact_failing_index() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("static scenario");
    let validation_fail_steps = vec![
        ReplayStep::BeginStage2,
        ReplayStep::FinishStage2,
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![],
            },
        }),
        ReplayStep::EndTurn,
    ];
    let mut prefix_oracle =
        TurnEngine::from_static_scenario(scenario.clone(), 503).expect("oracle");
    let _ = replay_steps(&mut prefix_oracle, &validation_fail_steps[..2])
        .expect("prefix steps 0..2 must succeed");

    let mut target_engine = TurnEngine::from_static_scenario(scenario, 503).expect("target");
    let validation_error = replay_steps(&mut target_engine, &validation_fail_steps)
        .expect_err("step 2 must fail validation");
    assert_eq!(validation_error.step_index, 2);
    assert!(matches!(
        validation_error.cause,
        ReplayStepError::Validation(ref inner)
            if inner.code() == ValidationErrorCode::InvalidTarget
    ));
    assert_eq!(target_engine.state_hash(), prefix_oracle.state_hash());
    assert_eq!(target_engine.stage(), prefix_oracle.stage());
}

/// Verifies `replay_steps` maps engine failures across `BeginStage2`, `FinishStage2`, `EndTurn`,
/// and `Action` (`ApplyActionError::Engine`) with exact 0-based `step_index` (`G-5`, `INV-3`).
#[test]
fn replay_steps_maps_all_engine_error_arms_with_exact_step_index() {
    let fresh_world = sandbox_world(508);
    let max_action_seq_world = with_checkpoint_override(&fresh_world, |dynamic| {
        dynamic.turn_meta.action_seq = u64::MAX;
    });
    let mut victorious_world = fresh_world.clone();
    victorious_world
        .set_victor(PlayableSide::Allies)
        .expect("set victor");
    let entrench_step = ReplayStep::Action(TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    });

    let cases = [
        (
            "duplicate_begin_stage2",
            TurnEngine::new(fresh_world.clone()).expect("init engine"),
            vec![ReplayStep::BeginStage2, ReplayStep::BeginStage2],
            1_usize,
            FowErrorCode::StageViolation,
        ),
        (
            "finish_stage2_in_turn_start",
            TurnEngine::new(fresh_world.clone()).expect("init engine"),
            vec![ReplayStep::FinishStage2],
            0_usize,
            FowErrorCode::StageViolation,
        ),
        (
            "end_turn_during_stage2",
            TurnEngine::new(fresh_world).expect("init engine"),
            vec![ReplayStep::BeginStage2, ReplayStep::EndTurn],
            1_usize,
            FowErrorCode::StageViolation,
        ),
        (
            "action_at_u64_max_action_seq",
            TurnEngine::from_world_unmodified(max_action_seq_world),
            vec![entrench_step.clone()],
            0_usize,
            FowErrorCode::IntegerOverflow,
        ),
        (
            "end_turn_post_victory",
            TurnEngine::from_world_unmodified(victorious_world.clone()),
            vec![ReplayStep::EndTurn],
            0_usize,
            FowErrorCode::MatchEnded,
        ),
    ];

    for (case_label, mut engine, steps, expected_index, expected_code) in cases {
        let error = replay_steps(&mut engine, &steps).expect_err(case_label);
        assert_eq!(error.step_index, expected_index, "{case_label}");
        assert!(
            matches!(
                error.cause,
                ReplayStepError::Engine(ref fow_error) if fow_error.code == expected_code
            ),
            "{case_label}: expected Engine({expected_code:?}), got {:?}",
            error.cause
        );
        assert!(!engine.is_poisoned(), "{case_label}");
    }

    // Post-victory ReplayStep::Action fails at FowSession's validation guard (`MatchEnded`).
    let mut victorious_action_engine = TurnEngine::from_world_unmodified(victorious_world);
    let action_error = replay_steps(&mut victorious_action_engine, &[entrench_step])
        .expect_err("post-victory ReplayStep::Action must fail validation");
    assert_eq!(action_error.step_index, 0);
    assert!(matches!(
        action_error.cause,
        ReplayStepError::Validation(ref validation_error)
            if validation_error.code() == ValidationErrorCode::MatchEnded
    ));
    assert!(!victorious_action_engine.is_poisoned());
}

/// Builds a Stage 3 [`TacticalExecuteRequest`] for `major_power_slug` / `theater_slug`.
fn build_tactical_request(
    match_seed: u64,
    major_power_slug: &str,
    role_slug: &str,
    theater_slug: &str,
    plan: Option<TheaterPlanBundle>,
) -> TacticalExecuteRequest {
    TacticalExecuteRequest {
        match_seed: MatchSeedHex::from_u64(match_seed),
        major_power_id: slug(major_power_slug),
        role_id: slug(role_slug),
        theater_command_id: slug(theater_slug),
        plan,
        fallback_mode: FallbackPolicyMode::Hold,
        prior_plan: None,
    }
}

/// Executes one Stage 3 theater plan through `executor`, records all committed actions, checks
/// `CINV-6`, and ends the active power's turn.
fn execute_tactical_turn_and_record(
    engine: &mut TurnEngine,
    executor: &DeterministicTacticalExecutor,
    request: &TacticalExecuteRequest,
    recorded_steps: &mut Vec<ReplayStep>,
) -> usize {
    let response = executor
        .execute_theater_plan(engine, request)
        .expect("tactical execution must succeed");
    assert!(response.halted_error.is_none());
    let committed_count = response.applied_actions.len();
    recorded_steps.extend(response.applied_actions.into_iter().map(ReplayStep::Action));
    engine
        .world()
        .expect("unpoisoned soak world")
        .verify_cinv6()
        .expect("CINV-6 ship and entity conservation must hold");
    let _ = engine.end_turn().expect("soak end_turn must succeed");
    recorded_steps.push(ReplayStep::EndTurn);
    committed_count
}

/// Applies UK's Stage 2 strategic economy and campaign actions for `round_number` and records
/// each committed [`ReplayStep`].
fn run_uk_soak_stage2(
    engine: &mut TurnEngine,
    round_number: u32,
    recorded_steps: &mut Vec<ReplayStep>,
) {
    engine.begin_stage2().expect("UK begin Stage 2");
    recorded_steps.push(ReplayStep::BeginStage2);

    let research_action = TurnAction::Economy {
        action: EconomyAction::InvestResearch {
            tech_track_id: slug("armor"),
            ic_spend: safe_i64(10),
        },
    };
    if engine.validate_action(&research_action).is_ok() {
        let _ = engine
            .apply_action(&research_action)
            .expect("UK InvestResearch");
        recorded_steps.push(ReplayStep::Action(research_action));
    }
    if round_number == 1 {
        for strategic_action in [
            TurnAction::Economy {
                action: EconomyAction::QueueProduction {
                    unit_type_id: slug("infantry_div"),
                    target_hex: HexCoord::new(0, 0),
                    command_node_id: slug("uk_theater_west"),
                    owner_nation: major_nation("uk"),
                },
            },
            TurnAction::Campaign {
                action: CampaignAction::InfluenceMinor {
                    minor_nation_id: slug("norway"),
                    ic_spend: safe_i64(10),
                },
            },
        ] {
            let _ = engine
                .apply_action(&strategic_action)
                .expect("UK Round 1 Stage 2 strategic action");
            recorded_steps.push(ReplayStep::Action(strategic_action));
        }
    }

    let _ = engine.finish_stage2().expect("UK finish Stage 2");
    recorded_steps.push(ReplayStep::FinishStage2);
}

/// Builds UK's multi-domain Stage 3 theater plan for `round_number`.
fn build_uk_soak_plan(round_number: u32) -> TheaterPlanBundle {
    let naval = (round_number == 1).then(|| NavalMissionPlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: round_number,
        missions: vec![NavalObjective::AssembleFleet {
            port_hex: HexCoord::new(5, 5),
            ship_ids: vec![slug("uk_destroyer_1")],
            sea_hex: HexCoord::new(6, 5),
            owner_nation: major_nation("uk"),
        }],
        notes: None,
    });
    TheaterPlanBundle {
        operational: Some(OperationalPlan {
            major_power_id: slug("uk"),
            theater_command_id: slug("uk_theater_west"),
            role_id: slug("uk_theater_west_role"),
            turn: round_number,
            posture: OperationalPosture::Offensive,
            objectives: vec![GroundObjective::CaptureHex {
                target_hex: HexCoord::new(7, 1),
                priority: 10,
                assigned_units: vec![slug("uk_infantry_1")],
            }],
            notes: None,
        }),
        air: Some(AirDirectivePlan {
            major_power_id: slug("uk"),
            theater_command_id: slug("uk_theater_west"),
            role_id: slug("uk_theater_west_role"),
            turn: round_number,
            directives: vec![AirWingObjective {
                air_wing_id: slug("uk_air_wing_1"),
                directive: AirDirectiveKind::AirSuperiority,
                target_hex: HexCoord::new(2, 1),
                radius_hexes: 1,
                rebase_to_airfield: None,
            }],
            notes: None,
        }),
        naval,
    }
}

/// Builds Germany's Stage 3 ground and air theater plan for `round_number`.
fn build_germany_soak_plan(round_number: u32) -> TheaterPlanBundle {
    TheaterPlanBundle {
        operational: Some(OperationalPlan {
            major_power_id: slug("germany"),
            theater_command_id: slug("germany_theater_west"),
            role_id: slug("germany_theater_role"),
            turn: round_number,
            posture: OperationalPosture::Balanced,
            objectives: vec![GroundObjective::CaptureHex {
                target_hex: HexCoord::new(5, 1),
                priority: 10,
                assigned_units: vec![slug("germany_infantry_1")],
            }],
            notes: None,
        }),
        air: Some(AirDirectivePlan {
            major_power_id: slug("germany"),
            theater_command_id: slug("germany_theater_west"),
            role_id: slug("germany_theater_role"),
            turn: round_number,
            directives: vec![AirWingObjective {
                air_wing_id: slug("germany_air_wing_1"),
                directive: AirDirectiveKind::AirSuperiority,
                target_hex: HexCoord::new(9, 1),
                radius_hexes: 1,
                rebase_to_airfield: None,
            }],
            notes: None,
        }),
        naval: None,
    }
}

/// Runs a deterministic multi-domain soak across 3 full rounds (9 power turns) driving
/// `TurnEngine` with `tactical_executor::DeterministicTacticalExecutor` (`[dev-dependencies]`
/// only), asserting `CINV-6` ship/entity conservation after every turn and exact action-only
/// replay parity (`G-5`, `G-6`, `INV-1`, `INV-4`).
#[test]
fn multi_domain_soak_with_tactical_executor_preserves_cinv6_and_replay_parity() {
    let scenario = StaticScenario::from_bundle(multi_domain_bundle()).expect("soak scenario");
    let match_seed = 504_u64;

    let mut engine = TurnEngine::from_static_scenario(scenario.clone(), match_seed)
        .expect("init soak TurnEngine");
    let executor = DeterministicTacticalExecutor;
    let mut recorded_steps: Vec<ReplayStep> = Vec::new();
    let mut total_tactical_actions: usize = 0;

    for round_number in 1..=3_u32 {
        run_uk_soak_stage2(&mut engine, round_number, &mut recorded_steps);
        let uk_request = build_tactical_request(
            match_seed,
            "uk",
            "uk_theater_west_role",
            "uk_theater_west",
            Some(build_uk_soak_plan(round_number)),
        );
        total_tactical_actions += execute_tactical_turn_and_record(
            &mut engine,
            &executor,
            &uk_request,
            &mut recorded_steps,
        );

        let usa_request = build_tactical_request(
            match_seed,
            "usa",
            "usa_theater_role",
            "usa_theater_atlantic",
            None,
        );
        total_tactical_actions += execute_tactical_turn_and_record(
            &mut engine,
            &executor,
            &usa_request,
            &mut recorded_steps,
        );

        let germany_request = build_tactical_request(
            match_seed,
            "germany",
            "germany_theater_role",
            "germany_theater_west",
            Some(build_germany_soak_plan(round_number)),
        );
        total_tactical_actions += execute_tactical_turn_and_record(
            &mut engine,
            &executor,
            &germany_request,
            &mut recorded_steps,
        );
    }

    assert!(
        total_tactical_actions >= 6,
        "soak must commit real multi-domain tactical actions"
    );
    let final_live_hash = engine.state_hash();
    let (replayed_engine, replay_outcome) =
        replay_from_static_scenario(scenario, match_seed, &recorded_steps)
            .expect("action-only replay of soak must succeed");
    assert_eq!(replay_outcome.final_state_hash, final_live_hash);
    assert_eq!(replay_outcome.final_turn, 4);
    replayed_engine
        .world()
        .expect("replayed world")
        .verify_cinv6()
        .expect("replayed CINV-6");
}
