//! Contract tests for `SaveContainer` validation steps 2–3 and 7–11: exact-match version matrix,
//! streaming raw-JSON duplicate-key precedence on headers and bodies, strict `deny_unknown_fields`
//! across all wire structs, Step 8 unverified memory mirror preserving Step 9 `ScenarioMismatch`,
//! Step 9 header-vs-body cross-checks, Step 10 Turn-0 genesis anchor and checkpoint invariants,
//! and Step 11 structural/cryptographic validation without `O(T)` `replay_steps` (`G-2`, `G-4`,
//! `INV-1`, `INV-3`, `INV-4`, `INV-5`).

mod common;

use std::collections::BTreeSet;

use common::{
    alternate_sandbox_bundle, build_synthetic_multi_turn_save, build_synthetic_turn_zero_save,
    compress_raw_deflate_level_6, compute_expected_genesis_chain_hash,
    make_raw_memory_envelope_json, mid_turn_victory_action, mid_turn_victory_bundle,
    pack_raw_save_frame, recompute_save_chain_hashes, recompute_save_chain_hashes_from,
    repack_save_container, retain_checkpoints, sandbox_bundle, sha256_digest_hex, slug,
};
use match_protocol::{
    MatchProtocolErrorCode, MatchSession, ProtocolReplayStep, SAVE_CONTAINER_MAGIC,
    SAVE_FORMAT_VERSION,
};
use serde_json::{Value, json};
use sim_core::{
    CombatSupportInput, DigestHex, GroundAction, HexCoord, HexId, MemoryBankKind, PlayableSide,
    StaticScenario, TurnAction, WorldDynamicState, WorldState,
};

/// Verifies Step 3 exact-match version checks reject every incompatible header version field and
/// conditional `memory_schema_version` with `IncompatibleVersion` (`G-4`, `INV-4`).
#[test]
fn save_header_version_matrix_rejects_incompatible_versions() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, body_json, _) = build_synthetic_turn_zero_save(&scenario, "ver-matrix", 710);

    type HeaderMutation = fn(&mut Value);
    let version_cases: [(&str, HeaderMutation); 7] = [
        ("wrong_schema_version", |header| {
            header["schema_version"] = json!("2.0");
        }),
        ("wrong_protocol_version", |header| {
            header["protocol_version"] = json!("1.1");
        }),
        ("wrong_ruleset_version", |header| {
            header["ruleset_version"] = json!("0.9");
        }),
        ("wrong_canonical_hash_version", |header| {
            header["canonical_hash_version"] = json!("2.0");
        }),
        (
            "missing_memory_schema_version_when_memories_present",
            |header| {
                header["memory_envelope_count"] = json!(1);
                header["memory_schema_version"] = Value::Null;
            },
        ),
        (
            "absent_memory_schema_version_when_memories_present",
            |header| {
                header["memory_envelope_count"] = json!(1);
                header
                    .as_object_mut()
                    .expect("header object")
                    .remove("memory_schema_version");
                header["future_field"] = json!(true);
            },
        ),
        (
            "wrong_memory_schema_version_when_memories_present",
            |header| {
                header["memory_envelope_count"] = json!(1);
                header["memory_schema_version"] = json!("2.0");
            },
        ),
    ];

    for (case_label, mutate) in version_cases {
        let mut header_json = base_header.clone();
        mutate(&mut header_json);
        let framed = repack_save_container(&mut header_json, &body_json, false);
        let error = MatchSession::inspect_save_header(&framed)
            .expect_err("version mismatch must fail Step 3");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::IncompatibleVersion,
            "{case_label}"
        );
    }
}

/// Verifies Step 2–4 raw-JSON streaming precedence on `SaveHeader`: forbidden key beats future
/// version, future version beats `deny_unknown_fields`, duplicate version keys are not shadowed,
/// and malformed UTF-8/JSON falls through to `SerializationError` (`G-4`, `INV-3`, `INV-4`).
#[test]
fn save_header_streaming_precedence_handles_duplicate_keys_and_malformed_input() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, body_json, _) = build_synthetic_turn_zero_save(&scenario, "ver-prec", 710);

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

/// Verifies Step 7 streaming `SaveBody` key scanning catches nested and duplicate-key-shadowed
/// forbidden keys as `CredentialRejected` ahead of Step 8 `deny_unknown_fields`, while malformed
/// UTF-8 and truncated JSON `SaveBody` payloads fall through to `SerializationError` (`G-4`,
/// `INV-3`, `INV-4`, `§2.4`).
#[test]
fn save_container_step_7_scans_body_keys_ahead_of_step_8_and_falls_through_on_malformed_json() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, _) = build_synthetic_turn_zero_save(&scenario, "step7-scan", 716);
    let valid_body_text = serde_json::to_string(&base_body).expect("serialize base body");

    let nested_forbidden_body = format!(
        r#"{{"nested":[{{"x-api-key":"secret"}}],{}"#,
        &valid_body_text[1..]
    );
    let duplicate_shadowed_body = format!(
        r#"{{"shadow":{{"apiKey":"v"}},"shadow":{{"safe":"ok"}},{}"#,
        &valid_body_text[1..]
    );

    let cases: [(&str, Vec<u8>, MatchProtocolErrorCode); 4] = [
        (
            "nested_forbidden_body_key",
            nested_forbidden_body.into_bytes(),
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "duplicate_shadowed_forbidden_body_key",
            duplicate_shadowed_body.into_bytes(),
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "malformed_utf8_body",
            vec![0xFF, 0xFE, 0xFD],
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "truncated_json_body",
            b"{\"turn_records\":[".to_vec(),
            MatchProtocolErrorCode::SerializationError,
        ),
    ];

    for (case_label, plain_body_bytes, expected_code) in cases {
        let compressed = compress_raw_deflate_level_6(&plain_body_bytes);
        let mut header_json = base_header.clone();
        header_json["body_sha256"] = Value::String(sha256_digest_hex(&compressed).to_hex());
        let header_bytes = serde_json::to_vec(&header_json).expect("header bytes");
        let frame = pack_raw_save_frame(
            SAVE_CONTAINER_MAGIC,
            SAVE_FORMAT_VERSION,
            &header_bytes,
            &compressed,
        );
        let error = MatchSession::from_save_bytes(scenario.clone(), &frame)
            .expect_err("Step 7/8 invalid SaveBody must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
    }
}

/// Verifies strict `#[serde(deny_unknown_fields)]` rejects benign unknown keys across every save
/// wire struct (`SaveHeader`, `SaveBody`, `CommittedTurnRecord`, `ProtocolReplayStep`,
/// `RetainedCheckpoint`, outer `StaffDispatchRecord`, inner `DispatchProvenance`, and
/// `UnverifiedMemoryEnvelope`) with `SerializationError` (`G-4`, `INV-4`).
#[test]
fn unknown_benign_fields_rejected_across_every_save_wire_struct() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "unknown-fields",
        711,
        &[("turn-1-key", vec![ProtocolReplayStep::EndTurn {}])],
    );

    let make_dispatch_json = || {
        json!({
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
                "fallback_cause": null
            }
        })
    };

    let mut outer_dispatch = make_dispatch_json();
    outer_dispatch["benign_extra"] = json!(true);
    let mut inner_provenance = make_dispatch_json();
    inner_provenance["provenance"]["benign_extra"] = json!(true);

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

    let mut case_pairs: Vec<(&str, Value, Value)> = Vec::new();
    let push_mutated = |list: &mut Vec<(&str, Value, Value)>,
                        label: &'static str,
                        edit: fn(&mut Value, &mut Value)| {
        let mut header_json = base_header.clone();
        let mut body_json = base_body.clone();
        edit(&mut header_json, &mut body_json);
        list.push((label, header_json, body_json));
    };

    push_mutated(&mut case_pairs, "save_header", |header, _| {
        header["benign_extra"] = json!(1);
    });
    push_mutated(&mut case_pairs, "save_body", |_, body| {
        body["benign_extra"] = json!(1);
    });
    push_mutated(&mut case_pairs, "committed_turn_record", |_, body| {
        body["turn_records"][0]["benign_extra"] = json!(1);
    });
    push_mutated(&mut case_pairs, "protocol_replay_step", |_, body| {
        body["turn_records"][0]["steps"][0]["benign_extra"] = json!(1);
    });
    push_mutated(&mut case_pairs, "retained_checkpoint", |_, body| {
        body["checkpoints"][0]["benign_extra"] = json!(1);
    });

    for (label, dispatch_value) in [
        ("staff_dispatch_record", outer_dispatch),
        ("dispatch_provenance", inner_provenance),
    ] {
        let mut header_json = base_header.clone();
        let mut body_json = base_body.clone();
        header_json["retained_dispatch_count"] = json!(1);
        body_json["staff_dispatches"] = json!([dispatch_value]);
        case_pairs.push((label, header_json, body_json));
    }

    let mut memory_header = base_header;
    let mut memory_body = base_body;
    memory_header["memory_envelope_count"] = json!(1);
    memory_header["memory_schema_version"] = json!("1.0");
    memory_body["memory_envelopes"] = json!([raw_memory]);
    case_pairs.push(("unverified_memory_envelope", memory_header, memory_body));

    for (case_label, mut header_json, body_json) in case_pairs {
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
/// `InvalidFormat` (including unmasked interior non-ascending `[0, 1, 1, 3]`, memory count
/// mismatch, and Turn-0 `latest_chain_hash` mismatch) and wrong bundle hash with
/// `ScenarioMismatch` (`G-2`, `INV-4`).
#[test]
fn save_container_step_9_enforces_all_header_vs_body_cross_checks() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "step9-checks",
        713,
        &[
            ("turn-1-key", vec![ProtocolReplayStep::EndTurn {}]),
            ("turn-2-key", vec![ProtocolReplayStep::EndTurn {}]),
            ("turn-3-key", vec![ProtocolReplayStep::EndTurn {}]),
        ],
    );

    type SavePairMutation = fn(&mut Value, &mut Value);
    let cases: [(&str, SavePairMutation, MatchProtocolErrorCode); 11] = [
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
            "checkpoints_not_strictly_ascending_with_valid_endpoints",
            |_, body| {
                let duplicate_turn_1 = body["checkpoints"][1].clone();
                body["checkpoints"][2] = duplicate_turn_1;
            },
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "checkpoints_missing_turn_zero",
            |header, body| {
                body["checkpoints"].as_array_mut().expect("arr").remove(0);
                header["retained_checkpoint_count"] = json!(3);
            },
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "checkpoints_missing_latest_turn_seq",
            |header, body| {
                body["checkpoints"].as_array_mut().expect("arr").remove(3);
                header["retained_checkpoint_count"] = json!(3);
                header["latest_state_hash"] = body["checkpoints"][2]["state_hash"].clone();
            },
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "staff_dispatches_len_mismatch",
            |header, _| header["retained_dispatch_count"] = json!(1),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "memory_envelopes_len_mismatch",
            |header, _| {
                header["memory_envelope_count"] = json!(1);
                header["memory_schema_version"] = json!("1.0");
            },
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

    // Turn-0 latest_chain_hash disagreeing with computed genesis chain_hash fails Step 9.
    let (mut turn_zero_header, turn_zero_body, _) =
        build_synthetic_turn_zero_save(&scenario, "step9-t0-chain", 713);
    turn_zero_header["latest_chain_hash"] = json!("f".repeat(64));
    let framed_turn_zero = repack_save_container(&mut turn_zero_header, &turn_zero_body, true);
    assert_eq!(
        MatchSession::from_save_bytes(scenario, &framed_turn_zero)
            .expect_err("Turn-0 latest_chain_hash mismatch must fail Step 9")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );
}

/// Verifies Step 10 Turn-0 genesis anchor rejects a self-consistent forged Turn-0 checkpoint
/// (passing Steps 1–9 and `WorldState::from_checkpoint`) with `StateHashMismatch` (`G-2`, `INV-1`,
/// `§2.4`).
#[test]
fn save_container_step_10_rejects_forged_turn_zero_genesis_anchor() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (mut forged_header, mut forged_body, _) =
        build_synthetic_turn_zero_save(&scenario, "forged-genesis", 714);

    let mut forged_dynamic: WorldDynamicState =
        serde_json::from_value(forged_body["checkpoints"][0]["dynamic_state"].clone())
            .expect("decode Turn-0 dynamic state");
    forged_dynamic
        .economy
        .stockpiles
        .get_mut("uk")
        .expect("uk stockpile")
        .fuel += 1;
    let forged_world = WorldState::from_checkpoint(scenario.clone(), forged_dynamic.clone())
        .expect("mutated Turn-0 checkpoint must still pass WorldState::from_checkpoint");
    let forged_valid_hash = forged_world.compute_hash();
    let forged_genesis_chain = compute_expected_genesis_chain_hash(
        scenario.bundle_hash(),
        "forged-genesis",
        714,
        forged_valid_hash,
    );

    forged_header["initial_state_hash"] = json!(forged_valid_hash);
    forged_header["latest_state_hash"] = json!(forged_valid_hash);
    forged_header["latest_chain_hash"] = json!(forged_genesis_chain);
    forged_body["checkpoints"][0]["state_hash"] = json!(forged_valid_hash);
    forged_body["checkpoints"][0]["dynamic_state"] =
        serde_json::to_value(&forged_dynamic).expect("encode forged dynamic state");
    let framed = repack_save_container(&mut forged_header, &forged_body, true);

    let error = MatchSession::from_save_bytes(scenario, &framed)
        .expect_err("self-consistent forged Turn-0 checkpoint must fail Step 10 genesis anchor");
    assert_eq!(error.code, MatchProtocolErrorCode::StateHashMismatch);
}

/// Verifies Step 10 `WorldState::from_checkpoint` verification rejects tampered checkpoint state
/// hashes (`StateHashMismatch`), checkpoint-vs-record `expected_hash` mismatches
/// (`StateHashMismatch`), mismatched `match_seed` (`InvalidFormat`), and structurally invalid
/// `WorldDynamicState` (`InvalidFormat`) (`G-2`, `INV-5`, `§2.4`).
#[test]
fn save_container_step_10_validates_checkpoint_hashes_seed_and_from_checkpoint_invariants() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "step10-from-cp",
        717,
        &[
            ("turn-1-key", vec![ProtocolReplayStep::EndTurn {}]),
            ("turn-2-key", vec![ProtocolReplayStep::EndTurn {}]),
        ],
    );

    // 1. Interior checkpoint dynamic_state tampered without updating cp.state_hash -> StateHashMismatch.
    let mut tampered_dynamic_header = base_header.clone();
    let mut tampered_dynamic_body = base_body.clone();
    tampered_dynamic_body["checkpoints"][1]["dynamic_state"]["economy"]["stockpiles"]["uk"]["fuel"] =
        json!(999);
    let tampered_dynamic_frame =
        repack_save_container(&mut tampered_dynamic_header, &tampered_dynamic_body, true);
    assert_eq!(
        MatchSession::from_save_bytes(scenario.clone(), &tampered_dynamic_frame)
            .expect_err("interior checkpoint compute_hash mismatch must fail")
            .code,
        MatchProtocolErrorCode::StateHashMismatch
    );

    // 2. Interior checkpoint self-consistent, but cp.state_hash != turn_records[0].post_state_hash.
    let mut mismatched_expected_header = base_header.clone();
    let mut mismatched_expected_body = base_body.clone();
    let mut interior_dynamic: WorldDynamicState =
        serde_json::from_value(mismatched_expected_body["checkpoints"][1]["dynamic_state"].clone())
            .expect("decode interior dynamic state");
    interior_dynamic
        .economy
        .stockpiles
        .get_mut("uk")
        .expect("uk")
        .fuel += 1;
    let interior_world = WorldState::from_checkpoint(scenario.clone(), interior_dynamic.clone())
        .expect("valid interior checkpoint");
    mismatched_expected_body["checkpoints"][1]["state_hash"] = json!(interior_world.compute_hash());
    mismatched_expected_body["checkpoints"][1]["dynamic_state"] =
        serde_json::to_value(&interior_dynamic).expect("encode");
    let mismatched_expected_frame = repack_save_container(
        &mut mismatched_expected_header,
        &mismatched_expected_body,
        true,
    );
    assert_eq!(
        MatchSession::from_save_bytes(scenario.clone(), &mismatched_expected_frame)
            .expect_err("interior checkpoint state_hash != expected_hash must fail")
            .code,
        MatchProtocolErrorCode::StateHashMismatch
    );

    // 3. Altered dynamic_state.turn_meta.match_seed with recomputed hashes -> InvalidFormat.
    let mut wrong_seed_header = base_header.clone();
    let mut wrong_seed_body = base_body.clone();
    let mut wrong_seed_dynamic: WorldDynamicState =
        serde_json::from_value(wrong_seed_body["checkpoints"][1]["dynamic_state"].clone())
            .expect("decode interior dynamic state");
    wrong_seed_dynamic.turn_meta.match_seed = 9999;
    let wrong_seed_world =
        WorldState::from_checkpoint(scenario.clone(), wrong_seed_dynamic.clone())
            .expect("checkpoint with altered match_seed still parses");
    let wrong_seed_hash = wrong_seed_world.compute_hash();
    wrong_seed_body["checkpoints"][1]["state_hash"] = json!(wrong_seed_hash);
    wrong_seed_body["checkpoints"][1]["dynamic_state"] =
        serde_json::to_value(&wrong_seed_dynamic).expect("encode");
    wrong_seed_body["turn_records"][0]["post_state_hash"] = json!(wrong_seed_hash);
    wrong_seed_body["turn_records"][1]["prev_state_hash"] = json!(wrong_seed_hash);
    recompute_save_chain_hashes(&mut wrong_seed_header, &mut wrong_seed_body);
    let wrong_seed_frame = repack_save_container(&mut wrong_seed_header, &wrong_seed_body, true);
    assert_eq!(
        MatchSession::from_save_bytes(scenario.clone(), &wrong_seed_frame)
            .expect_err("checkpoint match_seed mismatch must fail InvalidFormat")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );

    // 4. Structurally invalid dynamic_state (empty hexes) rejected by WorldState::from_checkpoint.
    let mut broken_dynamic_header = base_header;
    let mut broken_dynamic_body = base_body;
    broken_dynamic_body["checkpoints"][1]["dynamic_state"]["hexes"] = json!([]);
    let broken_dynamic_frame =
        repack_save_container(&mut broken_dynamic_header, &broken_dynamic_body, true);
    assert_eq!(
        MatchSession::from_save_bytes(scenario, &broken_dynamic_frame)
            .expect_err("structurally invalid WorldDynamicState must fail")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );
}

/// Verifies Step 10 enforces bidirectional equality between `header.victor` and
/// `latest_checkpoint_world.turn_meta().victor` (`InvalidFormat`), including forged
/// `header.victor = Some(...)` omitting trailing `EndTurn` (`G-2`, `INV-4`).
#[test]
fn save_container_step_10_rejects_bidirectional_header_victor_mismatch() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (mut forged_victor_header, mut forged_victor_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "forged-victor",
        714,
        &[
            ("turn-1-key", vec![ProtocolReplayStep::EndTurn {}]),
            ("turn-2-key", vec![ProtocolReplayStep::EndTurn {}]),
        ],
    );
    forged_victor_header["victor"] = json!("allies");
    forged_victor_body["turn_records"][1]["steps"] = json!([{"kind": "begin_stage2"}]);
    let forged_victor_frame =
        repack_save_container(&mut forged_victor_header, &forged_victor_body, true);
    assert_eq!(
        MatchSession::from_save_bytes(scenario, &forged_victor_frame)
            .expect_err("forged header.victor mismatch must fail Step 10")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );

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
}

/// Verifies Step 10 rejects stale `combat_support`, interior `victor.is_some()`, capitulated
/// active power while `victor.is_none()`, and decreasing `campaign_turn` or `action_seq` across
/// retained checkpoints with `InvalidBoundary` (`G-2`, `INV-5`, `§2.4`).
#[test]
fn save_container_step_10_enforces_checkpoint_boundary_invariants() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "step10-boundaries",
        714,
        &[
            ("turn-1-key", vec![ProtocolReplayStep::EndTurn {}]),
            ("turn-2-key", vec![ProtocolReplayStep::EndTurn {}]),
        ],
    );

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
            dynamic.turn_meta.victor = Some(PlayableSide::Allies);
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
            |dynamic| {
                dynamic.turn_meta.turn = 5;
            },
        ),
        ("decreasing_action_seq_across_checkpoints", 1, |dynamic| {
            dynamic.turn_meta.action_seq = 9;
        }),
    ];

    for (case_label, checkpoint_index, edit) in boundary_cases {
        let mut header_json = base_header.clone();
        let mut body_json = base_body.clone();
        let mut dynamic: WorldDynamicState = serde_json::from_value(
            body_json["checkpoints"][checkpoint_index]["dynamic_state"].clone(),
        )
        .expect("decode checkpoint dynamic state");
        edit(&mut dynamic);
        let restored = WorldState::from_checkpoint(scenario.clone(), dynamic.clone())
            .expect("mutated checkpoint must still pass WorldState::from_checkpoint");
        let updated_hash = restored.compute_hash();
        body_json["checkpoints"][checkpoint_index]["state_hash"] = json!(updated_hash);
        body_json["checkpoints"][checkpoint_index]["dynamic_state"] =
            serde_json::to_value(&dynamic).expect("encode dynamic state");
        if checkpoint_index >= 1 {
            body_json["turn_records"][checkpoint_index - 1]["post_state_hash"] =
                json!(updated_hash);
        }
        if checkpoint_index == 2 {
            header_json["latest_state_hash"] = json!(updated_hash);
        }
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

/// Verifies Step 11 does NOT execute `O(T)` `replay_steps` on load by loading a save whose
/// interior turn contains an unplayable action paired with valid recomputed hashes (`G-2`, `§2.4`).
#[test]
fn save_container_step_11_loads_valid_hash_chain_without_executing_replay_steps() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (mut header_json, mut body_json, _) = build_synthetic_multi_turn_save(
        &scenario,
        "step11-no-replay",
        715,
        &[
            ("turn-1-key", vec![ProtocolReplayStep::EndTurn {}]),
            ("turn-2-key", vec![ProtocolReplayStep::EndTurn {}]),
        ],
    );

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
    body_json["turn_records"][0]["steps"] =
        serde_json::to_value(&unplayable_steps).expect("encode steps");
    recompute_save_chain_hashes(&mut header_json, &mut body_json);
    let framed = repack_save_container(&mut header_json, &body_json, true);

    let loaded_without_replay = MatchSession::from_save_bytes(scenario, &framed)
        .expect("Step 11 must NOT execute O(T) replay_steps on load");
    assert_eq!(loaded_without_replay.current_turn_seq(), 2);
}

/// Verifies Step 11 rejects structural step violations, unmasked record metadata violations
/// (with interior checkpoints stripped so checkpoint-alignment cannot mask them), historical
/// `idempotency_key` grammar/`CINV-3` errors, non-contiguous `turn_seq`, and broken hash chains
/// (`G-2`, `G-4`, `INV-1`, `INV-3`, `INV-4`).
#[test]
fn save_container_step_11_rejects_structural_metadata_idempotency_and_chain_errors() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (full_header, full_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "step11-checks",
        715,
        &[
            ("turn-1-key", vec![ProtocolReplayStep::EndTurn {}]),
            ("turn-2-key", vec![ProtocolReplayStep::EndTurn {}]),
            ("turn-3-key", vec![ProtocolReplayStep::EndTurn {}]),
        ],
    );

    // Strip interior checkpoints [1, 2] so Turn 2 and Turn 3 metadata checks are not masked by
    // Step 11's checkpoint-aligned pre-turn metadata check.
    let mut stripped_header = full_header.clone();
    let mut stripped_body = full_body.clone();
    retain_checkpoints(&mut stripped_header, &mut stripped_body, &[0, 3]);

    type SavePairMutation = fn(&mut Value, &mut Value);
    let stripped_cases: [(&str, SavePairMutation, bool, MatchProtocolErrorCode); 16] = [
        (
            "empty_steps",
            |_, body| body["turn_records"][1]["steps"] = json!([]),
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "interior_end_turn",
            |_, body| {
                body["turn_records"][1]["steps"] =
                    json!([{"kind": "end_turn"}, {"kind": "end_turn"}]);
            },
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "missing_trailing_end_turn_on_interior_record",
            |_, body| body["turn_records"][1]["steps"] = json!([{"kind": "begin_stage2"}]),
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "missing_trailing_end_turn_on_non_terminal_final_record",
            |_, body| body["turn_records"][2]["steps"] = json!([{"kind": "begin_stage2"}]),
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "unmasked_campaign_turn_zero",
            |_, body| body["turn_records"][1]["campaign_turn"] = json!(0),
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "unmasked_decreasing_campaign_turn",
            |_, body| {
                body["turn_records"][1]["campaign_turn"] = json!(2);
                body["turn_records"][2]["campaign_turn"] = json!(1);
            },
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "unmasked_unknown_active_power",
            |_, body| body["turn_records"][1]["active_power"] = json!("atlantis"),
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "unmasked_active_power_immutable_side_mismatch",
            |_, body| body["turn_records"][1]["active_side"] = json!("axis"),
            true,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "non_contiguous_turn_seq",
            |_, body| body["turn_records"][1]["turn_seq"] = json!(9),
            true,
            MatchProtocolErrorCode::InvalidFormat,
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
            "turn_one_prev_chain_hash_not_genesis",
            |_, body| body["turn_records"][0]["prev_chain_hash"] = json!("aa".repeat(32)),
            true,
            MatchProtocolErrorCode::HashChainCorrupted,
        ),
        (
            "turn_one_prev_state_hash_not_initial",
            |_, body| body["turn_records"][0]["prev_state_hash"] = json!("bb".repeat(32)),
            true,
            MatchProtocolErrorCode::StateHashMismatch,
        ),
        (
            "unmasked_forged_final_chain_hash_digest",
            |header, body| {
                let forged_digest = "3".repeat(64);
                body["turn_records"][2]["chain_hash"] = json!(forged_digest);
                header["latest_chain_hash"] = json!(forged_digest);
            },
            false,
            MatchProtocolErrorCode::HashChainCorrupted,
        ),
        (
            "unmasked_broken_inter_turn_prev_chain_hash_link",
            |header, body| {
                body["turn_records"][1]["prev_chain_hash"] = json!("cc".repeat(32));
                recompute_save_chain_hashes_from(header, body, 1);
            },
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

    for (case_label, mutate, should_recompute_chain, expected_code) in stripped_cases {
        let mut header_json = stripped_header.clone();
        let mut body_json = stripped_body.clone();
        mutate(&mut header_json, &mut body_json);
        if should_recompute_chain {
            recompute_save_chain_hashes(&mut header_json, &mut body_json);
        }
        let framed = repack_save_container(&mut header_json, &body_json, true);
        let error = MatchSession::from_save_bytes(scenario.clone(), &framed)
            .expect_err("Step 11 violation must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
    }

    // Explicitly verify checkpoint-aligned pre-turn metadata checks against retained checkpoint 1.
    let aligned_cases: [(&str, SavePairMutation); 2] = [
        ("checkpoint_aligned_active_power_mismatch", |_, body| {
            body["turn_records"][1]["active_power"] = json!("uk");
        }),
        ("checkpoint_aligned_campaign_turn_mismatch", |_, body| {
            body["turn_records"][1]["campaign_turn"] = json!(2);
            body["turn_records"][2]["campaign_turn"] = json!(2);
        }),
    ];
    for (case_label, mutate) in aligned_cases {
        let mut aligned_header = full_header.clone();
        let mut aligned_body = full_body.clone();
        mutate(&mut aligned_header, &mut aligned_body);
        recompute_save_chain_hashes(&mut aligned_header, &mut aligned_body);
        let aligned_frame = repack_save_container(&mut aligned_header, &aligned_body, true);
        let error = MatchSession::from_save_bytes(scenario.clone(), &aligned_frame)
            .expect_err("checkpoint-aligned pre-turn metadata mismatch must fail");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::InvalidBoundary,
            "{case_label}"
        );
    }
}

/// Verifies `inspect_save_header` returns `SerializationError` (not `IncompatibleVersion`) on
/// truncated JSON, version-mismatch followed by a syntax error, and version-mismatch followed by
/// trailing tokens, while complete version-mismatched JSON still returns `IncompatibleVersion`
/// (`G-4`, `INV-4`, `CODE-004`).
#[test]
fn save_header_malformed_or_trailing_tokens_return_serialization_error_over_incompatible_version() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, _, _) = build_synthetic_turn_zero_save(&scenario, "header-malformed", 718);

    let mut mismatched_header = base_header;
    mismatched_header["schema_version"] = json!("2.0");
    let mismatched_valid_json =
        serde_json::to_string(&mismatched_header).expect("serialize mismatched header");
    let mismatched_with_trailing = format!("{mismatched_valid_json} trailing");

    let malformed_cases: [(&str, &[u8]); 3] = [
        (
            "truncated_header_with_positive_memory_count",
            br#"{"memory_envelope_count":1,"schema_version":"1.0""#,
        ),
        (
            "mismatched_version_followed_by_syntax_error",
            br#"{"schema_version":"2.0","#,
        ),
        (
            "valid_version_mismatched_header_with_trailing_tokens",
            mismatched_with_trailing.as_bytes(),
        ),
    ];

    for (case_label, raw_header_bytes) in malformed_cases {
        let frame = pack_raw_save_frame(
            SAVE_CONTAINER_MAGIC,
            SAVE_FORMAT_VERSION,
            raw_header_bytes,
            b"",
        );
        let error = MatchSession::inspect_save_header(&frame)
            .expect_err("malformed or trailing-token SaveHeader must fail");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::SerializationError,
            "{case_label}"
        );
    }

    let valid_mismatched_frame = pack_raw_save_frame(
        SAVE_CONTAINER_MAGIC,
        SAVE_FORMAT_VERSION,
        mismatched_valid_json.as_bytes(),
        b"",
    );
    assert_eq!(
        MatchSession::inspect_save_header(&valid_mismatched_frame)
            .expect_err("complete version-mismatched SaveHeader must return IncompatibleVersion")
            .code,
        MatchProtocolErrorCode::IncompatibleVersion
    );
}

/// Verifies `SaveContainer` Step 10 (`header.victor` mismatch and later checkpoint `state_hash`
/// mismatch) and Step 11 non-contiguous `turn_seq` each take precedence over an earlier
/// checkpoint's Step 11 `turn_records` metadata mismatch (`G-2`, `INV-4`, `§2.4`, `CODE-005`).
#[test]
fn save_container_step_10_and_contiguous_turn_seq_precede_step_11_checkpoint_alignment() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, base_frame) = build_synthetic_multi_turn_save(
        &scenario,
        "step10-step11-precedence",
        719,
        &[
            ("turn-1-key", vec![ProtocolReplayStep::EndTurn {}]),
            ("turn-2-key", vec![ProtocolReplayStep::EndTurn {}]),
            ("turn-3-key", vec![ProtocolReplayStep::EndTurn {}]),
        ],
    );

    assert_eq!(
        MatchSession::from_save_bytes(scenario.clone(), &base_frame)
            .expect("unmodified multi-turn save must load")
            .current_turn_seq(),
        3
    );

    type PrecedenceMutation = fn(&mut Value, &mut Value);
    let cases: [(&str, PrecedenceMutation, MatchProtocolErrorCode); 4] = [
        (
            "step10_header_victor_mismatch_beats_earlier_checkpoint_record_metadata",
            |header, body| {
                body["turn_records"][1]["campaign_turn"] = json!(2);
                body["turn_records"][2]["campaign_turn"] = json!(2);
                recompute_save_chain_hashes(header, body);
                header["victor"] = json!("allies");
            },
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "step10_later_checkpoint_state_hash_beats_earlier_checkpoint_record_metadata",
            |header, body| {
                body["turn_records"][1]["campaign_turn"] = json!(2);
                body["turn_records"][2]["campaign_turn"] = json!(2);
                recompute_save_chain_hashes(header, body);
                body["checkpoints"][2]["dynamic_state"]["economy"]["stockpiles"]["uk"]["fuel"] =
                    json!(999);
            },
            MatchProtocolErrorCode::StateHashMismatch,
        ),
        (
            "step11_non_contiguous_turn_seq_beats_checkpoint_aligned_campaign_turn",
            |header, body| {
                body["turn_records"][1]["turn_seq"] = json!(9);
                body["turn_records"][1]["campaign_turn"] = json!(2);
                body["turn_records"][2]["campaign_turn"] = json!(2);
                recompute_save_chain_hashes(header, body);
            },
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "isolated_checkpoint_aligned_campaign_turn_mismatch_reports_invalid_boundary",
            |header, body| {
                body["turn_records"][1]["campaign_turn"] = json!(2);
                body["turn_records"][2]["campaign_turn"] = json!(2);
                recompute_save_chain_hashes(header, body);
            },
            MatchProtocolErrorCode::InvalidBoundary,
        ),
    ];

    for (case_label, mutate, expected_code) in cases {
        let mut header_json = base_header.clone();
        let mut body_json = base_body.clone();
        mutate(&mut header_json, &mut body_json);
        let framed = repack_save_container(&mut header_json, &body_json, true);
        let error = MatchSession::from_save_bytes(scenario.clone(), &framed)
            .expect_err("tampered save must fail with ordered precedence code");
        assert_eq!(error.code, expected_code, "{case_label}");
    }
}

/// Verifies `from_save_bytes` rejects a save whose `turn_records` reuse an `idempotency_key`
/// across distinct turns with `IdempotencyConflict` (`G-2`, `INV-4`, `DEC-110`).
#[test]
fn save_container_step_11_rejects_duplicate_idempotency_key_across_turns() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (mut header_json, mut body_json, _) = build_synthetic_multi_turn_save(
        &scenario,
        "save-dup-key",
        716,
        &[
            ("turn-1-key", vec![ProtocolReplayStep::EndTurn {}]),
            ("turn-2-key", vec![ProtocolReplayStep::EndTurn {}]),
        ],
    );
    body_json["turn_records"][1]["idempotency_key"] = json!("turn-1-key");
    header_json["idempotency_key"] = json!("turn-1-key");
    recompute_save_chain_hashes(&mut header_json, &mut body_json);

    let framed = repack_save_container(&mut header_json, &body_json, true);
    let error = MatchSession::from_save_bytes(scenario, &framed)
        .expect_err("duplicate idempotency_key across save turns must fail");
    assert_eq!(error.code, MatchProtocolErrorCode::IdempotencyConflict);
}
