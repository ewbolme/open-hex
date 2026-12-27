//! Native and `wasm32-unknown-unknown` cross-architecture determinism and parity suite verifying
//! exact canonical land/sea A* paths, `DeterministicTacticalExecutor` `applied_actions`,
//! `AiRngKey` draws, independent `WorldStateHash` parity, `EngineTransportHost` `.openhex` base64
//! execution, and `DirectoryPath` -> `UnsupportedOperation` non-reflection & session preservation
//! on `wasm32` (`G-6`, `INV-1`, `INV-5`).

mod common;

use std::collections::BTreeMap;

use common::{
    major_nation, sandbox_bundle, sandbox_hex_id, sandbox_openhex_base64, sandbox_world, slug,
    spawn_land_unit, uk_west_request,
};
use fog_of_war::SimulationEngine;
use ground_and_supply::GroundSliceEngine;
use scenario_schema::{NavalShipPlacement, TaskForcePlacement};
use sim_core::{AiRngKey, GroundAction, HexCoord, TurnAction, WorldState};
#[cfg(target_arch = "wasm32")]
use tactical_executor::EngineTransportErrorCode;
use tactical_executor::{
    DeterministicTacticalExecutor, EngineTransportHost, EngineTransportRequest,
    EngineTransportResponse, FallbackPolicyMode, GroundObjective, MatchSeedHex, OperationalPlan,
    OperationalPosture, PROTOCOL_ABI_VERSION, ScenarioLoadSource, SeaGoalMode, TacticalExecutor,
    TheaterPlanBundle, find_bounded_land_path, find_bounded_sea_path,
};

/// Verifies land and sea bounded A* return exact canonical paths on both native and `wasm32` (`INV-1`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_bounded_land_and_sea_astar_paths_are_bit_identical() {
    let mut bundle = sandbox_bundle();
    bundle.oob.task_forces.insert(
        slug("uk_tf_wasm"),
        TaskForcePlacement {
            owner_nation: major_nation("uk"),
            command_node_id: slug("uk_theater_west"),
            sea_hex: HexCoord::new(4, 5),
            ships: BTreeMap::from([(
                slug("uk_dd_wasm"),
                NavalShipPlacement {
                    unit_type_id: slug("destroyer"),
                    hp_bps: 10_000,
                },
            )]),
        },
    );
    let engine = GroundSliceEngine::from_scenario(bundle, 1001).expect("engine");
    let view = engine.active_fow_view().expect("view");
    let scenario = engine.static_scenario();

    let land_path =
        find_bounded_land_path(view, scenario, &slug("uk_infantry_1"), HexCoord::new(4, 1))
            .expect("land path");
    assert_eq!(land_path, vec![HexCoord::new(3, 0), HexCoord::new(4, 1)]);

    let sea_path = find_bounded_sea_path(
        view,
        scenario,
        &slug("uk_tf_wasm"),
        HexCoord::new(7, 5),
        SeaGoalMode::ExactHex,
    )
    .expect("sea path");
    assert_eq!(
        sea_path,
        vec![
            HexCoord::new(5, 4),
            HexCoord::new(6, 5),
            HexCoord::new(7, 5),
        ]
    );
}

/// Verifies `DeterministicTacticalExecutor` emits exact canonical `applied_actions`, exact
/// `AiRngKey` tie-break (`ai_steps_executed == 1`), and identical `WorldStateHash` matching an
/// independent `GroundSliceEngine` replay on both native and `wasm32` (`INV-1`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_tactical_executor_produces_deterministic_actions_and_state_hashes() {
    let executor = DeterministicTacticalExecutor;
    let match_seed = 1002_u64;

    let build_tie_world = || {
        let mut world = sandbox_world(match_seed);
        // Move `uk_armor_1` to `(1, 2)` so only `uk_infantry_1` at `(2, 1)` is adjacent to `(3, 0)` and `(3, 1)`.
        world
            .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(1, 2), 5, false)
            .expect("relocate uk_armor_1 to (1, 2)");
        world
            .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 0), 4, false)
            .expect("place first equal defender at (3, 0)");
        spawn_land_unit(
            &mut world,
            "germany_wasm_tie",
            "infantry_div",
            major_nation("germany"),
            "germany_theater_west",
            HexCoord::new(3, 1),
            10_000,
            0,
        );
        world
    };

    let mut draw_index = 0_u32;
    let expected_tie_index = AiRngKey {
        match_seed,
        turn: 1,
        major_power_id: slug("uk"),
        role_id: slug("uk_theater_west_role"),
        ai_step_seq: 0,
    }
    .draw_bounded_u64(2, &mut draw_index)
    .expect("AiRngKey draw") as usize;
    let expected_attack_target = [HexCoord::new(3, 0), HexCoord::new(3, 1)][expected_tie_index];
    let expected_actions = vec![
        TurnAction::Ground {
            action: GroundAction::AttackHex {
                attacker_id: slug("uk_infantry_1"),
                target_hex: expected_attack_target,
            },
        },
        TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("uk_armor_1"),
            },
        },
    ];

    let plan = TheaterPlanBundle {
        operational: Some(OperationalPlan {
            major_power_id: slug("uk"),
            theater_command_id: slug("uk_theater_west"),
            role_id: slug("uk_theater_west_role"),
            turn: 1,
            posture: OperationalPosture::Offensive,
            objectives: vec![
                GroundObjective::CaptureHex {
                    target_hex: HexCoord::new(6, 1),
                    priority: 10,
                    assigned_units: vec![slug("uk_infantry_1")],
                },
                GroundObjective::HoldHex {
                    target_hex: HexCoord::new(1, 2),
                    priority: 5,
                    entrench: true,
                    assigned_units: vec![slug("uk_armor_1")],
                },
            ],
            notes: None,
        }),
        air: None,
        naval: None,
    };
    let request = uk_west_request(match_seed, Some(plan), FallbackPolicyMode::Hold, None);

    let mut first_engine = GroundSliceEngine::new(build_tie_world()).expect("first engine");
    let first_response = executor
        .execute_theater_plan(&mut first_engine, &request)
        .expect("first run");

    let mut second_engine = GroundSliceEngine::new(build_tie_world()).expect("second engine");
    let second_response = executor
        .execute_theater_plan(&mut second_engine, &request)
        .expect("second run");

    let mut independent_engine =
        GroundSliceEngine::new(build_tie_world()).expect("independent replay engine");
    for action in &expected_actions {
        independent_engine
            .apply_action(action)
            .expect("independent replay action");
    }

    assert_eq!(first_response, second_response);
    assert_eq!(first_response.ai_steps_executed, 1);
    assert_eq!(first_response.applied_actions, expected_actions);
    assert_eq!(first_engine.state_hash(), second_engine.state_hash());
    assert_eq!(first_engine.state_hash(), independent_engine.state_hash());
}

/// Verifies `EngineTransportHost::for_ground_slice()` loads `.openhex` base64 archives and runs
/// `ExecuteTheaterPlan` + `EndTurn` on both native and `wasm32`, while rejecting `DirectoryPath`
/// with non-reflecting `UnsupportedOperation` and preserving session state on `wasm32` (`G-6`, `INV-1`, `INV-5`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_transport_host_loads_openhex_base64_and_rejects_directory_path_on_wasm32() {
    let mut host = EngineTransportHost::for_ground_slice();
    let expected_world = WorldState::from_scenario(sandbox_bundle(), 1003).expect("world");
    let expected_bundle_hash = expected_world.static_scenario().bundle_hash().to_hex();

    match host.handle_request(EngineTransportRequest::InitMatch {
        abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        source: ScenarioLoadSource::OpenHexArchiveBase64 {
            openhex_base64: sandbox_openhex_base64(),
        },
        match_seed: MatchSeedHex::from_u64(1003),
    }) {
        EngineTransportResponse::StateSummary { summary } => {
            assert_eq!(summary.scenario_bundle_hash.to_hex(), expected_bundle_hash);
            assert_eq!(summary.active_power, slug("uk"));
        }
        other => panic!("expected StateSummary from OpenHexArchiveBase64, got {other:?}"),
    }

    match host.handle_request(EngineTransportRequest::ExecuteTheaterPlan {
        request: uk_west_request(1003, None, FallbackPolicyMode::Hold, None),
    }) {
        EngineTransportResponse::TheaterPlanExecuted { result } => {
            assert!(result.fallback_used);
            assert_eq!(result.applied_actions.len(), 3);
            assert_eq!(result.halted_error, None);
        }
        other => panic!("expected TheaterPlanExecuted, got {other:?}"),
    }

    match host.handle_request(EngineTransportRequest::EndTurn) {
        EngineTransportResponse::TurnEnded { result } => {
            assert_eq!(result.completed_power, slug("uk"));
            assert_eq!(result.next_active_power, slug("usa"));
        }
        other => panic!("expected TurnEnded, got {other:?}"),
    }

    #[cfg(target_arch = "wasm32")]
    {
        let pre_directory_summary = host.handle_request(EngineTransportRequest::GetStateSummary);
        let secret_path = "scenarios/secret_wasm_canary_77".to_owned();
        match host.handle_request(EngineTransportRequest::InitMatch {
            abi_version: PROTOCOL_ABI_VERSION.to_owned(),
            source: ScenarioLoadSource::DirectoryPath { path: secret_path },
            match_seed: MatchSeedHex::from_u64(1003),
        }) {
            EngineTransportResponse::Error { error } => {
                assert_eq!(error.code, EngineTransportErrorCode::UnsupportedOperation);
                assert!(
                    !error.message.contains("secret_wasm_canary_77"),
                    "wasm32 DirectoryPath error must not reflect path"
                );
            }
            other => {
                panic!("DirectoryPath on wasm32 must return UnsupportedOperation, got {other:?}")
            }
        }
        assert_eq!(
            host.handle_request(EngineTransportRequest::GetStateSummary),
            pre_directory_summary,
            "failed wasm32 DirectoryPath InitMatch must preserve prior session atomically"
        );
    }
}
