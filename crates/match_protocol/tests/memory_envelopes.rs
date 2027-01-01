//! Contract tests for direct `Vec<sim_core::MemoryEnvelope>` persistence without outer wrappers,
//! canonical `(major_power_id, bank_kind)` sorting/uniqueness, Step 12 `verify_for_world` error
//! mappings on write and load, caller-bound `SideId` isolation, poison write guards, and
//! sealed-victory-gated `all_memory_envelopes` (`G-2`, `G-5`, `INV-2`, `INV-5`).

mod common;

use common::{
    allies_side, axis_side, build_genuinely_poisoned_session, build_synthetic_turn_zero_save,
    make_memory_envelope, make_raw_memory_envelope_json, mid_turn_victory_action,
    mid_turn_victory_bundle, repack_save_container, sandbox_bundle, sha256_digest_hex, slug,
    unpack_save_container,
};
use match_protocol::{MatchProtocolErrorCode, MatchSession};
use serde_json::{Value, json};
use sim_core::{
    DigestHex, MAX_MEMORY_PAYLOAD_BYTES, MEMORY_SCHEMA_VERSION, MemoryBankKind, MemoryEnvelope,
    StaticScenario,
};

/// Verifies `MemoryEnvelope` records persist directly inside `SaveBody::memory_envelopes` in
/// canonical `(major_power_id, bank_kind)` order without an outer wrapper and set
/// `SaveHeader::memory_schema_version` strictly to `Some("1.0")` (`G-2`, `INV-5`).
#[test]
fn memory_envelopes_persist_flat_in_canonical_order_and_round_trip_through_saves() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario.clone(), "mem-flat", 740).expect("new session");

    let uk_strategic = make_memory_envelope(
        "allies",
        "uk",
        1,
        MemoryBankKind::Strategic,
        r#"{"plan":"defend_channel"}"#,
    );
    let germany_intel = make_memory_envelope(
        "axis",
        "germany",
        1,
        MemoryBankKind::Intel,
        r#"{"recon":"west_wall"}"#,
    );
    let uk_intel = make_memory_envelope(
        "allies",
        "uk",
        1,
        MemoryBankKind::Intel,
        r#"{"radar":"dover"}"#,
    );

    session
        .set_memory_envelope(&allies_side(), uk_strategic.clone())
        .expect("store uk strategic");
    session
        .set_memory_envelope_json(
            &axis_side(),
            &serde_json::to_string(&germany_intel).expect("serialize germany intel"),
        )
        .expect("store germany intel via JSON");
    session
        .set_memory_envelope(&allies_side(), uk_intel.clone())
        .expect("store uk intel");

    let save_bytes = session.to_save_bytes().expect("encode save with memories");
    let header = MatchSession::inspect_save_header(&save_bytes).expect("inspect header");
    assert_eq!(header.memory_envelope_count, 3);
    assert_eq!(
        header.memory_schema_version.as_deref(),
        Some(MEMORY_SCHEMA_VERSION)
    );

    let unpacked = unpack_save_container(&save_bytes);
    let stored_array = unpacked.body_json["memory_envelopes"]
        .as_array()
        .expect("flat memory_envelopes array");
    assert_eq!(stored_array.len(), 3);
    assert_eq!(stored_array[0]["major_power_id"], "germany");
    assert_eq!(stored_array[0]["bank_kind"], "intel");
    assert_eq!(stored_array[1]["major_power_id"], "uk");
    assert_eq!(stored_array[1]["bank_kind"], "intel");
    assert_eq!(stored_array[2]["major_power_id"], "uk");
    assert_eq!(stored_array[2]["bank_kind"], "strategic");

    let reloaded = MatchSession::from_save_bytes(scenario, &save_bytes).expect("reload save");
    assert_eq!(
        reloaded
            .memory_envelope(&allies_side(), &slug("uk"), MemoryBankKind::Intel)
            .expect("uk intel"),
        Some(&uk_intel)
    );
    assert_eq!(
        reloaded
            .memory_envelope(&allies_side(), &slug("uk"), MemoryBankKind::Strategic)
            .expect("uk strategic"),
        Some(&uk_strategic)
    );
    assert_eq!(
        reloaded
            .memory_envelope(&axis_side(), &slug("germany"), MemoryBankKind::Intel)
            .expect("germany intel"),
        Some(&germany_intel)
    );
    assert_eq!(
        reloaded
            .memory_envelope(&axis_side(), &slug("germany"), MemoryBankKind::Strategic)
            .expect("absent own-side bank"),
        None
    );
}

/// Verifies `SaveContainer` Step 12 rejects unsorted/duplicate slots (`InvalidFormat`) and maps
/// every `MemoryEnvelope::verify_for_world` failure to its exact `MatchProtocolErrorCode`
/// (`G-2`, `INV-4`, `INV-5`, `§2.4`).
#[test]
fn save_container_step_12_enforces_ordering_uniqueness_and_verify_for_world_error_mappings() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, _) = build_synthetic_turn_zero_save(&scenario, "mem-step12", 741);

    let uk_intel = make_raw_memory_envelope_json(
        "1.0",
        "allies",
        "uk",
        1,
        MemoryBankKind::Intel,
        r#"{"note":"ok"}"#,
        sha256_digest_hex(br#"{"note":"ok"}"#),
    );
    let germany_intel = make_raw_memory_envelope_json(
        "1.0",
        "axis",
        "germany",
        1,
        MemoryBankKind::Intel,
        r#"{"note":"ok"}"#,
        sha256_digest_hex(br#"{"note":"ok"}"#),
    );

    let oversized_payload = format!(
        r#"{{"pad":"{}"}}"#,
        "a".repeat(MAX_MEMORY_PAYLOAD_BYTES as usize)
    );
    let oversized_digest = sha256_digest_hex(oversized_payload.as_bytes());

    let cases: [(&str, Value, MatchProtocolErrorCode); 8] = [
        (
            "unsorted_memory_envelopes",
            json!([uk_intel.clone(), germany_intel]),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "duplicate_memory_envelope_slot",
            json!([uk_intel.clone(), uk_intel]),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "corrupted_payload_digest",
            json!([make_raw_memory_envelope_json(
                "1.0",
                "allies",
                "uk",
                1,
                MemoryBankKind::Intel,
                r#"{"note":"tampered"}"#,
                DigestHex([0xAA; 32]),
            )]),
            MatchProtocolErrorCode::MemoryDigestMismatch,
        ),
        (
            "wrong_inner_memory_schema_version",
            json!([make_raw_memory_envelope_json(
                "2.0",
                "allies",
                "uk",
                1,
                MemoryBankKind::Intel,
                r#"{"note":"ok"}"#,
                sha256_digest_hex(br#"{"note":"ok"}"#),
            )]),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "payload_exceeds_max_memory_payload_bytes",
            json!([make_raw_memory_envelope_json(
                "1.0",
                "allies",
                "uk",
                1,
                MemoryBankKind::Intel,
                &oversized_payload,
                oversized_digest,
            )]),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "mismatched_immutable_side_id",
            json!([make_raw_memory_envelope_json(
                "1.0",
                "axis",
                "uk",
                1,
                MemoryBankKind::Intel,
                r#"{"note":"ok"}"#,
                sha256_digest_hex(br#"{"note":"ok"}"#),
            )]),
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "unknown_major_power_id",
            json!([make_raw_memory_envelope_json(
                "1.0",
                "allies",
                "atlantis",
                1,
                MemoryBankKind::Intel,
                r#"{"note":"ok"}"#,
                sha256_digest_hex(br#"{"note":"ok"}"#),
            )]),
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "future_turn_updated_beyond_world_turn",
            json!([make_raw_memory_envelope_json(
                "1.0",
                "allies",
                "uk",
                99,
                MemoryBankKind::Intel,
                r#"{"note":"ok"}"#,
                sha256_digest_hex(br#"{"note":"ok"}"#),
            )]),
            MatchProtocolErrorCode::InvalidBoundary,
        ),
    ];

    for (case_label, memories_json, expected_code) in cases {
        let mut header_json = base_header.clone();
        let mut body_json = base_body.clone();
        let memory_count = memories_json.as_array().expect("array").len() as u32;
        header_json["memory_envelope_count"] = json!(memory_count);
        header_json["memory_schema_version"] = json!(MEMORY_SCHEMA_VERSION);
        body_json["memory_envelopes"] = memories_json;
        let framed = repack_save_container(&mut header_json, &body_json, true);

        let error = MatchSession::from_save_bytes(scenario.clone(), &framed)
            .expect_err("Step 12 invalid memory envelope must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
    }
}

/// Verifies live `set_memory_envelope` and `memory_envelope` enforce caller-bound `SideId`
/// ownership and unknown-power rejection with `InvalidBoundary` (`G-5`, `INV-2`, `§2.2.5`).
#[test]
fn live_memory_envelope_enforces_caller_side_ownership() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario, "mem-owner", 742).expect("new session");
    let valid_uk = make_memory_envelope(
        "allies",
        "uk",
        1,
        MemoryBankKind::Intel,
        r#"{"sector":"north_sea"}"#,
    );

    assert_eq!(
        session
            .set_memory_envelope(&axis_side(), valid_uk)
            .expect_err("cross-side write must fail")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    assert_eq!(
        session
            .memory_envelope(&axis_side(), &slug("uk"), MemoryBankKind::Intel)
            .expect_err("cross-side read must fail")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    assert_eq!(
        session
            .memory_envelope(&allies_side(), &slug("atlantis"), MemoryBankKind::Intel)
            .expect_err("unknown power read must fail")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    assert_eq!(
        session
            .memory_envelope(&allies_side(), &slug("uk"), MemoryBankKind::Intel)
            .expect("own-side slot remains empty"),
        None
    );
}

/// Verifies `set_memory_envelope` maps every `verify_for_world` failure to its exact
/// `MatchProtocolErrorCode` without mutating session state (`G-5`, `INV-5`).
#[test]
fn set_memory_envelope_maps_verify_for_world_errors() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario, "mem-verify", 745).expect("new session");
    let valid_uk = make_memory_envelope(
        "allies",
        "uk",
        1,
        MemoryBankKind::Intel,
        r#"{"sector":"north_sea"}"#,
    );

    let mut bad_digest = valid_uk.clone();
    bad_digest.payload_digest = DigestHex([0xBB; 32]);
    let mut bad_version = valid_uk.clone();
    bad_version.memory_schema_version = "2.0".to_owned();
    let mut wrong_envelope_side = valid_uk.clone();
    wrong_envelope_side.side_id = axis_side();
    let mut future_turn = valid_uk.clone();
    future_turn.turn_updated = 5;
    let mut unknown_power = valid_uk;
    unknown_power.major_power_id = slug("atlantis");

    let oversized_payload = format!(
        r#"{{"pad":"{}"}}"#,
        "z".repeat(MAX_MEMORY_PAYLOAD_BYTES as usize)
    );
    let oversized_envelope = MemoryEnvelope {
        memory_schema_version: MEMORY_SCHEMA_VERSION.to_owned(),
        side_id: allies_side(),
        major_power_id: slug("uk"),
        turn_updated: 1,
        bank_kind: MemoryBankKind::Intel,
        payload_digest: sha256_digest_hex(oversized_payload.as_bytes()),
        payload_utf8: oversized_payload,
    };

    let cases = [
        (
            "bad_digest",
            bad_digest,
            MatchProtocolErrorCode::MemoryDigestMismatch,
        ),
        (
            "bad_version",
            bad_version,
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "wrong_envelope_side",
            wrong_envelope_side,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "future_turn",
            future_turn,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "unknown_power",
            unknown_power,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "oversized_payload",
            oversized_envelope,
            MatchProtocolErrorCode::InvalidFormat,
        ),
    ];

    for (case_label, bad_envelope, expected_code) in cases {
        let error = session
            .set_memory_envelope(&allies_side(), bad_envelope)
            .expect_err("invalid memory write must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
    }
    assert_eq!(
        session
            .memory_envelope(&allies_side(), &slug("uk"), MemoryBankKind::Intel)
            .expect("slot remains empty"),
        None
    );
}

/// Verifies `set_memory_envelope_json` rejects forbidden keys, unknown fields, cross-side
/// `caller_side`, tampered `payload_digest`, and incompatible `memory_schema_version` (`G-4`,
/// `G-5`, `INV-3`, `INV-4`).
#[test]
fn set_memory_envelope_json_validates_keys_unknown_fields_side_digest_and_version() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario, "mem-json", 746).expect("new session");

    let valid_uk = make_memory_envelope(
        "allies",
        "uk",
        1,
        MemoryBankKind::Intel,
        r#"{"sector":"north_sea"}"#,
    );
    let valid_json = serde_json::to_string(&valid_uk).expect("serialize valid_uk");

    let mut extra_field_json = serde_json::to_value(&valid_uk).expect("value");
    extra_field_json["extra"] = json!(1);

    let bad_digest_json = make_raw_memory_envelope_json(
        MEMORY_SCHEMA_VERSION,
        "allies",
        "uk",
        1,
        MemoryBankKind::Intel,
        r#"{"sector":"north_sea"}"#,
        DigestHex([0xEE; 32]),
    )
    .to_string();
    let bad_version_json = make_raw_memory_envelope_json(
        "2.0",
        "allies",
        "uk",
        1,
        MemoryBankKind::Intel,
        r#"{"sector":"north_sea"}"#,
        sha256_digest_hex(br#"{"sector":"north_sea"}"#),
    )
    .to_string();

    let cases = [
        (
            "forbidden_key",
            allies_side(),
            r#"{"apiKey":"x"}"#.to_owned(),
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "unknown_field",
            allies_side(),
            extra_field_json.to_string(),
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "cross_side_caller",
            axis_side(),
            valid_json,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "tampered_payload_digest",
            allies_side(),
            bad_digest_json,
            MatchProtocolErrorCode::MemoryDigestMismatch,
        ),
        (
            "incompatible_memory_schema_version",
            allies_side(),
            bad_version_json,
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
    ];

    for (case_label, caller_side, raw_json, expected_code) in cases {
        let error = session
            .set_memory_envelope_json(&caller_side, &raw_json)
            .expect_err("invalid JSON memory write must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
    }
    assert_eq!(
        session
            .memory_envelope(&allies_side(), &slug("uk"), MemoryBankKind::Intel)
            .expect("slot remains empty"),
        None
    );
}

/// Verifies poisoned sessions reject `set_memory_envelope`, `set_memory_envelope_json`, and
/// `all_memory_envelopes` with `SessionPoisoned` (`G-5`, `G-7`).
#[test]
fn poisoned_session_rejects_memory_writes_and_all_memory_envelopes() {
    let (_, mut poisoned_session, _) =
        build_genuinely_poisoned_session("mem-poison", 743, false, false);
    let uk_intel = make_memory_envelope("allies", "uk", 1, MemoryBankKind::Intel, r#"{"ok":1}"#);

    assert_eq!(
        poisoned_session
            .set_memory_envelope(&allies_side(), uk_intel.clone())
            .expect_err("poisoned set_memory_envelope")
            .code,
        MatchProtocolErrorCode::SessionPoisoned
    );
    assert_eq!(
        poisoned_session
            .set_memory_envelope_json(
                &allies_side(),
                &serde_json::to_string(&uk_intel).expect("json"),
            )
            .expect_err("poisoned set_memory_envelope_json")
            .code,
        MatchProtocolErrorCode::SessionPoisoned
    );
    assert_eq!(
        poisoned_session
            .all_memory_envelopes()
            .expect_err("poisoned all_memory_envelopes")
            .code,
        MatchProtocolErrorCode::SessionPoisoned
    );
}

/// Verifies `all_memory_envelopes` stays gated behind sealed victory and returns all sides'
/// verified envelopes in canonical `(major_power_id, bank_kind)` order after `seal_terminal_turn`
/// (`G-5`, `INV-2`, `§2.2.5`).
#[test]
fn sealed_victory_gate_controls_all_memory_envelopes() {
    let victory_scenario =
        StaticScenario::from_bundle(mid_turn_victory_bundle()).expect("victory scenario");
    let mut session =
        MatchSession::new(victory_scenario, "mem-sealed-win", 744).expect("victory session");
    let uk_intel = make_memory_envelope("allies", "uk", 1, MemoryBankKind::Intel, r#"{"ok":1}"#);
    let germany_intel =
        make_memory_envelope("axis", "germany", 1, MemoryBankKind::Intel, r#"{"ok":2}"#);
    session
        .set_memory_envelope(&allies_side(), uk_intel.clone())
        .expect("store uk intel");
    session
        .set_memory_envelope(&axis_side(), germany_intel.clone())
        .expect("store germany intel");

    assert_eq!(
        session
            .all_memory_envelopes()
            .expect_err("non-terminal all_memory_envelopes")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    let _ = session
        .apply_action(&mid_turn_victory_action())
        .expect("trigger mid-turn victory");
    assert_eq!(
        session
            .all_memory_envelopes()
            .expect_err("unsealed mid-turn victory blocks all_memory_envelopes")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    let _ = session
        .seal_terminal_turn("seal-mem-win")
        .expect("seal terminal victory");
    let all_memories = session
        .all_memory_envelopes()
        .expect("sealed victory unlocks all_memory_envelopes");
    assert_eq!(all_memories, vec![&germany_intel, &uk_intel]);
}

/// Verifies `set_memory_envelope_json` rejects oversized `raw_json` inputs exceeding
/// `MAX_PBEM_BUNDLE_BYTES` with `InvalidFormat` without mutating session state, while a normal
/// valid JSON memory envelope succeeds (`G-4`, `G-5`, `CODE-008`).
#[test]
fn set_memory_envelope_json_rejects_oversized_raw_json_and_accepts_valid_neighbor() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario, "memory-json-cap", 747).expect("new session");

    let valid_envelope = make_memory_envelope(
        "allies",
        "uk",
        1,
        MemoryBankKind::Intel,
        r#"{"sector":"dover"}"#,
    );
    let valid_json = serde_json::to_string(&valid_envelope).expect("serialize valid envelope");

    let oversized_limit = match_protocol::MAX_PBEM_BUNDLE_BYTES + 1;
    let oversized_padded_valid = format!(
        "{}{}",
        " ".repeat(oversized_limit - valid_json.len()),
        valid_json
    );
    assert_eq!(oversized_padded_valid.len(), oversized_limit);
    let oversized_spaces_only = " ".repeat(oversized_limit);

    for (case_label, oversized_input) in [
        ("oversized_padded_valid_json", oversized_padded_valid),
        ("oversized_whitespace_json", oversized_spaces_only),
    ] {
        let error = session
            .set_memory_envelope_json(&allies_side(), &oversized_input)
            .expect_err("oversized raw_json must reject with InvalidFormat");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::InvalidFormat,
            "{case_label}"
        );
    }
    assert_eq!(
        session
            .memory_envelope(&allies_side(), &slug("uk"), MemoryBankKind::Intel)
            .expect("slot remains empty after oversized rejections"),
        None
    );

    session
        .set_memory_envelope_json(&allies_side(), &valid_json)
        .expect("normal-sized valid memory envelope JSON must pass");
    assert_eq!(
        session
            .memory_envelope(&allies_side(), &slug("uk"), MemoryBankKind::Intel)
            .expect("stored memory envelope"),
        Some(&valid_envelope)
    );
}
