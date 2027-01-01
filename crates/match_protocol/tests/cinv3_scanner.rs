//! Contract tests for the streaming zero-DOM `CINV-3` credential/URL scanner (normalized key set,
//! allowlisted token keys, case-insensitive URL/query/auth/prefix/userinfo patterns, benign WWII
//! prose exemptions, strict complete single-value JSON `MemoryEnvelope::payload_utf8` parsing with
//! depth-129 and trailing-token rejection and escaped-secret decoding) and all metadata byte caps
//! (`G-4`, `INV-3`, `§2.2.1`, `§2.4`).

mod common;

use common::{
    allies_side, build_synthetic_turn_one_bundle, build_synthetic_turn_zero_save, make_dispatch,
    make_memory_envelope, make_provenance, make_raw_memory_envelope_json, repack_save_container,
    sandbox_bundle, sha256_digest_hex,
};
use match_protocol::{
    MAX_DISPATCH_TEXT_BYTES, MAX_FALLBACK_CAUSE_BYTES, MAX_IDEMPOTENCY_KEY_BYTES,
    MAX_MATCH_ID_BYTES, MAX_PROVIDER_OR_MODEL_ID_BYTES, MatchProtocolErrorCode, MatchSession,
    ProtocolReplayStep,
};
use serde_json::json;
use sim_core::{MEMORY_SCHEMA_VERSION, MemoryBankKind, StaticScenario};

/// Verifies normalized streaming JSON key scanning rejects all 19 canonical forbidden keys across
/// camelCase, snake_case, kebab-case, uppercase, nested arrays/objects, and duplicate keys while
/// allowing `input_tokens`, `output_tokens`, and `cached_input_tokens` (`G-4`, `INV-3`, `§2.4`).
#[test]
fn streaming_raw_json_key_scanner_rejects_all_forbidden_keys_and_preserves_allowlisted_token_keys()
{
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario, "cinv3-keys", 750).expect("new session");

    let forbidden_payloads = [
        ("apikey_camel", r#"{"apiKey":"v"}"#),
        (
            "apikey_env",
            r#"{"nested":[{"apiKeyEnv":"OPENAI_API_KEY"}]}"#,
        ),
        ("x_api_key", r#"{"X-API-Key":"v"}"#),
        ("x_goog_api_key", r#"{"x_goog_api_key":"v"}"#),
        ("authorization", r#"{"Authorization":"v"}"#),
        ("proxy_auth", r#"{"proxy-auth":"v"}"#),
        ("bearer", r#"{"Bearer":"v"}"#),
        ("password", r#"{"password":"v"}"#),
        ("passwd", r#"{"PASSWD":"v"}"#),
        ("secret", r#"{"secret":"v"}"#),
        ("access_token", r#"{"access_token":"v"}"#),
        ("refresh_token", r#"{"refresh-token":"v"}"#),
        ("auth_token", r#"{"authToken":"v"}"#),
        ("client_secret", r#"{"client_secret":"v"}"#),
        ("private_key", r#"{"privateKey":"v"}"#),
        ("base_url", r#"{"baseUrl":"local"}"#),
        ("endpoint_url", r#"{"endpoint_url":"local"}"#),
        ("proxy_url", r#"{"proxy-url":"local"}"#),
        ("extra_headers", r#"{"extraHeaders":{}}"#),
        ("unicode_escaped_key", r#"{"api\u005fkey":"v"}"#),
        (
            "duplicate_key_shadowing",
            r#"{"apiKey":"first","benign":"second"}"#,
        ),
    ];

    for (case_label, payload_utf8) in forbidden_payloads {
        let envelope = make_memory_envelope("allies", "uk", 1, MemoryBankKind::Intel, payload_utf8);
        let error = session
            .set_memory_envelope(&allies_side(), envelope)
            .expect_err("forbidden key inside payload_utf8 must reject");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::CredentialRejected,
            "{case_label}"
        );
    }

    // Allowlisted token metric keys must pass cleanly.
    let allowlisted_payload = r#"{"input_tokens":100,"output_tokens":50,"cached_input_tokens":25}"#;
    let allowed_envelope = make_memory_envelope(
        "allies",
        "uk",
        1,
        MemoryBankKind::Intel,
        allowlisted_payload,
    );
    session
        .set_memory_envelope(&allies_side(), allowed_envelope)
        .expect("allowlisted token keys must pass CINV-3 scanner");
}

/// Verifies string-value scanning rejects URL schemes, query secrets, auth headers,
/// boundary-anchored API-key prefixes, and `userinfo@` URL-authority syntax case-insensitively
/// while accepting benign WWII prose (`G-4`, `INV-3`, `§2.4`).
#[test]
fn string_value_scanner_rejects_secrets_and_urls_while_accepting_benign_wwii_prose() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario, "cinv3-values", 751).expect("new session");

    let rejected_values = [
        ("http_scheme", "Reach http://relay.local/turn"),
        ("https_scheme_upper", "Contact HTTPS://api.example.com"),
        ("ws_scheme", "Stream ws://localhost:8080"),
        ("wss_scheme", "Stream WSS://relay.example.net"),
        ("query_key_q", "path?key=abc"),
        ("query_key_amp", "path?a=1&KEY=abc"),
        ("query_token_q", "path?token=abc"),
        ("query_token_amp", "path?a=1&token=abc"),
        ("query_api_key_snake", "path?api_key=abc"),
        ("query_api_key_amp_snake", "path?a=1&api_key=abc"),
        ("query_api_key_kebab", "path?api-key=abc"),
        ("query_api_key_amp_kebab", "path?a=1&api-key=abc"),
        ("query_access_token_q", "path?access_token=abc"),
        ("query_access_token_amp", "path?a=1&access_token=abc"),
        ("header_authorization", "Authorization: opaque"),
        ("header_bearer", "Bearer mytoken123"),
        ("header_api_key", "api-key: 12345"),
        ("header_x_api_key", "X-API-Key: 12345"),
        ("header_x_goog_api_key", "x-goog-api-key: 12345"),
        ("prefix_sk_start", "sk-live12345"),
        ("prefix_sk_punct", "key=(SK-live12345)"),
        ("prefix_aiza_space", "use AIzaSyDummyKey"),
        ("prefix_ghp_punct", "[ghp_dummyToken]"),
        ("userinfo_scheme", "relay://operator:pass@host/path"),
        ("userinfo_schemeless", "//operator@relay.local/path"),
    ];

    for (index, (case_label, secret_text)) in rejected_values.iter().enumerate() {
        let dispatch = make_dispatch(
            (index + 1) as u32,
            1,
            1,
            "allies",
            "uk",
            "uk_high_command",
            "stage_strategic",
            secret_text,
        );
        let error = session
            .record_staff_dispatch(dispatch)
            .expect_err("secret/URL pattern must reject");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::CredentialRejected,
            "{case_label}"
        );
    }

    // Benign WWII prose with substrings like "task-force", "Kursk-Orel", "authorized",
    // "secret orders", and "token resistance" must pass cleanly.
    let benign_prose = [
        "Deploy task-force north of Brest",
        "Hold the Kursk-Orel salient against counterattack",
        "High Command authorized forward deployment",
        "Deliver secret orders to theater headquarters",
        "Expect only token resistance along the coastal road",
    ];
    for (index, prose) in benign_prose.iter().enumerate() {
        let dispatch = make_dispatch(
            (index + 1) as u32,
            1,
            1,
            "allies",
            "uk",
            "uk_high_command",
            "stage_strategic",
            prose,
        );
        session
            .record_staff_dispatch(dispatch)
            .expect("benign WWII prose must pass CINV-3 scanner");
    }
}

/// Verifies `MemoryEnvelope::payload_utf8` requires strict complete single-value JSON parsing
/// (rejecting depth 129, trailing tokens, and malformed/raw text with `SerializationError`) while
/// decoding JSON escapes (`\/`, `\u002d`) to return `CredentialRejected` on both write and load
/// (`G-4`, `INV-3`, `§2.4`).
#[test]
fn memory_payload_utf8_enforces_strict_json_parsing_and_decoded_escape_scanning() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario.clone(), "cinv3-mem-json", 752).expect("session");

    let depth_129 = format!("{}{}", "[".repeat(129), "]".repeat(129));
    let depth_128 = format!("{}{}", "[".repeat(128), "]".repeat(128));

    // Depth 128 valid JSON passes.
    session
        .set_memory_envelope(
            &allies_side(),
            make_memory_envelope("allies", "uk", 1, MemoryBankKind::Strategic, &depth_128),
        )
        .expect("depth 128 JSON must pass");

    let cases: [(&str, &str, MatchProtocolErrorCode); 6] = [
        (
            "depth_129_overflow",
            &depth_129,
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "trailing_second_json_value",
            r#"{"note":"ok"} {"extra":1}"#,
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "malformed_truncated_json",
            r#"{"note":"#,
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "plain_non_json_text_no_fallback",
            "plain wwii briefing without json quotes",
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "escaped_slash_https_url",
            r#"{"url":"https:\/\/relay.example.com"}"#,
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "unicode_escaped_hyphen_sk_prefix",
            r#"{"note":"sk\u002dlive999"}"#,
            MatchProtocolErrorCode::CredentialRejected,
        ),
    ];

    let (base_header, base_body, _) =
        build_synthetic_turn_zero_save(&scenario, "cinv3-mem-load", 752);

    for (case_label, payload_utf8, expected_code) in cases {
        let envelope = make_memory_envelope("allies", "uk", 1, MemoryBankKind::Intel, payload_utf8);
        let write_error = session
            .set_memory_envelope(&allies_side(), envelope)
            .expect_err("write must reject bad payload_utf8");
        assert_eq!(write_error.code, expected_code, "write:{case_label}");

        let mut header_json = base_header.clone();
        let mut body_json = base_body.clone();
        header_json["memory_envelope_count"] = json!(1);
        header_json["memory_schema_version"] = json!(MEMORY_SCHEMA_VERSION);
        body_json["memory_envelopes"] = json!([make_raw_memory_envelope_json(
            MEMORY_SCHEMA_VERSION,
            "allies",
            "uk",
            1,
            MemoryBankKind::Intel,
            payload_utf8,
            sha256_digest_hex(payload_utf8.as_bytes()),
        )]);
        let framed = repack_save_container(&mut header_json, &body_json, true);
        let load_error = MatchSession::from_save_bytes(scenario.clone(), &framed)
            .expect_err("load must reject bad payload_utf8");
        assert_eq!(load_error.code, expected_code, "load:{case_label}");
    }
}

/// Verifies `CINV-3` scanning and exact byte-cap enforcement across `match_id`, `idempotency_key`,
/// `StaffDispatchRecord::summary_text`, `DispatchProvenance::{provider_id,model_id,fallback_cause}`,
/// and standalone `PBEM` bundle encoding/decoding (`G-4`, `INV-3`, `§2.2.1`).
#[test]
fn metadata_byte_caps_and_cinv3_apply_across_identifiers_provenance_and_pbem_codec() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");

    // Exact cap match_id accepted; cap + 1 rejected as InvalidFormat; empty rejected.
    let exact_match_id = "m".repeat(MAX_MATCH_ID_BYTES);
    let mut session = MatchSession::new(scenario.clone(), exact_match_id, 753)
        .expect("128-byte match_id must succeed");
    assert_eq!(
        MatchSession::new(scenario.clone(), "m".repeat(MAX_MATCH_ID_BYTES + 1), 753)
            .expect_err("129-byte match_id")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );
    assert_eq!(
        MatchSession::new(scenario.clone(), "", 753)
            .expect_err("empty match_id")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );

    // Exact caps on summary_text, provider_id, model_id, and fallback_cause accepted.
    let mut exact_cap_dispatch = make_dispatch(
        1,
        1,
        1,
        "allies",
        "uk",
        "uk_high_command",
        "stage_strategic",
        &"x".repeat(MAX_DISPATCH_TEXT_BYTES),
    );
    exact_cap_dispatch.provenance = make_provenance(
        &"p".repeat(MAX_PROVIDER_OR_MODEL_ID_BYTES),
        &"q".repeat(MAX_PROVIDER_OR_MODEL_ID_BYTES),
        Some(&"f".repeat(MAX_FALLBACK_CAUSE_BYTES)),
    );
    session
        .record_staff_dispatch(exact_cap_dispatch)
        .expect("exact-cap dispatch and provenance must succeed");

    // Cap + 1 rejections (`InvalidFormat`) and provenance secret rejections (`CredentialRejected`).
    let mut over_summary = make_dispatch(
        2,
        1,
        1,
        "allies",
        "uk",
        "uk_high_command",
        "stage_strategic",
        &"x".repeat(MAX_DISPATCH_TEXT_BYTES + 1),
    );
    let mut over_provider = make_dispatch(
        2,
        1,
        1,
        "allies",
        "uk",
        "uk_high_command",
        "stage_strategic",
        "ok",
    );
    over_provider.provenance.provider_id = "p".repeat(MAX_PROVIDER_OR_MODEL_ID_BYTES + 1);
    let mut over_model = make_dispatch(
        2,
        1,
        1,
        "allies",
        "uk",
        "uk_high_command",
        "stage_strategic",
        "ok",
    );
    over_model.provenance.model_id = "q".repeat(MAX_PROVIDER_OR_MODEL_ID_BYTES + 1);
    let mut over_fallback = make_dispatch(
        2,
        1,
        1,
        "allies",
        "uk",
        "uk_high_command",
        "stage_strategic",
        "ok",
    );
    over_fallback.provenance.fallback_cause = Some("f".repeat(MAX_FALLBACK_CAUSE_BYTES + 1));
    let mut url_provider = make_dispatch(
        2,
        1,
        1,
        "allies",
        "uk",
        "uk_high_command",
        "stage_strategic",
        "ok",
    );
    url_provider.provenance.provider_id = "https://bad.provider".to_owned();
    let mut secret_fallback = make_dispatch(
        2,
        1,
        1,
        "allies",
        "uk",
        "uk_high_command",
        "stage_strategic",
        "ok",
    );
    secret_fallback.provenance.fallback_cause = Some("ghp_leakedtoken".to_owned());

    let dispatch_cases = [
        (
            "summary_over_cap",
            &mut over_summary,
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "provider_over_cap",
            &mut over_provider,
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "model_over_cap",
            &mut over_model,
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "fallback_over_cap",
            &mut over_fallback,
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "provider_url",
            &mut url_provider,
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "fallback_secret",
            &mut secret_fallback,
            MatchProtocolErrorCode::CredentialRejected,
        ),
    ];
    for (case_label, candidate, expected_code) in dispatch_cases {
        let error = session
            .record_staff_dispatch(candidate.clone())
            .expect_err("cap or CINV-3 violation must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
    }

    // idempotency_key exact cap accepted; cap + 1 and CINV-3 secret rejected on end_turn and PBEM.
    assert_eq!(
        session
            .end_turn("k".repeat(MAX_IDEMPOTENCY_KEY_BYTES + 1))
            .expect_err("129-byte idempotency_key")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );
    assert_eq!(
        session
            .end_turn("https://secret.example/key")
            .expect_err("URL in idempotency_key")
            .code,
        MatchProtocolErrorCode::CredentialRejected
    );
    let _ = session
        .end_turn("k".repeat(MAX_IDEMPOTENCY_KEY_BYTES))
        .expect("128-byte idempotency_key must succeed");

    let mut bundle = build_synthetic_turn_one_bundle(
        &scenario,
        "pbem-cap-match",
        754,
        "turn-1",
        vec![ProtocolReplayStep::EndTurn {}],
    );
    bundle.header.idempotency_key = "sk-bundlekey99".to_owned();
    assert_eq!(
        MatchSession::encode_turn_bundle_json(&bundle)
            .expect_err("encode_turn_bundle_json must scan idempotency_key")
            .code,
        MatchProtocolErrorCode::CredentialRejected
    );
    let raw_secret_bundle = serde_json::to_string(&bundle).expect("raw json");
    assert_eq!(
        MatchSession::decode_turn_bundle_json(&raw_secret_bundle)
            .expect_err("decode_turn_bundle_json must scan idempotency_key")
            .code,
        MatchProtocolErrorCode::CredentialRejected
    );
}
