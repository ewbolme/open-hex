//! Phase A (air) and Phase B (naval) execution tests for `DeterministicTacticalExecutor` over
//! `fog_of_war::testkit::ReferenceEngine`'s six supported naval/air actions, mid-Phase-B sea
//! spatial-index and backward-Dijkstra cache invalidation parity, unsupported naval action
//! planning (`EmbarkUnit`/`DisembarkUnit`/`NavalStrike`/`AmphibiousLanding`), Phase C exclusion
//! of claimed `EmbarkUnit` units, and clean `ValidationRejected`/`DomainNotSupported` degradation
//! (`G-4`, `INV-1`, `INV-3`).

mod common;

use std::collections::BTreeMap;

use common::{major_nation, sandbox_bundle, sandbox_hex_id, sandbox_world, slug, uk_west_request};
use fog_of_war::SimulationEngine;
use fog_of_war::testkit::ReferenceEngine;
use ground_and_supply::GroundSliceEngine;
use scenario_schema::{NavalShipPlacement, TaskForcePlacement};
use sim_core::{
    ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirDirectiveKind, ConvoyMissionKind,
    GroundAction, HexCoord, NavalAirAction, ScenarioBundle, TurnAction, WorldState,
};
use tactical_executor::{
    AirDirectivePlan, AirWingObjective, DegradedObjectiveNote, DegradedObjectiveReason,
    DeterministicTacticalExecutor, FallbackPolicyMode, GroundObjective, NavalMissionPlan,
    NavalObjective, OperationalPlan, OperationalPosture, SeaGoalMode, TacticalDomain,
    TacticalExecutor, TheaterPlanBundle, find_bounded_sea_path,
};

/// Inserts a single-ship task force placement into `bundle` at `sea_hex`.
fn insert_task_force(
    bundle: &mut ScenarioBundle,
    task_force_name: &str,
    ship_name: &str,
    ship_type_name: &str,
    owner_nation: sim_core::NationId,
    command_node_name: &str,
    sea_hex: HexCoord,
) {
    bundle.oob.task_forces.insert(
        slug(task_force_name),
        TaskForcePlacement {
            owner_nation,
            command_node_id: slug(command_node_name),
            sea_hex,
            ships: BTreeMap::from([(
                slug(ship_name),
                NavalShipPlacement {
                    unit_type_id: slug(ship_type_name),
                    hp_bps: 10_000,
                },
            )]),
        },
    );
}

/// Clears the eastern UK coastal ports at `(6, 3)` and `(7, 3)` so adjacent sea hexes start unspotted.
fn clear_eastern_uk_ports(bundle: &mut ScenarioBundle) {
    bundle.economy.convoy_routes.clear();
    for column in [6_u16, 7] {
        let hex_override = bundle
            .map
            .hex_overrides
            .get_mut(&sandbox_hex_id(column, 3))
            .expect("sandbox bundle must define eastern UK coastal port override");
        hex_override.port_level = 0;
        hex_override.initial_owner = None;
    }
}

/// Builds a UK `uk_theater_west` naval mission plan for turn 1.
fn uk_naval_plan(missions: Vec<NavalObjective>) -> NavalMissionPlan {
    NavalMissionPlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: 1,
        missions,
        notes: None,
    }
}

/// Verifies Phase A end-to-end execution of `RebaseAirWing` and `SetAirDirective` on
/// `ReferenceEngine`, including ascending `AirWingId` sort, same-airfield rebase no-op, and clean
/// `!has_acted` gating after rebase without emitting `ValidationRejected` (`G-4`, `INV-3`).
#[test]
fn executor_phase_a_executes_rebase_same_airfield_noop_and_air_directives_with_has_acted_gating() {
    let executor = DeterministicTacticalExecutor;
    let mut engine = ReferenceEngine::new(sandbox_world(901));

    let air_plan = AirDirectivePlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: 1,
        directives: vec![
            // Deliberately list `uk_air_wing_2` before `uk_air_wing_1`; `uk_air_wing_2` is already
            // based at `(2, 0)` so `rebase_to_airfield: Some((2, 0))` must be a no-op!
            AirWingObjective {
                air_wing_id: slug("uk_air_wing_2"),
                directive: AirDirectiveKind::AirSuperiority,
                target_hex: HexCoord::new(3, 1),
                radius_hexes: 2,
                rebase_to_airfield: Some(HexCoord::new(2, 0)),
            },
            AirWingObjective {
                air_wing_id: slug("uk_air_wing_1"),
                directive: AirDirectiveKind::CloseAirSupport,
                target_hex: HexCoord::new(3, 1),
                radius_hexes: 1,
                rebase_to_airfield: Some(HexCoord::new(2, 0)),
            },
        ],
        notes: None,
    };

    let response = executor
        .execute_theater_plan(
            &mut engine,
            &uk_west_request(
                901,
                Some(TheaterPlanBundle {
                    operational: None,
                    air: Some(air_plan),
                    naval: None,
                }),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("Phase A air execution succeeds");

    assert_eq!(
        response.applied_actions,
        vec![
            TurnAction::NavalAir {
                action: NavalAirAction::RebaseAirWing {
                    air_wing_id: slug("uk_air_wing_1"),
                    target_airfield_hex: HexCoord::new(2, 0),
                },
            },
            TurnAction::NavalAir {
                action: NavalAirAction::SetAirDirective {
                    air_wing_id: slug("uk_air_wing_2"),
                    directive: AirDirectiveKind::AirSuperiority,
                    target_hex: HexCoord::new(3, 1),
                    radius_hexes: 2,
                },
            },
        ]
    );
    assert!(response.degraded_objectives.is_empty());
    assert_eq!(
        engine.world().entities().air_wings["uk_air_wing_1"].airfield_hex,
        sandbox_hex_id(2, 0)
    );
    assert_eq!(
        engine.world().entities().air_wings["uk_air_wing_2"]
            .directive
            .as_ref()
            .map(|active| active.directive),
        Some(ActiveAirDirectiveKind::AirSuperiority)
    );
}

/// Verifies Phase A degrades `AirDirectivePlan` cleanly with `DomainNotSupported` when executed
/// against `GroundSliceEngine` (`G-4`, `INV-3`).
#[test]
fn executor_phase_a_degrades_air_directives_with_domain_not_supported_on_ground_slice() {
    let executor = DeterministicTacticalExecutor;
    let mut engine = GroundSliceEngine::from_scenario(sandbox_bundle(), 902).expect("ground slice");
    let air_plan = AirDirectivePlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: 1,
        directives: vec![AirWingObjective {
            air_wing_id: slug("uk_air_wing_2"),
            directive: AirDirectiveKind::AirSuperiority,
            target_hex: HexCoord::new(3, 1),
            radius_hexes: 1,
            rebase_to_airfield: None,
        }],
        notes: None,
    };

    let response = executor
        .execute_theater_plan(
            &mut engine,
            &uk_west_request(
                902,
                Some(TheaterPlanBundle {
                    operational: None,
                    air: Some(air_plan),
                    naval: None,
                }),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("Air on GroundSliceEngine degrades cleanly");
    assert!(response.applied_actions.is_empty());
    assert_eq!(
        response.degraded_objectives,
        vec![DegradedObjectiveNote {
            domain: TacticalDomain::Air,
            objective_index: Some(0),
            reason: DegradedObjectiveReason::DomainNotSupported,
            from_prior_plan: false,
        }]
    );
}

/// Verifies Phase B executes `AssembleFleet` first (binding `command_node_id`), then executes
/// task-force missions sorted ascending by `TaskForceId` regardless of submission order, including
/// adjacent `DisbandTaskForce` and non-adjacent `ReturnToPort` `AdjacentSeaHex` approach (`G-4`).
#[test]
fn executor_phase_b_assembles_fleet_sorts_task_forces_ascending_and_approaches_return_to_port() {
    let executor = DeterministicTacticalExecutor;
    let mut bundle = sandbox_bundle();
    insert_task_force(
        &mut bundle,
        "uk_tf_a_return_adj",
        "uk_dd_ret_adj",
        "destroyer",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(4, 5),
    );
    insert_task_force(
        &mut bundle,
        "uk_tf_m_patrol",
        "uk_dd_patrol",
        "destroyer",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(4, 4),
    );
    insert_task_force(
        &mut bundle,
        "uk_tf_z_return_far",
        "uk_dd_ret_far",
        "destroyer",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(6, 5),
    );

    let mut engine = ReferenceEngine::new(WorldState::from_scenario(bundle, 903).expect("world"));
    // Deliberately submit task force missions in REVERSE TaskForceId order and place AssembleFleet last.
    let naval_plan = uk_naval_plan(vec![
        NavalObjective::ReturnToPort {
            task_force_id: slug("uk_tf_z_return_far"),
            port_hex: HexCoord::new(3, 5),
        },
        NavalObjective::PatrolOrMove {
            task_force_id: slug("uk_tf_m_patrol"),
            target_hex: HexCoord::new(5, 4),
        },
        NavalObjective::ReturnToPort {
            task_force_id: slug("uk_tf_a_return_adj"),
            port_hex: HexCoord::new(3, 5),
        },
        NavalObjective::AssembleFleet {
            port_hex: HexCoord::new(3, 5),
            ship_ids: vec![slug("uk_destroyer_1")],
            sea_hex: HexCoord::new(4, 5),
            owner_nation: major_nation("uk"),
        },
    ]);

    let response = executor
        .execute_theater_plan(
            &mut engine,
            &uk_west_request(
                903,
                Some(TheaterPlanBundle {
                    operational: None,
                    air: None,
                    naval: Some(naval_plan),
                }),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("Phase B assemble/sort/return execution succeeds");

    assert!(response.degraded_objectives.is_empty());
    assert_eq!(
        response.applied_actions,
        vec![
            TurnAction::NavalAir {
                action: NavalAirAction::AssembleTaskForce {
                    owner_nation: major_nation("uk"),
                    command_node_id: slug("uk_theater_west"),
                    port_hex: HexCoord::new(3, 5),
                    ship_ids: vec![slug("uk_destroyer_1")],
                    sea_hex: HexCoord::new(4, 5),
                },
            },
            TurnAction::NavalAir {
                action: NavalAirAction::DisbandTaskForce {
                    task_force_id: slug("uk_tf_a_return_adj"),
                    port_hex: HexCoord::new(3, 5),
                },
            },
            TurnAction::NavalAir {
                action: NavalAirAction::MoveTaskForce {
                    task_force_id: slug("uk_tf_m_patrol"),
                    path: vec![HexCoord::new(5, 4)],
                },
            },
            TurnAction::NavalAir {
                action: NavalAirAction::MoveTaskForce {
                    task_force_id: slug("uk_tf_z_return_far"),
                    path: vec![HexCoord::new(5, 4), HexCoord::new(4, 5)],
                },
            },
        ]
    );
}

/// Verifies Phase B `ConvoyMission` executes off-route `Clear`, on-route `Escort` and `Raid`,
/// frontier-first blocked-hex detour, and all-blocked `UnreachableTarget` (`G-4`, `INV-3`).
#[test]
fn executor_phase_b_executes_convoy_clear_on_route_escort_raid_and_blocked_detours() {
    let executor = DeterministicTacticalExecutor;
    let mut bundle = sandbox_bundle();
    // 1. Off-route `Clear` at `(4, 5)` (`sz_west`) targeting `convoy_east_far` -> direct SetConvoyMission.
    insert_task_force(
        &mut bundle,
        "uk_tf_a_clear",
        "uk_dd_clear",
        "destroyer",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(4, 5),
    );
    // 2. Already-on-route `Escort` at `(6, 5)` (`sz_east`) -> direct SetConvoyMission(Escort).
    insert_task_force(
        &mut bundle,
        "uk_tf_b_escort_on",
        "uk_dd_escort_on",
        "destroyer",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(6, 5),
    );
    // 3. Already-on-route `Raid` at `(5, 5)` (`sz_mid`) -> direct SetConvoyMission(Raid).
    insert_task_force(
        &mut bundle,
        "uk_tf_c_raid_on",
        "uk_dd_raid_on",
        "destroyer",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(5, 5),
    );
    // 4. Off-route `Escort` at `(5, 4)` (`sz_mid`, equidistant g=1 from `(6, 4)` HexId 54 and
    //    `(6, 5)` HexId 66 in `sz_east`): spotted enemy blocking `(6, 4)` must divert to `(6, 5)`.
    insert_task_force(
        &mut bundle,
        "uk_tf_d_detour",
        "uk_dd_detour",
        "destroyer",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(5, 4),
    );
    insert_task_force(
        &mut bundle,
        "de_tf_block_top",
        "de_dd_block_top",
        "destroyer",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(6, 4),
    );

    let mut engine = ReferenceEngine::new(WorldState::from_scenario(bundle, 904).expect("world"));
    let naval_plan = uk_naval_plan(vec![
        NavalObjective::ConvoyMission {
            task_force_id: slug("uk_tf_a_clear"),
            route_id: slug("convoy_east_far"),
            mission: ConvoyMissionKind::Clear,
        },
        NavalObjective::ConvoyMission {
            task_force_id: slug("uk_tf_b_escort_on"),
            route_id: slug("convoy_east_far"),
            mission: ConvoyMissionKind::Escort,
        },
        NavalObjective::ConvoyMission {
            task_force_id: slug("uk_tf_c_raid_on"),
            route_id: slug("convoy_mid_east"),
            mission: ConvoyMissionKind::Raid,
        },
        NavalObjective::ConvoyMission {
            task_force_id: slug("uk_tf_d_detour"),
            route_id: slug("convoy_east_far"),
            mission: ConvoyMissionKind::Escort,
        },
    ]);

    let response = executor
        .execute_theater_plan(
            &mut engine,
            &uk_west_request(
                904,
                Some(TheaterPlanBundle {
                    operational: None,
                    air: None,
                    naval: Some(naval_plan),
                }),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("convoy run succeeds");
    assert!(response.degraded_objectives.is_empty());
    assert!(response.applied_actions.contains(&TurnAction::NavalAir {
        action: NavalAirAction::SetConvoyMission {
            task_force_id: slug("uk_tf_a_clear"),
            route_id: slug("convoy_east_far"),
            mission: ConvoyMissionKind::Clear,
        },
    }));
    assert_eq!(
        engine.world().entities().task_forces["uk_tf_a_clear"].convoy_mission,
        None
    );
    assert_eq!(
        engine.world().entities().task_forces["uk_tf_b_escort_on"]
            .convoy_mission
            .as_ref()
            .map(|assignment| assignment.mission),
        Some(ActiveConvoyMissionKind::Escort)
    );
    assert_eq!(
        engine.world().entities().task_forces["uk_tf_c_raid_on"]
            .convoy_mission
            .as_ref()
            .map(|assignment| assignment.mission),
        Some(ActiveConvoyMissionKind::Raid)
    );
    assert!(response.applied_actions.contains(&TurnAction::NavalAir {
        action: NavalAirAction::MoveTaskForce {
            task_force_id: slug("uk_tf_d_detour"),
            path: vec![HexCoord::new(6, 5)],
        },
    }));
}

/// Verifies Phase B `ConvoyMission` emits `UnreachableTarget` when every hex in the target convoy
/// route's sea zones is blocked by spotted enemy Task Forces (`G-4`, `INV-3`).
#[test]
fn executor_phase_b_emits_unreachable_target_when_all_convoy_route_hexes_are_blocked() {
    let executor = DeterministicTacticalExecutor;
    let mut blocked_bundle = sandbox_bundle();
    insert_task_force(
        &mut blocked_bundle,
        "uk_tf_blocked",
        "uk_dd_blocked",
        "destroyer",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(4, 5),
    );
    for (index, coordinate) in [
        HexCoord::new(5, 4),
        HexCoord::new(5, 5),
        HexCoord::new(6, 4),
        HexCoord::new(6, 5),
    ]
    .into_iter()
    .enumerate()
    {
        insert_task_force(
            &mut blocked_bundle,
            &format!("de_tf_seal_{index}"),
            &format!("de_dd_seal_{index}"),
            "destroyer",
            major_nation("germany"),
            "germany_theater_west",
            coordinate,
        );
    }
    let mut blocked_engine = ReferenceEngine::new(
        WorldState::from_scenario(blocked_bundle, 904).expect("blocked world"),
    );
    blocked_engine
        .apply_recon_sweep(
            &slug("allies"),
            &[
                sandbox_hex_id(5, 4),
                sandbox_hex_id(5, 5),
                sandbox_hex_id(6, 4),
                sandbox_hex_id(6, 5),
            ],
        )
        .expect("spot all route hexes");
    let blocked_response = executor
        .execute_theater_plan(
            &mut blocked_engine,
            &uk_west_request(
                904,
                Some(TheaterPlanBundle {
                    operational: None,
                    air: None,
                    naval: Some(uk_naval_plan(vec![NavalObjective::ConvoyMission {
                        task_force_id: slug("uk_tf_blocked"),
                        route_id: slug("convoy_mid_east"),
                        mission: ConvoyMissionKind::Escort,
                    }])),
                }),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("all-blocked convoy degrades cleanly");
    assert_eq!(
        blocked_response.degraded_objectives,
        vec![DegradedObjectiveNote {
            domain: TacticalDomain::Naval,
            objective_index: Some(0),
            reason: DegradedObjectiveReason::UnreachableTarget,
            from_prior_plan: false,
        }]
    );
}

/// Verifies mid-Phase-B FoW reveal of `de_tf_ambush` at `(7, 4)` invalidates the executor's sea
/// spatial index so `uk_tf_b` diverts around `(7, 4)` matching stateless `find_bounded_sea_path` (`G-4`, `INV-2`).
#[test]
fn executor_phase_b_invalidates_sea_spatial_index_after_mid_phase_reveal() {
    let executor = DeterministicTacticalExecutor;
    let build_world = || {
        let mut bundle = sandbox_bundle();
        clear_eastern_uk_ports(&mut bundle);
        insert_task_force(
            &mut bundle,
            "uk_tf_a",
            "uk_dd_a",
            "destroyer",
            major_nation("uk"),
            "uk_theater_west",
            HexCoord::new(4, 5),
        );
        insert_task_force(
            &mut bundle,
            "uk_tf_b",
            "uk_dd_b",
            "destroyer",
            major_nation("uk"),
            "uk_theater_west",
            HexCoord::new(4, 4),
        );
        // `(7, 4)` lies directly on `uk_tf_b`'s canonical unrevealed path `[(5,4),(6,4),(7,4),(8,5)]`,
        // is distance 3 from `(4,4)`/`(4,5)` (unspotted), and distance 2 from `(5,5)` (spotted!).
        insert_task_force(
            &mut bundle,
            "de_tf_ambush",
            "de_dd_ambush",
            "destroyer",
            major_nation("germany"),
            "germany_theater_west",
            HexCoord::new(7, 4),
        );
        WorldState::from_scenario(bundle, 905).expect("world")
    };

    let mut engine = ReferenceEngine::new(build_world());
    let pre_reveal_view = engine.active_fow_view().expect("initial view");
    assert!(
        !pre_reveal_view
            .spotted_task_forces
            .contains_key("de_tf_ambush")
    );
    let pre_reveal_path = find_bounded_sea_path(
        pre_reveal_view,
        engine.static_scenario(),
        &slug("uk_tf_b"),
        HexCoord::new(8, 5),
        SeaGoalMode::ExactHex,
    )
    .expect("pre-reveal path must exist");
    assert!(
        pre_reveal_path.contains(&HexCoord::new(7, 4)),
        "pre-reveal path must route through unspotted ambush hex (7, 4): {pre_reveal_path:?}"
    );

    let mut shadow_engine = ReferenceEngine::new(build_world());
    shadow_engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::MoveTaskForce {
                task_force_id: slug("uk_tf_a"),
                path: vec![HexCoord::new(5, 5)],
            },
        })
        .expect("shadow scout move");
    let post_reveal_view = shadow_engine.active_fow_view().expect("post-reveal view");
    assert!(
        post_reveal_view
            .spotted_task_forces
            .contains_key("de_tf_ambush")
    );
    let expected_task_force_b_path = find_bounded_sea_path(
        post_reveal_view,
        shadow_engine.static_scenario(),
        &slug("uk_tf_b"),
        HexCoord::new(8, 5),
        SeaGoalMode::ExactHex,
    )
    .expect("post-reveal stateless sea path");
    assert!(!expected_task_force_b_path.contains(&HexCoord::new(7, 4)));
    assert_ne!(expected_task_force_b_path, pre_reveal_path);

    let naval_plan = uk_naval_plan(vec![
        NavalObjective::PatrolOrMove {
            task_force_id: slug("uk_tf_a"),
            target_hex: HexCoord::new(5, 5),
        },
        NavalObjective::PatrolOrMove {
            task_force_id: slug("uk_tf_b"),
            target_hex: HexCoord::new(8, 5),
        },
    ]);
    let response = executor
        .execute_theater_plan(
            &mut engine,
            &uk_west_request(
                905,
                Some(TheaterPlanBundle {
                    operational: None,
                    air: None,
                    naval: Some(naval_plan),
                }),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("mid-Phase-B reveal succeeds");

    let task_force_b_path = response
        .applied_actions
        .iter()
        .find_map(|action| match action {
            TurnAction::NavalAir {
                action:
                    NavalAirAction::MoveTaskForce {
                        task_force_id,
                        path,
                    },
            } if task_force_id.as_str() == "uk_tf_b" => Some(path.clone()),
            _ => None,
        })
        .expect("uk_tf_b must commit MoveTaskForce");
    assert_eq!(task_force_b_path, expected_task_force_b_path);
}

/// Verifies low-MP (`1 MP` / `2 MP`) Phase B missions targeting the same distant sea goal
/// invalidate the cached sea backward Dijkstra table when the first task force reveals an enemy (`G-4`).
#[test]
fn executor_phase_b_invalidates_sea_backward_dijkstra_cache_after_mid_phase_reveal() {
    let executor = DeterministicTacticalExecutor;
    let mut bundle = sandbox_bundle();
    clear_eastern_uk_ports(&mut bundle);
    insert_task_force(
        &mut bundle,
        "uk_tf_a",
        "uk_dd_a",
        "destroyer",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(4, 5),
    );
    insert_task_force(
        &mut bundle,
        "uk_tf_b",
        "uk_dd_b",
        "destroyer",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(4, 4),
    );
    insert_task_force(
        &mut bundle,
        "de_tf_ambush",
        "de_dd_ambush",
        "destroyer",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(7, 4),
    );
    let mut world = WorldState::from_scenario(bundle, 906).expect("world");
    // `uk_tf_a` (1 MP) populates sea backward Dijkstra for `(8, 5)` unspotted, steps to `(5, 4)`
    // revealing `(7, 4)`; `uk_tf_b` (2 MP) must invalidate the cache and steer south to `(6, 5)`.
    world
        .move_task_force(&slug("uk_tf_a"), sandbox_hex_id(4, 5), 1, false)
        .expect("limit uk_tf_a to 1 MP");
    world
        .move_task_force(&slug("uk_tf_b"), sandbox_hex_id(4, 4), 2, false)
        .expect("limit uk_tf_b to 2 MP");
    let mut engine = ReferenceEngine::new(world);
    assert!(
        !engine
            .active_fow_view()
            .expect("initial view")
            .spotted_task_forces
            .contains_key("de_tf_ambush")
    );

    let naval_plan = uk_naval_plan(vec![
        NavalObjective::PatrolOrMove {
            task_force_id: slug("uk_tf_a"),
            target_hex: HexCoord::new(8, 5),
        },
        NavalObjective::PatrolOrMove {
            task_force_id: slug("uk_tf_b"),
            target_hex: HexCoord::new(8, 5),
        },
    ]);
    let response = executor
        .execute_theater_plan(
            &mut engine,
            &uk_west_request(
                906,
                Some(TheaterPlanBundle {
                    operational: None,
                    air: None,
                    naval: Some(naval_plan),
                }),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("low-MP mid-Phase-B reveal succeeds");

    assert_eq!(
        response.applied_actions,
        vec![
            TurnAction::NavalAir {
                action: NavalAirAction::MoveTaskForce {
                    task_force_id: slug("uk_tf_a"),
                    path: vec![HexCoord::new(5, 4)],
                },
            },
            TurnAction::NavalAir {
                action: NavalAirAction::MoveTaskForce {
                    task_force_id: slug("uk_tf_b"),
                    path: vec![HexCoord::new(5, 4), HexCoord::new(6, 5)],
                },
            },
        ]
    );
}

/// Verifies Phase B planning of `EmbarkUnit`/`DisembarkUnit`/`NavalStrike`/`AmphibiousLanding`
/// degrades cleanly (`ValidationRejected` on `ReferenceEngine`) while excluding claimed
/// `EmbarkUnit` ground units from Phase C auto-assignment (while unclaimed idle units still move) (`G-4`).
#[test]
fn executor_phase_b_plans_unsupported_naval_missions_and_excludes_embark_unit_from_phase_c() {
    let executor = DeterministicTacticalExecutor;
    let mut bundle = sandbox_bundle();
    for (task_force_name, ship_name, ship_type, sea_hex) in [
        (
            "uk_tf_1_embark",
            "uk_tr_emb",
            "transport",
            HexCoord::new(4, 5),
        ),
        (
            "uk_tf_2_disembark",
            "uk_tr_dis",
            "transport",
            HexCoord::new(4, 4),
        ),
        (
            "uk_tf_3_strike",
            "uk_dd_str",
            "destroyer",
            HexCoord::new(5, 5),
        ),
        (
            "uk_tf_4_amphib",
            "uk_tr_amp",
            "transport",
            HexCoord::new(8, 4),
        ),
    ] {
        insert_task_force(
            &mut bundle,
            task_force_name,
            ship_name,
            ship_type,
            major_nation("uk"),
            "uk_theater_west",
            sea_hex,
        );
    }

    let mut world = WorldState::from_scenario(bundle, 907).expect("world");
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(3, 5), 4, false)
        .expect("place uk_infantry_1 at coastal port (3, 5)");
    world
        .move_ground_unit(&slug("canada_infantry_1"), sandbox_hex_id(3, 4), 4, false)
        .expect("place canada_infantry_1 at coastal (3, 4)");
    world
        .embark_ground_unit(&slug("canada_infantry_1"), &slug("uk_tf_2_disembark"))
        .expect("embark canada_infantry_1");
    common::spawn_land_unit(
        &mut world,
        "uk_marine_1",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(3, 4),
        10_000,
        0,
    );
    world
        .embark_ground_unit(&slug("uk_marine_1"), &slug("uk_tf_4_amphib"))
        .expect("embark uk_marine_1 for amphibious landing");

    let mut engine = ReferenceEngine::new(world);
    let plan = TheaterPlanBundle {
        operational: Some(OperationalPlan {
            major_power_id: slug("uk"),
            theater_command_id: slug("uk_theater_west"),
            role_id: slug("uk_theater_west_role"),
            turn: 1,
            posture: OperationalPosture::Offensive,
            objectives: vec![GroundObjective::CaptureHex {
                target_hex: HexCoord::new(4, 2),
                priority: 9,
                assigned_units: Vec::new(),
            }],
            notes: None,
        }),
        air: None,
        naval: Some(uk_naval_plan(vec![
            NavalObjective::EmbarkUnit {
                task_force_id: slug("uk_tf_1_embark"),
                unit_id: slug("uk_infantry_1"),
            },
            NavalObjective::DisembarkUnit {
                task_force_id: slug("uk_tf_2_disembark"),
                unit_id: slug("canada_infantry_1"),
                target_hex: HexCoord::new(3, 4),
            },
            NavalObjective::NavalStrike {
                task_force_id: slug("uk_tf_3_strike"),
                target_hex: HexCoord::new(6, 5),
            },
            NavalObjective::AmphibiousLanding {
                task_force_id: slug("uk_tf_4_amphib"),
                unit_id: slug("uk_marine_1"),
                target_hex: HexCoord::new(9, 4),
            },
        ])),
    };

    let response = executor
        .execute_theater_plan(
            &mut engine,
            &uk_west_request(907, Some(plan), FallbackPolicyMode::Hold, None),
        )
        .expect("unsupported naval actions on ReferenceEngine degrade cleanly");

    let naval_reasons: Vec<(Option<u32>, DegradedObjectiveReason)> = response
        .degraded_objectives
        .iter()
        .filter(|note| note.domain == TacticalDomain::Naval)
        .map(|note| (note.objective_index, note.reason))
        .collect();
    assert_eq!(
        naval_reasons,
        vec![
            (Some(0), DegradedObjectiveReason::ValidationRejected),
            (Some(1), DegradedObjectiveReason::ValidationRejected),
            (Some(2), DegradedObjectiveReason::ValidationRejected),
            (Some(3), DegradedObjectiveReason::ValidationRejected),
        ]
    );
    // Claimed `uk_infantry_1` must hold in place during Phase C, while unclaimed idle `uk_armor_1` MUST move!
    assert!(
        !response.applied_actions.iter().any(|action| matches!(
            action,
            TurnAction::Ground {
                action: GroundAction::MoveUnit { unit_id, .. }
                    | GroundAction::EntrenchUnit { unit_id },
            } if unit_id.as_str() == "uk_infantry_1"
        )),
        "ground unit claimed by Phase B EmbarkUnit must hold in place during Phase C"
    );
    assert!(
        response.applied_actions.iter().any(|action| matches!(
            action,
            TurnAction::Ground {
                action: GroundAction::MoveUnit { unit_id, .. },
            } if unit_id.as_str() == "uk_armor_1"
        )),
        "unclaimed idle uk_armor_1 must still execute Phase C movement"
    );
}

/// Verifies Phase B `NavalStrike` approaches a distant target via bounded `AdjacentSeaHex`
/// movement on `ReferenceEngine` and degrades naval missions with `DomainNotSupported` on
/// `GroundSliceEngine` (`G-4`, `INV-3`).
#[test]
fn executor_phase_b_approaches_distant_naval_strike_and_degrades_with_domain_not_supported_on_ground_slice()
 {
    let executor = DeterministicTacticalExecutor;
    let mut bundle = sandbox_bundle();
    insert_task_force(
        &mut bundle,
        "uk_tf_strike",
        "uk_dd_strike",
        "destroyer",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(4, 5),
    );
    let mut reference_engine =
        ReferenceEngine::new(WorldState::from_scenario(bundle, 908).expect("world"));
    let distant_strike = uk_naval_plan(vec![NavalObjective::NavalStrike {
        task_force_id: slug("uk_tf_strike"),
        target_hex: HexCoord::new(8, 5),
    }]);
    let strike_response = executor
        .execute_theater_plan(
            &mut reference_engine,
            &uk_west_request(
                908,
                Some(TheaterPlanBundle {
                    operational: None,
                    air: None,
                    naval: Some(distant_strike),
                }),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("distant NavalStrike approach succeeds");
    assert_eq!(strike_response.applied_actions.len(), 1);
    assert!(matches!(
        &strike_response.applied_actions[0],
        TurnAction::NavalAir {
            action: NavalAirAction::MoveTaskForce {
                task_force_id,
                path,
            },
        } if task_force_id.as_str() == "uk_tf_strike" && !path.is_empty()
    ));
    assert!(strike_response.degraded_objectives.is_empty());

    // On GroundSliceEngine, naval actions degrade strictly with DomainNotSupported.
    let mut ground_slice_engine =
        GroundSliceEngine::from_scenario(sandbox_bundle(), 908).expect("ground slice");
    let ground_slice_naval = uk_naval_plan(vec![NavalObjective::AssembleFleet {
        port_hex: HexCoord::new(3, 5),
        ship_ids: vec![slug("uk_destroyer_1")],
        sea_hex: HexCoord::new(4, 5),
        owner_nation: major_nation("uk"),
    }]);
    let ground_slice_response = executor
        .execute_theater_plan(
            &mut ground_slice_engine,
            &uk_west_request(
                908,
                Some(TheaterPlanBundle {
                    operational: None,
                    air: None,
                    naval: Some(ground_slice_naval),
                }),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("Naval on GroundSliceEngine degrades cleanly");
    assert_eq!(
        ground_slice_response.degraded_objectives,
        vec![DegradedObjectiveNote {
            domain: TacticalDomain::Naval,
            objective_index: Some(0),
            reason: DegradedObjectiveReason::DomainNotSupported,
            from_prior_plan: false,
        }]
    );
}

/// Builds a UK Phase A request ordering `uk_air_wing_1` to rebase to `target_airfield_hex`.
fn uk_air_wing_rebase_request(
    match_seed: u64,
    target_airfield_hex: HexCoord,
) -> tactical_executor::TacticalExecuteRequest {
    let air_plan = AirDirectivePlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: 1,
        directives: vec![AirWingObjective {
            air_wing_id: slug("uk_air_wing_1"),
            directive: AirDirectiveKind::CloseAirSupport,
            target_hex: HexCoord::new(3, 1),
            radius_hexes: 1,
            rebase_to_airfield: Some(target_airfield_hex),
        }],
        notes: None,
    };
    uk_west_request(
        match_seed,
        Some(TheaterPlanBundle {
            operational: None,
            air: Some(air_plan),
            naval: None,
        }),
        FallbackPolicyMode::Hold,
        None,
    )
}

/// Verifies Phase A skips rebasing an already-acted air wing without emitting a degraded note (`G-4`, `INV-3`).
#[test]
fn executor_phase_a_skips_already_acted_air_wing_rebase_without_degraded_note() {
    let executor = DeterministicTacticalExecutor;
    let mut engine = ReferenceEngine::new(sandbox_world(909));
    engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::SetAirDirective {
                air_wing_id: slug("uk_air_wing_1"),
                directive: AirDirectiveKind::AirSuperiority,
                target_hex: HexCoord::new(2, 1),
                radius_hexes: 1,
            },
        })
        .expect("mark uk_air_wing_1 as already acted at (0, 0)");

    let pre_execution_wing = &engine
        .active_fow_view()
        .expect("active view before Phase A")
        .friendly_air_wings["uk_air_wing_1"];
    assert!(pre_execution_wing.has_acted);
    assert_eq!(pre_execution_wing.airfield_hex, HexCoord::new(0, 0));

    let response = executor
        .execute_theater_plan(
            &mut engine,
            &uk_air_wing_rebase_request(909, HexCoord::new(2, 0)),
        )
        .expect("Phase A execution over already-acted wing succeeds");

    assert!(response.applied_actions.is_empty());
    assert!(response.degraded_objectives.is_empty());
    assert_eq!(
        engine.world().entities().air_wings["uk_air_wing_1"].airfield_hex,
        sandbox_hex_id(0, 0)
    );
}

/// Verifies Phase A commits `RebaseAirWing` for a ready air wing rebasing to another friendly airfield (`G-4`, `INV-3`).
#[test]
fn executor_phase_a_rebases_ready_air_wing_to_other_friendly_airfield() {
    let executor = DeterministicTacticalExecutor;
    let mut engine = ReferenceEngine::new(sandbox_world(910));

    let response = executor
        .execute_theater_plan(
            &mut engine,
            &uk_air_wing_rebase_request(910, HexCoord::new(2, 0)),
        )
        .expect("Phase A execution over ready wing succeeds");

    assert_eq!(
        response.applied_actions,
        vec![TurnAction::NavalAir {
            action: NavalAirAction::RebaseAirWing {
                air_wing_id: slug("uk_air_wing_1"),
                target_airfield_hex: HexCoord::new(2, 0),
            },
        }]
    );
    assert!(response.degraded_objectives.is_empty());
    assert_eq!(
        engine.world().entities().air_wings["uk_air_wing_1"].airfield_hex,
        sandbox_hex_id(2, 0)
    );
}

/// Builds a `ReferenceEngine` with a 1-movement-point UK escort at `(8, 5)` and spotted enemy blockers.
fn build_low_movement_convoy_engine(blocker_coordinates: &[HexCoord]) -> ReferenceEngine {
    let mut bundle = sandbox_bundle();
    insert_task_force(
        &mut bundle,
        "uk_convoy_escort",
        "uk_escort_destroyer",
        "destroyer",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(8, 5),
    );
    for (blocker_index, &blocker_coordinate) in blocker_coordinates.iter().enumerate() {
        insert_task_force(
            &mut bundle,
            &format!("germany_blocker_{blocker_index}"),
            &format!("germany_blocker_ship_{blocker_index}"),
            "destroyer",
            major_nation("germany"),
            "germany_theater_west",
            blocker_coordinate,
        );
    }

    let mut world = WorldState::from_scenario(bundle, 911).expect("convoy approach world");
    world
        .move_task_force(&slug("uk_convoy_escort"), sandbox_hex_id(8, 5), 1, false)
        .expect("limit uk_convoy_escort to 1 movement point");
    ReferenceEngine::new(world)
}

/// Verifies Phase B Step-2 convoy fallback commits a partial-turn move toward the canonical nearest unblocked route hex (`G-4`, `INV-3`).
#[test]
fn executor_phase_b_executes_step_two_partial_convoy_approach_without_setting_mission() {
    let executor = DeterministicTacticalExecutor;
    let start_coordinate = HexCoord::new(8, 5);
    assert_eq!(
        sim_core::hex_distance(start_coordinate, HexCoord::new(6, 4)),
        2
    );
    assert_eq!(
        sim_core::hex_distance(start_coordinate, HexCoord::new(6, 5)),
        2
    );
    assert!(sandbox_hex_id(6, 4) < sandbox_hex_id(6, 5));

    let approach_cases: &[(&str, &[HexCoord], HexCoord, HexCoord)] = &[
        (
            "unblocked route ties break toward lower HexId (6, 4)",
            &[],
            HexCoord::new(6, 4),
            HexCoord::new(7, 4),
        ),
        (
            "blocked (6, 4) and (7, 4) divert toward next unblocked route hex (6, 5)",
            &[HexCoord::new(6, 4), HexCoord::new(7, 4)],
            HexCoord::new(6, 5),
            HexCoord::new(7, 5),
        ),
    ];

    for &(case_label, blocker_coordinates, expected_route_goal, expected_step) in approach_cases {
        let mut engine = build_low_movement_convoy_engine(blocker_coordinates);
        let initial_view = engine.active_fow_view().expect("initial naval view");
        for blocker_index in 0..blocker_coordinates.len() {
            assert!(
                initial_view
                    .spotted_task_forces
                    .contains_key(format!("germany_blocker_{blocker_index}").as_str()),
                "{case_label}: blocker {blocker_index} must be spotted"
            );
        }
        let expected_path = find_bounded_sea_path(
            initial_view,
            engine.static_scenario(),
            &slug("uk_convoy_escort"),
            expected_route_goal,
            SeaGoalMode::ExactHex,
        )
        .expect("bounded sea path toward nearest unblocked route hex");
        assert_eq!(expected_path, vec![expected_step], "{case_label}");

        let naval_plan = uk_naval_plan(vec![NavalObjective::ConvoyMission {
            task_force_id: slug("uk_convoy_escort"),
            route_id: slug("convoy_mid_east"),
            mission: ConvoyMissionKind::Escort,
        }]);
        let response = executor
            .execute_theater_plan(
                &mut engine,
                &uk_west_request(
                    911,
                    Some(TheaterPlanBundle {
                        operational: None,
                        air: None,
                        naval: Some(naval_plan),
                    }),
                    FallbackPolicyMode::Hold,
                    None,
                ),
            )
            .expect("Step-2 partial convoy approach succeeds");

        assert_eq!(
            response.applied_actions,
            vec![TurnAction::NavalAir {
                action: NavalAirAction::MoveTaskForce {
                    task_force_id: slug("uk_convoy_escort"),
                    path: vec![expected_step],
                },
            }],
            "{case_label}: must commit only partial MoveTaskForce without SetConvoyMission"
        );
        assert!(response.degraded_objectives.is_empty(), "{case_label}");
        assert_eq!(
            engine.world().entities().task_forces["uk_convoy_escort"].convoy_mission,
            None,
            "{case_label}: convoy mission must remain unset while still off-route"
        );
    }
}
