//! Contract tests for `OHSV` `SaveContainer` binary framing, `O(1)` uncompressed `SaveHeader`
//! inspection, Step 1–6 error precedence, raw RFC 1951 DEFLATE (`Compression::new(6)`), trailing
//! byte detection, decompression byte ceiling, and `Option<T>` explicit-`null` / absent decoding
//! (`G-2`, `G-4`, `INV-3`, `INV-4`).

mod common;

use std::io::Write;

use common::{
    build_synthetic_multi_turn_save, build_synthetic_turn_zero_save, compress_raw_deflate_level_6,
    pack_raw_save_frame, repack_save_container, sandbox_bundle, sha256_digest_hex,
    unpack_save_container,
};
use flate2::Compression;
use flate2::write::{GzEncoder, ZlibEncoder};
use match_protocol::{
    MAX_IDEMPOTENCY_KEY_BYTES, MAX_MATCH_ID_BYTES, MAX_SAVE_HEADER_BYTES, MatchProtocolErrorCode,
    MatchSession, PROTOCOL_VERSION, ProtocolReplayStep, SAVE_CONTAINER_MAGIC, SAVE_FORMAT_VERSION,
};
use serde_json::{Value, json};
use sim_core::{CANONICAL_HASH_VERSION, RULESET_VERSION, SCHEMA_VERSION, StaticScenario};

/// Verifies `MatchSession::to_save_bytes` emits an `OHSV` frame with raw RFC 1951 DEFLATE at
/// `Compression::new(6)`, explicit `null` optional fields, and exact round-trip parity through
/// `inspect_save_header` and `from_save_bytes` (`G-2`, `INV-1`).
#[test]
fn save_container_round_trips_with_deflate_level_6_and_explicit_null_header_options() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let session = MatchSession::new(scenario.clone(), "roundtrip-01", 701).expect("new session");
    let save_bytes = session.to_save_bytes().expect("encode Turn-0 save");

    assert_eq!(&save_bytes[0..4], &SAVE_CONTAINER_MAGIC);
    assert_eq!(save_bytes[4], SAVE_FORMAT_VERSION);

    let unpacked = unpack_save_container(&save_bytes);
    let header_text = std::str::from_utf8(&unpacked.raw_header_bytes).expect("UTF-8 header");
    assert!(header_text.contains(r#""memory_schema_version":null"#));
    assert!(header_text.contains(r#""idempotency_key":null"#));
    assert!(header_text.contains(r#""victor":null"#));

    let recomputed_compressed = compress_raw_deflate_level_6(&unpacked.raw_body_plain_bytes);
    assert_eq!(
        unpacked.compressed_body, recomputed_compressed,
        "SaveBody must be compressed via raw RFC 1951 DeflateEncoder at Compression::new(6)"
    );

    let inspected = MatchSession::inspect_save_header(&save_bytes).expect("inspect SaveHeader");
    assert_eq!(inspected.schema_version, SCHEMA_VERSION);
    assert_eq!(inspected.protocol_version, PROTOCOL_VERSION);
    assert_eq!(inspected.ruleset_version, RULESET_VERSION);
    assert_eq!(inspected.canonical_hash_version, CANONICAL_HASH_VERSION);
    assert_eq!(inspected.memory_schema_version, None);
    assert_eq!(inspected.match_id, "roundtrip-01");
    assert_eq!(inspected.match_seed, "00000000000002bd");
    assert_eq!(inspected.turn_seq, 0);
    assert_eq!(inspected.idempotency_key, None);
    assert_eq!(inspected.retained_checkpoint_count, 1);
    assert_eq!(inspected.retained_dispatch_count, 0);
    assert_eq!(inspected.memory_envelope_count, 0);
    assert_eq!(inspected.victor, None);
    assert_eq!(
        inspected.body_sha256,
        sha256_digest_hex(&unpacked.compressed_body)
    );

    let restored = MatchSession::from_save_bytes(scenario, &save_bytes).expect("restore save");
    assert_eq!(restored.match_id(), "roundtrip-01");
    assert_eq!(restored.match_seed(), 701);
    assert_eq!(restored.current_turn_seq(), 0);
    assert_eq!(restored.initial_state_hash(), session.initial_state_hash());
    assert_eq!(restored.state_hash(), session.state_hash());
    assert_eq!(restored.latest_chain_hash(), session.latest_chain_hash());
    assert_eq!(
        restored.to_save_bytes().expect("re-encode"),
        save_bytes,
        "round-tripped save bytes must be bit-identical"
    );
}

/// Verifies `inspect_save_header` succeeds in `O(1)` without decompressing `SaveBody` and accepts
/// absent optional header keys (`memory_schema_version`, `idempotency_key`, `victor`) (`G-2`).
#[test]
fn inspect_save_header_skips_body_decompression_and_accepts_absent_optional_keys() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (mut header_json, _, _) = build_synthetic_turn_zero_save(&scenario, "header-only", 702);
    let header_object = header_json.as_object_mut().expect("header object");
    header_object.remove("memory_schema_version");
    header_object.remove("idempotency_key");
    header_object.remove("victor");

    let header_bytes = serde_json::to_vec(&header_json).expect("header bytes");
    let garbage_body = b"not-deflate-and-wrong-sha256";
    let framed = pack_raw_save_frame(
        SAVE_CONTAINER_MAGIC,
        SAVE_FORMAT_VERSION,
        &header_bytes,
        garbage_body,
    );

    let inspected = MatchSession::inspect_save_header(&framed)
        .expect("O(1) inspect_save_header must ignore body bytes and accept omitted Option keys");
    assert_eq!(inspected.match_id, "header-only");
    assert_eq!(inspected.memory_schema_version, None);
    assert_eq!(inspected.idempotency_key, None);
    assert_eq!(inspected.victor, None);
}

/// Verifies Step 1 binary framing violations return `InvalidFormat` across short frames, bad
/// magic, bad format version, header lengths exceeding `MAX_SAVE_HEADER_BYTES`, and truncated
/// header slices (`G-2`, `INV-4`).
#[test]
fn save_container_step_1_framing_rejects_malformed_envelopes_with_invalid_format() {
    let oversized_header_frame = {
        let mut frame = Vec::from(SAVE_CONTAINER_MAGIC);
        frame.push(SAVE_FORMAT_VERSION);
        frame.extend_from_slice(&((MAX_SAVE_HEADER_BYTES as u32) + 1).to_le_bytes());
        frame.extend_from_slice(b"{}");
        frame
    };
    let truncated_header_frame = {
        let mut frame = Vec::from(SAVE_CONTAINER_MAGIC);
        frame.push(SAVE_FORMAT_VERSION);
        frame.extend_from_slice(&128_u32.to_le_bytes());
        frame.extend_from_slice(b"{\"short\":true}");
        frame
    };

    let cases: [(&str, Vec<u8>); 6] = [
        ("empty_slice", Vec::new()),
        (
            "eight_byte_short_frame",
            vec![b'O', b'H', b'S', b'V', 1, 0, 0, 0],
        ),
        (
            "bad_magic",
            pack_raw_save_frame(*b"BAD!", SAVE_FORMAT_VERSION, b"{}", b""),
        ),
        (
            "bad_format_version",
            pack_raw_save_frame(SAVE_CONTAINER_MAGIC, 2, b"{}", b""),
        ),
        ("header_len_over_64kib", oversized_header_frame),
        ("header_slice_truncated", truncated_header_frame),
    ];

    for (case_label, framed_bytes) in cases {
        let error = MatchSession::inspect_save_header(&framed_bytes)
            .expect_err("Step 1 framing failure must reject");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::InvalidFormat,
            "{case_label}"
        );
    }
}

/// Verifies Step 4 `O(1)` `SaveHeader` self-consistency checks return `InvalidFormat` for
/// string-typed grammar/count invariants and `SerializationError` for malformed typed hex digests
/// (`G-2`, `G-4`, `INV-4`).
#[test]
fn save_header_step_4_distinguishes_invalid_format_from_typed_digest_serialization_error() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_turn_zero_header, base_turn_zero_body, _) =
        build_synthetic_turn_zero_save(&scenario, "header-checks", 703);
    let (base_turn_one_header, base_turn_one_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "header-checks-t1",
        703,
        &[("turn-1-key", vec![ProtocolReplayStep::EndTurn {}])],
    );

    type HeaderMutation = fn(&mut Value);
    let cases: [(&str, &Value, &Value, HeaderMutation, MatchProtocolErrorCode); 15] = [
        (
            "uppercase_match_seed_hex",
            &base_turn_zero_header,
            &base_turn_zero_body,
            |header| header["match_seed"] = json!("00000000000002BF"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "short_match_seed_hex",
            &base_turn_zero_header,
            &base_turn_zero_body,
            |header| header["match_seed"] = json!("00000000000002b"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "turn_zero_with_idempotency_key",
            &base_turn_zero_header,
            &base_turn_zero_body,
            |header| header["idempotency_key"] = json!("unexpected-key"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "turn_zero_with_nonzero_dispatch_count",
            &base_turn_zero_header,
            &base_turn_zero_body,
            |header| header["retained_dispatch_count"] = json!(1),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "turn_zero_with_two_checkpoints",
            &base_turn_zero_header,
            &base_turn_zero_body,
            |header| header["retained_checkpoint_count"] = json!(2),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "turn_zero_latest_hash_differs_from_initial",
            &base_turn_zero_header,
            &base_turn_zero_body,
            |header| header["latest_state_hash"] = json!("0".repeat(64)),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "zero_memories_with_non_null_memory_schema_version",
            &base_turn_zero_header,
            &base_turn_zero_body,
            |header| header["memory_schema_version"] = json!("1.0"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "zero_memories_with_future_memory_schema_version_is_invalid_format",
            &base_turn_zero_header,
            &base_turn_zero_body,
            |header| header["memory_schema_version"] = json!("9.9"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "turn_one_missing_idempotency_key",
            &base_turn_one_header,
            &base_turn_one_body,
            |header| header["idempotency_key"] = Value::Null,
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "turn_one_with_only_one_checkpoint",
            &base_turn_one_header,
            &base_turn_one_body,
            |header| header["retained_checkpoint_count"] = json!(1),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "turn_one_with_seventeen_checkpoints",
            &base_turn_one_header,
            &base_turn_one_body,
            |header| header["retained_checkpoint_count"] = json!(17),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "turn_one_with_257_dispatches",
            &base_turn_one_header,
            &base_turn_one_body,
            |header| header["retained_dispatch_count"] = json!(257),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "malformed_scenario_bundle_hash_hex",
            &base_turn_zero_header,
            &base_turn_zero_body,
            |header| header["scenario_bundle_hash"] = json!("not-64-hex"),
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "uppercase_initial_state_hash_hex",
            &base_turn_zero_header,
            &base_turn_zero_body,
            |header| header["initial_state_hash"] = json!("A".repeat(64)),
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "malformed_body_sha256_hex",
            &base_turn_zero_header,
            &base_turn_zero_body,
            |header| header["body_sha256"] = json!("zzzz"),
            MatchProtocolErrorCode::SerializationError,
        ),
    ];

    for (case_label, base_header, body_json, mutate, expected_code) in cases {
        let mut header_json = base_header.clone();
        mutate(&mut header_json);
        let framed = repack_save_container(&mut header_json, body_json, false);
        let error = MatchSession::inspect_save_header(&framed)
            .expect_err("mutated SaveHeader must fail Step 4");
        assert_eq!(error.code, expected_code, "{case_label}");
    }
}

/// Verifies Step 4 `inspect_save_header` enforces `match_id`/`idempotency_key` grammar (including
/// rejecting `:`/`/` in `match_id` and empty `idempotency_key` while accepting `:`/`/` in
/// `idempotency_key`), byte caps (`InvalidFormat`), and `CINV-3` scanning (`CredentialRejected`)
/// (`G-4`, `INV-3`, `§2.4`).
#[test]
fn save_header_step_4_rejects_bad_identifier_grammar_caps_and_cinv3_secrets() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_turn_one_header, base_turn_one_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "header-id-scan",
        706,
        &[("turn-1-key", vec![ProtocolReplayStep::EndTurn {}])],
    );

    type HeaderMutation = fn(&mut Value);
    let cases: [(&str, HeaderMutation, MatchProtocolErrorCode); 10] = [
        (
            "match_id_with_space",
            |header| header["match_id"] = json!("bad match id"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "match_id_with_colon",
            |header| header["match_id"] = json!("match:1"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "match_id_with_slash",
            |header| header["match_id"] = json!("match/2"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "match_id_with_colon_and_slash",
            |header| header["match_id"] = json!("match:1/2"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "match_id_over_128_bytes",
            |header| header["match_id"] = json!("m".repeat(MAX_MATCH_ID_BYTES + 1)),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "empty_idempotency_key",
            |header| header["idempotency_key"] = json!(""),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "idempotency_key_with_space",
            |header| header["idempotency_key"] = json!("bad key space"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "idempotency_key_over_128_bytes",
            |header| header["idempotency_key"] = json!("k".repeat(MAX_IDEMPOTENCY_KEY_BYTES + 1)),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "match_id_cinv3_secret_prefix",
            |header| header["match_id"] = json!("sk-headerscan1"),
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "idempotency_key_cinv3_url_scheme",
            |header| header["idempotency_key"] = json!("https://relay.example/key"),
            MatchProtocolErrorCode::CredentialRejected,
        ),
    ];

    for (case_label, mutate, expected_code) in cases {
        let mut header_json = base_turn_one_header.clone();
        mutate(&mut header_json);
        let framed = repack_save_container(&mut header_json, &base_turn_one_body, false);
        let error = MatchSession::inspect_save_header(&framed)
            .expect_err("Step 4 header identifier or CINV-3 violation must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
    }

    let mut allowed_key_header = base_turn_one_header;
    allowed_key_header["idempotency_key"] = json!("match-1:turn/1.0_ok");
    let allowed_framed = repack_save_container(&mut allowed_key_header, &base_turn_one_body, false);
    let inspected = MatchSession::inspect_save_header(&allowed_framed)
        .expect("idempotency_key containing ':' and '/' must pass Step 4");
    assert_eq!(
        inspected.idempotency_key.as_deref(),
        Some("match-1:turn/1.0_ok")
    );
}

/// Verifies Step 5 `body_sha256` runs before Step 6 decompression, and Step 6 rejects gzip/zlib
/// wrappers and trailing post-DEFLATE bytes via `decoder.total_in()` with `CompressionError`
/// (`G-2`, `INV-4`).
#[test]
fn save_container_steps_5_and_6_verify_body_sha256_raw_deflate_and_trailing_bytes() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, body_json, _) =
        build_synthetic_turn_zero_save(&scenario, "deflate-checks", 704);
    let plain_body = serde_json::to_vec(&body_json).expect("plain body bytes");
    let valid_deflate = compress_raw_deflate_level_6(&plain_body);

    let mut wrong_sha_header = base_header;
    let wrong_sha_header_bytes = serde_json::to_vec(&wrong_sha_header).expect("header bytes");
    let wrong_sha_frame = pack_raw_save_frame(
        SAVE_CONTAINER_MAGIC,
        SAVE_FORMAT_VERSION,
        &wrong_sha_header_bytes,
        b"corrupted-not-deflate",
    );
    assert_eq!(
        MatchSession::from_save_bytes(scenario.clone(), &wrong_sha_frame)
            .expect_err("bad body_sha256 must fail before decompression")
            .code,
        MatchProtocolErrorCode::HashChainCorrupted
    );

    let gzip_bytes = {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::new(6));
        encoder.write_all(&plain_body).expect("gzip write");
        encoder.finish().expect("gzip finish")
    };
    let zlib_bytes = {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(6));
        encoder.write_all(&plain_body).expect("zlib write");
        encoder.finish().expect("zlib finish")
    };
    let mut deflate_with_trailing_byte = valid_deflate;
    deflate_with_trailing_byte.push(0x00);

    let compression_cases = [
        ("gzip_wrapper_rejected", gzip_bytes),
        ("zlib_wrapper_rejected", zlib_bytes),
        (
            "trailing_byte_after_deflate_eof",
            deflate_with_trailing_byte,
        ),
        (
            "invalid_deflate_stream_with_valid_sha",
            vec![0xFF, 0xFF, 0xFF],
        ),
    ];

    for (case_label, compressed_payload) in compression_cases {
        wrong_sha_header["body_sha256"] =
            Value::String(sha256_digest_hex(&compressed_payload).to_hex());
        let header_bytes = serde_json::to_vec(&wrong_sha_header).expect("header bytes");
        let frame = pack_raw_save_frame(
            SAVE_CONTAINER_MAGIC,
            SAVE_FORMAT_VERSION,
            &header_bytes,
            &compressed_payload,
        );
        let error = MatchSession::from_save_bytes(scenario.clone(), &frame)
            .expect_err("Step 6 must reject non-raw-DEFLATE or trailing bytes");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::CompressionError,
            "{case_label}"
        );
    }
}

/// Verifies Step 6 `Take` cap rejects a valid raw RFC 1951 DEFLATE stream expanding to
/// `MAX_SAVE_BODY_UNCOMPRESSED_BYTES + 1` bytes with `CompressionError` (`G-2`, `§2.4`).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn save_container_step_6_rejects_deflate_stream_exceeding_256_mib_ceiling() {
    use flate2::write::DeflateEncoder;
    use match_protocol::MAX_SAVE_BODY_UNCOMPRESSED_BYTES;

    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (mut header_json, _, _) = build_synthetic_turn_zero_save(&scenario, "deflate-bomb", 705);

    let chunk = vec![b' '; 1_048_576];
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(6));
    let full_chunks = MAX_SAVE_BODY_UNCOMPRESSED_BYTES / chunk.len();
    for _ in 0..full_chunks {
        encoder.write_all(&chunk).expect("write 1 MiB chunk");
    }
    encoder.write_all(b" ").expect("write overflow byte");
    let oversized_deflate = encoder.finish().expect("finish oversized deflate");

    header_json["body_sha256"] = Value::String(sha256_digest_hex(&oversized_deflate).to_hex());
    let header_bytes = serde_json::to_vec(&header_json).expect("header bytes");
    let frame = pack_raw_save_frame(
        SAVE_CONTAINER_MAGIC,
        SAVE_FORMAT_VERSION,
        &header_bytes,
        &oversized_deflate,
    );

    let error = MatchSession::from_save_bytes(scenario, &frame)
        .expect_err("DEFLATE payload exceeding 256 MiB must fail");
    assert_eq!(error.code, MatchProtocolErrorCode::CompressionError);
}

/// Verifies saving and reloading the released `scenarios/europe_atlantic` pack round-trips
/// bit-equally across `to_save_bytes`, `inspect_save_header`, `from_save_bytes`, and
/// `ReplaySession` with buffered raw DEFLATE compression (`G-2`, `INV-1`, `DEC-110`).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn europe_atlantic_pack_save_and_reload_round_trip() {
    use match_protocol::{DEFAULT_REPLAY_CACHE_BYTES, ReplaySession};
    use std::path::Path;

    let pack_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/europe_atlantic");
    let loaded = scenario_schema::load_from_dir(&pack_path).expect("load europe_atlantic pack");
    let scenario =
        StaticScenario::from_bundle(loaded.bundle).expect("construct europe_atlantic scenario");
    let mut session =
        MatchSession::new(scenario.clone(), "ea-roundtrip-01", 7).expect("new ea session");

    for turn_seq in 1..=3_u32 {
        let _ = session
            .end_turn(format!("ea-turn-{turn_seq}"))
            .expect("seal ea turn");
    }

    let save_bytes = session.to_save_bytes().expect("save ea session");
    let header = MatchSession::inspect_save_header(&save_bytes).expect("inspect ea header");
    assert_eq!(header.turn_seq, 3);
    assert_eq!(header.match_id, "ea-roundtrip-01");

    let reloaded = MatchSession::from_save_bytes(scenario.clone(), &save_bytes).expect("reload ea");
    assert_eq!(reloaded.current_turn_seq(), 3);
    assert_eq!(reloaded.state_hash(), session.state_hash());
    assert_eq!(reloaded.latest_chain_hash(), session.latest_chain_hash());

    let mut replay =
        ReplaySession::from_save_bytes(scenario, &save_bytes, DEFAULT_REPLAY_CACHE_BYTES)
            .expect("open ea replay");
    replay.jump_to_turn(1).expect("jump to turn 1");
    assert_eq!(replay.current_turn_seq(), 1);
    replay.jump_to_turn(3).expect("jump back to turn 3");
    assert_eq!(replay.state_hash(), session.state_hash());
}
