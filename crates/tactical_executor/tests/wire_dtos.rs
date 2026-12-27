//! Wire Data Transfer Object (DTO) schema pinning, round-trips across all envelopes, runtime
//! `deny_unknown_fields` enforcement (including all nine `EmptyObject` variants), and strict RFC
//! 4648 base64 `.openhex` decoding (`G-1`, `G-6`, `INV-2`, `INV-5`).

mod common;

use std::collections::BTreeMap;

use common::{encode_base64, major_nation, sandbox_world, slug};
use fog_of_war::testkit::ReferenceEngine;
use fog_of_war::{
    CombatReportLog, FowErrorCode, PowerEconomyView, SimulationEngine, TurnEventLog,
    TurnExecutionStage, ValidationError, ValidationErrorCode,
};
use serde_json::Value;
use sim_core::{
    AirDirectiveKind, ConvoyMissionKind, DigestHex, GroundAction, HexCoord, PlayableSide,
    RoleTopology, SafeI64, TurnAction,
};
use tactical_executor::{
    AirDirectivePlan, AirWingObjective, ApplyActionWireResult, DegradedObjectiveNote,
    DegradedObjectiveReason, EndTurnWireResult, EngineStateSummary, EngineTransportError,
    EngineTransportErrorCode, EngineTransportRequest, EngineTransportResponse, FallbackPolicyMode,
    GroundObjective, MAX_OPENHEX_BASE64_DECODED_BYTES, MatchSeedHex, NavalMissionPlan,
    NavalObjective, OperationalPlan, OperationalPosture, ScenarioLoadSource, Stage2aDeltaSummary,
    TacticalDomain, TacticalErrorCode, TacticalExecuteRequest, TacticalExecuteResponse,
    TacticalHaltCode, TacticalHaltError, TheaterPlanBundle, decode_openhex_base64,
};

/// Builds a representative Stage 3 [`TheaterPlanBundle`] covering all ground, air, and naval variants.
fn sample_plan_bundle() -> TheaterPlanBundle {
    TheaterPlanBundle {
        operational: Some(OperationalPlan {
            major_power_id: slug("uk"),
            theater_command_id: slug("uk_theater_west"),
            role_id: slug("uk_theater_west_role"),
            turn: 1,
            posture: OperationalPosture::Balanced,
            objectives: vec![
                GroundObjective::CaptureHex {
                    target_hex: HexCoord::new(4, 1),
                    priority: 9,
                    assigned_units: vec![slug("uk_infantry_1")],
                },
                GroundObjective::HoldHex {
                    target_hex: HexCoord::new(2, 1),
                    priority: 5,
                    entrench: true,
                    assigned_units: Vec::new(),
                },
                GroundObjective::AdvanceAxis {
                    waypoints: vec![HexCoord::new(3, 1), HexCoord::new(4, 1)],
                    priority: 7,
                    assigned_units: vec![slug("uk_armor_1")],
                },
                GroundObjective::RelocateFieldHq {
                    command_node_id: slug("uk_hq_west"),
                    target_hex: HexCoord::new(2, 1),
                },
            ],
            notes: Some("push east".to_owned()),
        }),
        air: Some(AirDirectivePlan {
            major_power_id: slug("uk"),
            theater_command_id: slug("uk_theater_west"),
            role_id: slug("uk_theater_west_role"),
            turn: 1,
            directives: vec![AirWingObjective {
                air_wing_id: slug("uk_air_wing_1"),
                directive: AirDirectiveKind::AirSuperiority,
                target_hex: HexCoord::new(2, 1),
                radius_hexes: 2,
                rebase_to_airfield: Some(HexCoord::new(2, 0)),
            }],
            notes: None,
        }),
        naval: Some(NavalMissionPlan {
            major_power_id: slug("uk"),
            theater_command_id: slug("uk_theater_west"),
            role_id: slug("uk_theater_west_role"),
            turn: 1,
            missions: vec![
                NavalObjective::PatrolOrMove {
                    task_force_id: slug("task_force_1"),
                    target_hex: HexCoord::new(5, 5),
                },
                NavalObjective::ConvoyMission {
                    task_force_id: slug("task_force_1"),
                    route_id: slug("convoy_mid_east"),
                    mission: ConvoyMissionKind::Escort,
                },
                NavalObjective::NavalStrike {
                    task_force_id: slug("task_force_1"),
                    target_hex: HexCoord::new(6, 5),
                },
                NavalObjective::EmbarkUnit {
                    task_force_id: slug("task_force_1"),
                    unit_id: slug("uk_infantry_1"),
                },
                NavalObjective::DisembarkUnit {
                    task_force_id: slug("task_force_1"),
                    unit_id: slug("uk_infantry_1"),
                    target_hex: HexCoord::new(3, 4),
                },
                NavalObjective::AmphibiousLanding {
                    task_force_id: slug("task_force_1"),
                    unit_id: slug("uk_infantry_1"),
                    target_hex: HexCoord::new(9, 4),
                },
                NavalObjective::AssembleFleet {
                    port_hex: HexCoord::new(3, 5),
                    ship_ids: vec![slug("uk_destroyer_1")],
                    sea_hex: HexCoord::new(4, 5),
                    owner_nation: major_nation("uk"),
                },
                NavalObjective::ReturnToPort {
                    task_force_id: slug("task_force_1"),
                    port_hex: HexCoord::new(3, 5),
                },
            ],
            notes: None,
        }),
    }
}

/// Builds a representative [`TacticalExecuteRequest`] carrying [`sample_plan_bundle`].
fn sample_execute_request() -> TacticalExecuteRequest {
    TacticalExecuteRequest {
        match_seed: MatchSeedHex::from_u64(0xdead_beef_cafe_0001),
        major_power_id: slug("uk"),
        role_id: slug("uk_theater_west_role"),
        theater_command_id: slug("uk_theater_west"),
        plan: Some(sample_plan_bundle()),
        fallback_mode: FallbackPolicyMode::RepeatPriorPlan,
        prior_plan: None,
    }
}

/// Builds a representative [`TacticalExecuteResponse`] with a degraded note and halt error.
fn sample_execute_response() -> TacticalExecuteResponse {
    TacticalExecuteResponse {
        applied_actions: vec![TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            },
        }],
        events: Vec::new(),
        combat_reports: Vec::new(),
        fallback_used: true,
        degraded_objectives: vec![DegradedObjectiveNote {
            domain: TacticalDomain::Ground,
            objective_index: Some(0),
            reason: DegradedObjectiveReason::UnreachableTarget,
            from_prior_plan: false,
        }],
        visibility_expanded: false,
        ai_steps_executed: 2,
        final_state_hash: DigestHex([0xab; 32]),
        halted_error: Some(TacticalHaltError {
            code: TacticalHaltCode::FowError,
            fow_error_code: Some(FowErrorCode::IntegerOverflow),
        }),
    }
}

/// Builds a representative [`Stage2aDeltaSummary`] for wire schema and round-trip assertions.
fn sample_stage2_delta() -> Stage2aDeltaSummary {
    let economy_snapshot = PowerEconomyView {
        materials: BTreeMap::from([(slug("raw_materials"), SafeI64::new(50).expect("safe"))]),
        fuel: SafeI64::new(100).expect("safe"),
        manpower: SafeI64::new(1_000).expect("safe"),
        available_ic: SafeI64::new(20).expect("safe"),
        last_ic_headroom_bps: 10_000,
    };
    Stage2aDeltaSummary {
        major_power_id: slug("uk"),
        turn: 1,
        committed_action_count: 2,
        economy_before: economy_snapshot.clone(),
        economy_after: economy_snapshot,
        fuel_delta: SafeI64::new(-5).expect("safe"),
        manpower_delta: SafeI64::new(0).expect("safe"),
        available_ic_delta: SafeI64::new(-10).expect("safe"),
        material_deltas: BTreeMap::from([(slug("steel"), SafeI64::new(-3).expect("safe"))]),
        unlocked_tech_tier_changes: BTreeMap::from([(slug("armor"), 2)]),
        newly_queued_production_count: 1,
        belligerent_changed_to_true: vec![major_nation("usa")],
        resolved_pending_decisions: vec![slug("evt_mobilize")],
    }
}

/// Builds a representative [`EngineStateSummary`] for transport envelope tests.
fn sample_state_summary() -> EngineStateSummary {
    EngineStateSummary {
        turn: 1,
        active_side: PlayableSide::Allies,
        active_side_id: slug("allies"),
        active_power: slug("uk"),
        victor: None,
        stage: TurnExecutionStage::TurnStart,
        scenario_bundle_hash: DigestHex([0x11; 32]),
        state_hash: DigestHex([0x22; 32]),
        role_topology: RoleTopology::default(),
    }
}

/// Inserts a rogue unknown key into a serialized JSON object value.
fn with_unknown_field(mut serialized_value: Value) -> Value {
    serialized_value
        .as_object_mut()
        .expect("serialized DTO must be a JSON object")
        .insert("unexpected_extra_field".to_owned(), serde_json::json!(true));
    serialized_value
}

/// Verifies `MatchSeedHex` preserves full 64-bit seeds losslessly across JSON and rejects invalid hex (`G-1`).
#[test]
fn match_seed_hex_round_trips_full_64_bit_values_and_rejects_malformed_hex() {
    let valid_seeds: &[(u64, &str)] = &[
        (0, "\"0000000000000000\""),
        (1, "\"0000000000000001\""),
        (0x0123_4567_89ab_cdef, "\"0123456789abcdef\""),
        (u64::MAX, "\"ffffffffffffffff\""),
    ];
    for &(raw_seed, expected_json) in valid_seeds {
        let wrapped = MatchSeedHex::from_u64(raw_seed);
        assert_eq!(wrapped.to_u64(), raw_seed);
        let serialized = serde_json::to_string(&wrapped).expect("serialize MatchSeedHex");
        assert_eq!(serialized, expected_json);
        let decoded: MatchSeedHex =
            serde_json::from_str(&serialized).expect("deserialize valid MatchSeedHex");
        assert_eq!(decoded, wrapped);
        assert_eq!(decoded.to_u64(), raw_seed);
    }

    let invalid_inputs: &[(&str, &str)] = &[
        ("uppercase hex", "\"0123456789ABCDEF\""),
        ("too short", "\"0123456789abcde\""),
        ("too long", "\"0123456789abcdef0\""),
        ("hex prefix", "\"0x0123456789abcd\""),
        ("non-hex character", "\"0123456789abcdeg\""),
        ("numeric json", "42"),
    ];
    for &(case_label, invalid_json) in invalid_inputs {
        let parse_result = serde_json::from_str::<MatchSeedHex>(invalid_json);
        assert!(
            parse_result.is_err(),
            "MatchSeedHex must reject {case_label}: {invalid_json}"
        );
    }
}

/// Verifies Stage 3 plans and `TacticalExecuteRequest` pin wire tags/enum casings and round-trip (`G-1`).
#[test]
fn stage3_plan_and_request_dtos_pin_wire_tags_and_round_trip() {
    let request = sample_execute_request();
    let encoded_value = serde_json::to_value(&request).expect("serialize TacticalExecuteRequest");
    assert_eq!(encoded_value["fallback_mode"], "repeat_prior_plan");
    assert_eq!(encoded_value["match_seed"], "deadbeefcafe0001");
    assert_eq!(encoded_value["plan"]["operational"]["posture"], "balanced");
    assert_eq!(
        encoded_value["plan"]["operational"]["objectives"][0]["kind"],
        "capture_hex"
    );
    assert_eq!(
        encoded_value["plan"]["operational"]["objectives"][3]["kind"],
        "relocate_field_hq"
    );
    assert_eq!(
        encoded_value["plan"]["naval"]["missions"][0]["kind"],
        "patrol_or_move"
    );
    assert_eq!(
        encoded_value["plan"]["naval"]["missions"][6]["kind"],
        "assemble_fleet"
    );

    let decoded_request: TacticalExecuteRequest =
        serde_json::from_value(encoded_value).expect("deserialize TacticalExecuteRequest");
    assert_eq!(decoded_request, request);
}

/// Verifies `TacticalExecuteResponse`, `TacticalHaltError`, and `Stage2aDeltaSummary` pin JSON wire tokens (`G-1`).
#[test]
fn tactical_response_halt_error_and_stage2_delta_pin_wire_tokens_and_round_trip() {
    let response = sample_execute_response();
    let response_value =
        serde_json::to_value(&response).expect("serialize TacticalExecuteResponse");
    assert_eq!(response_value["degraded_objectives"][0]["domain"], "ground");
    assert_eq!(
        response_value["degraded_objectives"][0]["reason"],
        "UNREACHABLE_TARGET"
    );
    assert_eq!(response_value["halted_error"]["code"], "FOW_ERROR");
    let decoded_response: TacticalExecuteResponse =
        serde_json::from_value(response_value).expect("deserialize TacticalExecuteResponse");
    assert_eq!(decoded_response, response);

    for (halt_code, expected_token) in [
        (TacticalHaltCode::FowError, "FOW_ERROR"),
        (TacticalHaltCode::IntegerOverflow, "INTEGER_OVERFLOW"),
        (
            TacticalHaltCode::UnexpectedValidationFailure,
            "UNEXPECTED_VALIDATION_FAILURE",
        ),
    ] {
        let halt = TacticalHaltError {
            code: halt_code,
            fow_error_code: None,
        };
        let encoded = serde_json::to_value(&halt).expect("serialize TacticalHaltError");
        assert_eq!(encoded["code"], expected_token);
        let decoded: TacticalHaltError =
            serde_json::from_value(encoded).expect("deserialize TacticalHaltError");
        assert_eq!(decoded, halt);
    }

    let delta = sample_stage2_delta();
    let delta_value = serde_json::to_value(&delta).expect("serialize Stage2aDeltaSummary");
    assert_eq!(delta_value["major_power_id"], "uk");
    assert_eq!(delta_value["committed_action_count"], 2);
    assert_eq!(delta_value["unlocked_tech_tier_changes"]["armor"], 2);
    let decoded_delta: Stage2aDeltaSummary =
        serde_json::from_value(delta_value).expect("deserialize Stage2aDeltaSummary");
    assert_eq!(decoded_delta, delta);
}

/// Verifies all 14 `EngineTransportRequest` variants and `ScenarioLoadSource` pin wire tags and round-trip (`G-1`, `G-6`).
#[test]
fn engine_transport_requests_round_trip_all_fourteen_variants_and_pin_op_tags() {
    let entrench_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    let request_cases: Vec<(&str, EngineTransportRequest)> = vec![
        ("abi_version", EngineTransportRequest::AbiVersion),
        (
            "init_match",
            EngineTransportRequest::InitMatch {
                abi_version: "a".repeat(64),
                source: ScenarioLoadSource::DirectoryPath {
                    path: "scenarios/mini".to_owned(),
                },
                match_seed: MatchSeedHex::from_u64(42),
            },
        ),
        (
            "init_match",
            EngineTransportRequest::InitMatch {
                abi_version: "a".repeat(64),
                source: ScenarioLoadSource::OpenHexArchiveBase64 {
                    openhex_base64: "Zm9v".to_owned(),
                },
                match_seed: MatchSeedHex::from_u64(43),
            },
        ),
        ("get_state_summary", EngineTransportRequest::GetStateSummary),
        (
            "get_fow_view",
            EngineTransportRequest::GetFowView {
                side_id: Some(slug("allies")),
            },
        ),
        (
            "get_theater_fow_slice",
            EngineTransportRequest::GetTheaterFowSlice {
                side_id: None,
                major_power_id: slug("uk"),
                theater_command_id: slug("uk_theater_west"),
                ao_margin_hexes: Some(4),
            },
        ),
        (
            "get_turn_logs",
            EngineTransportRequest::GetTurnLogs { side_id: None },
        ),
        ("begin_stage2", EngineTransportRequest::BeginStage2),
        (
            "get_stage2_delta_summary",
            EngineTransportRequest::GetStage2DeltaSummary,
        ),
        ("finish_stage2", EngineTransportRequest::FinishStage2),
        (
            "validate_action",
            EngineTransportRequest::ValidateAction {
                action: entrench_action.clone(),
            },
        ),
        (
            "apply_action",
            EngineTransportRequest::ApplyAction {
                action: entrench_action,
            },
        ),
        (
            "execute_theater_plan",
            EngineTransportRequest::ExecuteTheaterPlan {
                request: sample_execute_request(),
            },
        ),
        ("end_turn", EngineTransportRequest::EndTurn),
        ("shutdown", EngineTransportRequest::Shutdown),
    ];

    for (expected_op_tag, request) in request_cases {
        let encoded_value = serde_json::to_value(&request).expect("serialize request");
        assert_eq!(encoded_value["op"], expected_op_tag);
        let decoded: EngineTransportRequest =
            serde_json::from_value(encoded_value).expect("deserialize request");
        assert_eq!(decoded, request);
    }

    let source_directory =
        serde_json::to_value(ScenarioLoadSource::DirectoryPath { path: "x".into() })
            .expect("serialize DirectoryPath");
    assert_eq!(source_directory["kind"], "directory_path");
    let source_archive = serde_json::to_value(ScenarioLoadSource::OpenHexArchiveBase64 {
        openhex_base64: "Zm9v".into(),
    })
    .expect("serialize OpenHexArchiveBase64");
    assert_eq!(source_archive["kind"], "open_hex_archive_base64");
}

/// Verifies all 14 `EngineTransportResponse` variants pin `kind`/error-code tags and round-trip (`G-1`, `G-6`).
#[test]
fn engine_transport_responses_round_trip_all_fourteen_variants_and_pin_kind_tags() {
    let reference_engine = ReferenceEngine::new(sandbox_world(101));
    let fow_view = reference_engine
        .active_fow_view()
        .expect("active FoW view")
        .clone();
    let theater_slice = reference_engine
        .theater_fow_slice(
            &slug("allies"),
            &slug("uk"),
            &slug("uk_theater_west"),
            Some(3),
        )
        .expect("theater slice");
    let empty_event_log = TurnEventLog {
        viewing_side: slug("allies"),
        turn: 1,
        truncated_count: 0,
        entries: Vec::new(),
    };
    let empty_combat_log = CombatReportLog {
        viewing_side: slug("allies"),
        turn: 1,
        truncated_count: 0,
        reports: Vec::new(),
    };

    let response_cases: Vec<(&str, EngineTransportResponse)> = vec![
        (
            "abi_version",
            EngineTransportResponse::AbiVersion {
                abi_version: "b".repeat(64),
            },
        ),
        (
            "state_summary",
            EngineTransportResponse::StateSummary {
                summary: sample_state_summary(),
            },
        ),
        (
            "fow_view",
            EngineTransportResponse::FowView {
                view: fow_view.clone(),
            },
        ),
        (
            "theater_fow_slice",
            EngineTransportResponse::TheaterFowSlice {
                slice: theater_slice,
            },
        ),
        (
            "turn_logs",
            EngineTransportResponse::TurnLogs {
                turn_event_log: empty_event_log.clone(),
                combat_reports: empty_combat_log.clone(),
            },
        ),
        (
            "stage2_started",
            EngineTransportResponse::Stage2Started {
                summary: sample_state_summary(),
            },
        ),
        (
            "stage2_delta",
            EngineTransportResponse::Stage2Delta {
                delta: sample_stage2_delta(),
            },
        ),
        (
            "stage2_finished",
            EngineTransportResponse::Stage2Finished {
                view: fow_view,
                delta: sample_stage2_delta(),
            },
        ),
        ("validation_ok", EngineTransportResponse::ValidationOk),
        (
            "action_applied",
            EngineTransportResponse::ActionApplied {
                result: ApplyActionWireResult {
                    events: Vec::new(),
                    combat_reports: Vec::new(),
                    visibility_expanded: false,
                    state_hash: DigestHex([0x33; 32]),
                },
            },
        ),
        (
            "theater_plan_executed",
            EngineTransportResponse::TheaterPlanExecuted {
                result: sample_execute_response(),
            },
        ),
        (
            "turn_ended",
            EngineTransportResponse::TurnEnded {
                result: EndTurnWireResult {
                    completed_turn: 1,
                    completed_power: slug("uk"),
                    completed_side_id: slug("allies"),
                    transient_reveals_cleared: false,
                    turn_event_log: empty_event_log,
                    combat_reports: empty_combat_log,
                    next_turn: 1,
                    next_active_side: PlayableSide::Allies,
                    next_active_power: slug("usa"),
                    state_hash: DigestHex([0x44; 32]),
                },
            },
        ),
        ("shutdown_ack", EngineTransportResponse::ShutdownAck),
        (
            "error",
            EngineTransportResponse::Error {
                error: EngineTransportError {
                    code: EngineTransportErrorCode::ValidationFailed,
                    validation_error: Some(ValidationError::new(
                        ValidationErrorCode::InvalidTarget,
                        "invalid target",
                    )),
                    fow_error_code: None,
                    message: "action failed validation".to_owned(),
                },
            },
        ),
    ];

    for (expected_kind_tag, response) in response_cases {
        let encoded_value = serde_json::to_value(&response).expect("serialize response");
        assert_eq!(encoded_value["kind"], expected_kind_tag);
        if expected_kind_tag == "error" {
            assert_eq!(encoded_value["error"]["code"], "VALIDATION_FAILED");
        }
        let decoded: EngineTransportResponse =
            serde_json::from_value(encoded_value).expect("deserialize response");
        assert_eq!(decoded, response);
    }
}

/// Verifies runtime `deny_unknown_fields` on Stage 3 structs, executor DTOs, non-empty transport
/// envelopes, and all nine parameterless `EmptyObject` variants (`G-1`, `G-6`).
#[test]
fn wire_dtos_reject_unknown_fields_at_runtime_across_structs_and_tagged_variants() {
    let plan_bundle = sample_plan_bundle();
    let operational = plan_bundle.operational.clone().expect("operational");
    let air = plan_bundle.air.clone().expect("air");
    let naval = plan_bundle.naval.clone().expect("naval");

    assert!(
        serde_json::from_value::<OperationalPlan>(with_unknown_field(
            serde_json::to_value(&operational).expect("operational value")
        ))
        .is_err()
    );
    assert!(
        serde_json::from_value::<AirDirectivePlan>(with_unknown_field(
            serde_json::to_value(&air).expect("air value")
        ))
        .is_err()
    );
    assert!(
        serde_json::from_value::<NavalMissionPlan>(with_unknown_field(
            serde_json::to_value(&naval).expect("naval value")
        ))
        .is_err()
    );
    assert!(
        serde_json::from_value::<TheaterPlanBundle>(with_unknown_field(
            serde_json::to_value(&plan_bundle).expect("bundle value")
        ))
        .is_err()
    );
    assert!(
        serde_json::from_value::<TacticalExecuteRequest>(with_unknown_field(
            serde_json::to_value(sample_execute_request()).expect("request value")
        ))
        .is_err()
    );
    assert!(
        serde_json::from_value::<TacticalExecuteResponse>(with_unknown_field(
            serde_json::to_value(sample_execute_response()).expect("response value")
        ))
        .is_err()
    );
    assert!(
        serde_json::from_value::<Stage2aDeltaSummary>(with_unknown_field(
            serde_json::to_value(sample_stage2_delta()).expect("delta value")
        ))
        .is_err()
    );
    assert!(
        serde_json::from_value::<ScenarioLoadSource>(with_unknown_field(
            serde_json::to_value(ScenarioLoadSource::DirectoryPath { path: "p".into() })
                .expect("source value")
        ))
        .is_err()
    );

    let non_empty_requests = [
        EngineTransportRequest::InitMatch {
            abi_version: "a".repeat(64),
            source: ScenarioLoadSource::DirectoryPath { path: "p".into() },
            match_seed: MatchSeedHex::from_u64(1),
        },
        EngineTransportRequest::GetFowView { side_id: None },
        EngineTransportRequest::GetTurnLogs { side_id: None },
    ];
    for request in non_empty_requests {
        let poisoned = with_unknown_field(serde_json::to_value(&request).expect("request value"));
        assert!(serde_json::from_value::<EngineTransportRequest>(poisoned).is_err());
    }

    let non_empty_responses = [
        EngineTransportResponse::AbiVersion {
            abi_version: "a".repeat(64),
        },
        EngineTransportResponse::StateSummary {
            summary: sample_state_summary(),
        },
    ];
    for response in non_empty_responses {
        let valid_value = serde_json::to_value(&response).expect("response value");
        assert_eq!(
            serde_json::from_value::<EngineTransportResponse>(valid_value.clone())
                .expect("valid response must deserialize"),
            response
        );
        let poisoned = with_unknown_field(valid_value);
        assert!(serde_json::from_value::<EngineTransportResponse>(poisoned).is_err());
    }
}

/// Verifies all nine parameterless tagged `EngineTransportRequest`/`Response` variants accept
/// bare tag objects and reject any extra field via `EmptyObject` (`G-1`, `G-6`).
#[test]
fn engine_transport_empty_variants_accept_bare_tags_and_reject_unknown_fields() {
    for (op_tag, expected_variant) in [
        ("abi_version", EngineTransportRequest::AbiVersion),
        ("get_state_summary", EngineTransportRequest::GetStateSummary),
        ("begin_stage2", EngineTransportRequest::BeginStage2),
        (
            "get_stage2_delta_summary",
            EngineTransportRequest::GetStage2DeltaSummary,
        ),
        ("finish_stage2", EngineTransportRequest::FinishStage2),
        ("end_turn", EngineTransportRequest::EndTurn),
        ("shutdown", EngineTransportRequest::Shutdown),
    ] {
        let valid_json = format!(r#"{{"op":"{op_tag}"}}"#);
        assert_eq!(
            serde_json::from_str::<EngineTransportRequest>(&valid_json).expect("valid empty op"),
            expected_variant
        );
        let extra_json = format!(r#"{{"op":"{op_tag}","rogue":1}}"#);
        assert!(serde_json::from_str::<EngineTransportRequest>(&extra_json).is_err());
    }

    for (kind_tag, expected_variant) in [
        ("validation_ok", EngineTransportResponse::ValidationOk),
        ("shutdown_ack", EngineTransportResponse::ShutdownAck),
    ] {
        let valid_json = format!(r#"{{"kind":"{kind_tag}"}}"#);
        assert_eq!(
            serde_json::from_str::<EngineTransportResponse>(&valid_json).expect("valid empty kind"),
            expected_variant
        );
        let extra_json = format!(r#"{{"kind":"{kind_tag}","rogue":true}}"#);
        assert!(serde_json::from_str::<EngineTransportResponse>(&extra_json).is_err());
    }
}

/// Verifies `decode_openhex_base64` handles RFC 4648 test vectors and rejects non-zero padding bits
/// or malformed encodings with `TacticalErrorCode::InvalidBase64` (`G-6`).
#[test]
fn decode_openhex_base64_validates_rfc4648_vectors_and_strict_zero_padding_bits() {
    let valid_vectors: &[(&str, &[u8])] = &[
        ("", b""),
        ("Zg==", b"f"),
        ("Zm8=", b"fo"),
        ("Zm9v", b"foo"),
        ("Zm9vYg==", b"foob"),
        ("Zm9vYmE=", b"fooba"),
        ("Zm9vYmFy", b"foobar"),
    ];
    for &(encoded, expected_bytes) in valid_vectors {
        let decoded = decode_openhex_base64(encoded)
            .unwrap_or_else(|error| panic!("valid base64 `{encoded}` must decode: {error}"));
        assert_eq!(decoded.as_slice(), expected_bytes);
    }

    let all_bytes: Vec<u8> = (0_u8..=255_u8).collect();
    let encoded_all = encode_base64(&all_bytes);
    assert_eq!(
        decode_openhex_base64(&encoded_all).expect("full byte alphabet round-trips"),
        all_bytes
    );

    let invalid_cases: &[(&str, &str)] = &[
        ("length mod 4 == 1", "A"),
        ("all padding quantum", "===="),
        ("non-zero 4-bit padding (==)", "Zh=="),
        ("non-zero 2-bit padding (=)", "Zm9="),
        ("unpadded length 2", "Zg"),
        ("unpadded length 3", "Zm8"),
        ("internal padding before end", "Z=g="),
        ("padding in first quantum", "===A"),
        ("embedded newline", "Zm9v\n"),
        ("leading space", " Zm9v"),
        ("url-safe hyphen", "Zm-v"),
        ("url-safe underscore", "Zm_v"),
    ];
    for &(case_label, invalid_base64) in invalid_cases {
        let error = decode_openhex_base64(invalid_base64)
            .expect_err(&format!("must reject {case_label}: `{invalid_base64}`"));
        assert_eq!(
            error.code,
            TacticalErrorCode::InvalidBase64,
            "unexpected error code for {case_label}: {error:?}"
        );
    }
}

/// Verifies `decode_openhex_base64` enforces exact `23 MiB` decoded cap and pre-allocation
/// `FramingLimitExceeded` precedence even when oversized input contains invalid base64 characters (`G-6`).
#[test]
fn decode_openhex_base64_enforces_exact_23_mib_decoded_cap_and_preallocation_precedence() {
    // 24_117_248 = 8_039_082 * 3 + 2 -> 32_156_331 'A' characters + 1 '=' padding character.
    let exact_cap_char_len = (MAX_OPENHEX_BASE64_DECODED_BYTES / 3) * 4 + 4;
    let mut exact_cap_encoded = vec![b'A'; exact_cap_char_len];
    *exact_cap_encoded.last_mut().expect("non-empty") = b'=';
    let exact_cap_string = String::from_utf8(exact_cap_encoded).expect("ASCII");

    let decoded_at_cap = decode_openhex_base64(&exact_cap_string)
        .expect("exact 23 MiB decoded payload must succeed");
    assert_eq!(decoded_at_cap.len(), MAX_OPENHEX_BASE64_DECODED_BYTES);

    // Replacing trailing '=' with 'A' encodes 24_117_249 bytes (MAX + 1).
    let mut over_by_one_encoded = exact_cap_string.into_bytes();
    *over_by_one_encoded.last_mut().expect("non-empty") = b'A';
    let over_by_one_string = String::from_utf8(over_by_one_encoded).expect("ASCII");
    let over_by_one_error = decode_openhex_base64(&over_by_one_string)
        .expect_err("23 MiB + 1 byte must fail with FramingLimitExceeded");
    assert_eq!(
        over_by_one_error.code,
        TacticalErrorCode::FramingLimitExceeded
    );

    // Pre-allocation length cap must trigger FramingLimitExceeded before decoding invalid chars.
    let oversized_invalid = "!".repeat(exact_cap_char_len + 4);
    let oversized_invalid_error = decode_openhex_base64(&oversized_invalid)
        .expect_err("oversized invalid base64 must fail with FramingLimitExceeded");
    assert_eq!(
        oversized_invalid_error.code,
        TacticalErrorCode::FramingLimitExceeded
    );
}
