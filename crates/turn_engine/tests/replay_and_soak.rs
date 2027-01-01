//! Generic action-only replay (`replay_steps<E: SimulationEngine>`, `replay_from_static_scenario`),
//! forward-only partial-commit failure indexing, and deterministic multi-domain soak execution
//! driving `TurnEngine` with `tactical_executor::DeterministicTacticalExecutor` (`G-5`, `G-6`,
//! `INV-1`, `INV-4`).

mod common;

use common::{
    add_atlantic_convoy_route, land_only_parity_bundle, major_nation, safe_i64, sandbox_bundle,
    slug,
};
use fog_of_war::{FowErrorCode, SimulationEngine, ValidationErrorCode};
use ground_and_supply::GroundSliceEngine;
use sim_core::{
    AirDirectiveKind, CampaignAction, CommandableEntityRef, EconomyAction, GroundAction, HexCoord,
    NavalAirAction, PlayableSide, StaticScenario, TurnAction,
};
use tactical_executor::{
    AirDirectivePlan, AirWingObjective, DeterministicTacticalExecutor, FallbackPolicyMode,
    GroundObjective, MatchSeedHex, NavalMissionPlan, NavalObjective, OperationalPlan,
    OperationalPosture, TacticalExecuteRequest, TacticalExecutor, TheaterPlanBundle,
};
use turn_engine::{
    ReplayStep, ReplayStepError, TurnEngine, replay_from_static_scenario, replay_steps,
};

/// Builds a multi-domain 2-round `Vec<ReplayStep>` mixing Stage-2-framed and direct turns.
fn multi_domain_replay_steps() -> Vec<ReplayStep> {
    vec![
        // Turn 1 UK: Stage 2 economy + campaign + reassign, then live ground + naval.
        ReplayStep::BeginStage2,
        ReplayStep::Action(TurnAction::Economy {
            action: EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: safe_i64(10),
            },
        }),
        ReplayStep::Action(TurnAction::Campaign {
            action: CampaignAction::InfluenceMinor {
                minor_nation_id: slug("norway"),
                ic_spend: safe_i64(10),
            },
        }),
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_infantry_1"),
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
        ReplayStep::Action(TurnAction::NavalAir {
            action: NavalAirAction::AssembleTaskForce {
                port_hex: HexCoord::new(5, 5),
                ship_ids: vec![slug("uk_destroyer_1")],
                sea_hex: HexCoord::new(6, 5),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
        }),
        ReplayStep::EndTurn,
        // Turn 1 USA: direct live turn without Stage 2.
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("usa_infantry_1"),
            },
        }),
        ReplayStep::EndTurn,
        // Turn 1 Germany: direct live move + round rollover to Turn 2 UK.
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("germany_infantry_1"),
                path: vec![HexCoord::new(8, 1)],
            },
        }),
        ReplayStep::EndTurn,
    ]
}

/// Verifies `replay_steps` and `replay_from_static_scenario` reproduce exact per-turn and final
/// `WorldStateHash` across Stage-2-framed and direct multi-domain turns (`G-5`, `INV-1`).
#[test]
fn replay_steps_and_from_static_scenario_reproduce_exact_multi_domain_hashes() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("static scenario");
    let steps = multi_domain_replay_steps();

    let mut manual_engine =
        TurnEngine::from_static_scenario(scenario.clone(), 501).expect("init manual engine");
    for step in &steps {
        match step {
            ReplayStep::BeginStage2 => manual_engine.begin_stage2().expect("begin Stage 2"),
            ReplayStep::FinishStage2 => {
                let _ = manual_engine.finish_stage2().expect("finish Stage 2");
            }
            ReplayStep::Action(action) => {
                let _ = manual_engine.apply_action(action).expect("apply action");
            }
            ReplayStep::EndTurn => {
                let _ = manual_engine.end_turn().expect("end turn");
            }
        }
    }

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

    // Prefix steps 0..2 succeed; step 2 fails validation (empty movement path).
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

    let mut target_engine =
        TurnEngine::from_static_scenario(scenario.clone(), 503).expect("target");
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

    // Step 1 fails engine stage check (`BeginStage2` twice -> FowErrorCode::StageViolation).
    let mut stage_engine = TurnEngine::from_static_scenario(scenario, 503).expect("stage target");
    let stage_error = replay_steps(
        &mut stage_engine,
        &[ReplayStep::BeginStage2, ReplayStep::BeginStage2],
    )
    .expect_err("duplicate BeginStage2 must fail at step_index 1");
    assert_eq!(stage_error.step_index, 1);
    assert!(matches!(
        stage_error.cause,
        ReplayStepError::Engine(ref fow_error)
            if fow_error.code == FowErrorCode::StageViolation
    ));
    assert!(!stage_engine.is_poisoned());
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
    let mut bundle = sandbox_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .initial_belligerent = true;
    add_atlantic_convoy_route(&mut bundle);
    let scenario = StaticScenario::from_bundle(bundle).expect("soak static scenario");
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
