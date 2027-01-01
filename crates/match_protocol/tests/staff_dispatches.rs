//! Contract tests for sliding-window [`StaffDispatchRecord`] retention (`<= 256`, FIFO eviction),
//! slug-only `RoleId`/`StageId` validation, Cut 7 `DispatchProvenance` round-tripping, turn-owner
//! and `turn_seq`/`campaign_turn` boundaries on write and load, Step 13 byte-cap and `CINV-3`
//! load checks, side filtering, and sealed-victory-gated `all_staff_dispatches` (`G-2`, `G-5`,
//! `INV-2`, `INV-3`, `INV-5`).

mod common;

use common::{
    allies_side, axis_side, build_genuinely_poisoned_session, build_synthetic_multi_turn_save,
    make_dispatch, make_provenance, mid_turn_victory_action, mid_turn_victory_bundle,
    repack_save_container, sandbox_bundle, turn_zero_victory_bundle,
};
use match_protocol::{
    MAX_DISPATCH_TEXT_BYTES, MAX_FALLBACK_CAUSE_BYTES, MAX_PROVIDER_OR_MODEL_ID_BYTES,
    MAX_RETAINED_STAFF_DISPATCHES, MatchProtocolErrorCode, MatchSession, ProtocolReplayStep,
    StaffDispatchRecord,
};
use serde_json::{Value, json};
use sim_core::StaticScenario;

/// Verifies FIFO sliding-window eviction caps retained dispatches at 256, accepts slug-only
/// `RoleId`/`StageId` values absent from `role_topology()`, and round-trips Cut 7
/// `DispatchProvenance` through `SaveContainer` (`G-2`, `INV-5`).
#[test]
fn staff_dispatches_evict_oldest_fifo_accept_custom_slugs_and_round_trip_provenance() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session =
        MatchSession::new(scenario.clone(), "dispatch-fifo", 730).expect("new session");
    let _ = session.end_turn("turn-1").expect("seal turn 1");

    for sequence in 1..=260_u32 {
        let mut dispatch = make_dispatch(
            sequence,
            1,
            1,
            "allies",
            "uk",
            "custom_non_topology_role",
            "custom_non_topology_stage",
            &format!("Dispatch number {sequence}"),
        );
        if sequence == 260 {
            dispatch.provenance =
                make_provenance("openai-local", "gpt-staff-v1", Some("timeout_fallback"));
        }
        session
            .record_staff_dispatch(dispatch)
            .expect("custom slug dispatch must succeed");
    }

    let allies_dispatches = session.staff_dispatches_for_side(&allies_side());
    assert_eq!(allies_dispatches.len(), MAX_RETAINED_STAFF_DISPATCHES);
    assert_eq!(allies_dispatches.first().expect("first").sequence, 5);
    assert_eq!(allies_dispatches.last().expect("last").sequence, 260);
    assert_eq!(
        allies_dispatches
            .last()
            .expect("last")
            .provenance
            .fallback_cause
            .as_deref(),
        Some("timeout_fallback")
    );
    assert!(
        allies_dispatches
            .last()
            .expect("last")
            .provenance
            .fallback_used
    );
    assert!(session.staff_dispatches_for_side(&axis_side()).is_empty());

    let save_bytes = session.to_save_bytes().expect("save 256 dispatches");
    let header = MatchSession::inspect_save_header(&save_bytes).expect("inspect header");
    assert_eq!(header.retained_dispatch_count, 256);

    let reloaded = MatchSession::from_save_bytes(scenario, &save_bytes).expect("reload save");
    let reloaded_allies = reloaded.staff_dispatches_for_side(&allies_side());
    assert_eq!(reloaded_allies.len(), 256);
    assert_eq!(reloaded_allies[0].sequence, 5);
    assert_eq!(reloaded_allies[255].sequence, 260);
    assert_eq!(
        reloaded_allies[255].provenance.fallback_cause.as_deref(),
        Some("timeout_fallback")
    );
}

/// Verifies `record_staff_dispatch` rejects non-monotonic sequence, `turn_seq == 0`, out-of-range
/// `turn_seq`, `campaign_turn` mismatches, unknown power / side mismatches, and sealed/open
/// turn-owner attribution mismatches with `InvalidBoundary` (`G-5`, `INV-2`, `INV-5`).
#[test]
fn record_staff_dispatch_rejects_sequence_turn_campaign_side_and_owner_mismatches() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario, "dispatch-guards", 731).expect("new session");
    let _ = session.end_turn("turn-1").expect("seal turn 1 UK");
    session
        .record_staff_dispatch(make_dispatch(
            10,
            1,
            1,
            "allies",
            "uk",
            "uk_high_command",
            "stage_strategic",
            "Valid baseline sealed UK dispatch",
        ))
        .expect("baseline dispatch");

    let cases = [
        (
            "duplicate_sequence",
            make_dispatch(
                10,
                1,
                1,
                "allies",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "Dup",
            ),
        ),
        (
            "decreasing_sequence",
            make_dispatch(
                9,
                1,
                1,
                "allies",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "Dec",
            ),
        ),
        (
            "turn_seq_zero",
            make_dispatch(
                11,
                0,
                1,
                "allies",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "Zero",
            ),
        ),
        (
            "turn_seq_beyond_open_turn",
            make_dispatch(
                11,
                3,
                1,
                "allies",
                "usa",
                "usa_high_command",
                "stage_strategic",
                "Skip",
            ),
        ),
        (
            "campaign_turn_zero",
            make_dispatch(
                11,
                1,
                0,
                "allies",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "CT0",
            ),
        ),
        (
            "campaign_turn_mismatch",
            make_dispatch(
                11,
                1,
                2,
                "allies",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "CT2",
            ),
        ),
        (
            "unknown_major_power",
            make_dispatch(
                11,
                1,
                1,
                "allies",
                "atlantis",
                "uk_high_command",
                "stage_strategic",
                "Unk",
            ),
        ),
        (
            "immutable_side_mismatch",
            make_dispatch(
                11,
                1,
                1,
                "axis",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "Side",
            ),
        ),
        (
            "sealed_turn_owner_mismatch",
            make_dispatch(
                11,
                1,
                1,
                "allies",
                "usa",
                "usa_high_command",
                "stage_strategic",
                "Owner",
            ),
        ),
        (
            "open_turn_owner_mismatch",
            make_dispatch(
                11,
                2,
                1,
                "allies",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "Open",
            ),
        ),
        (
            "open_turn_campaign_turn_mismatch",
            make_dispatch(
                11,
                2,
                2,
                "allies",
                "usa",
                "usa_high_command",
                "stage_strategic",
                "OpenCT2",
            ),
        ),
    ];

    for (case_label, bad_dispatch) in cases {
        let error = session
            .record_staff_dispatch(bad_dispatch)
            .expect_err("invalid dispatch must fail");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::InvalidBoundary,
            "{case_label}"
        );
    }
    assert_eq!(session.staff_dispatches_for_side(&allies_side()).len(), 1);
}

/// Verifies `SaveContainer` Step 13 rejects out-of-range `turn_seq`, non-monotonic `sequence`,
/// `campaign_turn` mismatch, turn-owner mismatch, unknown `major_power_id`, and immutable `side_id`
/// mismatch on load with `InvalidBoundary` (`G-2`, `INV-4`, `§2.4`).
#[test]
fn save_container_step_13_rejects_corrupt_dispatch_attribution_sequence_and_bounds() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "dispatch-load-step13",
        732,
        &[("turn-1-key", vec![ProtocolReplayStep::EndTurn {}])],
    );

    let cases: [(&str, Value); 9] = [
        (
            "turn_seq_zero_on_load",
            json!([make_dispatch(
                1,
                0,
                1,
                "allies",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "Zero"
            )]),
        ),
        (
            "turn_seq_beyond_header_on_load",
            json!([make_dispatch(
                1,
                2,
                1,
                "allies",
                "usa",
                "usa_high_command",
                "stage_strategic",
                "Future"
            )]),
        ),
        (
            "campaign_turn_mismatch_on_load",
            json!([make_dispatch(
                1,
                1,
                2,
                "allies",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "CT"
            )]),
        ),
        (
            "turn_owner_mismatch_on_load",
            json!([make_dispatch(
                1,
                1,
                1,
                "axis",
                "germany",
                "germany_high_command",
                "stage_strategic",
                "WrongOwner"
            )]),
        ),
        (
            "same_side_cross_power_owner_mismatch_on_load",
            json!([make_dispatch(
                1,
                1,
                1,
                "allies",
                "usa",
                "usa_high_command",
                "stage_strategic",
                "SameSideWrongPower"
            )]),
        ),
        (
            "unknown_major_power_on_load",
            json!([make_dispatch(
                1,
                1,
                1,
                "allies",
                "atlantis",
                "uk_high_command",
                "stage_strategic",
                "Unknown"
            )]),
        ),
        (
            "immutable_side_mismatch_on_load",
            json!([make_dispatch(
                1,
                1,
                1,
                "axis",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "BadSide"
            )]),
        ),
        (
            "non_monotonic_sequence_on_load",
            json!([
                make_dispatch(
                    2,
                    1,
                    1,
                    "allies",
                    "uk",
                    "uk_high_command",
                    "stage_strategic",
                    "Two"
                ),
                make_dispatch(
                    2,
                    1,
                    1,
                    "allies",
                    "uk",
                    "uk_high_command",
                    "stage_strategic",
                    "Dup"
                ),
            ]),
        ),
        (
            "decreasing_sequence_on_load",
            json!([
                make_dispatch(
                    2,
                    1,
                    1,
                    "allies",
                    "uk",
                    "uk_high_command",
                    "stage_strategic",
                    "Two"
                ),
                make_dispatch(
                    1,
                    1,
                    1,
                    "allies",
                    "uk",
                    "uk_high_command",
                    "stage_strategic",
                    "One"
                ),
            ]),
        ),
    ];

    for (case_label, dispatches_json) in cases {
        let mut header_json = base_header.clone();
        let mut body_json = base_body.clone();
        let dispatch_count = dispatches_json.as_array().expect("array").len() as u32;
        header_json["retained_dispatch_count"] = json!(dispatch_count);
        body_json["staff_dispatches"] = dispatches_json;
        let framed = repack_save_container(&mut header_json, &body_json, true);

        let error = MatchSession::from_save_bytes(scenario.clone(), &framed)
            .expect_err("Step 13 invalid dispatch must fail");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::InvalidBoundary,
            "{case_label}"
        );
    }
}

/// Verifies `SaveContainer` Step 13 enforces metadata byte caps (`InvalidFormat`) and `CINV-3`
/// scanning (`CredentialRejected`) across loaded `summary_text` and `DispatchProvenance` fields
/// (`G-2`, `INV-3`, `§2.4`).
#[test]
fn save_container_step_13_rejects_over_cap_and_cinv3_secret_dispatches() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "dispatch-load-caps",
        736,
        &[("turn-1-key", vec![ProtocolReplayStep::EndTurn {}])],
    );
    let base_dispatch = make_dispatch(
        1,
        1,
        1,
        "allies",
        "uk",
        "uk_high_command",
        "stage_strategic",
        "Valid text",
    );

    type DispatchMutation = fn(&mut StaffDispatchRecord);
    let cases: [(&str, DispatchMutation, MatchProtocolErrorCode); 8] = [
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
            "summary_url_secret",
            |record| record.summary_text = "Fetch https://relay.example/turn".to_owned(),
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "provider_url_secret",
            |record| record.provenance.provider_id = "http://internal.endpoint".to_owned(),
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "model_api_key_secret",
            |record| record.provenance.model_id = "AIzaSyLeakedModelKey".to_owned(),
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "fallback_api_key_secret",
            |record| record.provenance.fallback_cause = Some("sk-leakedfallback".to_owned()),
            MatchProtocolErrorCode::CredentialRejected,
        ),
    ];

    for (case_label, mutate, expected_code) in cases {
        let mut candidate = base_dispatch.clone();
        mutate(&mut candidate);
        let mut header_json = base_header.clone();
        let mut body_json = base_body.clone();
        header_json["retained_dispatch_count"] = json!(1);
        body_json["staff_dispatches"] = json!([candidate]);
        let framed = repack_save_container(&mut header_json, &body_json, true);

        let error = MatchSession::from_save_bytes(scenario.clone(), &framed)
            .expect_err("Step 13 cap or CINV-3 dispatch violation must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
    }
}

/// Verifies poisoned sessions reject both `record_staff_dispatch` and `all_staff_dispatches` with
/// `SessionPoisoned` (`G-5`, `G-7`).
#[test]
fn poisoned_session_rejects_dispatch_write_and_cross_side_read() {
    let (_, mut poisoned_session, _) =
        build_genuinely_poisoned_session("dispatch-poison", 733, false, false);
    assert_eq!(
        poisoned_session
            .record_staff_dispatch(make_dispatch(
                5,
                1,
                1,
                "allies",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "Poison write",
            ))
            .expect_err("poisoned dispatch write")
            .code,
        MatchProtocolErrorCode::SessionPoisoned
    );
    assert_eq!(
        poisoned_session
            .all_staff_dispatches()
            .expect_err("poisoned all_staff_dispatches")
            .code,
        MatchProtocolErrorCode::SessionPoisoned
    );
}

/// Verifies Turn-0 instant victory rejects open-turn `turn_seq == 1` dispatches with
/// `InvalidBoundary` while unlocking `all_staff_dispatches` (`G-5`, `INV-2`, `§2.2.5`).
#[test]
fn turn_zero_victory_rejects_open_turn_dispatch_and_unlocks_cross_side_read() {
    let turn_zero_scenario =
        StaticScenario::from_bundle(turn_zero_victory_bundle()).expect("turn-0 victory scenario");
    let mut turn_zero_session =
        MatchSession::new(turn_zero_scenario, "dispatch-t0-win", 734).expect("t0 win session");
    assert_eq!(
        turn_zero_session
            .record_staff_dispatch(make_dispatch(
                1,
                1,
                1,
                "allies",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "Post turn-0 victory write",
            ))
            .expect_err("Turn-0 instant victory must reject open-turn dispatch")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    assert!(
        turn_zero_session
            .all_staff_dispatches()
            .expect("sealed Turn-0 victory unlocks all_staff_dispatches")
            .is_empty()
    );
}

/// Verifies `all_staff_dispatches` stays blocked while non-terminal or unsealed mid-turn victory,
/// unlocks after `seal_terminal_turn`, and rejects `turn_seq > current_turn_seq` post-seal (`G-5`,
/// `INV-2`, `§2.2.5`).
#[test]
fn mid_turn_victory_gates_cross_side_dispatches_until_sealed() {
    let victory_scenario =
        StaticScenario::from_bundle(mid_turn_victory_bundle()).expect("mid-turn victory scenario");
    let mut session =
        MatchSession::new(victory_scenario, "dispatch-mid-win", 735).expect("mid-win session");
    assert_eq!(
        session
            .all_staff_dispatches()
            .expect_err("non-terminal all_staff_dispatches")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    session
        .record_staff_dispatch(make_dispatch(
            1,
            1,
            1,
            "allies",
            "uk",
            "uk_high_command",
            "stage_strategic",
            "UK pre-victory dispatch",
        ))
        .expect("record open UK dispatch");
    let _ = session
        .apply_action(&mid_turn_victory_action())
        .expect("trigger mid-turn victory");
    assert_eq!(
        session
            .all_staff_dispatches()
            .expect_err("unsealed mid-turn victory must block all_staff_dispatches")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    let _ = session
        .seal_terminal_turn("seal-mid-win")
        .expect("seal terminal turn");
    assert_eq!(
        session
            .record_staff_dispatch(make_dispatch(
                2,
                2,
                1,
                "allies",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "Past sealed victory",
            ))
            .expect_err("sealed victory must reject turn_seq > current_turn_seq")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    let all_dispatches = session
        .all_staff_dispatches()
        .expect("sealed victory unlocks all_staff_dispatches");
    assert_eq!(all_dispatches.len(), 1);
    assert_eq!(all_dispatches[0].summary_text, "UK pre-victory dispatch");
}

/// Verifies `role_id` and `stage_id` slugs carrying lowercase forbidden API-key prefixes reject
/// with `CredentialRejected` on both `record_staff_dispatch` and `from_save_bytes` Step 13,
/// while benign custom slugs pass cleanly (`G-4`, `INV-3`, `CODE-007`).
#[test]
fn dispatch_role_id_and_stage_id_reject_lowercase_forbidden_token_prefixes_on_write_and_load() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session =
        MatchSession::new(scenario.clone(), "dispatch-slug-cinv3", 737).expect("new session");
    let _ = session.end_turn("turn-1").expect("seal turn 1");

    let (base_header, base_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "dispatch-slug-cinv3-load",
        737,
        &[("turn-1-key", vec![ProtocolReplayStep::EndTurn {}])],
    );

    let forbidden_slug_cases = [
        (
            "role_id_sk_prefix",
            "sk-live1234567890abcdef",
            "stage_strategic",
        ),
        (
            "role_id_ghp_prefix",
            "ghp_1234567890abcdefghij",
            "stage_strategic",
        ),
        ("role_id_aiza_prefix", "aizasy1234567890", "stage_strategic"),
        (
            "stage_id_sk_prefix",
            "uk_high_command",
            "sk-live1234567890abcdef",
        ),
        (
            "stage_id_ghp_prefix",
            "uk_high_command",
            "ghp_1234567890abcdefghij",
        ),
        (
            "stage_id_aiza_prefix",
            "uk_high_command",
            "aizasy1234567890",
        ),
    ];

    for (case_label, role_slug, stage_slug) in forbidden_slug_cases {
        let forbidden_dispatch = make_dispatch(
            1,
            1,
            1,
            "allies",
            "uk",
            role_slug,
            stage_slug,
            "Hold the line",
        );
        let write_error = session
            .record_staff_dispatch(forbidden_dispatch.clone())
            .expect_err("forbidden prefix in role_id or stage_id must reject on write");
        assert_eq!(
            write_error.code,
            MatchProtocolErrorCode::CredentialRejected,
            "write:{case_label}"
        );

        let mut header_json = base_header.clone();
        let mut body_json = base_body.clone();
        header_json["retained_dispatch_count"] = json!(1);
        body_json["staff_dispatches"] = json!([forbidden_dispatch]);
        let framed = repack_save_container(&mut header_json, &body_json, true);
        let load_error = MatchSession::from_save_bytes(scenario.clone(), &framed)
            .expect_err("forbidden prefix in role_id or stage_id must reject on load");
        assert_eq!(
            load_error.code,
            MatchProtocolErrorCode::CredentialRejected,
            "load:{case_label}"
        );
    }

    let benign_dispatch = make_dispatch(
        1,
        1,
        1,
        "allies",
        "uk",
        "task-force_commander",
        "stage_operational_alpha",
        "Hold the coastal road",
    );
    session
        .record_staff_dispatch(benign_dispatch)
        .expect("benign role_id and stage_id slugs must pass on write");
    let save_bytes = session
        .to_save_bytes()
        .expect("save benign custom dispatch slugs");
    MatchSession::from_save_bytes(scenario, &save_bytes)
        .expect("benign role_id and stage_id slugs must pass on load");
}
