//! White-box unit tests verifying internal error mappers, checked length/size ceilings,
//! `u32::MAX` turn sequence overflow guards, stale `combat_support` save rejection, unsealed
//! dispatch rejection in `ReplaySession::from_completed_session`, and internal `SaveBody` wire
//! schema enforcement (`G-2`, `G-5`, `G-6`, `G-7`, `INV-4`, `INV-5`).

use std::collections::BTreeSet;
use std::io::Read;

use flate2::read::DeflateDecoder;
use fog_of_war::{FowError, FowErrorCode};
use sim_core::{
    CampaignAction, CombatSupportInput, HexId, PlayableSide, StaticScenario, TurnAction, WorldState,
};
use turn_engine::{TurnEngineError, TurnEngineErrorCode};

use crate::error::{
    encode_checked_u32_length, map_replay_snapshot_error, map_turn_engine_error,
    validate_save_frame_sizes,
};
use crate::unit_tests::fixtures::{
    mid_turn_victory_scenario, minimal_two_power_bundle, sample_uk_dispatch, slug,
    turn_zero_victory_scenario,
};
use crate::wire::{RetainedCheckpoint, SaveBody, UnverifiedMemoryEnvelope};
use crate::{
    MAX_SAVE_BODY_UNCOMPRESSED_BYTES, MAX_SAVE_HEADER_BYTES, MatchProtocolErrorCode, MatchSession,
    ReplaySession,
};

/// Verifies `map_turn_engine_error` maps `SessionPoisoned`, `Fow(StageViolation)`, and all other
/// `TurnEngineErrorCode` variants to exact `MatchProtocolErrorCode` values (`G-7`).
#[test]
fn map_turn_engine_error_preserves_poison_boundary_and_engine_codes() {
    let cases = [
        (
            "session_poisoned",
            TurnEngineError {
                code: TurnEngineErrorCode::SessionPoisoned,
                message: "poisoned",
            },
            MatchProtocolErrorCode::SessionPoisoned,
        ),
        (
            "stage_violation",
            TurnEngineError {
                code: TurnEngineErrorCode::Fow(FowErrorCode::StageViolation),
                message: "stage violation",
            },
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "sim_core_error",
            TurnEngineError {
                code: TurnEngineErrorCode::SimCoreError,
                message: "sim core error",
            },
            MatchProtocolErrorCode::EngineError,
        ),
        (
            "other_fow_error",
            TurnEngineError {
                code: TurnEngineErrorCode::Fow(FowErrorCode::SimCoreError),
                message: "other fow error",
            },
            MatchProtocolErrorCode::EngineError,
        ),
    ];

    for (case_label, turn_error, expected_code) in cases {
        let mapped = map_turn_engine_error(turn_error);
        assert_eq!(mapped.code, expected_code, "{case_label}");
    }
}

/// Verifies `map_replay_snapshot_error` maps `IntegerOverflow`, `ScenarioMismatch`, and other
/// `FowError` codes per `design.md` §2.2.6 (`G-6`, `G-7`).
#[test]
fn map_replay_snapshot_error_preserves_overflow_scenario_and_engine_codes() {
    let cases = [
        (
            "integer_overflow",
            FowError {
                code: FowErrorCode::IntegerOverflow,
                message: "overflow",
            },
            MatchProtocolErrorCode::IntegerOverflow,
        ),
        (
            "scenario_mismatch",
            FowError {
                code: FowErrorCode::ScenarioMismatch,
                message: "mismatch",
            },
            MatchProtocolErrorCode::ScenarioMismatch,
        ),
        (
            "other_sim_core",
            FowError {
                code: FowErrorCode::SimCoreError,
                message: "sim error",
            },
            MatchProtocolErrorCode::EngineError,
        ),
        (
            "other_unknown_side",
            FowError {
                code: FowErrorCode::UnknownSide,
                message: "unknown side",
            },
            MatchProtocolErrorCode::EngineError,
        ),
    ];

    for (case_label, fow_error, expected_code) in cases {
        let mapped = map_replay_snapshot_error(fow_error);
        assert_eq!(mapped.code, expected_code, "{case_label}");
    }
}

/// Verifies checked big-endian `u32` length encoding succeeds up to `u32::MAX` and maps overflow
/// to `IntegerOverflow` on 64-bit targets (`INV-1`, `§2.2.4`).
#[test]
fn encode_checked_u32_length_encodes_big_endian_and_rejects_overflow() {
    assert_eq!(
        encode_checked_u32_length(0).expect("zero length"),
        [0, 0, 0, 0]
    );
    assert_eq!(
        encode_checked_u32_length(0x0102_0304).expect("mid length"),
        [0x01, 0x02, 0x03, 0x04]
    );

    #[cfg(target_pointer_width = "64")]
    {
        let overflow_length = (u32::MAX as usize) + 1;
        let error =
            encode_checked_u32_length(overflow_length).expect_err("must reject > u32::MAX length");
        assert_eq!(error.code, MatchProtocolErrorCode::IntegerOverflow);
    }
}

/// Verifies outbound `SaveHeader` and uncompressed `SaveBody` byte-ceiling checks reject values
/// above `MAX_SAVE_HEADER_BYTES` and `MAX_SAVE_BODY_UNCOMPRESSED_BYTES` with `InvalidFormat`
/// (`G-2`, `§2.2.2`).
#[test]
fn validate_save_frame_sizes_enforces_header_and_body_caps() {
    assert!(
        validate_save_frame_sizes(MAX_SAVE_HEADER_BYTES, MAX_SAVE_BODY_UNCOMPRESSED_BYTES).is_ok()
    );
    assert_eq!(
        validate_save_frame_sizes(MAX_SAVE_HEADER_BYTES + 1, 2)
            .expect_err("oversized header")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );
    assert_eq!(
        validate_save_frame_sizes(2, MAX_SAVE_BODY_UNCOMPRESSED_BYTES + 1)
            .expect_err("oversized body")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );
}

/// Verifies `record_staff_dispatch` maps `current_turn_seq.checked_add(1)` overflow at `u32::MAX`
/// to `IntegerOverflow` (`G-5`, `§2.2.5`).
#[test]
fn record_staff_dispatch_at_u32_max_returns_integer_overflow() {
    let scenario =
        StaticScenario::from_bundle(minimal_two_power_bundle()).expect("minimal scenario");
    let mut session = MatchSession::new(scenario, "overflow-dispatch", 11).expect("new session");
    session.set_current_turn_seq_for_test(u32::MAX);

    let error = session
        .record_staff_dispatch(sample_uk_dispatch(1, 1))
        .expect_err("open-turn u32::MAX checked_add(1) must overflow");
    assert_eq!(error.code, MatchProtocolErrorCode::IntegerOverflow);
}

/// Verifies `end_turn` maps `current_turn_seq.checked_add(1)` overflow at `u32::MAX` to
/// `IntegerOverflow` without mutating session state (`G-5`, `§2.2.5`).
#[test]
fn end_turn_at_u32_max_returns_integer_overflow() {
    let scenario =
        StaticScenario::from_bundle(minimal_two_power_bundle()).expect("minimal scenario");
    let mut session = MatchSession::new(scenario, "overflow-end-turn", 12).expect("new session");
    let hash_before = session.state_hash();
    session.set_current_turn_seq_for_test(u32::MAX);

    let error = session
        .end_turn("key-overflow-1")
        .expect_err("end_turn at u32::MAX must overflow");
    assert_eq!(error.code, MatchProtocolErrorCode::IntegerOverflow);
    assert_eq!(session.state_hash(), hash_before);
}

/// Verifies `seal_terminal_turn` maps `current_turn_seq.checked_add(1)` overflow at `u32::MAX`
/// to `IntegerOverflow` (`G-5`, `§2.2.5`).
#[test]
fn seal_terminal_turn_at_u32_max_returns_integer_overflow() {
    let scenario = mid_turn_victory_scenario();
    let mut session = MatchSession::new(scenario, "overflow-terminal", 13).expect("new session");
    let _ = session
        .apply_action(&TurnAction::Campaign {
            action: CampaignAction::RespondDecision {
                event_id: slug("ev_mid_turn_win"),
                option_id: slug("opt_victory"),
            },
        })
        .expect("mid-turn victory decision");
    session.set_current_turn_seq_for_test(u32::MAX);

    let error = session
        .seal_terminal_turn("key-overflow-terminal")
        .expect_err("seal_terminal_turn at u32::MAX must overflow");
    assert_eq!(error.code, MatchProtocolErrorCode::IntegerOverflow);
}

/// Verifies `MatchSession::to_save_bytes` rejects stale transient `combat_support.is_some()` on
/// the live world with `InvalidBoundary` (`G-2`, `INV-5`, `§2.2.5`).
#[test]
fn to_save_bytes_rejects_stale_combat_support_with_invalid_boundary() {
    let scenario =
        StaticScenario::from_bundle(minimal_two_power_bundle()).expect("minimal scenario");
    let mut session =
        MatchSession::new(scenario.clone(), "stale-combat-support", 15).expect("new session");

    let mut dynamic_state = WorldState::from_static_scenario(scenario.clone(), 15)
        .expect("seed world")
        .to_dynamic_state();
    dynamic_state.turn_meta.combat_support = Some(CombatSupportInput {
        target_hex: HexId(0),
        attacker_side: PlayableSide::Allies,
        cas_attack_bonus_bps: 500,
        cas_defense_penalty_bps: 0,
        shore_bombardment_attack_bonus_bps: 0,
        shore_bombardment_defense_penalty_bps: 0,
        supporting_air_wings: BTreeSet::new(),
        supporting_task_forces: BTreeSet::new(),
    });
    let world_with_support =
        WorldState::from_checkpoint(scenario, dynamic_state).expect("checkpoint with support");
    session.replace_engine_world_for_test(world_with_support);

    let error = session
        .to_save_bytes()
        .expect_err("stale combat_support must fail to_save_bytes");
    assert_eq!(error.code, MatchProtocolErrorCode::InvalidBoundary);
}

/// Verifies `ReplaySession::from_completed_session` rejects a sealed victorious session carrying
/// an unsealed dispatch (`turn_seq > current_turn_seq`) with `InvalidBoundary` (`G-6`, `§2.2.6`).
#[test]
fn from_completed_session_rejects_unsealed_dispatch_with_invalid_boundary() {
    let scenario = turn_zero_victory_scenario();
    let mut session = MatchSession::new(scenario, "unsealed-replay-dispatch", 16)
        .expect("turn-zero victory session");
    session.push_dispatch_unchecked_for_test(sample_uk_dispatch(1, 1));

    let error = ReplaySession::from_completed_session(&session, crate::DEFAULT_REPLAY_CACHE_BYTES)
        .expect_err("unsealed dispatch on completed session must fail");
    assert_eq!(error.code, MatchProtocolErrorCode::InvalidBoundary);
}

/// Verifies internal `SaveBody`, `RetainedCheckpoint`, and `UnverifiedMemoryEnvelope` wire types
/// match encoded `to_save_bytes()` DEFLATE payloads and enforce `deny_unknown_fields` (`G-2`,
/// `INV-4`).
#[test]
fn internal_save_body_wire_structs_match_encoded_payload_and_deny_unknown_fields() {
    let scenario =
        StaticScenario::from_bundle(minimal_two_power_bundle()).expect("minimal scenario");
    let session = MatchSession::new(scenario, "internal-wire-check", 17).expect("new session");
    let save_bytes = session.to_save_bytes().expect("encode save container");

    let header_len =
        u32::from_le_bytes([save_bytes[5], save_bytes[6], save_bytes[7], save_bytes[8]]) as usize;
    let compressed_body = &save_bytes[(9 + header_len)..];
    let mut body_json = Vec::new();
    DeflateDecoder::new(compressed_body)
        .read_to_end(&mut body_json)
        .expect("decompress SaveBody");

    let decoded_body: SaveBody =
        serde_json::from_slice(&body_json).expect("decode crate-internal SaveBody");
    assert_eq!(decoded_body.checkpoints.len(), 1);
    let checkpoint: &RetainedCheckpoint = &decoded_body.checkpoints[0];
    assert_eq!(checkpoint.turn_seq, 0);

    assert!(
        serde_json::from_str::<UnverifiedMemoryEnvelope>(
            r#"{"memory_schema_version":"1.0","side_id":"allies","major_power_id":"uk","turn_updated":1,"bank_kind":"intel","payload_utf8":"{}","payload_digest":"0000000000000000000000000000000000000000000000000000000000000000","extra":1}"#
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<SaveBody>(
            r#"{"turn_records":[],"checkpoints":[],"staff_dispatches":[],"memory_envelopes":[],"extra":1}"#
        )
        .is_err()
    );
}
