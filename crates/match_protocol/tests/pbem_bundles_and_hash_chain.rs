//! Contract tests for relay-ready [`PbemTurnBundle`] export/import, domain-tagged `SHA-256`
//! hash-chain verification (`§2.2.4`), symmetric `MAX_PBEM_BUNDLE_BYTES` limits, strict private
//! state exclusions (`CINV-2`), idempotent re-import (`AlreadyApplied` vs `IdempotencyConflict`),
//! and `import_turn_bundle` Steps 1–8 error precedence with byte-identical rollback (`G-3`, `G-4`,
//! `G-5`, `INV-1`, `INV-2`, `INV-4`).

mod common;

use common::{
    allies_side, alternate_sandbox_bundle, apply_protocol_steps_on_session, axis_side,
    build_genuinely_poisoned_session, build_synthetic_turn_one_bundle,
    compute_expected_genesis_chain_hash, compute_expected_turn_chain_hash, make_dispatch,
    make_memory_envelope, mid_turn_victory_action, mid_turn_victory_bundle, multi_domain_bundle,
    multi_domain_three_turns, sandbox_bundle, slug,
};
use match_protocol::{
    ImportBundleOutcome, MAX_PBEM_BUNDLE_BYTES, MatchProtocolErrorCode, MatchSession,
    PROTOCOL_VERSION, PbemTurnBundle, ProtocolReplayStep,
};
use serde_json::json;
use sim_core::{
    CANONICAL_HASH_VERSION, DigestHex, GroundAction, HexCoord, MemoryBankKind, PlayableSide,
    RULESET_VERSION, SCHEMA_VERSION, StaticScenario, TurnAction, WorldStateHash,
};

/// Recomputes `bundle.header.chain_hash` using the independent `§2.2.4` binary SHA-256 oracle.
fn refresh_bundle_chain_hash(bundle: &mut PbemTurnBundle) {
    bundle.header.chain_hash = compute_expected_turn_chain_hash(
        bundle.header.prev_chain_hash,
        bundle.header.turn_seq,
        bundle.header.campaign_turn,
        bundle.header.active_side,
        &bundle.header.active_power,
        &bundle.header.idempotency_key,
        bundle.header.prev_state_hash,
        bundle.header.post_state_hash,
        &bundle.steps,
    );
}

/// Verifies multi-turn multi-domain `PbemTurnBundle` export/import achieves bit-identical peer
/// replay parity, matches the independent `§2.2.4` domain-tagged `SHA-256` hash-chain oracle,
/// excludes all private sender dispatches/memories, and preserves receiver local state (`G-3`,
/// `INV-1`, `INV-2`).
#[test]
fn pbem_bundles_match_hash_chain_oracle_exclude_private_state_and_preserve_receiver_locals() {
    let scenario = StaticScenario::from_bundle(multi_domain_bundle()).expect("multi-domain");
    let mut sender = MatchSession::new(scenario.clone(), "pbem-parity-01", 602).expect("sender");
    let mut receiver =
        MatchSession::new(scenario.clone(), "pbem-parity-01", 602).expect("receiver");

    let expected_genesis = compute_expected_genesis_chain_hash(
        scenario.bundle_hash(),
        "pbem-parity-01",
        602,
        sender.initial_state_hash(),
    );
    assert_eq!(sender.latest_chain_hash(), expected_genesis);

    // Seed private sender state and private receiver state to prove CINV-2 separation.
    let sender_secret_note = "PRIVATE_UK_DISPATCH_TEXT_NEVER_EXPORTED";
    let sender_memory_note = r#"{"private_uk_plan":"OVERLORD_INTERNAL"}"#;
    sender
        .set_memory_envelope(
            &allies_side(),
            make_memory_envelope(
                "allies",
                "uk",
                1,
                MemoryBankKind::Strategic,
                sender_memory_note,
            ),
        )
        .expect("sender memory");
    let receiver_memory = make_memory_envelope(
        "axis",
        "germany",
        1,
        MemoryBankKind::Intel,
        r#"{"local_axis_note":"keep_across_import"}"#,
    );
    receiver
        .set_memory_envelope(&axis_side(), receiver_memory.clone())
        .expect("receiver local memory");

    let turns = multi_domain_three_turns();
    let mut expected_prev_chain = expected_genesis;
    let mut expected_prev_state = sender.initial_state_hash();

    for (turn_index, steps) in turns.iter().enumerate() {
        let turn_seq = (turn_index + 1) as u32;
        let campaign_turn = sender.turn();
        let active_side = sender.active_side();
        let active_power = sender.active_power().clone();

        if turn_seq == 1 {
            sender
                .record_staff_dispatch(make_dispatch(
                    1,
                    1,
                    1,
                    "allies",
                    "uk",
                    "uk_high_command",
                    "stage_strategic",
                    sender_secret_note,
                ))
                .expect("sender private dispatch");
        }

        apply_protocol_steps_on_session(&mut sender, steps);
        let idempotency_key = format!("pbem-turn-{turn_seq}");
        let (_, bundle) = sender
            .end_turn(idempotency_key.clone())
            .expect("sender end_turn");

        let expected_chain = compute_expected_turn_chain_hash(
            expected_prev_chain,
            turn_seq,
            campaign_turn,
            active_side,
            &active_power,
            &idempotency_key,
            expected_prev_state,
            sender.state_hash(),
            steps,
        );
        assert_eq!(bundle.header.prev_chain_hash, expected_prev_chain);
        assert_eq!(bundle.header.chain_hash, expected_chain);
        assert_eq!(sender.latest_chain_hash(), expected_chain);
        assert_eq!(
            sender.export_turn_bundle(turn_seq).expect("export bundle"),
            bundle
        );

        let bundle_json =
            MatchSession::encode_turn_bundle_json(&bundle).expect("encode bundle JSON");
        assert!(!bundle_json.contains(sender_secret_note));
        assert!(!bundle_json.contains("OVERLORD_INTERNAL"));
        assert!(!bundle_json.contains("memory_schema_version"));
        assert!(!bundle_json.contains("staff_dispatches"));
        assert!(!bundle_json.contains("memory_envelopes"));
        assert!(!bundle_json.contains("checkpoints"));

        assert_eq!(
            receiver
                .import_turn_bundle_json(&bundle_json)
                .expect("receiver imports turn bundle"),
            ImportBundleOutcome::Applied
        );
        assert_eq!(receiver.state_hash(), sender.state_hash());
        assert_eq!(receiver.latest_chain_hash(), sender.latest_chain_hash());
        assert_eq!(receiver.current_turn_seq(), turn_seq);

        expected_prev_chain = expected_chain;
        expected_prev_state = sender.state_hash();
    }

    // Export of unknown turns (0 or future) returns UnknownTurn.
    assert_eq!(
        sender
            .export_turn_bundle(0)
            .expect_err("turn 0 export")
            .code,
        MatchProtocolErrorCode::UnknownTurn
    );
    assert_eq!(
        sender
            .export_turn_bundle(4)
            .expect_err("turn 4 export")
            .code,
        MatchProtocolErrorCode::UnknownTurn
    );

    // Receiver's local memory envelope survived every Applied import intact.
    assert_eq!(
        receiver
            .memory_envelope(&axis_side(), &slug("germany"), MemoryBankKind::Intel)
            .expect("receiver local memory survives"),
        Some(&receiver_memory)
    );
}

/// Verifies standalone `decode_turn_bundle_json` and `encode_turn_bundle_json` enforce symmetric
/// `MAX_PBEM_BUNDLE_BYTES` caps, exact version checks (including rejecting `memory_schema_version`
/// as an unknown field), streaming `CINV-3` key precedence, and identifier grammar (`G-3`, `G-4`,
/// `INV-3`, `INV-4`).
#[test]
fn standalone_pbem_json_codec_enforces_size_caps_versions_streaming_keys_and_deny_unknown_fields() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let valid_bundle = build_synthetic_turn_one_bundle(
        &scenario,
        "pbem-codec",
        770,
        "key-1",
        vec![ProtocolReplayStep::EndTurn {}],
    );
    let valid_json = serde_json::to_string(&valid_bundle).expect("valid bundle json");
    let mut valid_value: serde_json::Value =
        serde_json::from_str(&valid_json).expect("valid bundle value");

    // 1. Symmetric MAX_PBEM_BUNDLE_BYTES cap on decode pre-parse and outbound encode.
    let oversized_decode_input = " ".repeat(MAX_PBEM_BUNDLE_BYTES + 1);
    assert_eq!(
        MatchSession::decode_turn_bundle_json(&oversized_decode_input)
            .expect_err("oversized PBEM JSON decode")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );

    let mut oversized_bundle = valid_bundle.clone();
    // Each `{"kind":"begin_stage2"}` + comma is 24 bytes -> 700_000 steps exceeds 16 MiB.
    oversized_bundle.steps = vec![ProtocolReplayStep::BeginStage2 {}; 700_000];
    assert_eq!(
        MatchSession::encode_turn_bundle_json(&oversized_bundle)
            .expect_err("oversized PBEM JSON encode")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );

    // 2. Table-driven Step 2 decode rejections & precedence.
    let mut forbidden_and_future = valid_value.clone();
    forbidden_and_future["header"]["protocol_version"] = json!("2.0");
    forbidden_and_future["header"]["apiKey"] = json!("x");

    let mut future_with_unknown = valid_value.clone();
    future_with_unknown["header"]["schema_version"] = json!("2.0");
    future_with_unknown["header"]["future_field"] = json!(true);

    let mut wrong_ruleset = valid_value.clone();
    wrong_ruleset["header"]["ruleset_version"] = json!("2.0");

    let mut wrong_canonical_hash = valid_value.clone();
    wrong_canonical_hash["header"]["canonical_hash_version"] = json!("2.0");

    let mut disallowed_memory_version = valid_value.clone();
    disallowed_memory_version["header"]["memory_schema_version"] = json!("1.0");

    let mut unknown_top_field = valid_value.clone();
    unknown_top_field["extra_root"] = json!(1);

    let mut unknown_step_field = valid_value.clone();
    unknown_step_field["steps"][0]["extra_step"] = json!(1);

    let mut bad_match_id = valid_value.clone();
    bad_match_id["header"]["match_id"] = json!("bad match id");

    valid_value["header"]["idempotency_key"] = json!("bad key space");

    let decode_cases = [
        (
            "forbidden_key_beats_future_version",
            forbidden_and_future.to_string(),
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "future_version_beats_unknown_field",
            future_with_unknown.to_string(),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "wrong_ruleset_version",
            wrong_ruleset.to_string(),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "wrong_canonical_hash_version",
            wrong_canonical_hash.to_string(),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "memory_schema_version_disallowed_on_pbem_header",
            disallowed_memory_version.to_string(),
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "unknown_top_level_field",
            unknown_top_field.to_string(),
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "unknown_step_field",
            unknown_step_field.to_string(),
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "bad_match_id_grammar",
            bad_match_id.to_string(),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "bad_idempotency_key_grammar",
            valid_value.to_string(),
            MatchProtocolErrorCode::InvalidFormat,
        ),
    ];

    for (case_label, raw_json, expected_code) in decode_cases {
        let error = MatchSession::decode_turn_bundle_json(&raw_json)
            .expect_err("invalid PBEM JSON must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
    }

    // Malformed JSON falls through to SerializationError; duplicate protocol_version key caught.
    assert_eq!(
        MatchSession::decode_turn_bundle_json("{bad json")
            .expect_err("malformed PBEM JSON")
            .code,
        MatchProtocolErrorCode::SerializationError
    );
    let shadowed_pbem = valid_json.replacen(
        r#""protocol_version":"1.0""#,
        r#""protocol_version":"2.0","protocol_version":"1.0""#,
        1,
    );
    assert_eq!(
        MatchSession::decode_turn_bundle_json(&shadowed_pbem)
            .expect_err("duplicate protocol_version key must not be shadowed")
            .code,
        MatchProtocolErrorCode::IncompatibleVersion
    );

    // Standalone encode_turn_bundle_json rejects bad match_id grammar with InvalidFormat.
    let mut bad_encode_bundle = valid_bundle;
    bad_encode_bundle.header.match_id = "bad match id".to_owned();
    assert_eq!(
        MatchSession::encode_turn_bundle_json(&bad_encode_bundle)
            .expect_err("encode bad match_id")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );
}

/// Verifies `import_turn_bundle` Steps 1 and 3–8 error precedence, duplicate `AlreadyApplied`
/// idempotency (mid-turn and post-victory) vs `IdempotencyConflict`, Step 1 `SessionPoisoned`
/// ahead of duplicates, Step 5 `HashChainCorrupted` ahead of duplicates, and byte-identical
/// rollback on every failure (`G-3`, `G-5`, `INV-4`).
#[test]
fn import_turn_bundle_enforces_steps_1_through_8_precedence_idempotency_and_zero_mutation() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let other_scenario =
        StaticScenario::from_bundle(alternate_sandbox_bundle()).expect("alternate scenario");

    let mut sender = MatchSession::new(scenario.clone(), "pbem-prec", 771).expect("sender");
    let (_, turn1_bundle) = sender.end_turn("turn-1-key").expect("sender turn 1");
    let (_, turn2_bundle) = sender.end_turn("turn-2-key").expect("sender turn 2");
    let (_, turn3_bundle) = sender.end_turn("turn-3-key").expect("sender turn 3");

    let mut receiver = MatchSession::new(scenario.clone(), "pbem-prec", 771).expect("receiver");
    assert_eq!(
        receiver
            .import_turn_bundle(&turn1_bundle)
            .expect("apply turn 1"),
        ImportBundleOutcome::Applied
    );
    let baseline_save = receiver
        .to_save_bytes()
        .expect("baseline save after turn 1");

    // Step 1: Poisoned session returns SessionPoisoned EVEN for an exact committed duplicate!
    let (_, mut poisoned_session, _) =
        build_genuinely_poisoned_session("poison-dup", 772, false, false);
    let committed_turn1 = poisoned_session
        .export_turn_bundle(1)
        .expect("committed turn 1 from poisoned session");
    assert_eq!(
        poisoned_session
            .import_turn_bundle(&committed_turn1)
            .expect_err("Step 1 poison must precede Step 6 duplicate AlreadyApplied")
            .code,
        MatchProtocolErrorCode::SessionPoisoned
    );

    // Build table of failing inbound bundles against `receiver` (currently at TurnStart, seq == 1).
    let mut wrong_version = turn2_bundle.clone();
    wrong_version.header.protocol_version = "2.0".to_owned();

    let mut wrong_scenario = turn2_bundle.clone();
    wrong_scenario.header.scenario_bundle_hash = other_scenario.bundle_hash();

    let mut wrong_match_id = turn2_bundle.clone();
    wrong_match_id.header.match_id = "different-match".to_owned();

    let mut bad_in_memory_key = turn2_bundle.clone();
    bad_in_memory_key.header.idempotency_key = "bad space key".to_owned();

    let mut secret_in_memory_key = turn2_bundle.clone();
    secret_in_memory_key.header.idempotency_key = "sk-inmemory99".to_owned();

    let mut empty_steps = turn2_bundle.clone();
    empty_steps.steps.clear();
    refresh_bundle_chain_hash(&mut empty_steps);

    let mut interior_end_turn = turn2_bundle.clone();
    interior_end_turn.steps = vec![
        ProtocolReplayStep::EndTurn {},
        ProtocolReplayStep::EndTurn {},
    ];
    refresh_bundle_chain_hash(&mut interior_end_turn);

    // Step 5 precedes Step 6: duplicate turn_seq=1 with corrupt chain_hash -> HashChainCorrupted!
    let mut corrupt_dup_chain = turn1_bundle.clone();
    corrupt_dup_chain.header.chain_hash = DigestHex([0xEE; 32]);

    // Step 6: turn_seq == 0 -> InvalidBoundary; future turn_seq == 3 -> InvalidBoundary.
    let mut turn_zero_bundle = turn2_bundle.clone();
    turn_zero_bundle.header.turn_seq = 0;
    refresh_bundle_chain_hash(&mut turn_zero_bundle);

    // Step 6: duplicate turn_seq == 1 with altered idempotency_key (and valid chain_hash) -> IdempotencyConflict.
    let mut conflict_dup = turn1_bundle.clone();
    conflict_dup.header.idempotency_key = "conflicting-key".to_owned();
    refresh_bundle_chain_hash(&mut conflict_dup);

    // Step 7: wrong pre-turn active_power, wrong prev_chain_hash, wrong prev_state_hash.
    let mut wrong_pre_turn_power = turn2_bundle.clone();
    wrong_pre_turn_power.header.active_power = slug("uk");
    refresh_bundle_chain_hash(&mut wrong_pre_turn_power);

    let mut wrong_prev_chain = turn2_bundle.clone();
    wrong_prev_chain.header.prev_chain_hash = DigestHex([0xCC; 32]);
    refresh_bundle_chain_hash(&mut wrong_prev_chain);

    let mut wrong_prev_state = turn2_bundle.clone();
    wrong_prev_state.header.prev_state_hash = WorldStateHash([0xDD; 32]);
    refresh_bundle_chain_hash(&mut wrong_prev_state);

    // Step 8: invalid replay step -> EngineError; missing EndTurn without victory -> InvalidBoundary;
    // wrong post_state_hash -> StateHashMismatch.
    let mut failing_replay_step = turn2_bundle.clone();
    failing_replay_step.steps = vec![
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
    refresh_bundle_chain_hash(&mut failing_replay_step);

    let mut missing_end_turn_no_victory = turn2_bundle.clone();
    missing_end_turn_no_victory.steps = vec![ProtocolReplayStep::ApplyAction {
        action: TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("usa_infantry_1"),
            },
        },
    }];
    refresh_bundle_chain_hash(&mut missing_end_turn_no_victory);

    let mut wrong_post_state = turn2_bundle.clone();
    wrong_post_state.header.post_state_hash = WorldStateHash([0x99; 32]);
    refresh_bundle_chain_hash(&mut wrong_post_state);

    let cases = [
        (
            "step3_version",
            &wrong_version,
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "step3_scenario",
            &wrong_scenario,
            MatchProtocolErrorCode::ScenarioMismatch,
        ),
        (
            "step3_match_id",
            &wrong_match_id,
            MatchProtocolErrorCode::MatchMismatch,
        ),
        (
            "step3_in_memory_key_grammar",
            &bad_in_memory_key,
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "step3_in_memory_key_secret",
            &secret_in_memory_key,
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "step4_empty_steps",
            &empty_steps,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step4_interior_end_turn",
            &interior_end_turn,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step5_corrupt_chain_beats_dup",
            &corrupt_dup_chain,
            MatchProtocolErrorCode::HashChainCorrupted,
        ),
        (
            "step6_turn_zero",
            &turn_zero_bundle,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step6_idempotency_conflict",
            &conflict_dup,
            MatchProtocolErrorCode::IdempotencyConflict,
        ),
        (
            "step6_future_turn_seq",
            &turn3_bundle,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step7_pre_turn_metadata",
            &wrong_pre_turn_power,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step7_prev_chain_mismatch",
            &wrong_prev_chain,
            MatchProtocolErrorCode::HashChainCorrupted,
        ),
        (
            "step7_prev_state_mismatch",
            &wrong_prev_state,
            MatchProtocolErrorCode::StateHashMismatch,
        ),
        (
            "step8_bad_replay_step",
            &failing_replay_step,
            MatchProtocolErrorCode::EngineError,
        ),
        (
            "step8_bad_terminal_omission",
            &missing_end_turn_no_victory,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step8_post_state_mismatch",
            &wrong_post_state,
            MatchProtocolErrorCode::StateHashMismatch,
        ),
    ];

    for (case_label, bad_bundle, expected_code) in cases {
        let error = receiver
            .import_turn_bundle(bad_bundle)
            .expect_err("invalid inbound bundle must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
        assert_eq!(
            receiver.to_save_bytes().expect("save after failed import"),
            baseline_save,
            "{case_label}: MatchSession must remain byte-identical after failure"
        );
    }

    // Step 7: unsealed local dispatch blocks next-turn import with InvalidBoundary and zero mutation.
    receiver
        .record_staff_dispatch(make_dispatch(
            1,
            2,
            1,
            "allies",
            "usa",
            "usa_high_command",
            "stage_strategic",
            "Local open-turn USA dispatch",
        ))
        .expect("record local open-turn dispatch");
    assert_eq!(
        receiver
            .import_turn_bundle(&turn2_bundle)
            .expect_err("unsealed local dispatch must block next-turn import")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    // Exact duplicate Turn 1 STILL resolves idempotently even with unsealed dispatch & pending step!
    receiver.begin_stage2().expect("enter Stage 2 mid-turn");
    assert_eq!(
        receiver
            .import_turn_bundle(&turn1_bundle)
            .expect("duplicate turn 1 succeeds mid-turn"),
        ImportBundleOutcome::AlreadyApplied
    );
    assert_eq!(
        receiver
            .import_turn_bundle(&turn2_bundle)
            .expect_err("Stage2Strategic blocks next-turn import")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
}

/// Verifies post-victory `import_turn_bundle` accepts exact committed duplicates (`AlreadyApplied`),
/// rejects next-turn bundles (`InvalidBoundary`), and rejects post-victory trailing steps in
/// Step 8 (`InvalidBoundary`) (`G-3`, `G-5`, `INV-4`).
#[test]
fn import_turn_bundle_handles_terminal_victory_duplicates_and_post_victory_trailing_steps() {
    let scenario =
        StaticScenario::from_bundle(mid_turn_victory_bundle()).expect("mid-turn victory scenario");
    let mut sender = MatchSession::new(scenario.clone(), "pbem-victory", 773).expect("sender");
    let _ = sender
        .apply_action(&mid_turn_victory_action())
        .expect("trigger mid-turn victory");
    let terminal_bundle = sender
        .seal_terminal_turn("win-turn-1")
        .expect("seal terminal victory");

    // Step 8: bundle with trailing EndTurn AFTER mid-turn victory step must fail InvalidBoundary.
    let mut trailing_after_victory = terminal_bundle.clone();
    trailing_after_victory
        .steps
        .push(ProtocolReplayStep::EndTurn {});
    refresh_bundle_chain_hash(&mut trailing_after_victory);

    let mut receiver = MatchSession::new(scenario.clone(), "pbem-victory", 773).expect("receiver");
    assert_eq!(
        receiver
            .import_turn_bundle(&trailing_after_victory)
            .expect_err("post-victory trailing EndTurn must fail Step 8 with InvalidBoundary")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    assert_eq!(receiver.current_turn_seq(), 0);
    assert_eq!(receiver.victor(), None);

    // Valid terminal bundle applies cleanly.
    assert_eq!(
        receiver
            .import_turn_bundle(&terminal_bundle)
            .expect("apply terminal victory bundle"),
        ImportBundleOutcome::Applied
    );
    assert_eq!(receiver.victor(), Some(PlayableSide::Allies));

    // Re-importing the committed terminal bundle after victory succeeds as AlreadyApplied.
    assert_eq!(
        receiver
            .import_turn_bundle(&terminal_bundle)
            .expect("post-victory duplicate must return AlreadyApplied"),
        ImportBundleOutcome::AlreadyApplied
    );

    // Importing turn_seq == 2 after sealed victory fails Step 7 with InvalidBoundary.
    let mut post_victory_next = PbemTurnBundle {
        header: match_protocol::PbemTurnBundleHeader {
            schema_version: SCHEMA_VERSION.to_owned(),
            protocol_version: PROTOCOL_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            scenario_bundle_hash: scenario.bundle_hash(),
            match_id: "pbem-victory".to_owned(),
            turn_seq: 2,
            campaign_turn: 1,
            active_side: PlayableSide::Allies,
            active_power: slug("uk"),
            idempotency_key: "after-victory".to_owned(),
            prev_state_hash: receiver.state_hash(),
            post_state_hash: receiver.state_hash(),
            prev_chain_hash: receiver.latest_chain_hash(),
            chain_hash: DigestHex([0; 32]),
        },
        steps: vec![ProtocolReplayStep::EndTurn {}],
    };
    refresh_bundle_chain_hash(&mut post_victory_next);
    assert_eq!(
        receiver
            .import_turn_bundle(&post_victory_next)
            .expect_err("next-turn bundle after victory must fail InvalidBoundary")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
}
