//! Contract tests for `SaveContainer` validation steps 2–3 and 7–11: exact-match version matrix,
//! streaming raw-JSON duplicate-key precedence, strict `deny_unknown_fields`, Step 8 unverified
//! memory mirror preserving Step 9 `ScenarioMismatch`, Step 9 header-vs-body cross-checks, Step 10
//! Turn-0 genesis anchor and checkpoint invariants, and Step 11 structural/cryptographic
//! validation without `O(T)` `replay_steps` (`G-2`, `G-4`, `INV-1`, `INV-4`, `INV-5`).

mod common;

use std::collections::BTreeSet;

use common::{
    alternate_sandbox_bundle, build_synthetic_multi_turn_save, build_synthetic_turn_zero_save,
    compute_expected_turn_chain_hash, make_raw_memory_envelope_json, mid_turn_victory_action,
    mid_turn_victory_bundle, pack_raw_save_frame, repack_save_container, sandbox_bundle,
    sha256_digest_hex, slug,
};
use match_protocol::{
    MatchProtocolErrorCode, MatchSession, ProtocolReplayStep, SAVE_CONTAINER_MAGIC,
    SAVE_FORMAT_VERSION,
};
use serde_json::{Value, json};
use sim_core::{
    CombatSupportInput, DigestHex, GroundAction, HexCoord, HexId, MemoryBankKind, PlayableSide,
    StaticScenario, TurnAction, WorldDynamicState, WorldState, WorldStateHash,
};

/// Verifies the exact v1 version matrix and raw-JSON streaming precedence across `SaveHeader`
/// (duplicate-key shadowing without last-key-wins, malformed UTF-8/JSON fallthrough, future
/// version + unknown field -> `IncompatibleVersion`, forbidden key + future version ->
/// `CredentialRejected`) (`G-4`, `INV-4`).
#[test]
fn save_header_version_matrix_and_streaming_precedence_enforce_exact_error_order() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, body_json, _) = build_synthetic_turn_zero_save(&scenario, "ver-matrix", 710);

    type HeaderMutation = fn(&mut Value);
    let version_cases: [(&str, HeaderMutation, MatchProtocolErrorCode); 6] = [
        (
            "wrong_schema_version",
            |header| header["schema_version"] = json!("2.0"),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "wrong_protocol_version",
            |header| header["protocol_version"] = json!("1.1"),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "wrong_ruleset_version",
            |header| header["ruleset_version"] = json!("0.9"),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "wrong_canonical_hash_version",
            |header| header["canonical_hash_version"] = json!("2.0"),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "missing_memory_schema_version_when_memories_present",
            |header| {
                header["memory_envelope_count"] = json!(1);
                header["memory_schema_version"] = Value::Null;
            },
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "wrong_memory_schema_version_when_memories_present",
            |header| {
                header["memory_envelope_count"] = json!(1);
                header["memory_schema_version"] = json!("2.0");
            },
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
    ];

    for (case_label, mutate, expected_code) in version_cases {
        let mut header_json = base_header.clone();
        mutate(&mut header_json);
        let framed = repack_save_container(&mut header_json, &body_json, false);
        let error = MatchSession::inspect_save_header(&framed)
            .expect_err("version mismatch must fail Step 3");
        assert_eq!(error.code, expected_code, "{case_label}");
    }

    // Future version paired with unknown field must return IncompatibleVersion (Step 3 < Step 4).
    let mut future_with_unknown = base_header.clone();
    future_with_unknown["protocol_version"] = json!("2.0");
    future_with_unknown["future_extension_flag"] = json!(true);
    let framed_future = repack_save_container(&mut future_with_unknown, &body_json, false);
    assert_eq!(
        MatchSession::inspect_save_header(&framed_future)
            .expect_err("future version with unknown field")
            .code,
        MatchProtocolErrorCode::IncompatibleVersion
    );

    // Forbidden key paired with future version must return CredentialRejected (Step 2 < Step 3).
    let mut forbidden_and_future = base_header.clone();
    forbidden_and_future["protocol_version"] = json!("2.0");
    forbidden_and_future["apiKey"] = json!("redacted");
    let framed_forbidden = repack_save_container(&mut forbidden_and_future, &body_json, false);
    assert_eq!(
        MatchSession::inspect_save_header(&framed_forbidden)
            .expect_err("forbidden key with future version")
            .code,
        MatchProtocolErrorCode::CredentialRejected
    );

    // Duplicate JSON key shadowing: first protocol_version is "2.0", second is "1.0".
    let valid_header_text = serde_json::to_string(&base_header).expect("valid header string");
    let shadowed_header = valid_header_text.replacen(
        r#""protocol_version":"1.0""#,
        r#""protocol_version":"2.0","protocol_version":"1.0""#,
        1,
    );
    let shadowed_frame = pack_raw_save_frame(
        SAVE_CONTAINER_MAGIC,
        SAVE_FORMAT_VERSION,
        shadowed_header.as_bytes(),
        b"",
    );
    assert_eq!(
        MatchSession::inspect_save_header(&shadowed_frame)
            .expect_err("duplicate protocol_version key must not be shadowed")
            .code,
        MatchProtocolErrorCode::IncompatibleVersion
    );

    // Malformed UTF-8 and malformed JSON fall through raw scanners to SerializationError.
    let invalid_utf8_frame = pack_raw_save_frame(
        SAVE_CONTAINER_MAGIC,
        SAVE_FORMAT_VERSION,
        &[0xFF, 0xFE],
        b"",
    );
    assert_eq!(
        MatchSession::inspect_save_header(&invalid_utf8_frame)
            .expect_err("invalid UTF-8 header must fall through to SerializationError")
            .code,
        MatchProtocolErrorCode::SerializationError
    );
    let truncated_json_frame = pack_raw_save_frame(
        SAVE_CONTAINER_MAGIC,
        SAVE_FORMAT_VERSION,
        b"{\"protocol_version\":",
        b"",
    );
    assert_eq!(
        MatchSession::inspect_save_header(&truncated_json_frame)
            .expect_err("malformed JSON header must fall through to SerializationError")
            .code,
        MatchProtocolErrorCode::SerializationError
    );
}

/// Verifies strict `#[serde(deny_unknown_fields)]` rejects benign unknown keys across every wire
/// struct (`SaveHeader`, `SaveBody`, `CommittedTurnRecord`, `RetainedCheckpoint`,
/// `StaffDispatchRecord`, `DispatchProvenance`, `UnverifiedMemoryEnvelope`, `ProtocolReplayStep`)
/// with `SerializationError` (`G-4`, `INV-4`).
#[test]
fn unknown_benign_fields_rejected_across_every_save_wire_struct() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "unknown-fields",
        711,
        &[("turn-1-key", vec![ProtocolReplayStep::EndTurn {}])],
    );

    type SavePairMutation = fn(&mut Value, &mut Value);
    let cases: [(&str, SavePairMutation); 7] = [
        ("save_header", |header, _| header["benign_extra"] = json!(1)),
        ("save_body", |_, body| body["benign_extra"] = json!(1)),
        ("committed_turn_record", |_, body| {
            body["turn_records"][0]["benign_extra"] = json!(1)
        }),
        ("protocol_replay_step", |_, body| {
            body["turn_records"][0]["steps"][0]["benign_extra"] = json!(1)
        }),
        ("retained_checkpoint", |_, body| {
            body["checkpoints"][0]["benign_extra"] = json!(1)
        }),
        ("staff_dispatch_and_provenance", |header, body| {
            header["retained_dispatch_count"] = json!(1);
            body["staff_dispatches"] = json!([{
                "sequence": 1,
                "turn_seq": 1,
                "campaign_turn": 1,
                "side_id": "allies",
                "major_power_id": "uk",
                "role_id": "uk_high_command",
                "stage_id": "stage_strategic",
                "summary_text": "Hold",
                "provenance": {
                    "provider_id": "local",
                    "model_id": "v1",
                    "prompt_static_hash": "11".repeat(32),
                    "schema_hash": "22".repeat(32),
                    "input_tokens": 1,
                    "output_tokens": 1,
                    "cached_input_tokens": 0,
                    "attempts": 1,
                    "fallback_used": false,
                    "fallback_cause": null,
                    "benign_extra": true
                }
            }]);
        }),
        ("unverified_memory_envelope", |header, body| {
            header["memory_envelope_count"] = json!(1);
            header["memory_schema_version"] = json!("1.0");
            let mut raw_memory = make_raw_memory_envelope_json(
                "1.0",
                "allies",
                "uk",
                1,
                MemoryBankKind::Intel,
                "{}",
                sha256_digest_hex(b"{}"),
            );
            raw_memory["benign_extra"] = json!(1);
            body["memory_envelopes"] = json!([raw_memory]);
        }),
    ];

    for (case_label, mutate) in cases {
        let mut header_json = base_header.clone();
        let mut body_json = base_body.clone();
        mutate(&mut header_json, &mut body_json);
        let framed = repack_save_container(&mut header_json, &body_json, true);
        let error = MatchSession::from_save_bytes(scenario.clone(), &framed)
            .expect_err("unknown benign field must fail strict deserialization");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::SerializationError,
            "{case_label}"
        );
    }
}

/// Verifies Step 8 parses `SaveBody::memory_envelopes` via the unverified mirror so Step 9
/// returns `ScenarioMismatch` even when a persisted `MemoryEnvelope` has a corrupted digest
/// (`G-2`, `INV-4`, `§2.4`).
#[test]
fn step_8_unverified_memory_mirror_preserves_step_9_scenario_mismatch_precedence() {
    let source_scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("source scenario");
    let other_scenario =
        StaticScenario::from_bundle(alternate_sandbox_bundle()).expect("alternate scenario");

    let (mut header_json, mut body_json, _) =
        build_synthetic_turn_zero_save(&source_scenario, "step8-mirror", 712);
    header_json["memory_envelope_count"] = json!(1);
    header_json["memory_schema_version"] = json!("1.0");
    body_json["memory_envelopes"] = json!([make_raw_memory_envelope_json(
        "1.0",
        "allies",
        "uk",
        1,
        MemoryBankKind::Intel,
        r#"{"sector":"west"}"#,
        DigestHex([0xFF; 32]),
    )]);
    let framed = repack_save_container(&mut header_json, &body_json, true);

    let error = MatchSession::from_save_bytes(other_scenario, &framed)
        .expect_err("wrong scenario with corrupted memory digest must report ScenarioMismatch");
    assert_eq!(error.code, MatchProtocolErrorCode::ScenarioMismatch);
}

/// Verifies Step 9 rejects every `SaveHeader`-vs-`SaveBody` cross-check mismatch with
/// `InvalidFormat` (and wrong bundle hash with `ScenarioMismatch`) (`G-2`, `INV-4`).
#[test]
fn save_container_step_9_enforces_all_header_vs_body_cross_checks() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "step9-checks",
        713,
        &[("turn-1-key", vec![ProtocolReplayStep::EndTurn {}])],
    );

    type SavePairMutation = fn(&mut Value, &mut Value);
    let cases: [(&str, SavePairMutation, MatchProtocolErrorCode); 9] = [
        (
            "wrong_scenario_bundle_hash",
            |header, _| header["scenario_bundle_hash"] = json!("9".repeat(64)),
            MatchProtocolErrorCode::ScenarioMismatch,
        ),
        (
            "turn_records_len_mismatch",
            |_, body| body["turn_records"].as_array_mut().expect("arr").clear(),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "header_idempotency_key_mismatch",
            |header, _| header["idempotency_key"] = json!("different-key"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "checkpoints_len_mismatch",
            |header, _| header["retained_checkpoint_count"] = json!(3),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "checkpoints_not_strictly_ascending",
            |_, body| {
                let first = body["checkpoints"][0].clone();
                body["checkpoints"][1] = first;
            },
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "checkpoints_missing_turn_zero",
            |_, body| body["checkpoints"][0]["turn_seq"] = json!(1),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "staff_dispatches_len_mismatch",
            |header, _| header["retained_dispatch_count"] = json!(1),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "latest_state_hash_mismatch_final_checkpoint",
            |header, _| header["latest_state_hash"] = json!("1".repeat(64)),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "latest_chain_hash_mismatch_last_record",
            |header, _| header["latest_chain_hash"] = json!("2".repeat(64)),
            MatchProtocolErrorCode::InvalidFormat,
        ),
    ];

    for (case_label, mutate, expected_code) in cases {
        let mut header_json = base_header.clone();
        let mut body_json = base_body.clone();
        mutate(&mut header_json, &mut body_json);
        let framed = repack_save_container(&mut header_json, &body_json, true);
        let error = MatchSession::from_save_bytes(scenario.clone(), &framed)
            .expect_err("Step 9 mismatch must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
    }
}

/// Verifies Step 10 enforces Turn-0 genesis anchor, `WorldState::from_checkpoint` verification,
/// bidirectional `header.victor` vs `latest_checkpoint_world.turn_meta().victor` matching (including
/// forged `header.victor = Some(...)` omitting trailing `EndTurn`), and interior-checkpoint
/// invariants (`combat_support.is_none()`, interior `victor.is_none()`, `!active_power.capitulated`,
/// non-decreasing `campaign_turn` and `action_seq`) (`G-2`, `INV-1`, `INV-5`).
#[test]
fn save_container_step_10_validates_genesis_anchor_victor_and_checkpoint_invariants() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "step10-checks",
        714,
        &[
            ("turn-1-key", vec![ProtocolReplayStep::EndTurn {}]),
            ("turn-2-key", vec![ProtocolReplayStep::EndTurn {}]),
        ],
    );

    // 1. Forged Turn-0 genesis anchor (header.initial_state_hash disagrees with fresh TurnEngine).
    let (mut forged_genesis_header, mut forged_genesis_body, _) =
        build_synthetic_turn_zero_save(&scenario, "forged-genesis", 714);
    let fake_hash = "ab".repeat(32);
    forged_genesis_header["initial_state_hash"] = json!(fake_hash);
    forged_genesis_header["latest_state_hash"] = json!(fake_hash);
    forged_genesis_body["checkpoints"][0]["state_hash"] = json!(fake_hash);
    let forged_genesis_frame =
        repack_save_container(&mut forged_genesis_header, &forged_genesis_body, true);
    assert_eq!(
        MatchSession::from_save_bytes(scenario.clone(), &forged_genesis_frame)
            .expect_err("forged Turn-0 genesis hash must fail")
            .code,
        MatchProtocolErrorCode::StateHashMismatch
    );

    // 2. Forged header.victor = Some("allies") with non-terminal latest checkpoint AND omitted
    // trailing EndTurn on final record must fail at Step 10 with InvalidFormat.
    let mut forged_victor_header = base_header.clone();
    let mut forged_victor_body = base_body.clone();
    forged_victor_header["victor"] = json!("allies");
    forged_victor_body["turn_records"][1]["steps"] = json!([{"kind": "begin_stage2"}]);
    let forged_victor_frame =
        repack_save_container(&mut forged_victor_header, &forged_victor_body, true);
    assert_eq!(
        MatchSession::from_save_bytes(scenario.clone(), &forged_victor_frame)
            .expect_err("forged header.victor mismatch must fail Step 10")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );

    // 3. Reverse direction: terminal checkpoint with header.victor = null must fail InvalidFormat.
    let victory_scenario =
        StaticScenario::from_bundle(mid_turn_victory_bundle()).expect("victory scenario");
    let (mut missing_victor_header, missing_victor_body, _) = build_synthetic_multi_turn_save(
        &victory_scenario,
        "missing-victor",
        714,
        &[(
            "turn-1-win",
            vec![ProtocolReplayStep::ApplyAction {
                action: mid_turn_victory_action(),
            }],
        )],
    );
    missing_victor_header["victor"] = Value::Null;
    let missing_victor_frame =
        repack_save_container(&mut missing_victor_header, &missing_victor_body, true);
    assert_eq!(
        MatchSession::from_save_bytes(victory_scenario, &missing_victor_frame)
            .expect_err("missing header.victor on victorious checkpoint must fail Step 10")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );

    // 4. Table-driven Step 10 checkpoint boundary invariants (recomputing hashes so Step 10
    // reaches the exact boundary check cleanly).
    let mutate_checkpoint_at =
        |body: &mut Value,
         header: &mut Value,
         checkpoint_index: usize,
         edit: &dyn Fn(&mut WorldDynamicState)| {
            let mut dynamic: WorldDynamicState = serde_json::from_value(
                body["checkpoints"][checkpoint_index]["dynamic_state"].clone(),
            )
            .expect("decode checkpoint dynamic state");
            edit(&mut dynamic);
            let restored = WorldState::from_checkpoint(scenario.clone(), dynamic.clone())
                .expect("mutated checkpoint must still pass WorldState::from_checkpoint");
            let updated_hash = restored.compute_hash();
            body["checkpoints"][checkpoint_index]["state_hash"] = json!(updated_hash);
            body["checkpoints"][checkpoint_index]["dynamic_state"] =
                serde_json::to_value(&dynamic).expect("encode dynamic state");
            if checkpoint_index >= 1 {
                body["turn_records"][checkpoint_index - 1]["post_state_hash"] = json!(updated_hash);
            }
            if checkpoint_index == 2 {
                header["latest_state_hash"] = json!(updated_hash);
            }
        };

    type DynamicMutation = fn(&mut WorldDynamicState);
    let boundary_cases: [(&str, usize, DynamicMutation); 5] = [
        ("stale_combat_support_on_checkpoint", 2, |dynamic| {
            dynamic.turn_meta.combat_support = Some(CombatSupportInput {
                target_hex: HexId(0),
                attacker_side: PlayableSide::Allies,
                cas_attack_bonus_bps: 200,
                cas_defense_penalty_bps: 0,
                shore_bombardment_attack_bonus_bps: 0,
                shore_bombardment_defense_penalty_bps: 0,
                supporting_air_wings: BTreeSet::new(),
                supporting_task_forces: BTreeSet::new(),
            });
        }),
        ("victor_some_on_interior_checkpoint", 1, |dynamic| {
            dynamic.turn_meta.victor = Some(PlayableSide::Allies)
        }),
        ("capitulated_active_power_while_victor_none", 2, |dynamic| {
            let active_power_key = dynamic.turn_meta.active_power.as_str().to_owned();
            dynamic
                .diplomacy_weather
                .major_powers
                .get_mut(active_power_key.as_str())
                .expect("active power")
                .capitulated = true;
        }),
        (
            "decreasing_campaign_turn_across_checkpoints",
            1,
            |dynamic| dynamic.turn_meta.turn = 5,
        ),
        ("decreasing_action_seq_across_checkpoints", 1, |dynamic| {
            dynamic.turn_meta.action_seq = 9
        }),
    ];

    for (case_label, checkpoint_index, edit) in boundary_cases {
        let mut header_json = base_header.clone();
        let mut body_json = base_body.clone();
        mutate_checkpoint_at(&mut body_json, &mut header_json, checkpoint_index, &edit);
        let framed = repack_save_container(&mut header_json, &body_json, true);
        let error = MatchSession::from_save_bytes(scenario.clone(), &framed)
            .expect_err("Step 10 checkpoint boundary invariant must fail");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::InvalidBoundary,
            "{case_label}"
        );
    }
}

/// Verifies Step 11 validates structural/cryptographic `turn_records` invariants without running
/// `O(T)` `replay_steps` (so an unplayable action with valid hashes loads cleanly), and rejects
/// invalid steps, metadata mismatches, bad historical `idempotency_key`s, and hash-chain breaks
/// (`G-2`, `G-4`, `INV-1`, `INV-3`, `INV-4`).
#[test]
fn save_container_step_11_validates_records_without_replay_and_rejects_corrupt_history() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "step11-checks",
        715,
        &[
            ("turn-1-key", vec![ProtocolReplayStep::EndTurn {}]),
            ("turn-2-key", vec![ProtocolReplayStep::EndTurn {}]),
        ],
    );

    // Proof that Step 11 does NOT run O(T) replay_steps: inject an illegal move step into Turn 1
    // while recomputing Turn 1 and Turn 2 chain_hash so hashes remain cryptographically valid.
    let mut non_replayed_header = base_header.clone();
    let mut non_replayed_body = base_body.clone();
    let unplayable_steps = vec![
        ProtocolReplayStep::ApplyAction {
            action: TurnAction::Ground {
                action: GroundAction::MoveUnit {
                    unit_id: slug("uk_infantry_1"),
                    path: vec![HexCoord::new(11, 5)],
                },
            },
        },
        ProtocolReplayStep::EndTurn {},
    ];
    let recompute_chain = |header: &mut Value, body: &mut Value| {
        let mut prev_chain = DigestHex::from_hex(
            body["turn_records"][0]["prev_chain_hash"]
                .as_str()
                .expect("genesis chain"),
        )
        .expect("hex");
        for index in 0..2 {
            let record = &mut body["turn_records"][index];
            record["prev_chain_hash"] = json!(prev_chain);
            let turn_seq = record["turn_seq"].as_u64().expect("turn_seq") as u32;
            let campaign_turn = record["campaign_turn"].as_u64().expect("campaign_turn") as u32;
            let active_side: PlayableSide =
                serde_json::from_value(record["active_side"].clone()).expect("active_side");
            let active_power = slug(record["active_power"].as_str().expect("active_power"));
            let idempotency_key = record["idempotency_key"]
                .as_str()
                .expect("idempotency_key")
                .to_owned();
            let prev_state =
                WorldStateHash::from_hex(record["prev_state_hash"].as_str().expect("prev_state"))
                    .expect("hex");
            let post_state =
                WorldStateHash::from_hex(record["post_state_hash"].as_str().expect("post_state"))
                    .expect("hex");
            let steps: Vec<ProtocolReplayStep> =
                serde_json::from_value(record["steps"].clone()).expect("steps");
            let next_chain = compute_expected_turn_chain_hash(
                prev_chain,
                turn_seq,
                campaign_turn,
                active_side,
                &active_power,
                &idempotency_key,
                prev_state,
                post_state,
                &steps,
            );
            record["chain_hash"] = json!(next_chain);
            prev_chain = next_chain;
        }
        header["latest_chain_hash"] = json!(prev_chain);
    };

    non_replayed_body["turn_records"][0]["steps"] =
        serde_json::to_value(&unplayable_steps).expect("encode steps");
    recompute_chain(&mut non_replayed_header, &mut non_replayed_body);
    let non_replayed_frame =
        repack_save_container(&mut non_replayed_header, &non_replayed_body, true);
    let loaded_without_replay =
        MatchSession::from_save_bytes(scenario.clone(), &non_replayed_frame)
            .expect("Step 11 must NOT execute O(T) replay_steps on load");
    assert_eq!(loaded_without_replay.current_turn_seq(), 2);

    // Table-driven Step 11 rejections across structural, historical key, and chain checks.
    type SavePairMutation = fn(&mut Value, &mut Value);
    let cases: [(&str, SavePairMutation, bool, MatchProtocolErrorCode); 11] = [
        (
            "empty_steps",
            |_, body| body["turn_records"][0]["steps"] = json!([]),
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "interior_end_turn",
            |_, body| {
                body["turn_records"][0]["steps"] =
                    json!([{"kind": "end_turn"}, {"kind": "end_turn"}]);
            },
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "missing_trailing_end_turn_on_interior_record",
            |_, body| body["turn_records"][0]["steps"] = json!([{"kind": "begin_stage2"}]),
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "missing_trailing_end_turn_on_non_terminal_final_record",
            |_, body| body["turn_records"][1]["steps"] = json!([{"kind": "begin_stage2"}]),
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "campaign_turn_zero",
            |_, body| body["turn_records"][0]["campaign_turn"] = json!(0),
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "active_power_side_mismatch",
            |_, body| body["turn_records"][0]["active_side"] = json!("axis"),
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "checkpoint_pre_turn_metadata_mismatch",
            |_, body| body["turn_records"][1]["active_power"] = json!("uk"),
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "historical_turn_record_invalid_idempotency_key_grammar",
            |_, body| body["turn_records"][0]["idempotency_key"] = json!("bad key space"),
            true,
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "historical_turn_record_cinv3_secret_in_idempotency_key",
            |_, body| body["turn_records"][0]["idempotency_key"] = json!("sk-histsecret99"),
            true,
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "broken_chain_hash_without_recompute",
            |_, body| body["turn_records"][0]["chain_hash"] = json!("3".repeat(64)),
            false,
            MatchProtocolErrorCode::HashChainCorrupted,
        ),
        (
            "broken_prev_state_hash_link",
            |_, body| body["turn_records"][1]["prev_state_hash"] = json!("4".repeat(64)),
            true,
            MatchProtocolErrorCode::StateHashMismatch,
        ),
    ];

    for (case_label, mutate, should_recompute_chain, expected_code) in cases {
        let mut header_json = base_header.clone();
        let mut body_json = base_body.clone();
        mutate(&mut header_json, &mut body_json);
        if should_recompute_chain {
            recompute_chain(&mut header_json, &mut body_json);
        }
        let framed = repack_save_container(&mut header_json, &body_json, true);
        let error = MatchSession::from_save_bytes(scenario.clone(), &framed)
            .expect_err("Step 11 violation must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
    }
}
