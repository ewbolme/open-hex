//! Contract tests for the streaming zero-DOM `CINV-3` credential/URL scanner (normalized key set,
//! true duplicate-key shadowing, allowlisted and benign substring keys, case-insensitive
//! URL/query/auth/prefix/userinfo patterns, benign WWII prose and non-authority `@` controls,
//! strict complete single-value JSON `MemoryEnvelope::payload_utf8` parsing at `serde_json`'s
//! 127/128 recursion boundary with escaped-secret decoding) and all metadata byte caps (`G-4`,
//! `INV-3`, `§2.2.1`, `§2.4`).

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

/// Verifies normalized streaming JSON key scanning rejects all 19 canonical forbidden keys and
/// true duplicate-key shadowing without last-key-wins while allowing token metric keys and benign
/// substring keys (`G-4`, `INV-3`, `§2.4`).
#[test]
fn streaming_raw_json_key_scanner_rejects_all_forbidden_keys_and_duplicate_shadowing() {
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
        ("openai_api_key", r#"{"openai_api_key":"v"}"#),
        ("api_keys_plural", r#"{"api_keys":["v"]}"#),
        (
            "duplicate_key_shadowed_nested_forbidden_key",
            r#"{"section":{"apiKey":"v"},"section":{"safe":"ok"}}"#,
        ),
        (
            "duplicate_key_shadowed_secret_string_value",
            r#"{"note":"sk-live12345","note":"benign"}"#,
        ),
    ];

    for (case_label, payload_utf8) in forbidden_payloads {
        let envelope = make_memory_envelope("allies", "uk", 1, MemoryBankKind::Intel, payload_utf8);
        let error = session
            .set_memory_envelope(&allies_side(), envelope)
            .expect_err("forbidden key or shadowed secret inside payload_utf8 must reject");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::CredentialRejected,
            "{case_label}"
        );
    }

    let allowed_payload = r#"{"input_tokens":100,"output_tokens":50,"cached_input_tokens":25,"secret_orders":"defend","authorized_by":"high_command"}"#;
    let allowed_envelope =
        make_memory_envelope("allies", "uk", 1, MemoryBankKind::Intel, allowed_payload);
    session
        .set_memory_envelope(&allies_side(), allowed_envelope)
        .expect("allowlisted token keys and benign substring keys must pass");
}

/// Verifies string-value scanning rejects URL schemes, query secrets, auth headers,
/// boundary-anchored API-key prefixes, and `userinfo@` URL-authority syntax case-insensitively
/// while accepting benign WWII prose and non-authority `@` controls (`G-4`, `INV-3`, `§2.4`).
#[test]
fn string_value_scanner_rejects_secrets_and_urls_while_accepting_benign_prose() {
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
        ("prefix_gsk_start", "gsk_abcdef0123456789"),
        ("prefix_xai_space", "key xai-abcdef0123456789"),
        ("prefix_github_pat_punct", "(github_pat_abcdef0123456789)"),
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

    let benign_prose = [
        "Deploy task-force north of Brest",
        "Hold the Kursk-Orel salient against counterattack",
        "High Command authorized forward deployment",
        "Deliver secret orders to theater headquarters",
        "Expect only token resistance along the coastal road",
        "contact unit@sector for forward report",
        "//path/dir@tag archival reference",
        "//note user@host space separates authority",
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
            .expect("benign WWII prose and non-authority @ controls must pass");
    }
}

/// Verifies `MemoryEnvelope::payload_utf8` accepts `serde_json`'s 127-bracket maximum nesting
/// depth, rejects 128- and 129-bracket nesting, trailing tokens, and malformed/raw text with
/// `SerializationError`, and decodes escapes (`\/`, `\u002d`) to return `CredentialRejected` on
/// both write and load (`G-4`, `INV-3`, `§2.4`).
#[test]
fn memory_payload_utf8_enforces_strict_json_parsing_and_decoded_escape_scanning() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario.clone(), "cinv3-mem-json", 752).expect("session");

    let depth_127 = format!("{}{}", "[".repeat(127), "]".repeat(127));
    let depth_128 = format!("{}{}", "[".repeat(128), "]".repeat(128));
    let depth_129 = format!("{}{}", "[".repeat(129), "]".repeat(129));

    session
        .set_memory_envelope(
            &allies_side(),
            make_memory_envelope("allies", "uk", 1, MemoryBankKind::Strategic, &depth_127),
        )
        .expect("depth 127 nested JSON must pass serde_json default recursion limit");

    let cases: [(&str, &str, MatchProtocolErrorCode); 7] = [
        (
            "depth_128_overflow",
            &depth_128,
            MatchProtocolErrorCode::SerializationError,
        ),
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

/// Verifies `match_id` and `idempotency_key` enforce exact 128-byte caps, non-empty grammar
/// (forbidding `:`/`/` in `match_id` while permitting them in `idempotency_key`), and `CINV-3`
/// scanning on `MatchSession::new` and `MatchSession::end_turn` (`G-4`, `INV-3`, `§2.2.1`).
#[test]
fn match_id_and_idempotency_key_enforce_byte_caps_and_cinv3() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario.clone(), "m".repeat(MAX_MATCH_ID_BYTES), 753)
        .expect("128-byte match_id must succeed");

    let over_cap_match_id = "m".repeat(MAX_MATCH_ID_BYTES + 1);
    let bad_match_ids = [
        ("over_cap_match_id", over_cap_match_id.as_str()),
        ("empty_match_id", ""),
        ("colon_in_match_id", "match:1"),
        ("slash_in_match_id", "match/2"),
        ("colon_and_slash_in_match_id", "match:1/2"),
    ];
    for (case_label, bad_match_id) in bad_match_ids {
        assert_eq!(
            MatchSession::new(scenario.clone(), bad_match_id, 753)
                .expect_err("invalid match_id must fail")
                .code,
            MatchProtocolErrorCode::InvalidFormat,
            "{case_label}"
        );
    }
    assert_eq!(
        MatchSession::new(scenario, "sk-matchsecret1", 753)
            .expect_err("secret prefix in match_id must fail CINV-3")
            .code,
        MatchProtocolErrorCode::CredentialRejected
    );

    assert_eq!(
        session
            .end_turn("")
            .expect_err("empty idempotency_key")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );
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
    let _ = session
        .end_turn("match-1:turn/1.0_ok")
        .expect("idempotency_key with ':' and '/' must succeed");
}

/// Verifies `StaffDispatchRecord` and `DispatchProvenance` enforce exact byte caps and `CINV-3`
/// scanning across `summary_text`, `provider_id`, `model_id`, and `fallback_cause` (`G-4`,
/// `INV-3`, `§2.2.1`).
#[test]
fn dispatch_and_provenance_enforce_byte_caps_and_cinv3() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario, "dispatch-caps", 754).expect("new session");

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

    let base_dispatch = make_dispatch(
        2,
        1,
        1,
        "allies",
        "uk",
        "uk_high_command",
        "stage_strategic",
        "ok",
    );
    type DispatchMutation = fn(&mut match_protocol::StaffDispatchRecord);
    let cases: [(&str, DispatchMutation, MatchProtocolErrorCode); 7] = [
        (
            "summary_over_cap",
            |record| record.summary_text = "x".repeat(MAX_DISPATCH_TEXT_BYTES + 1),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "provider_over_cap",
            |record| record.provenance.provider_id = "p".repeat(MAX_PROVIDER_OR_MODEL_ID_BYTES + 1),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "model_over_cap",
            |record| record.provenance.model_id = "q".repeat(MAX_PROVIDER_OR_MODEL_ID_BYTES + 1),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "fallback_over_cap",
            |record| {
                record.provenance.fallback_cause = Some("f".repeat(MAX_FALLBACK_CAUSE_BYTES + 1))
            },
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "provider_url",
            |record| record.provenance.provider_id = "https://bad.provider".to_owned(),
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "model_secret_prefix",
            |record| record.provenance.model_id = "sk-modelsecret1".to_owned(),
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "fallback_secret",
            |record| record.provenance.fallback_cause = Some("ghp_leakedtoken".to_owned()),
            MatchProtocolErrorCode::CredentialRejected,
        ),
    ];

    for (case_label, mutate, expected_code) in cases {
        let mut candidate = base_dispatch.clone();
        mutate(&mut candidate);
        let error = session
            .record_staff_dispatch(candidate)
            .expect_err("cap or CINV-3 violation must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
    }
}

/// Verifies standalone `encode_turn_bundle_json` and `decode_turn_bundle_json` reject `CINV-3`
/// secrets in both `PbemTurnBundleHeader::match_id` and `idempotency_key` (`G-3`, `INV-3`).
#[test]
fn pbem_codec_rejects_secret_match_id_and_idempotency_key() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let base_bundle = build_synthetic_turn_one_bundle(
        &scenario,
        "pbem-cap-match",
        755,
        "turn-1",
        vec![ProtocolReplayStep::EndTurn {}],
    );

    type BundleMutation = fn(&mut match_protocol::PbemTurnBundle);
    let cases: [(&str, BundleMutation); 2] = [
        ("secret_idempotency_key", |bundle| {
            bundle.header.idempotency_key = "sk-bundlekey99".to_owned();
        }),
        ("secret_match_id", |bundle| {
            bundle.header.match_id = "sk-matchsecret99".to_owned();
        }),
    ];

    for (case_label, mutate) in cases {
        let mut bundle = base_bundle.clone();
        mutate(&mut bundle);
        assert_eq!(
            MatchSession::encode_turn_bundle_json(&bundle)
                .expect_err("encode_turn_bundle_json must scan header strings")
                .code,
            MatchProtocolErrorCode::CredentialRejected,
            "encode:{case_label}"
        );
        let raw_secret_bundle = serde_json::to_string(&bundle).expect("raw json");
        assert_eq!(
            MatchSession::decode_turn_bundle_json(&raw_secret_bundle)
                .expect_err("decode_turn_bundle_json must scan header strings")
                .code,
            MatchProtocolErrorCode::CredentialRejected,
            "decode:{case_label}"
        );
    }
}

/// Verifies `MemoryEnvelope::payload_utf8` rejects forbidden URLs, `userinfo@`, query secrets,
/// auth headers, and API-key prefixes placed as JSON object keys on both `set_memory_envelope`
/// and `from_save_bytes` Step 12, while benign WWII object keys pass cleanly (`G-4`, `INV-3`,
/// `CODE-002`).
#[test]
fn memory_payload_json_object_keys_reject_secrets_and_urls_on_write_and_load() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session =
        MatchSession::new(scenario.clone(), "cinv3-memory-keys", 756).expect("new session");
    let (base_header, base_body, _) =
        build_synthetic_turn_zero_save(&scenario, "cinv3-memory-keys-load", 756);

    let rejected_key_payloads = [
        (
            "url_with_query_secret_key",
            r#"{"https://api.openai.com/v1?api_key=sk-proj-SECRET123":true}"#,
        ),
        ("query_secret_key", r#"{"relay/path?api_key=secret123":1}"#),
        ("sk_prefix_key", r#"{"sk-proj-SECRET123":1}"#),
        ("aiza_prefix_key", r#"{"AIzaSyD-SECRET-KEY":1}"#),
        ("ghp_prefix_key", r#"{"ghp_1234567890abcdef":1}"#),
        ("auth_header_key", r#"{"Authorization: Bearer eyJ":1}"#),
        (
            "userinfo_authority_key",
            r#"{"//user:pass@relay.internal":1}"#,
        ),
    ];

    for (case_label, payload_utf8) in rejected_key_payloads {
        let envelope = make_memory_envelope("allies", "uk", 1, MemoryBankKind::Intel, payload_utf8);
        let write_error = session
            .set_memory_envelope(&allies_side(), envelope)
            .expect_err("secret JSON object key in payload_utf8 must reject on write");
        assert_eq!(
            write_error.code,
            MatchProtocolErrorCode::CredentialRejected,
            "write:{case_label}"
        );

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
        let framed_save = repack_save_container(&mut header_json, &body_json, true);
        let load_error = MatchSession::from_save_bytes(scenario.clone(), &framed_save)
            .expect_err("secret JSON object key in payload_utf8 must reject on load");
        assert_eq!(
            load_error.code,
            MatchProtocolErrorCode::CredentialRejected,
            "load:{case_label}"
        );
    }

    let benign_payload =
        r#"{"task-force":1,"Kursk-Orel":2,"secret_orders":"hold","token_resistance":true}"#;
    let benign_envelope =
        make_memory_envelope("allies", "uk", 1, MemoryBankKind::Intel, benign_payload);
    session
        .set_memory_envelope(&allies_side(), benign_envelope)
        .expect("benign WWII JSON object keys must pass on write");
    let save_bytes = session.to_save_bytes().expect("save benign memory keys");
    MatchSession::from_save_bytes(scenario, &save_bytes)
        .expect("benign WWII JSON object keys must pass on load");
}

/// Verifies URL-authority `userinfo@` scanning catches 2, 3, 4, and 5 leading slashes while
/// accepting benign non-authority `//path/dir@tag` (`G-4`, `INV-3`, `CODE-006`).
#[test]
fn url_userinfo_scanner_rejects_two_through_five_leading_slashes_and_allows_path_at_tag() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario, "cinv3-slashes", 757).expect("new session");

    let rejected_userinfo_cases = [
        ("two_slashes", "//user:pass@host"),
        ("three_slashes", "///admin:s3cr3t@proxy.internal"),
        ("three_slashes_with_scheme", "ftp:///user:pass@host"),
        ("four_slashes", "////user:pass@host"),
        ("five_slashes", "/////user:pass@host"),
    ];

    for (index, (case_label, candidate_text)) in rejected_userinfo_cases.iter().enumerate() {
        let dispatch = make_dispatch(
            (index + 1) as u32,
            1,
            1,
            "allies",
            "uk",
            "uk_high_command",
            "stage_strategic",
            candidate_text,
        );
        let error = session
            .record_staff_dispatch(dispatch)
            .expect_err("multi-slash userinfo@ pattern must reject");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::CredentialRejected,
            "{case_label}"
        );
    }

    let benign_dispatch = make_dispatch(
        1,
        1,
        1,
        "allies",
        "uk",
        "uk_high_command",
        "stage_strategic",
        "//path/dir@tag",
    );
    session
        .record_staff_dispatch(benign_dispatch)
        .expect("benign //path/dir@tag must pass");
}
