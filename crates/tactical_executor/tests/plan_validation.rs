//! Rust-side `RoleTopology` authorization, cycle-guarded `FowView` command-subtree derivation,
//! uniform ground/air/naval plan sanitization, O(1) nested-vector caps, per-ID stripping, post-
//! spatial deduplication, and domain-isolated `FallbackPolicy` (`G-2`, `INV-3`, `INV-4`).

mod common;

use std::collections::BTreeSet;

use common::{major_nation, sandbox_bundle, sandbox_world, slug, uk_west_request};
use fog_of_war::testkit::ReferenceEngine;
use fog_of_war::{GroundUnitLocationView, SimulationEngine};
use scenario_schema::PortShipPlacement;
use sim_core::{
    AirDirectiveKind, CommandNodeKind, CommandNodeState, ConvoyMissionKind, HexCoord, PlayableSide,
    RoleArchetype, RoleBindingDef, TaskForceId, WorldState,
};
use tactical_executor::{
    AirDirectivePlan, AirWingObjective, DegradedObjectiveNote, DegradedObjectiveReason,
    FallbackPolicyMode, GroundObjective, MAX_ASSIGNED_UNITS_PER_OBJECTIVE, MAX_PLAN_NOTES_BYTES,
    MAX_PLAN_OBJECTIVES, MAX_SHIPS_PER_FLEET, MAX_WAYPOINTS_PER_OBJECTIVE, NavalMissionPlan,
    NavalObjective, OperationalPlan, OperationalPosture, TacticalDomain, TacticalErrorCode,
    TheaterPlanBundle, validate_theater_plan_bundle,
};

/// Builds a minimal valid UK `uk_theater_west` operational plan with one `CaptureHex` objective.
fn simple_operational_plan(turn: u32) -> OperationalPlan {
    OperationalPlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn,
        posture: OperationalPosture::Offensive,
        objectives: vec![GroundObjective::CaptureHex {
            target_hex: HexCoord::new(4, 1),
            priority: 5,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
        notes: None,
    }
}

/// Builds a minimal valid UK `uk_theater_west` air directive plan with one in-range wing.
fn simple_air_plan(turn: u32) -> AirDirectivePlan {
    AirDirectivePlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn,
        directives: vec![AirWingObjective {
            air_wing_id: slug("uk_air_wing_1"),
            directive: AirDirectiveKind::AirSuperiority,
            target_hex: HexCoord::new(2, 1),
            radius_hexes: 1,
            rebase_to_airfield: None,
        }],
        notes: None,
    }
}

/// Builds a minimal valid UK `uk_theater_west` naval plan assembling `uk_destroyer_1` at `(3, 5)`.
fn simple_naval_plan(turn: u32) -> NavalMissionPlan {
    NavalMissionPlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn,
        missions: vec![NavalObjective::AssembleFleet {
            port_hex: HexCoord::new(3, 5),
            ship_ids: vec![slug("uk_destroyer_1")],
            sea_hex: HexCoord::new(4, 5),
            owner_nation: major_nation("uk"),
        }],
        notes: None,
    }
}

/// Builds a `ReferenceEngine` with two UK task forces (`task_force_west` in `sz_west`,
/// `task_force_east` in `sz_mid`) plus extra docked port ships for isolated naval tests.
fn naval_validation_engine(match_seed: u64) -> ReferenceEngine {
    let mut bundle = sandbox_bundle();
    for (ship_name, port_hex) in [
        ("uk_port_ship_a", HexCoord::new(3, 5)),
        ("uk_port_ship_b", HexCoord::new(3, 5)),
        ("uk_port_ship_c", HexCoord::new(3, 5)),
        ("uk_port_ship_d", HexCoord::new(3, 5)),
        ("uk_port_ship_e", HexCoord::new(3, 5)),
        ("uk_port_ship_f", HexCoord::new(3, 5)),
        ("uk_port_ship_g", HexCoord::new(3, 5)),
        ("uk_other_port_ship", HexCoord::new(6, 3)),
    ] {
        bundle.oob.port_ships.insert(
            slug(ship_name),
            PortShipPlacement {
                unit_type_id: slug("destroyer"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                port_hex,
                hp_bps: 10_000,
            },
        );
    }
    let mut world = WorldState::from_scenario(bundle, match_seed).expect("naval test world");
    let task_force_west_id: TaskForceId = slug("task_force_west");
    let task_force_east_id: TaskForceId = slug("task_force_east");
    let task_force_extra_id: TaskForceId = slug("task_force_extra");
    let sea_west = world.hex_id(HexCoord::new(4, 5)).expect("sea west");
    let sea_mid = world.hex_id(HexCoord::new(5, 5)).expect("sea mid");
    world
        .assemble_task_force(
            task_force_west_id,
            major_nation("uk"),
            slug("uk_theater_west"),
            sea_west,
            &[slug("uk_destroyer_1")],
        )
        .expect("assemble task_force_west");
    world
        .assemble_task_force(
            task_force_east_id.clone(),
            major_nation("uk"),
            slug("uk_theater_west"),
            sea_west,
            &[slug("uk_transport_1")],
        )
        .expect("assemble task_force_east");
    world
        .assemble_task_force(
            task_force_extra_id,
            major_nation("uk"),
            slug("uk_theater_west"),
            sea_west,
            &[slug("uk_port_ship_f")],
        )
        .expect("assemble task_force_extra");
    world
        .move_task_force(&task_force_east_id, sea_mid, 3, false)
        .expect("move task_force_east into sz_mid");
    ReferenceEngine::new(world)
}

/// Verifies fail-closed root scope and `RoleTopology` authorization failures, including isolated
/// `power_view.side_id` mismatch (`G-2`, `INV-4`).
#[test]
fn validate_theater_plan_bundle_rejects_invalid_root_scope_and_role_bindings() {
    let engine = ReferenceEngine::new(sandbox_world(601));
    let base_view = engine.active_fow_view().expect("active view").clone();
    let scenario = engine.static_scenario();
    let base_topology = engine.role_topology().clone();
    let base_request = uk_west_request(601, None, FallbackPolicyMode::Hold, None);

    let mut ended_view = base_view.clone();
    ended_view.victor = Some(PlayableSide::Allies);
    let ended_error =
        validate_theater_plan_bundle(&ended_view, scenario, &base_topology, &base_request)
            .expect_err("victor.is_some() must return MatchEnded");
    assert_eq!(ended_error.code, TacticalErrorCode::MatchEnded);

    let mut wrong_power_request = base_request.clone();
    wrong_power_request.major_power_id = slug("usa");

    let mut capitulated_view = base_view.clone();
    capitulated_view
        .diplomacy
        .major_powers
        .get_mut("uk")
        .expect("uk")
        .capitulated = true;

    let mut wrong_power_side_view = base_view.clone();
    wrong_power_side_view
        .diplomacy
        .major_powers
        .get_mut("uk")
        .expect("uk")
        .side_id = slug("axis");

    let mut wrong_viewing_side = base_view.clone();
    wrong_viewing_side.viewing_side = slug("axis");

    let mut missing_power_topology = base_topology.clone();
    missing_power_topology.major_powers.remove("uk");

    let mut wrong_topology_side = base_topology.clone();
    wrong_topology_side
        .major_powers
        .get_mut("uk")
        .expect("uk")
        .side_id = slug("axis");

    let mut hq_as_theater_request = base_request.clone();
    hq_as_theater_request.theater_command_id = slug("uk_hq_west");

    let mut foreign_theater_request = base_request.clone();
    foreign_theater_request.theater_command_id = slug("usa_theater_atlantic");

    let mut wrong_bound_role_request = base_request.clone();
    wrong_bound_role_request.role_id = slug("uk_theater_reserve_role");

    let invalid_scope_cases = [
        (
            "wrong active power",
            &base_view,
            &base_topology,
            &wrong_power_request,
        ),
        (
            "capitulated active power",
            &capitulated_view,
            &base_topology,
            &base_request,
        ),
        (
            "isolated power_view side_id mismatch",
            &wrong_power_side_view,
            &base_topology,
            &base_request,
        ),
        (
            "viewing side mismatch",
            &wrong_viewing_side,
            &base_topology,
            &base_request,
        ),
        (
            "missing power in topology",
            &base_view,
            &missing_power_topology,
            &base_request,
        ),
        (
            "topology side mismatch",
            &base_view,
            &wrong_topology_side,
            &base_request,
        ),
        (
            "FieldHq passed as theater root",
            &base_view,
            &base_topology,
            &hq_as_theater_request,
        ),
        (
            "allied foreign theater root",
            &base_view,
            &base_topology,
            &foreign_theater_request,
        ),
        (
            "mismatched bound role_id",
            &base_view,
            &base_topology,
            &wrong_bound_role_request,
        ),
    ];
    for (case_label, candidate_view, candidate_topology, candidate_request) in invalid_scope_cases {
        let error = validate_theater_plan_bundle(
            candidate_view,
            scenario,
            candidate_topology,
            candidate_request,
        )
        .expect_err(&format!("{case_label} must fail closed"));
        assert_eq!(
            error.code,
            TacticalErrorCode::InvalidScope,
            "unexpected error code for {case_label}: {error:?}"
        );
    }
}

/// Verifies sparse `power_roles` scopes unbound `RoleId` checks strictly per major power rather
/// than globally across allied powers (`G-2`, `INV-4`).
#[test]
fn validate_theater_plan_bundle_scopes_sparse_role_ids_strictly_per_power() {
    let engine = ReferenceEngine::new(sandbox_world(602));
    let view = engine.active_fow_view().expect("view");
    let mut sparse_topology = engine.role_topology().clone();
    sparse_topology
        .major_powers
        .get_mut("uk")
        .expect("uk topology")
        .roles
        .remove("uk_theater_west_role");
    let usa_roles = &mut sparse_topology
        .major_powers
        .get_mut("usa")
        .expect("usa topology")
        .roles;
    usa_roles.remove("usa_theater_role");
    usa_roles.insert(
        slug("shared_sparse_role"),
        RoleBindingDef {
            archetype: RoleArchetype::TheaterBranchCommander,
            command_node_id: slug("usa_theater_atlantic"),
        },
    );

    let mut colliding_uk_role = uk_west_request(602, None, FallbackPolicyMode::Hold, None);
    colliding_uk_role.role_id = slug("uk_high_command");
    let collision_error = validate_theater_plan_bundle(
        view,
        engine.static_scenario(),
        &sparse_topology,
        &colliding_uk_role,
    )
    .expect_err("role already bound to UK high command must be rejected");
    assert_eq!(collision_error.code, TacticalErrorCode::InvalidScope);

    let mut allied_name_request = uk_west_request(
        602,
        Some(TheaterPlanBundle {
            operational: None,
            air: None,
            naval: None,
        }),
        FallbackPolicyMode::Hold,
        None,
    );
    allied_name_request.role_id = slug("shared_sparse_role");
    let validated = validate_theater_plan_bundle(
        view,
        engine.static_scenario(),
        &sparse_topology,
        &allied_name_request,
    )
    .expect("per-power sparse RoleId absent from UK must succeed even if present in USA");
    assert!(!validated.fallback_used);
}

/// Verifies cycle-guarded ancestor walks reject corrupt active-power command trees while skipping
/// unrelated allied powers' command trees in the same side-scoped `FowView` (`G-2`, `INV-4`).
#[test]
fn validate_theater_plan_bundle_guards_cycles_and_ignores_unrelated_allied_trees() {
    let engine = ReferenceEngine::new(sandbox_world(603));
    let base_view = engine.active_fow_view().expect("view").clone();
    let scenario = engine.static_scenario();
    let topology = engine.role_topology();
    let request = uk_west_request(
        603,
        Some(TheaterPlanBundle {
            operational: Some(simple_operational_plan(1)),
            air: None,
            naval: None,
        }),
        FallbackPolicyMode::Hold,
        None,
    );

    let mut theater_cycle_view = base_view.clone();
    theater_cycle_view
        .friendly_command_nodes
        .get_mut("uk_theater_west")
        .expect("theater")
        .parent = Some(slug("uk_theater_west"));
    assert_eq!(
        validate_theater_plan_bundle(&theater_cycle_view, scenario, topology, &request)
            .expect_err("theater self-cycle must fail closed")
            .code,
        TacticalErrorCode::InvalidScope
    );

    let mut hq_cycle_view = base_view.clone();
    hq_cycle_view.friendly_command_nodes.insert(
        slug("uk_hq_cycle_b"),
        CommandNodeState {
            major_power_id: slug("uk"),
            parent: Some(slug("uk_hq_west")),
            kind: CommandNodeKind::FieldHq {
                hex: HexCoord::new(1, 2),
            },
        },
    );
    hq_cycle_view
        .friendly_command_nodes
        .get_mut("uk_hq_west")
        .expect("uk_hq_west")
        .parent = Some(slug("uk_hq_cycle_b"));
    assert_eq!(
        validate_theater_plan_bundle(&hq_cycle_view, scenario, topology, &request)
            .expect_err("active-power FieldHq cycle must fail closed")
            .code,
        TacticalErrorCode::InvalidScope
    );

    let mut cross_power_hq_view = base_view.clone();
    cross_power_hq_view
        .friendly_command_nodes
        .get_mut("uk_hq_west")
        .expect("uk_hq_west")
        .parent = Some(slug("usa_theater_atlantic"));
    assert_eq!(
        validate_theater_plan_bundle(&cross_power_hq_view, scenario, topology, &request)
            .expect_err("cross-power ancestor on UK FieldHq must fail closed")
            .code,
        TacticalErrorCode::InvalidScope
    );

    let mut allied_corrupt_view = base_view;
    allied_corrupt_view
        .friendly_command_nodes
        .get_mut("usa_theater_atlantic")
        .expect("usa theater")
        .parent = Some(slug("usa_theater_atlantic"));
    let validated =
        validate_theater_plan_bundle(&allied_corrupt_view, scenario, topology, &request)
            .expect("unrelated allied power command tree must be skipped");
    assert!(!validated.fallback_used);
    assert!(validated.operational.is_some());
}

/// Verifies `plan: None` triggers full-theater fallback while `Some(all-None)` is accepted as
/// intentionally empty with zero fallback (`G-2`, `INV-3`).
#[test]
fn validate_theater_plan_bundle_distinguishes_absent_bundle_from_empty_domains() {
    let engine = ReferenceEngine::new(sandbox_world(604));
    let view = engine.active_fow_view().expect("view");
    let scenario = engine.static_scenario();
    let topology = engine.role_topology();

    let absent_validated = validate_theater_plan_bundle(
        view,
        scenario,
        topology,
        &uk_west_request(604, None, FallbackPolicyMode::Hold, None),
    )
    .expect("absent plan falls back cleanly");
    assert!(absent_validated.fallback_used);
    assert!(absent_validated.ground_hold_fallback);
    assert!(absent_validated.operational.is_none());

    let empty_bundle = TheaterPlanBundle {
        operational: None,
        air: None,
        naval: None,
    };
    let empty_validated = validate_theater_plan_bundle(
        view,
        scenario,
        topology,
        &uk_west_request(604, Some(empty_bundle), FallbackPolicyMode::Hold, None),
    )
    .expect("empty bundle succeeds without fallback");
    assert!(!empty_validated.fallback_used);
    assert!(!empty_validated.ground_hold_fallback);
    assert!(empty_validated.degraded_objectives.is_empty());
}

/// Verifies exact `MAX_PLAN_OBJECTIVES` (`128`) and `MAX_PLAN_NOTES_BYTES` (`2_048`) acceptance
/// plus header, cap, and multi-byte UTF-8 `notes` rejections across Ground, Air, and Naval (`G-2`).
#[test]
fn validate_theater_plan_bundle_enforces_subplan_headers_caps_and_utf8_notes_across_domains() {
    let engine = ReferenceEngine::new(sandbox_world(605));
    let view = engine.active_fow_view().expect("view");
    let scenario = engine.static_scenario();
    let topology = engine.role_topology();

    // Exact cap acceptance: 128 ground objectives and exact 2_048-byte notes pass cleanly.
    let mut exact_cap_operational = simple_operational_plan(1);
    exact_cap_operational.objectives = vec![
        GroundObjective::HoldHex {
            target_hex: HexCoord::new(2, 1),
            priority: 5,
            entrench: false,
            assigned_units: Vec::new(),
        };
        MAX_PLAN_OBJECTIVES
    ];
    exact_cap_operational.notes = Some("a".repeat(MAX_PLAN_NOTES_BYTES));
    let exact_validated = validate_theater_plan_bundle(
        view,
        scenario,
        topology,
        &uk_west_request(
            605,
            Some(TheaterPlanBundle {
                operational: Some(exact_cap_operational),
                air: Some(simple_air_plan(1)),
                naval: Some(simple_naval_plan(1)),
            }),
            FallbackPolicyMode::Hold,
            None,
        ),
    )
    .expect("exact 128 objectives and 2048-byte notes must succeed");
    assert!(!exact_validated.fallback_used);
    assert_eq!(
        exact_validated
            .operational
            .expect("operational survives")
            .objectives
            .len(),
        MAX_PLAN_OBJECTIVES
    );

    // Multi-byte UTF-8 string: 700 '€' characters = 2_100 UTF-8 bytes (> 2_048 bytes, <= 2_048 chars).
    let multibyte_over_notes = "€".repeat(700);
    assert!(multibyte_over_notes.chars().count() < MAX_PLAN_NOTES_BYTES);
    assert!(multibyte_over_notes.len() > MAX_PLAN_NOTES_BYTES);

    let mut bad_ground_turn = simple_operational_plan(2);
    bad_ground_turn.notes = None;
    let mut bad_ground_notes = simple_operational_plan(1);
    bad_ground_notes.notes = Some(multibyte_over_notes.clone());
    let mut bad_air_power = simple_air_plan(1);
    bad_air_power.major_power_id = slug("usa");
    let mut bad_air_role = simple_air_plan(1);
    bad_air_role.role_id = slug("uk_theater_reserve_role");
    let mut bad_air_cap = simple_air_plan(1);
    bad_air_cap.directives = vec![bad_air_cap.directives[0].clone(); MAX_PLAN_OBJECTIVES + 1];
    let mut bad_naval_theater = simple_naval_plan(1);
    bad_naval_theater.theater_command_id = slug("uk_theater_reserve");
    let mut bad_naval_notes = simple_naval_plan(1);
    bad_naval_notes.notes = Some(multibyte_over_notes);

    let domain_header_cases = [
        (
            "ground wrong turn",
            TacticalDomain::Ground,
            TheaterPlanBundle {
                operational: Some(bad_ground_turn),
                air: Some(simple_air_plan(1)),
                naval: None,
            },
        ),
        (
            "ground multibyte UTF-8 notes over byte cap",
            TacticalDomain::Ground,
            TheaterPlanBundle {
                operational: Some(bad_ground_notes),
                air: Some(simple_air_plan(1)),
                naval: None,
            },
        ),
        (
            "air wrong power",
            TacticalDomain::Air,
            TheaterPlanBundle {
                operational: Some(simple_operational_plan(1)),
                air: Some(bad_air_power),
                naval: None,
            },
        ),
        (
            "air wrong role",
            TacticalDomain::Air,
            TheaterPlanBundle {
                operational: Some(simple_operational_plan(1)),
                air: Some(bad_air_role),
                naval: None,
            },
        ),
        (
            "air exceeds MAX_PLAN_OBJECTIVES",
            TacticalDomain::Air,
            TheaterPlanBundle {
                operational: Some(simple_operational_plan(1)),
                air: Some(bad_air_cap),
                naval: None,
            },
        ),
        (
            "naval wrong theater",
            TacticalDomain::Naval,
            TheaterPlanBundle {
                operational: Some(simple_operational_plan(1)),
                air: None,
                naval: Some(bad_naval_theater),
            },
        ),
        (
            "naval multibyte UTF-8 notes over byte cap",
            TacticalDomain::Naval,
            TheaterPlanBundle {
                operational: Some(simple_operational_plan(1)),
                air: None,
                naval: Some(bad_naval_notes),
            },
        ),
    ];

    for (case_label, failing_domain, bundle) in domain_header_cases {
        let validated = validate_theater_plan_bundle(
            view,
            scenario,
            topology,
            &uk_west_request(605, Some(bundle), FallbackPolicyMode::Hold, None),
        )
        .unwrap_or_else(|error| panic!("{case_label} must degrade via fallback: {error}"));
        assert!(
            validated.fallback_used,
            "{case_label} must trigger fallback"
        );
        assert_eq!(
            validated.ground_hold_fallback,
            failing_domain == TacticalDomain::Ground,
            "{case_label} ground_hold_fallback isolation"
        );
        if failing_domain == TacticalDomain::Ground {
            assert!(validated.operational.is_none());
            assert!(validated.air.is_some(), "air must stay untouched");
        } else {
            assert!(
                validated.operational.is_some(),
                "ground must stay untouched"
            );
            if failing_domain == TacticalDomain::Air {
                assert!(validated.air.is_none());
            } else {
                assert!(validated.naval.is_none());
            }
        }
        assert!(
            validated
                .degraded_objectives
                .contains(&DegradedObjectiveNote {
                    domain: failing_domain,
                    objective_index: None,
                    reason: DegradedObjectiveReason::PlanOwnershipRejected,
                    from_prior_plan: false,
                }),
            "{case_label} must record PlanOwnershipRejected"
        );
    }
}

/// Verifies O(1) nested-vector caps accept exact boundaries (`64`, `256`, `128`) and drop
/// empty/over-cap objectives with a single `ValidationRejected` note before per-entry iteration (`G-2`).
#[test]
fn validate_theater_plan_bundle_enforces_exact_and_violated_o1_nested_vector_caps() {
    let engine = ReferenceEngine::new(sandbox_world(606));
    let view = engine.active_fow_view().expect("view");
    let scenario = engine.static_scenario();
    let topology = engine.role_topology();

    // Exact cap acceptance: 64 waypoints, 256 assigned_units, and 128 ship_ids pass O(1) guard.
    let exact_bundle = TheaterPlanBundle {
        operational: Some(OperationalPlan {
            major_power_id: slug("uk"),
            theater_command_id: slug("uk_theater_west"),
            role_id: slug("uk_theater_west_role"),
            turn: 1,
            posture: OperationalPosture::Offensive,
            objectives: vec![GroundObjective::AdvanceAxis {
                waypoints: vec![HexCoord::new(3, 1); MAX_WAYPOINTS_PER_OBJECTIVE],
                priority: 8,
                assigned_units: vec![slug("uk_infantry_1"); MAX_ASSIGNED_UNITS_PER_OBJECTIVE],
            }],
            notes: None,
        }),
        air: None,
        naval: Some(NavalMissionPlan {
            major_power_id: slug("uk"),
            theater_command_id: slug("uk_theater_west"),
            role_id: slug("uk_theater_west_role"),
            turn: 1,
            missions: vec![NavalObjective::AssembleFleet {
                port_hex: HexCoord::new(3, 5),
                ship_ids: vec![slug("uk_destroyer_1"); MAX_SHIPS_PER_FLEET],
                sea_hex: HexCoord::new(4, 5),
                owner_nation: major_nation("uk"),
            }],
            notes: None,
        }),
    };
    let exact_validated = validate_theater_plan_bundle(
        view,
        scenario,
        topology,
        &uk_west_request(606, Some(exact_bundle), FallbackPolicyMode::Hold, None),
    )
    .expect("exact nested-vector caps must pass O(1) guard");
    assert!(!exact_validated.fallback_used);
    assert!(
        !exact_validated
            .degraded_objectives
            .iter()
            .any(|note| note.reason == DegradedObjectiveReason::ValidationRejected),
        "exact cap boundaries must never trigger ValidationRejected"
    );

    // Violated caps must emit exactly ONE ValidationRejected note per violating objective.
    let violated_bundle = TheaterPlanBundle {
        operational: Some(OperationalPlan {
            major_power_id: slug("uk"),
            theater_command_id: slug("uk_theater_west"),
            role_id: slug("uk_theater_west_role"),
            turn: 1,
            posture: OperationalPosture::Offensive,
            objectives: vec![
                GroundObjective::AdvanceAxis {
                    waypoints: Vec::new(),
                    priority: 5,
                    assigned_units: Vec::new(),
                },
                GroundObjective::AdvanceAxis {
                    waypoints: vec![HexCoord::new(3, 1); MAX_WAYPOINTS_PER_OBJECTIVE + 1],
                    priority: 5,
                    assigned_units: Vec::new(),
                },
                GroundObjective::CaptureHex {
                    target_hex: HexCoord::new(4, 1),
                    priority: 5,
                    assigned_units: vec![
                        slug("nonexistent_unit");
                        MAX_ASSIGNED_UNITS_PER_OBJECTIVE + 1
                    ],
                },
                GroundObjective::HoldHex {
                    target_hex: HexCoord::new(2, 1),
                    priority: 3,
                    entrench: false,
                    assigned_units: Vec::new(),
                },
            ],
            notes: None,
        }),
        air: None,
        naval: Some(NavalMissionPlan {
            major_power_id: slug("uk"),
            theater_command_id: slug("uk_theater_west"),
            role_id: slug("uk_theater_west_role"),
            turn: 1,
            missions: vec![
                NavalObjective::AssembleFleet {
                    port_hex: HexCoord::new(3, 5),
                    ship_ids: Vec::new(),
                    sea_hex: HexCoord::new(4, 5),
                    owner_nation: major_nation("uk"),
                },
                NavalObjective::AssembleFleet {
                    port_hex: HexCoord::new(3, 5),
                    ship_ids: vec![slug("nonexistent_ship"); MAX_SHIPS_PER_FLEET + 1],
                    sea_hex: HexCoord::new(4, 5),
                    owner_nation: major_nation("uk"),
                },
            ],
            notes: None,
        }),
    };
    let violated = validate_theater_plan_bundle(
        view,
        scenario,
        topology,
        &uk_west_request(606, Some(violated_bundle), FallbackPolicyMode::Hold, None),
    )
    .expect("violated O(1) caps degrade cleanly");
    assert_eq!(violated.degraded_objectives.len(), 5);
    assert!(
        violated
            .degraded_objectives
            .iter()
            .all(|note| note.reason == DegradedObjectiveReason::ValidationRejected)
    );
}

/// Verifies per-ID `assigned_units` stripping preserves partially valid objectives, drops
/// all-stripped objectives, keeps empty `assigned_units: []`, and excludes `Embarked` units and
/// capitulated controlled minor nations (`G-2`, `INV-4`).
#[test]
fn validate_theater_plan_bundle_strips_ground_unit_ids_with_partial_survival_and_minor_cap_check() {
    let engine = ReferenceEngine::new(sandbox_world(607));
    let mut view = engine.active_fow_view().expect("view").clone();
    view.friendly_ground_units
        .get_mut("uk_armor_1")
        .expect("uk_armor_1")
        .location = GroundUnitLocationView::Embarked {
        task_force_id: slug("task_force_1"),
    };
    view.diplomacy
        .minor_nations
        .get_mut("canada")
        .expect("canada")
        .capitulated = true;

    let operational = OperationalPlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: 1,
        posture: OperationalPosture::Balanced,
        objectives: vec![
            // Index 0: partial survival (`uk_infantry_1` survives while 5 invalid entries strip).
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(4, 1),
                priority: 9,
                assigned_units: vec![
                    slug("uk_infantry_1"),
                    slug("ghost_unit"),
                    slug("usa_infantry_1"),
                    slug("uk_reserve_1"),
                    slug("uk_armor_1"),
                    slug("canada_infantry_1"),
                ],
            },
            // Index 1: all non-empty assigned units invalid -> dropped completely.
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(5, 1),
                priority: 8,
                assigned_units: vec![slug("ghost_unit_2")],
            },
            // Index 2: explicit empty `assigned_units: []` -> survives for idle auto-assignment.
            GroundObjective::HoldHex {
                target_hex: HexCoord::new(2, 1),
                priority: 4,
                entrench: true,
                assigned_units: Vec::new(),
            },
        ],
        notes: None,
    };

    let validated = validate_theater_plan_bundle(
        &view,
        engine.static_scenario(),
        engine.role_topology(),
        &uk_west_request(
            607,
            Some(TheaterPlanBundle {
                operational: Some(operational),
                air: None,
                naval: None,
            }),
            FallbackPolicyMode::Hold,
            None,
        ),
    )
    .expect("partial ground survival must succeed");
    assert!(!validated.fallback_used);
    let surviving = validated
        .operational
        .expect("operational survives")
        .objectives;
    assert_eq!(surviving.len(), 2);
    assert_eq!(
        surviving[0],
        GroundObjective::CaptureHex {
            target_hex: HexCoord::new(4, 1),
            priority: 9,
            assigned_units: vec![slug("uk_infantry_1")],
        }
    );
    assert!(matches!(
        &surviving[1],
        GroundObjective::HoldHex { assigned_units, .. } if assigned_units.is_empty()
    ));

    let index_zero_reasons: BTreeSet<DegradedObjectiveReason> = validated
        .degraded_objectives
        .iter()
        .filter(|note| note.objective_index == Some(0))
        .map(|note| note.reason)
        .collect();
    assert_eq!(
        index_zero_reasons,
        BTreeSet::from([
            DegradedObjectiveReason::EntityNotFound,
            DegradedObjectiveReason::ForeignOwner,
            DegradedObjectiveReason::OutOfSubtree,
            DegradedObjectiveReason::InvalidSpatialTarget,
        ])
    );
}

/// Verifies ground `assigned_units` deduplication orders by `(priority DESC, objective_index ASC)`,
/// `RelocateFieldHq` deduplicates by ascending `objective_index`, and spatially rejected ground
/// objectives never consume deduplication slots (`G-2`, amended §2.3.1 #3).
#[test]
fn validate_theater_plan_bundle_deduplicates_ground_units_by_priority_and_index_and_hq_by_index() {
    let engine = ReferenceEngine::new(sandbox_world(608));
    let operational = OperationalPlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: 1,
        posture: OperationalPosture::Offensive,
        objectives: vec![
            // Index 0: priority-10 sea-targeted CaptureHex -> InvalidSpatialTarget (must NOT claim uk_infantry_1).
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(5, 5),
                priority: 10,
                assigned_units: vec![slug("uk_infantry_1")],
            },
            // Index 1: priority-4 CaptureHex on uk_infantry_1 -> DuplicateAssignment (loses to Index 2).
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(4, 1),
                priority: 4,
                assigned_units: vec![slug("uk_infantry_1")],
            },
            // Index 2: priority-9 CaptureHex on uk_infantry_1 -> SURVIVES!
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(5, 1),
                priority: 9,
                assigned_units: vec![slug("uk_infantry_1")],
            },
            // Index 3: priority-7 CaptureHex on uk_armor_1 -> SURVIVES (beats equal-priority Index 4)!
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(6, 1),
                priority: 7,
                assigned_units: vec![slug("uk_armor_1")],
            },
            // Index 4: equal-priority CaptureHex on uk_armor_1 -> DuplicateAssignment.
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(7, 1),
                priority: 7,
                assigned_units: vec![slug("uk_armor_1")],
            },
            // Index 5: sea-targeted RelocateFieldHq -> InvalidSpatialTarget (must NOT claim uk_hq_west).
            GroundObjective::RelocateFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(5, 5),
            },
            // Index 6: valid RelocateFieldHq -> SURVIVES!
            GroundObjective::RelocateFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(2, 1),
            },
            // Index 7: duplicate RelocateFieldHq -> DuplicateAssignment.
            GroundObjective::RelocateFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(3, 1),
            },
        ],
        notes: None,
    };

    let validated = validate_theater_plan_bundle(
        engine.active_fow_view().expect("view"),
        engine.static_scenario(),
        engine.role_topology(),
        &uk_west_request(
            608,
            Some(TheaterPlanBundle {
                operational: Some(operational),
                air: None,
                naval: None,
            }),
            FallbackPolicyMode::Hold,
            None,
        ),
    )
    .expect("dedup plan succeeds");
    assert!(!validated.fallback_used);
    let surviving = validated
        .operational
        .expect("operational survives")
        .objectives;
    assert_eq!(
        surviving,
        vec![
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(5, 1),
                priority: 9,
                assigned_units: vec![slug("uk_infantry_1")],
            },
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(6, 1),
                priority: 7,
                assigned_units: vec![slug("uk_armor_1")],
            },
            GroundObjective::RelocateFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(2, 1),
            },
        ]
    );
    let mut duplicate_indices: Vec<Option<u32>> = validated
        .degraded_objectives
        .iter()
        .filter(|note| note.reason == DegradedObjectiveReason::DuplicateAssignment)
        .map(|note| note.objective_index)
        .collect();
    assert_eq!(duplicate_indices.len(), 3);
    duplicate_indices.sort();
    assert_eq!(duplicate_indices, vec![Some(1), Some(4), Some(7)]);

    let mut spatial_indices: Vec<Option<u32>> = validated
        .degraded_objectives
        .iter()
        .filter(|note| note.reason == DegradedObjectiveReason::InvalidSpatialTarget)
        .map(|note| note.objective_index)
        .collect();
    assert_eq!(spatial_indices.len(), 2);
    spatial_indices.sort();
    assert_eq!(spatial_indices, vec![Some(0), Some(5)]);
}

/// Verifies ground spatial validation (`AdvanceAxis` sea/OOB, `RelocateFieldHq` bad node/sea) and
/// domain-atomic `operational` fallback when all combat objectives degrade despite surviving HQ (`G-2`, `INV-3`).
#[test]
fn validate_theater_plan_bundle_validates_ground_spatial_targets_and_atomic_operational_fallback() {
    let engine = ReferenceEngine::new(sandbox_world(609));
    let operational = OperationalPlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: 1,
        posture: OperationalPosture::Offensive,
        objectives: vec![
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(5, 5), // sea hex -> InvalidSpatialTarget
                priority: 5,
                assigned_units: Vec::new(),
            },
            GroundObjective::AdvanceAxis {
                waypoints: vec![HexCoord::new(3, 1), HexCoord::new(5, 5)], // sea waypoint -> InvalidSpatialTarget
                priority: 6,
                assigned_units: Vec::new(),
            },
            GroundObjective::AdvanceAxis {
                waypoints: vec![HexCoord::new(99, 0)], // OOB -> OutOfBounds
                priority: 7,
                assigned_units: Vec::new(),
            },
            GroundObjective::RelocateFieldHq {
                command_node_id: slug("missing_hq"), // unknown -> EntityNotFound
                target_hex: HexCoord::new(2, 1),
            },
            GroundObjective::RelocateFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(5, 5), // sea target -> InvalidSpatialTarget
            },
            // Valid HQ move that must still be discarded atomically because all combat objectives failed.
            GroundObjective::RelocateFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(2, 1),
            },
        ],
        notes: None,
    };

    let validated = validate_theater_plan_bundle(
        engine.active_fow_view().expect("view"),
        engine.static_scenario(),
        engine.role_topology(),
        &uk_west_request(
            609,
            Some(TheaterPlanBundle {
                operational: Some(operational),
                air: None,
                naval: None,
            }),
            FallbackPolicyMode::Hold,
            None,
        ),
    )
    .expect("atomic operational fallback must succeed");

    assert!(validated.fallback_used);
    assert!(validated.ground_hold_fallback);
    assert!(
        validated.operational.is_none(),
        "atomic operational fallback must discard surviving current-turn RelocateFieldHq"
    );
    let reason_for = |objective_index: u32| {
        validated
            .degraded_objectives
            .iter()
            .find(|note| note.objective_index == Some(objective_index))
            .map(|note| note.reason)
    };
    assert_eq!(
        reason_for(0),
        Some(DegradedObjectiveReason::InvalidSpatialTarget)
    );
    assert_eq!(
        reason_for(1),
        Some(DegradedObjectiveReason::InvalidSpatialTarget)
    );
    assert_eq!(reason_for(2), Some(DegradedObjectiveReason::OutOfBounds));
    assert_eq!(reason_for(3), Some(DegradedObjectiveReason::EntityNotFound));
    assert_eq!(
        reason_for(4),
        Some(DegradedObjectiveReason::InvalidSpatialTarget)
    );
}

/// Verifies `AirDirectivePlan` `rebase_to_airfield`, `is_hex_in_airfield_range`, `StandDown`
/// exemption, and post-spatial deduplication with exact surviving and degraded assertions (`G-2`).
#[test]
fn validate_theater_plan_bundle_validates_air_rebase_range_and_post_spatial_dedup() {
    let engine = ReferenceEngine::new(sandbox_world(610));
    let air_plan = AirDirectivePlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: 1,
        directives: vec![
            // Index 0: out-of-range non-StandDown -> InvalidSpatialTarget (must NOT consume uk_air_wing_1 dedup slot!).
            AirWingObjective {
                air_wing_id: slug("uk_air_wing_1"),
                directive: AirDirectiveKind::AirSuperiority,
                target_hex: HexCoord::new(11, 0),
                radius_hexes: 1,
                rebase_to_airfield: None,
            },
            // Index 1: rebase to non-airfield hex -> InvalidSpatialTarget.
            AirWingObjective {
                air_wing_id: slug("uk_air_wing_1"),
                directive: AirDirectiveKind::AirSuperiority,
                target_hex: HexCoord::new(2, 1),
                radius_hexes: 1,
                rebase_to_airfield: Some(HexCoord::new(1, 1)),
            },
            // Index 2: rebase to enemy airfield -> InvalidSpatialTarget.
            AirWingObjective {
                air_wing_id: slug("uk_air_wing_1"),
                directive: AirDirectiveKind::AirSuperiority,
                target_hex: HexCoord::new(2, 1),
                radius_hexes: 1,
                rebase_to_airfield: Some(HexCoord::new(11, 0)),
            },
            // Index 3: rebase out-of-bounds -> OutOfBounds.
            AirWingObjective {
                air_wing_id: slug("uk_air_wing_1"),
                directive: AirDirectiveKind::AirSuperiority,
                target_hex: HexCoord::new(2, 1),
                radius_hexes: 1,
                rebase_to_airfield: Some(HexCoord::new(99, 0)),
            },
            // Index 4: valid rebase to friendly airfield (2, 0) + in-range directive -> SURVIVES!
            AirWingObjective {
                air_wing_id: slug("uk_air_wing_1"),
                directive: AirDirectiveKind::AirSuperiority,
                target_hex: HexCoord::new(2, 1),
                radius_hexes: 1,
                rebase_to_airfield: Some(HexCoord::new(2, 0)),
            },
            // Index 5: duplicate valid directive on uk_air_wing_1 -> DuplicateAssignment.
            AirWingObjective {
                air_wing_id: slug("uk_air_wing_1"),
                directive: AirDirectiveKind::StandDown,
                target_hex: HexCoord::new(0, 0),
                radius_hexes: 0,
                rebase_to_airfield: None,
            },
            // Index 6: StandDown targeting distant hex (11, 0) on uk_air_wing_2 -> SURVIVES!
            AirWingObjective {
                air_wing_id: slug("uk_air_wing_2"),
                directive: AirDirectiveKind::StandDown,
                target_hex: HexCoord::new(11, 0),
                radius_hexes: 0,
                rebase_to_airfield: None,
            },
        ],
        notes: None,
    };

    let validated = validate_theater_plan_bundle(
        engine.active_fow_view().expect("view"),
        engine.static_scenario(),
        engine.role_topology(),
        &uk_west_request(
            610,
            Some(TheaterPlanBundle {
                operational: None,
                air: Some(air_plan.clone()),
                naval: None,
            }),
            FallbackPolicyMode::Hold,
            None,
        ),
    )
    .expect("air validation succeeds");

    assert!(!validated.fallback_used);
    assert_eq!(
        validated.air.expect("air survives").directives,
        vec![
            air_plan.directives[4].clone(),
            air_plan.directives[6].clone()
        ]
    );
    assert_eq!(
        validated.degraded_objectives,
        vec![
            DegradedObjectiveNote {
                domain: TacticalDomain::Air,
                objective_index: Some(0),
                reason: DegradedObjectiveReason::InvalidSpatialTarget,
                from_prior_plan: false,
            },
            DegradedObjectiveNote {
                domain: TacticalDomain::Air,
                objective_index: Some(1),
                reason: DegradedObjectiveReason::InvalidSpatialTarget,
                from_prior_plan: false,
            },
            DegradedObjectiveNote {
                domain: TacticalDomain::Air,
                objective_index: Some(2),
                reason: DegradedObjectiveReason::InvalidSpatialTarget,
                from_prior_plan: false,
            },
            DegradedObjectiveNote {
                domain: TacticalDomain::Air,
                objective_index: Some(3),
                reason: DegradedObjectiveReason::OutOfBounds,
                from_prior_plan: false,
            },
            DegradedObjectiveNote {
                domain: TacticalDomain::Air,
                objective_index: Some(5),
                reason: DegradedObjectiveReason::DuplicateAssignment,
                from_prior_plan: false,
            },
        ]
    );
}

/// Verifies `PatrolOrMove`, `NavalStrike`, `ConvoyMission`, `ReturnToPort` spatial checks and
/// post-spatial task-force deduplication (`G-2`, amended §2.3.1 #3).
#[test]
fn validate_theater_plan_bundle_validates_naval_spatial_rules_and_post_spatial_dedup() {
    let engine = naval_validation_engine(611);
    let task_force_west_id: TaskForceId = slug("task_force_west");
    let task_force_east_id: TaskForceId = slug("task_force_east");

    let naval_plan = NavalMissionPlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: 1,
        missions: vec![
            // Index 0: non-adjacent convoy zone -> InvalidSpatialTarget (must NOT consume task_force_west slot).
            NavalObjective::ConvoyMission {
                task_force_id: task_force_west_id.clone(),
                route_id: slug("convoy_east_far"),
                mission: ConvoyMissionKind::Escort,
            },
            // Index 1: PatrolOrMove targeting land hex -> InvalidSpatialTarget.
            NavalObjective::PatrolOrMove {
                task_force_id: task_force_west_id.clone(),
                target_hex: HexCoord::new(2, 1),
            },
            // Index 2: NavalStrike targeting OOB hex -> OutOfBounds.
            NavalObjective::NavalStrike {
                task_force_id: task_force_west_id.clone(),
                target_hex: HexCoord::new(99, 0),
            },
            // Index 3: ReturnToPort targeting non-port land hex -> InvalidSpatialTarget.
            NavalObjective::ReturnToPort {
                task_force_id: task_force_west_id.clone(),
                port_hex: HexCoord::new(3, 4),
            },
            // Index 4: ReturnToPort targeting enemy port -> InvalidSpatialTarget.
            NavalObjective::ReturnToPort {
                task_force_id: task_force_west_id.clone(),
                port_hex: HexCoord::new(9, 5),
            },
            // Index 5: valid PatrolOrMove on task_force_west -> SURVIVES!
            NavalObjective::PatrolOrMove {
                task_force_id: task_force_west_id.clone(),
                target_hex: HexCoord::new(5, 5),
            },
            // Index 6: duplicate valid ReturnToPort on task_force_west -> DuplicateAssignment.
            NavalObjective::ReturnToPort {
                task_force_id: task_force_west_id,
                port_hex: HexCoord::new(3, 5),
            },
            // Index 7: unknown convoy route_id -> dropped before claiming task_force_east.
            NavalObjective::ConvoyMission {
                task_force_id: task_force_east_id.clone(),
                route_id: slug("unknown_convoy_route"),
                mission: ConvoyMissionKind::Escort,
            },
            // Index 8: valid ReturnToPort on task_force_east -> SURVIVES!
            NavalObjective::ReturnToPort {
                task_force_id: task_force_east_id,
                port_hex: HexCoord::new(3, 5),
            },
        ],
        notes: None,
    };

    let validated = validate_theater_plan_bundle(
        engine.active_fow_view().expect("view"),
        engine.static_scenario(),
        engine.role_topology(),
        &uk_west_request(
            611,
            Some(TheaterPlanBundle {
                operational: None,
                air: None,
                naval: Some(naval_plan.clone()),
            }),
            FallbackPolicyMode::Hold,
            None,
        ),
    )
    .expect("naval spatial validation succeeds");

    assert!(!validated.fallback_used);
    assert_eq!(
        validated.naval.expect("naval survives").missions,
        vec![
            naval_plan.missions[5].clone(),
            naval_plan.missions[8].clone()
        ]
    );
    let reason_for = |objective_index: u32| {
        validated
            .degraded_objectives
            .iter()
            .find(|note| note.objective_index == Some(objective_index))
            .map(|note| note.reason)
    };
    assert_eq!(
        reason_for(0),
        Some(DegradedObjectiveReason::InvalidSpatialTarget)
    );
    assert_eq!(
        reason_for(1),
        Some(DegradedObjectiveReason::InvalidSpatialTarget)
    );
    assert_eq!(reason_for(2), Some(DegradedObjectiveReason::OutOfBounds));
    assert_eq!(
        reason_for(3),
        Some(DegradedObjectiveReason::InvalidSpatialTarget)
    );
    assert_eq!(
        reason_for(4),
        Some(DegradedObjectiveReason::InvalidSpatialTarget)
    );
    assert_eq!(
        reason_for(6),
        Some(DegradedObjectiveReason::DuplicateAssignment)
    );
    assert!(matches!(
        reason_for(7),
        Some(
            DegradedObjectiveReason::EntityNotFound | DegradedObjectiveReason::InvalidSpatialTarget
        )
    ));
}

/// Verifies `EmbarkUnit`, `DisembarkUnit`, `AmphibiousLanding` spatial checks and naval `unit_id`
/// deduplication across distinct task forces (`G-2`).
#[test]
fn validate_theater_plan_bundle_validates_embark_disembark_amphibious_and_unit_dedup() {
    let engine = naval_validation_engine(612);
    let mut view = engine.active_fow_view().expect("view").clone();
    // Place `canada_infantry_1` on coastal port hex (3, 5), and embark `uk_armor_1` aboard `task_force_east`.
    view.friendly_ground_units
        .get_mut("canada_infantry_1")
        .expect("canada_infantry_1")
        .location = GroundUnitLocationView::LandHex {
        coord: HexCoord::new(3, 5),
    };
    view.friendly_ground_units
        .get_mut("uk_armor_1")
        .expect("uk_armor_1")
        .location = GroundUnitLocationView::Embarked {
        task_force_id: slug("task_force_east"),
    };

    let task_force_west_id: TaskForceId = slug("task_force_west");
    let task_force_east_id: TaskForceId = slug("task_force_east");
    let task_force_extra_id: TaskForceId = slug("task_force_extra");
    let naval_plan = NavalMissionPlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: 1,
        missions: vec![
            // Index 0: EmbarkUnit on inland unit uk_infantry_1 at (2, 1) -> InvalidSpatialTarget.
            NavalObjective::EmbarkUnit {
                task_force_id: task_force_west_id.clone(),
                unit_id: slug("uk_infantry_1"),
            },
            // Index 1: EmbarkUnit on already-embarked uk_armor_1 -> InvalidSpatialTarget.
            NavalObjective::EmbarkUnit {
                task_force_id: task_force_west_id.clone(),
                unit_id: slug("uk_armor_1"),
            },
            // Index 2: DisembarkUnit on non-embarked canada_infantry_1 -> InvalidSpatialTarget.
            NavalObjective::DisembarkUnit {
                task_force_id: task_force_east_id.clone(),
                unit_id: slug("canada_infantry_1"),
                target_hex: HexCoord::new(3, 4),
            },
            // Index 3: DisembarkUnit with wrong carrier (`uk_armor_1` is on `task_force_east`, not `task_force_west`) -> InvalidSpatialTarget.
            NavalObjective::DisembarkUnit {
                task_force_id: task_force_west_id.clone(),
                unit_id: slug("uk_armor_1"),
                target_hex: HexCoord::new(3, 4),
            },
            // Index 4: DisembarkUnit onto enemy coastal hex (9, 4) -> InvalidSpatialTarget.
            NavalObjective::DisembarkUnit {
                task_force_id: task_force_east_id.clone(),
                unit_id: slug("uk_armor_1"),
                target_hex: HexCoord::new(9, 4),
            },
            // Index 5: AmphibiousLanding onto inland hex (10, 1) -> InvalidSpatialTarget.
            NavalObjective::AmphibiousLanding {
                task_force_id: task_force_east_id.clone(),
                unit_id: slug("uk_armor_1"),
                target_hex: HexCoord::new(10, 1),
            },
            // Index 6: valid EmbarkUnit on coastal port unit canada_infantry_1 -> SURVIVES!
            NavalObjective::EmbarkUnit {
                task_force_id: task_force_west_id,
                unit_id: slug("canada_infantry_1"),
            },
            // Index 7: valid AmphibiousLanding of embarked uk_armor_1 onto enemy coastal (9, 4) -> SURVIVES!
            NavalObjective::AmphibiousLanding {
                task_force_id: task_force_east_id,
                unit_id: slug("uk_armor_1"),
                target_hex: HexCoord::new(9, 4),
            },
            // Index 8: distinct unallocated task force reusing canada_infantry_1 -> strictly naval unit_id DuplicateAssignment!
            NavalObjective::EmbarkUnit {
                task_force_id: task_force_extra_id,
                unit_id: slug("canada_infantry_1"),
            },
        ],
        notes: None,
    };

    let validated = validate_theater_plan_bundle(
        &view,
        engine.static_scenario(),
        engine.role_topology(),
        &uk_west_request(
            612,
            Some(TheaterPlanBundle {
                operational: None,
                air: None,
                naval: Some(naval_plan.clone()),
            }),
            FallbackPolicyMode::Hold,
            None,
        ),
    )
    .expect("amphibious validation succeeds");

    assert!(!validated.fallback_used);
    assert_eq!(
        validated.naval.expect("naval survives").missions,
        vec![
            naval_plan.missions[6].clone(),
            naval_plan.missions[7].clone()
        ]
    );
    assert_eq!(validated.degraded_objectives.len(), 7);
    assert!(
        validated.degraded_objectives[..6]
            .iter()
            .all(|note| note.reason == DegradedObjectiveReason::InvalidSpatialTarget)
    );
    assert_eq!(
        validated.degraded_objectives[6],
        DegradedObjectiveNote {
            domain: TacticalDomain::Naval,
            objective_index: Some(8),
            reason: DegradedObjectiveReason::DuplicateAssignment,
            from_prior_plan: false,
        }
    );
}

/// Verifies `AssembleFleet` spatial checks (port, enemy port, adjacent sea hex, controlled owner)
/// and per-ship stripping/dedup with isolated unallocated `ShipId`s (`G-2`).
#[test]
fn validate_theater_plan_bundle_validates_assemble_fleet_spatial_and_ship_stripping() {
    let engine = naval_validation_engine(613);
    // Align each negative-case ship's `port_hex` with its objective's `port_hex` so strictly the
    // whole-objective `port_level > 0` and friendly-access checks reject Indices 0 and 1.
    let mut view = engine.active_fow_view().expect("view").clone();
    view.friendly_port_ships
        .get_mut("uk_port_ship_a")
        .expect("uk_port_ship_a")
        .port_hex = HexCoord::new(3, 4);
    view.friendly_port_ships
        .get_mut("uk_port_ship_b")
        .expect("uk_port_ship_b")
        .port_hex = HexCoord::new(9, 5);
    let naval_plan = NavalMissionPlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: 1,
        missions: vec![
            // Index 0: non-port hex (3, 4) with unique ship -> InvalidSpatialTarget.
            NavalObjective::AssembleFleet {
                port_hex: HexCoord::new(3, 4),
                ship_ids: vec![slug("uk_port_ship_a")],
                sea_hex: HexCoord::new(4, 4),
                owner_nation: major_nation("uk"),
            },
            // Index 1: enemy port (9, 5) with unique ship -> InvalidSpatialTarget.
            NavalObjective::AssembleFleet {
                port_hex: HexCoord::new(9, 5),
                ship_ids: vec![slug("uk_port_ship_b")],
                sea_hex: HexCoord::new(8, 5),
                owner_nation: major_nation("uk"),
            },
            // Index 2: non-adjacent sea hex (6, 5) with unique ship -> InvalidSpatialTarget.
            NavalObjective::AssembleFleet {
                port_hex: HexCoord::new(3, 5),
                ship_ids: vec![slug("uk_port_ship_c")],
                sea_hex: HexCoord::new(6, 5),
                owner_nation: major_nation("uk"),
            },
            // Index 3: foreign owner_nation (usa) with unique ship -> ForeignOwner.
            NavalObjective::AssembleFleet {
                port_hex: HexCoord::new(3, 5),
                ship_ids: vec![slug("uk_port_ship_d")],
                sea_hex: HexCoord::new(4, 5),
                owner_nation: major_nation("usa"),
            },
            // Index 4: partial survival — valid ship survives while out-of-subtree & wrong-port ships strip!
            NavalObjective::AssembleFleet {
                port_hex: HexCoord::new(3, 5),
                ship_ids: vec![
                    slug("uk_port_ship_e"),
                    slug("uk_reserve_destroyer"),
                    slug("uk_other_port_ship"),
                ],
                sea_hex: HexCoord::new(4, 5),
                owner_nation: major_nation("uk"),
            },
            // Index 5: duplicate ship_id already claimed by Index 4 -> stripped, zero ships left -> dropped!
            NavalObjective::AssembleFleet {
                port_hex: HexCoord::new(3, 5),
                ship_ids: vec![slug("uk_port_ship_e")],
                sea_hex: HexCoord::new(4, 5),
                owner_nation: major_nation("uk"),
            },
        ],
        notes: None,
    };

    let validated = validate_theater_plan_bundle(
        &view,
        engine.static_scenario(),
        engine.role_topology(),
        &uk_west_request(
            613,
            Some(TheaterPlanBundle {
                operational: None,
                air: None,
                naval: Some(naval_plan),
            }),
            FallbackPolicyMode::Hold,
            None,
        ),
    )
    .expect("AssembleFleet validation succeeds");

    assert!(!validated.fallback_used);
    assert_eq!(
        validated.naval.expect("naval survives").missions,
        vec![NavalObjective::AssembleFleet {
            port_hex: HexCoord::new(3, 5),
            ship_ids: vec![slug("uk_port_ship_e")],
            sea_hex: HexCoord::new(4, 5),
            owner_nation: major_nation("uk"),
        }]
    );
    let reason_for = |objective_index: u32| -> Vec<DegradedObjectiveReason> {
        validated
            .degraded_objectives
            .iter()
            .filter(|note| note.objective_index == Some(objective_index))
            .map(|note| note.reason)
            .collect()
    };
    assert_eq!(
        reason_for(0),
        vec![DegradedObjectiveReason::InvalidSpatialTarget]
    );
    assert_eq!(
        reason_for(1),
        vec![DegradedObjectiveReason::InvalidSpatialTarget]
    );
    assert_eq!(
        reason_for(2),
        vec![DegradedObjectiveReason::InvalidSpatialTarget]
    );
    assert_eq!(reason_for(3), vec![DegradedObjectiveReason::ForeignOwner]);
    assert_eq!(
        reason_for(4),
        vec![
            DegradedObjectiveReason::OutOfSubtree,
            DegradedObjectiveReason::InvalidSpatialTarget,
        ]
    );
    assert_eq!(
        reason_for(5),
        vec![DegradedObjectiveReason::DuplicateAssignment]
    );
}

/// Verifies `FallbackPolicyMode::RepeatPriorPlan` enforces `1 <= sub_plan.turn <= view.turn`,
/// `None`-slot pass-through without `PlanOwnershipRejected`, and `from_prior_plan: true` notes (`G-2`, `INV-3`).
#[test]
fn validate_theater_plan_bundle_repeat_prior_plan_enforces_turn_bounds_and_none_slots() {
    let mut engine = ReferenceEngine::new(sandbox_world(614));
    for _ in 0..3 {
        engine.end_turn().expect("advance to turn 2");
    }
    let view = engine.active_fow_view().expect("turn 2 view");
    assert_eq!(view.turn, 2);
    let scenario = engine.static_scenario();
    let topology = engine.role_topology();

    let mut prior_operational = simple_operational_plan(2);
    prior_operational
        .objectives
        .push(GroundObjective::CaptureHex {
            target_hex: HexCoord::new(99, 99),
            priority: 1,
            assigned_units: Vec::new(),
        });
    let full_fallback = validate_theater_plan_bundle(
        view,
        scenario,
        topology,
        &uk_west_request(
            614,
            None,
            FallbackPolicyMode::RepeatPriorPlan,
            Some(TheaterPlanBundle {
                operational: Some(prior_operational),
                air: Some(simple_air_plan(0)),
                naval: None,
            }),
        ),
    )
    .expect("RepeatPriorPlan full fallback succeeds");
    assert!(full_fallback.fallback_used);
    assert!(!full_fallback.ground_hold_fallback);
    assert!(full_fallback.operational.is_some());
    assert!(full_fallback.air.is_none());
    assert!(full_fallback.naval.is_none());
    assert!(
        full_fallback
            .degraded_objectives
            .contains(&DegradedObjectiveNote {
                domain: TacticalDomain::Ground,
                objective_index: Some(1),
                reason: DegradedObjectiveReason::OutOfBounds,
                from_prior_plan: true,
            })
    );
    assert!(
        full_fallback
            .degraded_objectives
            .contains(&DegradedObjectiveNote {
                domain: TacticalDomain::Air,
                objective_index: None,
                reason: DegradedObjectiveReason::PlanOwnershipRejected,
                from_prior_plan: true,
            })
    );
    assert!(
        !full_fallback
            .degraded_objectives
            .iter()
            .any(|note| note.domain == TacticalDomain::Naval),
        "None prior naval slot must pass through without PlanOwnershipRejected"
    );
}

/// Verifies domain-isolated `RepeatPriorPlan`, `prior_plan: None`, future-turn rejection, and
/// all-degraded-prior fallthrough to `Hold` (`G-2`, `INV-3`).
#[test]
fn validate_theater_plan_bundle_repeat_prior_plan_isolates_domains_and_falls_through_to_hold() {
    let mut engine = ReferenceEngine::new(sandbox_world(615));
    for _ in 0..3 {
        engine.end_turn().expect("advance to turn 2");
    }
    let view = engine.active_fow_view().expect("turn 2 view");
    let scenario = engine.static_scenario();
    let topology = engine.role_topology();

    // Bad current air falls back to prior air (turn 1) while valid ground (turn 2) and None naval stay untouched.
    let domain_isolated = validate_theater_plan_bundle(
        view,
        scenario,
        topology,
        &uk_west_request(
            615,
            Some(TheaterPlanBundle {
                operational: Some(simple_operational_plan(2)),
                air: Some(simple_air_plan(99)),
                naval: None,
            }),
            FallbackPolicyMode::RepeatPriorPlan,
            Some(TheaterPlanBundle {
                operational: Some(simple_operational_plan(1)),
                air: Some(simple_air_plan(1)),
                naval: Some(simple_naval_plan(1)),
            }),
        ),
    )
    .expect("domain-isolated RepeatPriorPlan succeeds");
    assert!(domain_isolated.fallback_used);
    assert_eq!(domain_isolated.operational.expect("current ground").turn, 2);
    assert_eq!(domain_isolated.air.expect("prior air").turn, 1);
    assert!(domain_isolated.naval.is_none());

    // `prior_plan: None` and all-degraded prior operational both fall through to Hold.
    let no_prior = validate_theater_plan_bundle(
        view,
        scenario,
        topology,
        &uk_west_request(615, None, FallbackPolicyMode::RepeatPriorPlan, None),
    )
    .expect("missing prior_plan falls through to Hold");
    assert!(no_prior.fallback_used && no_prior.ground_hold_fallback);

    let all_bad_prior = OperationalPlan {
        objectives: vec![GroundObjective::CaptureHex {
            target_hex: HexCoord::new(99, 99),
            priority: 5,
            assigned_units: Vec::new(),
        }],
        ..simple_operational_plan(1)
    };
    let degraded_prior = validate_theater_plan_bundle(
        view,
        scenario,
        topology,
        &uk_west_request(
            615,
            None,
            FallbackPolicyMode::RepeatPriorPlan,
            Some(TheaterPlanBundle {
                operational: Some(all_bad_prior),
                air: Some(simple_air_plan(3)), // > view.turn -> PlanOwnershipRejected
                naval: None,
            }),
        ),
    )
    .expect("all-degraded prior operational falls through to Hold");
    assert!(degraded_prior.fallback_used && degraded_prior.ground_hold_fallback);
    assert!(degraded_prior.operational.is_none());
    assert!(
        degraded_prior
            .degraded_objectives
            .contains(&DegradedObjectiveNote {
                domain: TacticalDomain::Ground,
                objective_index: Some(0),
                reason: DegradedObjectiveReason::OutOfBounds,
                from_prior_plan: true,
            })
    );
    assert!(
        degraded_prior
            .degraded_objectives
            .contains(&DegradedObjectiveNote {
                domain: TacticalDomain::Air,
                objective_index: None,
                reason: DegradedObjectiveReason::PlanOwnershipRejected,
                from_prior_plan: true,
            })
    );
}

/// Builds a `ReferenceEngine` containing in-subtree, out-of-subtree, and foreign allied air, naval, and FieldHq entities.
fn ownership_validation_engine(match_seed: u64) -> ReferenceEngine {
    use scenario_schema::{
        AirWingPlacement, CommandNodeDef, NavalShipPlacement, TaskForcePlacement,
    };
    use std::collections::BTreeMap;

    let mut bundle = sandbox_bundle();
    bundle
        .map
        .hex_overrides
        .get_mut(&common::sandbox_hex_id(0, 5))
        .expect("Washington hex override")
        .airfield_level = 1;
    bundle.oob.command_nodes.insert(
        slug("uk_hq_reserve"),
        CommandNodeDef {
            major_power_id: slug("uk"),
            parent: Some(slug("uk_theater_reserve")),
            kind: CommandNodeKind::FieldHq {
                hex: HexCoord::new(0, 1),
            },
        },
    );
    bundle.oob.command_nodes.insert(
        slug("usa_hq_atlantic"),
        CommandNodeDef {
            major_power_id: slug("usa"),
            parent: Some(slug("usa_theater_atlantic")),
            kind: CommandNodeKind::FieldHq {
                hex: HexCoord::new(1, 5),
            },
        },
    );
    for (wing_name, owner_power, command_node_name, airfield_hex) in [
        (
            "uk_reserve_air_wing",
            "uk",
            "uk_theater_reserve",
            HexCoord::new(0, 0),
        ),
        (
            "usa_air_wing_1",
            "usa",
            "usa_theater_atlantic",
            HexCoord::new(0, 5),
        ),
    ] {
        bundle.oob.air_wings.insert(
            slug(wing_name),
            AirWingPlacement {
                unit_type_id: slug("fighter_wing"),
                owner_nation: major_nation(owner_power),
                command_node_id: slug(command_node_name),
                airfield_hex,
                strength_bps: 10_000,
            },
        );
    }
    bundle.oob.port_ships.insert(
        slug("usa_port_ship_1"),
        PortShipPlacement {
            unit_type_id: slug("destroyer"),
            owner_nation: major_nation("usa"),
            command_node_id: slug("usa_theater_atlantic"),
            port_hex: HexCoord::new(5, 3),
            hp_bps: 10_000,
        },
    );
    for (task_force_name, ship_name, owner_power, command_node_name, sea_hex) in [
        (
            "uk_west_task_force",
            "uk_west_destroyer",
            "uk",
            "uk_theater_west",
            HexCoord::new(4, 5),
        ),
        (
            "uk_reserve_task_force",
            "uk_reserve_ship",
            "uk",
            "uk_theater_reserve",
            HexCoord::new(4, 4),
        ),
        (
            "usa_task_force_1",
            "usa_destroyer_1",
            "usa",
            "usa_theater_atlantic",
            HexCoord::new(5, 4),
        ),
    ] {
        bundle.oob.task_forces.insert(
            slug(task_force_name),
            TaskForcePlacement {
                owner_nation: major_nation(owner_power),
                command_node_id: slug(command_node_name),
                sea_hex,
                ships: BTreeMap::from([(
                    slug(ship_name),
                    NavalShipPlacement {
                        unit_type_id: slug("destroyer"),
                        hp_bps: 10_000,
                    },
                )]),
            },
        );
    }
    ReferenceEngine::new(WorldState::from_scenario(bundle, match_seed).expect("ownership world"))
}

/// Verifies `AirWingObjective` rejects missing, foreign-owned, and out-of-subtree air wings (`G-2`, `INV-4`).
#[test]
fn validate_theater_plan_bundle_rejects_air_wing_ownership_violations() {
    let engine = ownership_validation_engine(616);
    let view = engine.active_fow_view().expect("ownership view");
    let scenario = engine.static_scenario();
    let topology = engine.role_topology();

    let air_cases = [
        (
            "unknown air wing",
            "missing_air_wing",
            DegradedObjectiveReason::EntityNotFound,
        ),
        (
            "foreign allied air wing",
            "usa_air_wing_1",
            DegradedObjectiveReason::ForeignOwner,
        ),
        (
            "out-of-subtree UK reserve air wing",
            "uk_reserve_air_wing",
            DegradedObjectiveReason::OutOfSubtree,
        ),
    ];

    for (case_label, air_wing_name, expected_reason) in air_cases {
        let mut air_plan = simple_air_plan(1);
        air_plan.directives[0].air_wing_id = slug(air_wing_name);
        let validated = validate_theater_plan_bundle(
            view,
            scenario,
            topology,
            &uk_west_request(
                616,
                Some(TheaterPlanBundle {
                    operational: None,
                    air: Some(air_plan),
                    naval: None,
                }),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("air ownership rejection degrades cleanly");
        assert!(validated.air.is_none(), "{case_label}");
        assert!(validated.fallback_used, "{case_label}");
        assert!(!validated.ground_hold_fallback, "{case_label}");
        assert_eq!(
            validated.degraded_objectives,
            vec![DegradedObjectiveNote {
                domain: TacticalDomain::Air,
                objective_index: Some(0),
                reason: expected_reason,
                from_prior_plan: false,
            }],
            "{case_label}"
        );
    }
}

/// Verifies `RelocateFieldHq` rejects missing, foreign, out-of-subtree, and non-`FieldHq` nodes (`G-2`, `INV-4`).
#[test]
fn validate_theater_plan_bundle_rejects_field_hq_ownership_and_kind_violations() {
    let engine = ownership_validation_engine(616);
    let view = engine.active_fow_view().expect("ownership view");
    let scenario = engine.static_scenario();
    let topology = engine.role_topology();

    let field_hq_cases = [
        (
            "unknown FieldHq command node",
            "missing_field_hq",
            DegradedObjectiveReason::EntityNotFound,
        ),
        (
            "foreign allied FieldHq command node",
            "usa_hq_atlantic",
            DegradedObjectiveReason::ForeignOwner,
        ),
        (
            "out-of-subtree UK reserve FieldHq",
            "uk_hq_reserve",
            DegradedObjectiveReason::OutOfSubtree,
        ),
        (
            "non-FieldHq TheaterBranchCommand node",
            "uk_theater_west",
            DegradedObjectiveReason::InvalidSpatialTarget,
        ),
    ];

    for (case_label, command_node_name, expected_reason) in field_hq_cases {
        let operational = OperationalPlan {
            objectives: vec![GroundObjective::RelocateFieldHq {
                command_node_id: slug(command_node_name),
                target_hex: HexCoord::new(2, 1),
            }],
            ..simple_operational_plan(1)
        };
        let validated = validate_theater_plan_bundle(
            view,
            scenario,
            topology,
            &uk_west_request(
                616,
                Some(TheaterPlanBundle {
                    operational: Some(operational),
                    air: None,
                    naval: None,
                }),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("FieldHq ownership rejection degrades cleanly");
        assert!(validated.operational.is_none(), "{case_label}");
        assert!(validated.fallback_used, "{case_label}");
        assert!(validated.ground_hold_fallback, "{case_label}");
        assert_eq!(
            validated.degraded_objectives,
            vec![DegradedObjectiveNote {
                domain: TacticalDomain::Ground,
                objective_index: Some(0),
                reason: expected_reason,
                from_prior_plan: false,
            }],
            "{case_label}"
        );
    }
}

/// Verifies `NavalObjective` rejects missing, foreign, and out-of-subtree task forces, embark/disembark units, and ships (`G-2`, `INV-4`).
#[test]
fn validate_theater_plan_bundle_rejects_naval_entity_ownership_violations() {
    let engine = ownership_validation_engine(616);
    let view = engine.active_fow_view().expect("ownership view");
    let scenario = engine.static_scenario();
    let topology = engine.role_topology();
    let valid_task_force_id: TaskForceId = slug("uk_west_task_force");

    let naval_cases = [
        (
            "PatrolOrMove unknown task_force_id",
            NavalObjective::PatrolOrMove {
                task_force_id: slug("missing_task_force"),
                target_hex: HexCoord::new(5, 5),
            },
            DegradedObjectiveReason::EntityNotFound,
        ),
        (
            "PatrolOrMove foreign task_force_id",
            NavalObjective::PatrolOrMove {
                task_force_id: slug("usa_task_force_1"),
                target_hex: HexCoord::new(5, 5),
            },
            DegradedObjectiveReason::ForeignOwner,
        ),
        (
            "PatrolOrMove out-of-subtree task_force_id",
            NavalObjective::PatrolOrMove {
                task_force_id: slug("uk_reserve_task_force"),
                target_hex: HexCoord::new(5, 5),
            },
            DegradedObjectiveReason::OutOfSubtree,
        ),
        (
            "EmbarkUnit unknown unit_id",
            NavalObjective::EmbarkUnit {
                task_force_id: valid_task_force_id.clone(),
                unit_id: slug("missing_ground_unit"),
            },
            DegradedObjectiveReason::EntityNotFound,
        ),
        (
            "EmbarkUnit foreign unit_id",
            NavalObjective::EmbarkUnit {
                task_force_id: valid_task_force_id.clone(),
                unit_id: slug("usa_infantry_1"),
            },
            DegradedObjectiveReason::ForeignOwner,
        ),
        (
            "EmbarkUnit out-of-subtree unit_id",
            NavalObjective::EmbarkUnit {
                task_force_id: valid_task_force_id.clone(),
                unit_id: slug("uk_reserve_1"),
            },
            DegradedObjectiveReason::OutOfSubtree,
        ),
        (
            "DisembarkUnit unknown unit_id",
            NavalObjective::DisembarkUnit {
                task_force_id: valid_task_force_id.clone(),
                unit_id: slug("missing_ground_unit"),
                target_hex: HexCoord::new(3, 4),
            },
            DegradedObjectiveReason::EntityNotFound,
        ),
        (
            "DisembarkUnit foreign unit_id",
            NavalObjective::DisembarkUnit {
                task_force_id: valid_task_force_id.clone(),
                unit_id: slug("usa_infantry_1"),
                target_hex: HexCoord::new(3, 4),
            },
            DegradedObjectiveReason::ForeignOwner,
        ),
        (
            "DisembarkUnit out-of-subtree unit_id",
            NavalObjective::DisembarkUnit {
                task_force_id: valid_task_force_id,
                unit_id: slug("uk_reserve_1"),
                target_hex: HexCoord::new(3, 4),
            },
            DegradedObjectiveReason::OutOfSubtree,
        ),
        (
            "AssembleFleet unknown ship_id",
            NavalObjective::AssembleFleet {
                port_hex: HexCoord::new(3, 5),
                ship_ids: vec![slug("missing_port_ship")],
                sea_hex: HexCoord::new(4, 5),
                owner_nation: major_nation("uk"),
            },
            DegradedObjectiveReason::EntityNotFound,
        ),
        (
            "AssembleFleet foreign ship_id",
            NavalObjective::AssembleFleet {
                port_hex: HexCoord::new(3, 5),
                ship_ids: vec![slug("usa_port_ship_1")],
                sea_hex: HexCoord::new(4, 5),
                owner_nation: major_nation("uk"),
            },
            DegradedObjectiveReason::ForeignOwner,
        ),
        (
            "AssembleFleet out-of-subtree ship_id",
            NavalObjective::AssembleFleet {
                port_hex: HexCoord::new(3, 5),
                ship_ids: vec![slug("uk_reserve_destroyer")],
                sea_hex: HexCoord::new(4, 5),
                owner_nation: major_nation("uk"),
            },
            DegradedObjectiveReason::OutOfSubtree,
        ),
    ];

    for (case_label, mission, expected_reason) in naval_cases {
        let naval_plan = NavalMissionPlan {
            missions: vec![mission],
            ..simple_naval_plan(1)
        };
        let validated = validate_theater_plan_bundle(
            view,
            scenario,
            topology,
            &uk_west_request(
                616,
                Some(TheaterPlanBundle {
                    operational: None,
                    air: None,
                    naval: Some(naval_plan),
                }),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("naval ownership rejection degrades cleanly");
        assert!(validated.naval.is_none(), "{case_label}");
        assert!(validated.fallback_used, "{case_label}");
        assert!(!validated.ground_hold_fallback, "{case_label}");
        assert_eq!(
            validated.degraded_objectives,
            vec![DegradedObjectiveNote {
                domain: TacticalDomain::Naval,
                objective_index: Some(0),
                reason: expected_reason,
                from_prior_plan: false,
            }],
            "{case_label}"
        );
    }
}

/// Verifies domain-isolated and full-bundle naval `RepeatPriorPlan` replay tags prior degradations with `from_prior_plan: true` while isolating absent sibling domains (`G-2`, `INV-3`).
#[test]
fn validate_theater_plan_bundle_repeats_prior_naval_plan_with_domain_isolation() {
    let mut engine = ReferenceEngine::new(sandbox_world(617));
    for _ in 0..3 {
        engine.end_turn().expect("advance to turn 2");
    }
    let view = engine.active_fow_view().expect("turn 2 view");
    assert_eq!(view.turn, 2);
    let scenario = engine.static_scenario();
    let topology = engine.role_topology();

    let mut prior_naval = simple_naval_plan(1);
    prior_naval.missions.push(NavalObjective::AssembleFleet {
        port_hex: HexCoord::new(99, 99),
        ship_ids: vec![slug("uk_transport_1")],
        sea_hex: HexCoord::new(4, 5),
        owner_nation: major_nation("uk"),
    });

    // Domain-isolated naval fallback: rejected current naval replays prior naval while absent ground/air stay isolated.
    let isolated_replay = validate_theater_plan_bundle(
        view,
        scenario,
        topology,
        &uk_west_request(
            617,
            Some(TheaterPlanBundle {
                operational: None,
                air: None,
                naval: Some(simple_naval_plan(99)),
            }),
            FallbackPolicyMode::RepeatPriorPlan,
            Some(TheaterPlanBundle {
                operational: Some(simple_operational_plan(1)),
                air: Some(simple_air_plan(1)),
                naval: Some(prior_naval.clone()),
            }),
        ),
    )
    .expect("domain-isolated naval RepeatPriorPlan succeeds");
    assert!(isolated_replay.fallback_used);
    assert!(!isolated_replay.ground_hold_fallback);
    assert!(isolated_replay.operational.is_none());
    assert!(isolated_replay.air.is_none());
    assert_eq!(isolated_replay.naval, Some(simple_naval_plan(1)));
    assert_eq!(
        isolated_replay.degraded_objectives,
        vec![
            DegradedObjectiveNote {
                domain: TacticalDomain::Naval,
                objective_index: None,
                reason: DegradedObjectiveReason::PlanOwnershipRejected,
                from_prior_plan: false,
            },
            DegradedObjectiveNote {
                domain: TacticalDomain::Naval,
                objective_index: Some(1),
                reason: DegradedObjectiveReason::OutOfBounds,
                from_prior_plan: true,
            },
        ]
    );

    // Full-bundle absent plan (`plan: None`) replays prior naval while empty sibling prior slots remain isolated.
    let full_replay = validate_theater_plan_bundle(
        view,
        scenario,
        topology,
        &uk_west_request(
            617,
            None,
            FallbackPolicyMode::RepeatPriorPlan,
            Some(TheaterPlanBundle {
                operational: None,
                air: None,
                naval: Some(prior_naval),
            }),
        ),
    )
    .expect("full-bundle naval RepeatPriorPlan succeeds");
    assert!(full_replay.fallback_used);
    assert!(full_replay.ground_hold_fallback);
    assert!(full_replay.operational.is_none());
    assert!(full_replay.air.is_none());
    assert_eq!(full_replay.naval, Some(simple_naval_plan(1)));
    assert_eq!(
        full_replay.degraded_objectives,
        vec![DegradedObjectiveNote {
            domain: TacticalDomain::Naval,
            objective_index: Some(1),
            reason: DegradedObjectiveReason::OutOfBounds,
            from_prior_plan: true,
        }]
    );
}
