//! Contract tests for [`ProtocolReplayStep`] JSON round-tripping and lossless `turn_engine::ReplayStep`
//! conversions, plus closed 17-variant [`MatchProtocolErrorCode`] `SCREAMING_SNAKE_CASE` wire
//! encoding and non-reflecting static error templates (`G-4`, `G-5`, `G-7`, `INV-3`).

mod common;

use common::{
    build_synthetic_turn_zero_save, major_nation, make_dispatch, safe_i64, sandbox_bundle, slug,
};
use match_protocol::{MatchProtocolErrorCode, MatchSession, ProtocolReplayStep};
use sim_core::{
    CampaignAction, EconomyAction, GroundAction, HexCoord, NavalAirAction, StaticScenario,
    TurnAction,
};
use turn_engine::ReplayStep;

/// Verifies every `ProtocolReplayStep` variant (and all four `TurnAction` domains) round-trips
/// compact `kind`-tagged JSON without `serde#2294` unit-variant failures and converts losslessly
/// to and from `turn_engine::ReplayStep` (`G-5`, `INV-4`).
#[test]
fn protocol_replay_step_round_trips_json_and_turn_engine_replay_step() {
    let cases = [
        (
            "begin_stage2",
            ReplayStep::BeginStage2,
            ProtocolReplayStep::BeginStage2 {},
            r#"{"kind":"begin_stage2"}"#,
        ),
        (
            "finish_stage2",
            ReplayStep::FinishStage2,
            ProtocolReplayStep::FinishStage2 {},
            r#"{"kind":"finish_stage2"}"#,
        ),
        (
            "ground_action",
            ReplayStep::Action(TurnAction::Ground {
                action: GroundAction::EntrenchUnit {
                    unit_id: slug("uk_infantry_1"),
                },
            }),
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Ground {
                    action: GroundAction::EntrenchUnit {
                        unit_id: slug("uk_infantry_1"),
                    },
                },
            },
            r#"{"kind":"apply_action","action":{"domain":"ground","action":{"kind":"entrench_unit","unit_id":"uk_infantry_1"}}}"#,
        ),
        (
            "economy_action",
            ReplayStep::Action(TurnAction::Economy {
                action: EconomyAction::InvestResearch {
                    tech_track_id: slug("armor"),
                    ic_spend: safe_i64(10),
                },
            }),
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Economy {
                    action: EconomyAction::InvestResearch {
                        tech_track_id: slug("armor"),
                        ic_spend: safe_i64(10),
                    },
                },
            },
            r#"{"kind":"apply_action","action":{"domain":"economy","action":{"kind":"invest_research","tech_track_id":"armor","ic_spend":10}}}"#,
        ),
        (
            "campaign_action",
            ReplayStep::Action(TurnAction::Campaign {
                action: CampaignAction::InfluenceMinor {
                    minor_nation_id: slug("norway"),
                    ic_spend: safe_i64(10),
                },
            }),
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Campaign {
                    action: CampaignAction::InfluenceMinor {
                        minor_nation_id: slug("norway"),
                        ic_spend: safe_i64(10),
                    },
                },
            },
            r#"{"kind":"apply_action","action":{"domain":"campaign","action":{"kind":"influence_minor","minor_nation_id":"norway","ic_spend":10}}}"#,
        ),
        (
            "naval_air_action",
            ReplayStep::Action(TurnAction::NavalAir {
                action: NavalAirAction::AssembleTaskForce {
                    port_hex: HexCoord::new(5, 5),
                    ship_ids: vec![slug("uk_destroyer_1")],
                    sea_hex: HexCoord::new(6, 5),
                    command_node_id: slug("uk_theater_west"),
                    owner_nation: major_nation("uk"),
                },
            }),
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::NavalAir {
                    action: NavalAirAction::AssembleTaskForce {
                        port_hex: HexCoord::new(5, 5),
                        ship_ids: vec![slug("uk_destroyer_1")],
                        sea_hex: HexCoord::new(6, 5),
                        command_node_id: slug("uk_theater_west"),
                        owner_nation: major_nation("uk"),
                    },
                },
            },
            r#"{"kind":"apply_action","action":{"domain":"naval_air","action":{"kind":"assemble_task_force","port_hex":{"x":5,"y":5},"ship_ids":["uk_destroyer_1"],"sea_hex":{"x":6,"y":5},"command_node_id":"uk_theater_west","owner_nation":{"kind":"major","id":"uk"}}}}"#,
        ),
        (
            "end_turn",
            ReplayStep::EndTurn,
            ProtocolReplayStep::EndTurn {},
            r#"{"kind":"end_turn"}"#,
        ),
    ];

    for (case_label, engine_step, expected_wire_step, expected_json) in cases {
        let encoded_json =
            serde_json::to_string(&expected_wire_step).expect("ProtocolReplayStep must serialize");
        assert_eq!(encoded_json, expected_json, "{case_label}: canonical JSON");
        let decoded_wire_step: ProtocolReplayStep =
            serde_json::from_str(&encoded_json).expect("ProtocolReplayStep must deserialize");
        assert_eq!(decoded_wire_step, expected_wire_step, "{case_label}");

        let converted_to_wire = ProtocolReplayStep::from(engine_step.clone());
        assert_eq!(
            converted_to_wire, expected_wire_step,
            "{case_label}: ReplayStep -> ProtocolReplayStep"
        );
        let converted_to_engine: ReplayStep = converted_to_wire.into();
        assert_eq!(
            converted_to_engine, engine_step,
            "{case_label}: ProtocolReplayStep -> ReplayStep"
        );
    }
}

/// Verifies all 17 `MatchProtocolErrorCode` variants serialize in `SCREAMING_SNAKE_CASE` and that
/// errors emitted across untrusted inputs never reflect canary tokens (`G-7`, `INV-3`).
#[test]
fn error_codes_serialize_screaming_snake_case_and_errors_never_reflect_canaries() {
    let expected_wire_codes = [
        (MatchProtocolErrorCode::InvalidFormat, "\"INVALID_FORMAT\""),
        (
            MatchProtocolErrorCode::IncompatibleVersion,
            "\"INCOMPATIBLE_VERSION\"",
        ),
        (
            MatchProtocolErrorCode::ScenarioMismatch,
            "\"SCENARIO_MISMATCH\"",
        ),
        (MatchProtocolErrorCode::MatchMismatch, "\"MATCH_MISMATCH\""),
        (
            MatchProtocolErrorCode::HashChainCorrupted,
            "\"HASH_CHAIN_CORRUPTED\"",
        ),
        (
            MatchProtocolErrorCode::StateHashMismatch,
            "\"STATE_HASH_MISMATCH\"",
        ),
        (
            MatchProtocolErrorCode::MemoryDigestMismatch,
            "\"MEMORY_DIGEST_MISMATCH\"",
        ),
        (
            MatchProtocolErrorCode::CredentialRejected,
            "\"CREDENTIAL_REJECTED\"",
        ),
        (MatchProtocolErrorCode::UnknownTurn, "\"UNKNOWN_TURN\""),
        (
            MatchProtocolErrorCode::ReplayTurnOutOfRange,
            "\"REPLAY_TURN_OUT_OF_RANGE\"",
        ),
        (
            MatchProtocolErrorCode::IdempotencyConflict,
            "\"IDEMPOTENCY_CONFLICT\"",
        ),
        (
            MatchProtocolErrorCode::InvalidBoundary,
            "\"INVALID_BOUNDARY\"",
        ),
        (
            MatchProtocolErrorCode::SessionPoisoned,
            "\"SESSION_POISONED\"",
        ),
        (
            MatchProtocolErrorCode::SerializationError,
            "\"SERIALIZATION_ERROR\"",
        ),
        (
            MatchProtocolErrorCode::CompressionError,
            "\"COMPRESSION_ERROR\"",
        ),
        (MatchProtocolErrorCode::EngineError, "\"ENGINE_ERROR\""),
        (
            MatchProtocolErrorCode::IntegerOverflow,
            "\"INTEGER_OVERFLOW\"",
        ),
    ];

    for (error_code, expected_json) in expected_wire_codes {
        let serialized = serde_json::to_string(&error_code).expect("serialize error code");
        assert_eq!(serialized, expected_json);
        let round_tripped: MatchProtocolErrorCode =
            serde_json::from_str(&serialized).expect("deserialize error code");
        assert_eq!(round_tripped, error_code);
    }

    let canary = "CANARY_SECRET_TOKEN_98765";
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");

    let bad_match_id_error = MatchSession::new(scenario.clone(), format!("bad match {canary}"), 1)
        .expect_err("space in match_id must fail");
    assert_eq!(
        bad_match_id_error.code,
        MatchProtocolErrorCode::InvalidFormat
    );
    assert!(!bad_match_id_error.message.contains(canary));
    assert!(!bad_match_id_error.to_string().contains(canary));

    let secret_match_id_error = MatchSession::new(scenario.clone(), format!("sk-{canary}"), 1)
        .expect_err("secret prefix in match_id must fail");
    assert_eq!(
        secret_match_id_error.code,
        MatchProtocolErrorCode::CredentialRejected
    );
    assert!(!secret_match_id_error.message.contains(canary));
    assert!(!secret_match_id_error.to_string().contains(canary));

    let bad_json_error =
        MatchSession::decode_turn_bundle_json(&format!("{{\"apiKey\":\"{canary}\"}}"))
            .expect_err("forbidden key in PBEM JSON must fail");
    assert_eq!(
        bad_json_error.code,
        MatchProtocolErrorCode::CredentialRejected
    );
    assert!(!bad_json_error.message.contains(canary));
    assert!(!bad_json_error.to_string().contains(canary));

    let (_, _, save_bytes) = build_synthetic_turn_zero_save(&scenario, "clean-match", 2);
    let mut tampered_save = save_bytes;
    let last_index = tampered_save.len() - 1;
    tampered_save[last_index] ^= 0xFF;
    let tampered_error = MatchSession::from_save_bytes(scenario.clone(), &tampered_save)
        .expect_err("flipped body byte must fail body_sha256");
    assert_eq!(
        tampered_error.code,
        MatchProtocolErrorCode::HashChainCorrupted
    );

    let mut live_session = MatchSession::new(scenario, "clean-live", 3).expect("new session");
    let dispatch_error = live_session
        .record_staff_dispatch(make_dispatch(
            1,
            1,
            1,
            "allies",
            "uk",
            "uk_high_command",
            "stage_strategic",
            &format!("Authorization: Bearer {canary}"),
        ))
        .expect_err("auth header in dispatch summary must fail");
    assert_eq!(
        dispatch_error.code,
        MatchProtocolErrorCode::CredentialRejected
    );
    assert!(!dispatch_error.message.contains(canary));
    assert!(!dispatch_error.to_string().contains(canary));
}
