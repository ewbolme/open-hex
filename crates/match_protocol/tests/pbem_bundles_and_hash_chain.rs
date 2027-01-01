//! Contract tests for relay-ready [`PbemTurnBundle`] export/import, domain-tagged `SHA-256`
//! hash-chain verification (`§2.2.4`), symmetric `MAX_PBEM_BUNDLE_BYTES` limits, strict private
//! state exclusions (`CINV-2`), idempotent re-import (`AlreadyApplied` vs `IdempotencyConflict`),
//! peer checkpoint pruning (`<= 16`), and `import_turn_bundle` Steps 1–8 error precedence with
//! byte-identical rollback (`G-3`, `G-4`, `G-5`, `INV-1`, `INV-2`, `INV-4`).

mod common;

use common::{
    allies_side, alternate_sandbox_bundle, apply_protocol_steps_on_session, axis_side,
    build_genuinely_poisoned_session, build_synthetic_turn_one_bundle,
    compute_expected_genesis_chain_hash, compute_expected_turn_chain_hash, make_dispatch,
    make_memory_envelope, mid_turn_victory_action, mid_turn_victory_bundle, multi_domain_bundle,
    multi_domain_three_turns, sandbox_bundle, slug, tiny_two_power_bundle,
};
use fog_of_war::SimulationEngine;
use match_protocol::{
    ImportBundleOutcome, MAX_PBEM_BUNDLE_BYTES, MAX_RETAINED_CHECKPOINTS, MatchProtocolErrorCode,
    MatchSession, PROTOCOL_VERSION, PbemTurnBundle, PbemTurnBundleHeader, ProtocolReplayStep,
};
use serde_json::json;
use sim_core::{
    CANONICAL_HASH_VERSION, DigestHex, GroundAction, HexCoord, MemoryBankKind, PlayableSide,
    RULESET_VERSION, SCHEMA_VERSION, StaticScenario, TurnAction, WorldStateHash,
};
use turn_engine::TurnEngine;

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
    let receiver_dispatch = make_dispatch(
        1,
        1,
        1,
        "allies",
        "uk",
        "uk_high_command",
        "stage_strategic",
        "Receiver local sealed UK dispatch",
    );

    let turns = multi_domain_three_turns();
    let mut expected_previous_chain = expected_genesis;
    let mut expected_previous_state = sender.initial_state_hash();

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
            expected_previous_chain,
            turn_seq,
            campaign_turn,
            active_side,
            &active_power,
            &idempotency_key,
            expected_previous_state,
            sender.state_hash(),
            steps,
        );
        assert_eq!(bundle.header.prev_chain_hash, expected_previous_chain);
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
        if turn_seq == 1 {
            receiver
                .record_staff_dispatch(receiver_dispatch.clone())
                .expect("receiver records local sealed Turn-1 dispatch");
        }
        assert_eq!(receiver.state_hash(), sender.state_hash());
        assert_eq!(receiver.latest_chain_hash(), sender.latest_chain_hash());
        assert_eq!(receiver.current_turn_seq(), turn_seq);

        expected_previous_chain = expected_chain;
        expected_previous_state = sender.state_hash();
    }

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
    assert_eq!(
        receiver
            .memory_envelope(&axis_side(), &slug("germany"), MemoryBankKind::Intel)
            .expect("receiver local memory survives"),
        Some(&receiver_memory)
    );
    assert_eq!(
        receiver.staff_dispatches_for_side(&allies_side()),
        vec![&receiver_dispatch]
    );
}

/// Verifies symmetric `MAX_PBEM_BUNDLE_BYTES` (16 MiB) enforcement on both
/// `decode_turn_bundle_json` pre-parse and outbound `encode_turn_bundle_json` (`G-3`, `§2.2.1`).
#[test]
fn pbem_json_codec_enforces_symmetric_16_mib_size_caps() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut oversized_bundle = build_synthetic_turn_one_bundle(
        &scenario,
        "pbem-size-cap",
        770,
        "key-1",
        vec![ProtocolReplayStep::EndTurn {}],
    );

    let oversized_decode_input = " ".repeat(MAX_PBEM_BUNDLE_BYTES + 1);
    assert_eq!(
        MatchSession::decode_turn_bundle_json(&oversized_decode_input)
            .expect_err("oversized PBEM JSON decode")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );

    oversized_bundle.steps = vec![ProtocolReplayStep::BeginStage2 {}; 700_000];
    assert_eq!(
        MatchSession::encode_turn_bundle_json(&oversized_bundle)
            .expect_err("oversized PBEM JSON encode")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );
}

/// Verifies standalone `decode_turn_bundle_json` enforces Step 2 precedence (`CredentialRejected`
/// before `IncompatibleVersion` before `SerializationError`), exact version matching,
/// `deny_unknown_fields` (including forbidding `memory_schema_version`), duplicate version key
/// detection, malformed JSON fallthrough, and identifier grammar (`G-3`, `G-4`, `INV-3`, `INV-4`).
#[test]
fn decode_turn_bundle_json_enforces_step_2_precedence_versions_and_deny_unknown_fields() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let valid_bundle = build_synthetic_turn_one_bundle(
        &scenario,
        "pbem-codec",
        770,
        "key-1",
        vec![ProtocolReplayStep::EndTurn {}],
    );
    let valid_json = serde_json::to_string(&valid_bundle).expect("valid bundle json");
    let valid_value: serde_json::Value =
        serde_json::from_str(&valid_json).expect("valid bundle value");

    type ValueMutation = fn(&mut serde_json::Value);
    let cases: [(&str, ValueMutation, MatchProtocolErrorCode); 9] = [
        (
            "forbidden_key_beats_future_version",
            |bundle_value| {
                bundle_value["header"]["protocol_version"] = json!("2.0");
                bundle_value["header"]["apiKey"] = json!("x");
            },
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "future_version_beats_unknown_field",
            |bundle_value| {
                bundle_value["header"]["schema_version"] = json!("2.0");
                bundle_value["header"]["future_field"] = json!(true);
            },
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "wrong_ruleset_version",
            |bundle_value| bundle_value["header"]["ruleset_version"] = json!("2.0"),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "wrong_canonical_hash_version",
            |bundle_value| bundle_value["header"]["canonical_hash_version"] = json!("2.0"),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "memory_schema_version_disallowed_on_pbem_header",
            |bundle_value| bundle_value["header"]["memory_schema_version"] = json!("1.0"),
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "unknown_top_level_field",
            |bundle_value| bundle_value["extra_root"] = json!(1),
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "unknown_step_field",
            |bundle_value| bundle_value["steps"][0]["extra_step"] = json!(1),
            MatchProtocolErrorCode::SerializationError,
        ),
        (
            "bad_match_id_grammar",
            |bundle_value| bundle_value["header"]["match_id"] = json!("bad match id"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "bad_idempotency_key_grammar",
            |bundle_value| bundle_value["header"]["idempotency_key"] = json!("bad key space"),
            MatchProtocolErrorCode::InvalidFormat,
        ),
    ];

    for (case_label, mutate, expected_code) in cases {
        let mut mutated = valid_value.clone();
        mutate(&mut mutated);
        let error = MatchSession::decode_turn_bundle_json(&mutated.to_string())
            .expect_err("invalid PBEM JSON must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
    }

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
}

/// Verifies standalone `encode_turn_bundle_json` rejects malformed `match_id` and
/// `idempotency_key` grammar with `InvalidFormat` (`G-3`, `§2.2.5`).
#[test]
fn encode_turn_bundle_json_rejects_invalid_identifier_grammar() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let valid_bundle = build_synthetic_turn_one_bundle(
        &scenario,
        "pbem-encode-id",
        770,
        "key-1",
        vec![ProtocolReplayStep::EndTurn {}],
    );

    let mut bad_match_id = valid_bundle.clone();
    bad_match_id.header.match_id = "bad match id".to_owned();
    assert_eq!(
        MatchSession::encode_turn_bundle_json(&bad_match_id)
            .expect_err("encode bad match_id")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );

    let mut bad_key = valid_bundle;
    bad_key.header.idempotency_key = "bad space key".to_owned();
    assert_eq!(
        MatchSession::encode_turn_bundle_json(&bad_key)
            .expect_err("encode bad idempotency_key")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );
}

/// Verifies `import_turn_bundle` and `import_turn_bundle_json` Step 1 `SessionPoisoned` check
/// precedes both Step 2 JSON decoding and Step 6 duplicate `AlreadyApplied` resolution (`G-3`,
/// `G-5`, `§2.4`).
#[test]
fn import_turn_bundle_step_1_poison_precedes_step_2_json_and_step_6_duplicates() {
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
    assert_eq!(
        poisoned_session
            .import_turn_bundle_json("{bad json")
            .expect_err("Step 1 poison must precede Step 2 malformed JSON")
            .code,
        MatchProtocolErrorCode::SessionPoisoned
    );
    assert_eq!(
        poisoned_session
            .import_turn_bundle_json(r#"{"apiKey":"x"}"#)
            .expect_err("Step 1 poison must precede Step 2 forbidden JSON key")
            .code,
        MatchProtocolErrorCode::SessionPoisoned
    );
}

/// Verifies `import_turn_bundle` Steps 3–8 reject mismatched versions (all 4 fields), scenario,
/// `match_id`, steps, chain hashes (ahead of duplicates), pre-turn metadata (`campaign_turn`,
/// `active_side`, `active_power`), replay failures, genuine missing trailing `EndTurn`, and
/// `post_state_hash` divergence with byte-identical rollback (`G-3`, `INV-4`).
#[test]
fn import_turn_bundle_steps_3_through_8_reject_invalid_bundles_with_zero_mutation() {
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

    // Compute genuine post-EntrenchUnit WorldStateHash on USA's Turn 2 so missing_end_turn_no_victory
    // isolates Step 8's trailing-EndTurn rule without bundling a stale post_state_hash defect.
    let entrench_usa = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("usa_infantry_1"),
        },
    };
    let mut oracle_engine =
        TurnEngine::from_static_scenario(scenario.clone(), 771).expect("oracle engine");
    let _ = oracle_engine.end_turn().expect("advance to Turn 2 USA");
    let _ = oracle_engine
        .apply_action(&entrench_usa)
        .expect("entrench USA on Turn 2");
    let genuine_post_entrench_hash = oracle_engine.state_hash();

    let mutate_turn2 = |edit: fn(&mut PbemTurnBundle), recompute: bool| {
        let mut candidate = turn2_bundle.clone();
        edit(&mut candidate);
        if recompute {
            refresh_bundle_chain_hash(&mut candidate);
        }
        candidate
    };

    let mut wrong_scenario = turn2_bundle.clone();
    wrong_scenario.header.scenario_bundle_hash = other_scenario.bundle_hash();

    let mut corrupt_duplicate_chain = turn1_bundle;
    corrupt_duplicate_chain.header.chain_hash = DigestHex([0xEE; 32]);

    let mut missing_end_turn_no_victory = turn2_bundle.clone();
    missing_end_turn_no_victory.steps = vec![ProtocolReplayStep::ApplyAction {
        action: entrench_usa,
    }];
    missing_end_turn_no_victory.header.post_state_hash = genuine_post_entrench_hash;
    refresh_bundle_chain_hash(&mut missing_end_turn_no_victory);

    let cases: [(&str, PbemTurnBundle, MatchProtocolErrorCode); 21] = [
        (
            "step3_schema_version",
            mutate_turn2(
                |bundle| bundle.header.schema_version = "2.0".to_owned(),
                false,
            ),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "step3_protocol_version",
            mutate_turn2(
                |bundle| bundle.header.protocol_version = "2.0".to_owned(),
                false,
            ),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "step3_ruleset_version",
            mutate_turn2(
                |bundle| bundle.header.ruleset_version = "2.0".to_owned(),
                false,
            ),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "step3_canonical_hash_version",
            mutate_turn2(
                |bundle| bundle.header.canonical_hash_version = "2.0".to_owned(),
                false,
            ),
            MatchProtocolErrorCode::IncompatibleVersion,
        ),
        (
            "step3_scenario",
            wrong_scenario,
            MatchProtocolErrorCode::ScenarioMismatch,
        ),
        (
            "step3_match_id",
            mutate_turn2(
                |bundle| bundle.header.match_id = "different-match".to_owned(),
                false,
            ),
            MatchProtocolErrorCode::MatchMismatch,
        ),
        (
            "step3_in_memory_key_grammar",
            mutate_turn2(
                |bundle| bundle.header.idempotency_key = "bad space key".to_owned(),
                false,
            ),
            MatchProtocolErrorCode::InvalidFormat,
        ),
        (
            "step3_in_memory_key_secret",
            mutate_turn2(
                |bundle| bundle.header.idempotency_key = "sk-inmemory99".to_owned(),
                false,
            ),
            MatchProtocolErrorCode::CredentialRejected,
        ),
        (
            "step4_empty_steps",
            mutate_turn2(|bundle| bundle.steps.clear(), true),
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step4_interior_end_turn",
            mutate_turn2(
                |bundle| {
                    bundle.steps = vec![
                        ProtocolReplayStep::EndTurn {},
                        ProtocolReplayStep::EndTurn {},
                    ]
                },
                true,
            ),
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step5_corrupt_chain_beats_duplicate",
            corrupt_duplicate_chain,
            MatchProtocolErrorCode::HashChainCorrupted,
        ),
        (
            "step6_turn_zero",
            mutate_turn2(|bundle| bundle.header.turn_seq = 0, true),
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step6_future_turn_seq",
            turn3_bundle,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step7_pre_turn_campaign_turn",
            mutate_turn2(|bundle| bundle.header.campaign_turn = 9, true),
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step7_pre_turn_active_side",
            mutate_turn2(
                |bundle| bundle.header.active_side = PlayableSide::Axis,
                true,
            ),
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step7_pre_turn_active_power",
            mutate_turn2(|bundle| bundle.header.active_power = slug("uk"), true),
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step7_prev_chain_mismatch",
            mutate_turn2(
                |bundle| bundle.header.prev_chain_hash = DigestHex([0xCC; 32]),
                true,
            ),
            MatchProtocolErrorCode::HashChainCorrupted,
        ),
        (
            "step7_prev_state_mismatch",
            mutate_turn2(
                |bundle| bundle.header.prev_state_hash = WorldStateHash([0xDD; 32]),
                true,
            ),
            MatchProtocolErrorCode::StateHashMismatch,
        ),
        (
            "step8_bad_replay_step",
            mutate_turn2(
                |bundle| {
                    bundle.steps = vec![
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
                },
                true,
            ),
            MatchProtocolErrorCode::EngineError,
        ),
        (
            "step8_bad_terminal_omission",
            missing_end_turn_no_victory,
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "step8_post_state_mismatch",
            mutate_turn2(
                |bundle| bundle.header.post_state_hash = WorldStateHash([0x99; 32]),
                true,
            ),
            MatchProtocolErrorCode::StateHashMismatch,
        ),
    ];

    for (case_label, bad_bundle, expected_code) in cases {
        let error = receiver
            .import_turn_bundle(&bad_bundle)
            .expect_err("invalid inbound bundle must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
        assert_eq!(
            receiver.to_save_bytes().expect("save after failed import"),
            baseline_save,
            "{case_label}: MatchSession must remain byte-identical after failure"
        );
    }
}

/// Verifies Step 6 returns `IdempotencyConflict` when ANY committed field (`idempotency_key`,
/// `steps`, `campaign_turn`, `active_side`, `active_power`, or `prev_chain_hash`) differs on a
/// duplicate `turn_seq` even when `idempotency_key` matches and `chain_hash` is valid (`G-3`,
/// `§2.4`).
#[test]
fn import_turn_bundle_step_6_detects_idempotency_conflict_across_all_fields() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut sender = MatchSession::new(scenario.clone(), "pbem-conflict", 774).expect("sender");
    let (_, turn1_bundle) = sender.end_turn("turn-1-key").expect("sender turn 1");

    let mut receiver = MatchSession::new(scenario, "pbem-conflict", 774).expect("receiver");
    assert_eq!(
        receiver
            .import_turn_bundle(&turn1_bundle)
            .expect("apply turn 1"),
        ImportBundleOutcome::Applied
    );

    type BundleEdit = fn(&mut PbemTurnBundle);
    let cases: [(&str, BundleEdit); 6] = [
        ("different_idempotency_key", |conflicting_duplicate| {
            conflicting_duplicate.header.idempotency_key = "conflicting-key".to_owned();
        }),
        ("same_key_different_steps", |conflicting_duplicate| {
            conflicting_duplicate.steps = vec![
                ProtocolReplayStep::BeginStage2 {},
                ProtocolReplayStep::FinishStage2 {},
                ProtocolReplayStep::EndTurn {},
            ];
        }),
        (
            "same_key_different_campaign_turn",
            |conflicting_duplicate| {
                conflicting_duplicate.header.campaign_turn = 2;
            },
        ),
        ("same_key_different_active_side", |conflicting_duplicate| {
            conflicting_duplicate.header.active_side = PlayableSide::Axis;
        }),
        ("same_key_different_active_power", |conflicting_duplicate| {
            conflicting_duplicate.header.active_power = slug("usa");
        }),
        (
            "same_key_different_prev_chain_hash",
            |conflicting_duplicate| {
                conflicting_duplicate.header.prev_chain_hash = DigestHex([0x77; 32]);
            },
        ),
    ];

    for (case_label, edit) in cases {
        let mut conflicting_duplicate = turn1_bundle.clone();
        edit(&mut conflicting_duplicate);
        refresh_bundle_chain_hash(&mut conflicting_duplicate);
        let error = receiver
            .import_turn_bundle(&conflicting_duplicate)
            .expect_err("mutated duplicate turn_seq must return IdempotencyConflict");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::IdempotencyConflict,
            "{case_label}"
        );
    }
}

/// Verifies Step 7 `stage() == TurnStart`, live `pending_steps.is_empty()`, and zero unsealed
/// local dispatches each independently block next-turn import (`InvalidBoundary`, zero mutation)
/// while duplicate committed bundles resolve as `AlreadyApplied` mid-turn (`G-3`, `INV-4`, `§2.4`).
#[test]
fn import_turn_bundle_step_7_isolates_stage2_pending_steps_and_unsealed_dispatches() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut sender = MatchSession::new(scenario.clone(), "pbem-step7", 775).expect("sender");
    let (_, turn1_bundle) = sender.end_turn("turn-1-key").expect("sender turn 1");
    let (_, turn2_bundle) = sender.end_turn("turn-2-key").expect("sender turn 2");

    let build_turn1_receiver = || {
        let mut session = MatchSession::new(scenario.clone(), "pbem-step7", 775).expect("receiver");
        assert_eq!(
            session
                .import_turn_bundle(&turn1_bundle)
                .expect("apply turn 1"),
            ImportBundleOutcome::Applied
        );
        session
    };

    // 1. Stage2Strategic ONLY (zero unsealed dispatches).
    let mut stage2_receiver = build_turn1_receiver();
    stage2_receiver.begin_stage2().expect("enter Stage 2");
    let stage2_hash = stage2_receiver.state_hash();
    assert_eq!(
        stage2_receiver
            .import_turn_bundle(&turn2_bundle)
            .expect_err("Stage2Strategic blocks next-turn import")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    assert_eq!(stage2_receiver.current_turn_seq(), 1);
    assert_eq!(stage2_receiver.state_hash(), stage2_hash);
    assert_eq!(
        stage2_receiver
            .import_turn_bundle(&turn1_bundle)
            .expect("duplicate turn 1 succeeds in Stage 2"),
        ImportBundleOutcome::AlreadyApplied
    );

    // 2. Live pending_steps ONLY (zero unsealed dispatches).
    let mut pending_receiver = build_turn1_receiver();
    let _ = pending_receiver
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("usa_infantry_1"),
            },
        })
        .expect("entrench usa");
    let pending_hash = pending_receiver.state_hash();
    assert_eq!(
        pending_receiver
            .import_turn_bundle(&turn2_bundle)
            .expect_err("live pending_steps blocks next-turn import")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    assert_eq!(pending_receiver.current_turn_seq(), 1);
    assert_eq!(pending_receiver.state_hash(), pending_hash);
    assert_eq!(
        pending_receiver
            .import_turn_bundle(&turn1_bundle)
            .expect("duplicate turn 1 succeeds with pending live steps"),
        ImportBundleOutcome::AlreadyApplied
    );

    // 3. Unsealed local dispatch ONLY (TurnStart, empty pending_steps).
    let mut dispatch_receiver = build_turn1_receiver();
    dispatch_receiver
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
    let dispatch_hash = dispatch_receiver.state_hash();
    assert_eq!(
        dispatch_receiver
            .import_turn_bundle(&turn2_bundle)
            .expect_err("unsealed local dispatch blocks next-turn import")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    assert_eq!(dispatch_receiver.current_turn_seq(), 1);
    assert_eq!(dispatch_receiver.state_hash(), dispatch_hash);
    assert_eq!(
        dispatch_receiver
            .staff_dispatches_for_side(&allies_side())
            .len(),
        1
    );
}

/// Verifies `import_turn_bundle` prunes retained checkpoints to `MAX_RETAINED_CHECKPOINTS` (16)
/// across 18 imported peer turns (`G-2`, `G-3`, `§2.3`).
#[test]
fn import_turn_bundle_prunes_checkpoints_to_16_across_18_imported_turns() {
    let scenario =
        StaticScenario::from_bundle(tiny_two_power_bundle(20)).expect("tiny 20-round scenario");
    let mut sender = MatchSession::new(scenario.clone(), "pbem-prune", 776).expect("sender");
    let mut receiver = MatchSession::new(scenario, "pbem-prune", 776).expect("receiver");

    for turn_seq in 1..=18_u32 {
        let (_, bundle) = sender
            .end_turn(format!("prune-turn-{turn_seq}"))
            .expect("sender end_turn");
        assert_eq!(
            receiver
                .import_turn_bundle(&bundle)
                .expect("receiver imports turn"),
            ImportBundleOutcome::Applied
        );
    }

    let receiver_save = receiver.to_save_bytes().expect("receiver save");
    let header = MatchSession::inspect_save_header(&receiver_save).expect("inspect header");
    assert_eq!(header.turn_seq, 18);
    assert_eq!(
        header.retained_checkpoint_count as usize,
        MAX_RETAINED_CHECKPOINTS
    );
    assert_eq!(receiver.state_hash(), sender.state_hash());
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

    assert_eq!(
        receiver
            .import_turn_bundle(&terminal_bundle)
            .expect("apply terminal victory bundle"),
        ImportBundleOutcome::Applied
    );
    assert_eq!(receiver.victor(), Some(PlayableSide::Allies));
    assert_eq!(
        receiver
            .import_turn_bundle(&terminal_bundle)
            .expect("post-victory duplicate must return AlreadyApplied"),
        ImportBundleOutcome::AlreadyApplied
    );

    let mut post_victory_next = PbemTurnBundle {
        header: PbemTurnBundleHeader {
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

/// Verifies `decode_turn_bundle_json` returns `SerializationError` (not `IncompatibleVersion`) on
/// mismatched `header.protocol_version` followed by a syntax error or trailing tokens, while
/// complete version-mismatched bundle JSON still returns `IncompatibleVersion` (`G-4`, `INV-4`,
/// `CODE-004`).
#[test]
fn decode_turn_bundle_json_malformed_or_trailing_tokens_return_serialization_error() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut mismatched_bundle = build_synthetic_turn_one_bundle(
        &scenario,
        "pbem-malformed",
        777,
        "turn-1-key",
        vec![ProtocolReplayStep::EndTurn {}],
    );
    mismatched_bundle.header.protocol_version = "2.0".to_owned();
    let mismatched_valid_json =
        serde_json::to_string(&mismatched_bundle).expect("serialize mismatched bundle");
    let mismatched_with_trailing = format!("{mismatched_valid_json} trailing");

    let malformed_cases = [
        (
            "mismatched_protocol_version_followed_by_syntax_error",
            r#"{"header":{"protocol_version":"2.0","#,
        ),
        (
            "valid_version_mismatched_bundle_with_trailing_tokens",
            mismatched_with_trailing.as_str(),
        ),
    ];

    for (case_label, raw_bundle_json) in malformed_cases {
        let error = MatchSession::decode_turn_bundle_json(raw_bundle_json)
            .expect_err("malformed or trailing-token PBEM JSON must fail");
        assert_eq!(
            error.code,
            MatchProtocolErrorCode::SerializationError,
            "{case_label}"
        );
    }

    assert_eq!(
        MatchSession::decode_turn_bundle_json(&mismatched_valid_json)
            .expect_err("complete version-mismatched PBEM JSON must return IncompatibleVersion")
            .code,
        MatchProtocolErrorCode::IncompatibleVersion
    );
}

/// Verifies `import_turn_bundle` rejects a next-turn bundle reusing an earlier committed turn's
/// `idempotency_key` with `IdempotencyConflict` and leaves session state unchanged (`G-3`,
/// `INV-4`, `DEC-110`).
#[test]
fn import_turn_bundle_rejects_reused_idempotency_key_across_turns() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut sender = MatchSession::new(scenario.clone(), "pbem-dup-key", 778).expect("sender");
    let mut receiver = MatchSession::new(scenario.clone(), "pbem-dup-key", 778).expect("receiver");

    let (_, turn_one_bundle) = sender.end_turn("reused-key").expect("sender turn 1");
    assert_eq!(
        receiver
            .import_turn_bundle(&turn_one_bundle)
            .expect("apply turn 1"),
        ImportBundleOutcome::Applied
    );

    let prev_state_hash = receiver.state_hash();
    let prev_chain_hash = receiver.latest_chain_hash();
    let mut oracle = TurnEngine::from_static_scenario(scenario.clone(), 778).expect("oracle");
    let _ = oracle.end_turn().expect("oracle turn 1");
    let _ = oracle.end_turn().expect("oracle turn 2");
    let mut duplicate_key_turn_two = PbemTurnBundle {
        header: PbemTurnBundleHeader {
            schema_version: SCHEMA_VERSION.to_owned(),
            protocol_version: PROTOCOL_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            scenario_bundle_hash: scenario.bundle_hash(),
            match_id: "pbem-dup-key".to_owned(),
            turn_seq: 2,
            campaign_turn: 1,
            active_side: PlayableSide::Allies,
            active_power: slug("usa"),
            idempotency_key: "reused-key".to_owned(),
            prev_state_hash,
            post_state_hash: oracle.state_hash(),
            prev_chain_hash,
            chain_hash: DigestHex([0; 32]),
        },
        steps: vec![ProtocolReplayStep::EndTurn {}],
    };
    refresh_bundle_chain_hash(&mut duplicate_key_turn_two);

    let error = receiver
        .import_turn_bundle(&duplicate_key_turn_two)
        .expect_err("reused idempotency_key on turn 2 must fail");
    assert_eq!(error.code, MatchProtocolErrorCode::IdempotencyConflict);
    assert_eq!(receiver.current_turn_seq(), 1);
    assert_eq!(receiver.state_hash(), prev_state_hash);
    assert_eq!(receiver.latest_chain_hash(), prev_chain_hash);
}
