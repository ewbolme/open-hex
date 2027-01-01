//! Contract tests for [`ProtocolReplayStep`] JSON round-tripping and lossless
//! `turn_engine::ReplayStep` conversions, plus closed 17-variant [`MatchProtocolErrorCode`]
//! `SCREAMING_SNAKE_CASE` serialization and non-reflecting static error templates (`G-4`, `G-5`,
//! `G-7`, `INV-3`).

mod common;

use common::{major_nation, make_dispatch, safe_i64, sandbox_bundle, slug};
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
        assert_eq!(converted_to_wire, expected_wire_step, "{case_label}");
        let converted_to_engine: ReplayStep = converted_to_wire.into();
        assert_eq!(converted_to_engine, engine_step, "{case_label}");
    }
}

/// Verifies all 17 `MatchProtocolErrorCode` variants serialize in `SCREAMING_SNAKE_CASE` and that
/// a real `MatchProtocolError` returned by `inspect_save_header` encodes its expected wire code
/// (`G-7`).
#[test]
fn error_codes_serialize_screaming_snake_case() {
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

    let returned_error =
        MatchSession::inspect_save_header(&[]).expect_err("empty save slice must fail");
    let serialized_error = serde_json::to_value(&returned_error).expect("serialize error");
    assert_eq!(serialized_error["code"], "INVALID_FORMAT");
}

/// Verifies errors emitted across untrusted `match_id`, `PBEM` JSON, and dispatch inputs never
/// reflect caller canary tokens in `message` or `Display` (`G-7`, `INV-3`).
#[test]
fn error_messages_never_reflect_untrusted_canary_tokens() {
    let canary = "CANARY_SECRET_TOKEN_98765";
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut live_session =
        MatchSession::new(scenario.clone(), "clean-live", 3).expect("new session");

    let cases = [
        (
            "bad_match_id",
            MatchSession::new(scenario.clone(), format!("bad match {canary}"), 1)
                .expect_err("space in match_id must fail"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "secret_match_id",
            MatchSession::new(scenario, format!("sk-{canary}"), 1)
                .expect_err("secret prefix in match_id must fail"),
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "forbidden_pbem_key",
            MatchSession::decode_turn_bundle_json(&format!("{{\"apiKey\":\"{canary}\"}}"))
                .expect_err("forbidden key in PBEM JSON must fail"),
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "dispatch_auth_header",
            live_session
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
                .expect_err("auth header in dispatch summary must fail"),
            MatchProtocolErrorCode::CredentialRejected,
        ),
    ];

    for (case_label, error, expected_code) in cases {
        assert_eq!(error.code, expected_code, "{case_label}");
        assert!(!error.message.contains(canary), "{case_label}: message");
        assert!(!error.to_string().contains(canary), "{case_label}: display");
    }
}
