//! Integration tests for `EngineTransportHost<E, F, X>`: custom and failing `EngineFactory`,
//! `NoEngineFactory` / `for_ground_slice` / `from_engine` / `with_executor` / `engine()`,
//! `AbiVersion`/`AbiMismatch`, complete pre-init `MatchNotInitialized` + `Shutdown`, atomic
//! `InitMatch -> StateSummary`, `session_match_seed` parity, wire defaults vs explicit overrides,
//! `ValidateAction`, isolated `stage2_committed_actions` lifecycle, `FramingLimitExceeded` base64
//! mapping, `DirectoryPath` validation & bundle-hash parity, and non-reflecting errors (`G-6`,
//! `INV-2`, `INV-5`).

mod common;

#[cfg(not(target_arch = "wasm32"))]
use common::bundle_to_pack_files;
use common::{
    encode_base64, sandbox_bundle, sandbox_openhex_base64, sandbox_world, slug, uk_west_request,
};
use fog_of_war::testkit::ReferenceEngine;
use fog_of_war::{FowErrorCode, SimulationEngine, TurnExecutionStage, ValidationErrorCode};
use ground_and_supply::GroundSliceEngine;
use scenario_schema::ScenarioBundle;
use sim_core::{
    CommandableEntityRef, DigestHex, EconomyAction, GroundAction, HexCoord, SafeI64, TurnAction,
};
use tactical_executor::{
    EngineFactory, EngineTransportErrorCode, EngineTransportHost, EngineTransportRequest,
    EngineTransportResponse, FallbackPolicyMode, MAX_OPENHEX_BASE64_DECODED_BYTES, MatchSeedHex,
    PROTOCOL_ABI_VERSION, ScenarioLoadSource, TacticalError, TacticalErrorCode,
    TacticalExecuteRequest, TacticalExecuteResponse, TacticalExecutor, TacticalHaltCode,
    TacticalHaltError, compute_stage2a_delta_summary,
};

/// Custom `TacticalExecutor` returning either a halted `Ok` response or a scripted `TacticalError`.
enum ScriptedExecutor {
    /// Returns `Ok` with `halted_error: Some(FowError)`.
    Halted,
    /// Returns `Err(TacticalError)` with the configured error code.
    Error(TacticalErrorCode),
}

impl TacticalExecutor for ScriptedExecutor {
    fn execute_theater_plan<E: SimulationEngine>(
        &self,
        engine: &mut E,
        _request: &TacticalExecuteRequest,
    ) -> Result<TacticalExecuteResponse, TacticalError> {
        let state_hash = DigestHex(engine.state_hash().0);
        match self {
            Self::Halted => Ok(TacticalExecuteResponse {
                applied_actions: Vec::new(),
                events: Vec::new(),
                combat_reports: Vec::new(),
                fallback_used: false,
                degraded_objectives: Vec::new(),
                visibility_expanded: false,
                ai_steps_executed: 0,
                final_state_hash: state_hash,
                halted_error: Some(TacticalHaltError {
                    code: TacticalHaltCode::FowError,
                    fow_error_code: Some(FowErrorCode::IntegerOverflow),
                }),
            }),
            Self::Error(code) => Err(TacticalError::new(*code, "scripted tactical failure")),
        }
    }
}

/// Custom `EngineFactory` that builds `GroundSliceEngine` on call 1 and fails on call 2 to verify
/// `EngineTransportHost::new` and atomic session preservation.
struct FailingOnSecondInitFactory {
    calls: usize,
}

impl EngineFactory<GroundSliceEngine> for FailingOnSecondInitFactory {
    fn create_engine(
        &mut self,
        bundle: ScenarioBundle,
        match_seed: u64,
    ) -> Result<GroundSliceEngine, TacticalError> {
        self.calls += 1;
        if self.calls == 1 {
            GroundSliceEngine::from_scenario(bundle, match_seed).map_err(|_| {
                TacticalError::new(TacticalErrorCode::InvalidScope, "ground slice init failed")
            })
        } else {
            Err(TacticalError::new(
                TacticalErrorCode::Fow(FowErrorCode::IntegerOverflow),
                "scripted factory init failure",
            ))
        }
    }
}

/// Verifies `AbiVersion`, complete pre-init `MatchNotInitialized` coverage across all match-scoped
/// ops, `AbiMismatch` before loading, and pre-init `Shutdown -> ShutdownAck` (`G-6`).
#[test]
fn transport_host_enforces_abi_handshake_pre_init_guards_and_pre_init_shutdown() {
    let mut host = EngineTransportHost::for_ground_slice();
    assert!(host.engine().is_none());

    assert_eq!(
        host.handle_request(EngineTransportRequest::AbiVersion),
        EngineTransportResponse::AbiVersion {
            abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        }
    );

    let entrench_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    let pre_init_requests = [
        EngineTransportRequest::GetStateSummary,
        EngineTransportRequest::GetFowView { side_id: None },
        EngineTransportRequest::GetTheaterFowSlice {
            side_id: None,
            major_power_id: slug("uk"),
            theater_command_id: slug("uk_theater_west"),
            ao_margin_hexes: None,
        },
        EngineTransportRequest::GetTurnLogs { side_id: None },
        EngineTransportRequest::BeginStage2,
        EngineTransportRequest::GetStage2DeltaSummary,
        EngineTransportRequest::FinishStage2,
        EngineTransportRequest::ValidateAction {
            action: entrench_action.clone(),
        },
        EngineTransportRequest::ApplyAction {
            action: entrench_action,
        },
        EngineTransportRequest::ExecuteTheaterPlan {
            request: uk_west_request(1, None, FallbackPolicyMode::Hold, None),
        },
        EngineTransportRequest::EndTurn,
    ];
    for request in pre_init_requests {
        match host.handle_request(request) {
            EngineTransportResponse::Error { error } => {
                assert_eq!(error.code, EngineTransportErrorCode::MatchNotInitialized);
            }
            other => panic!("expected MatchNotInitialized before InitMatch, got {other:?}"),
        }
    }

    match host.handle_request(EngineTransportRequest::InitMatch {
        abi_version: "f".repeat(64),
        source: ScenarioLoadSource::OpenHexArchiveBase64 {
            openhex_base64: "not-even-valid-base64!!!".to_owned(),
        },
        match_seed: MatchSeedHex::from_u64(1),
    }) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::AbiMismatch);
        }
        other => panic!("expected AbiMismatch, got {other:?}"),
    }

    assert_eq!(
        host.handle_request(EngineTransportRequest::Shutdown),
        EngineTransportResponse::ShutdownAck
    );
}

/// Verifies `EngineTransportHost::new` custom & failing `EngineFactory` atomicity, `from_engine` /
/// `NoEngineFactory`, `engine()`, and `with_executor` error & `TacticalErrorCode::Fow` mapping (`G-6`).
#[test]
fn transport_host_supports_custom_and_failing_factories_from_engine_and_with_executor() {
    let valid_base64 = sandbox_openhex_base64();
    let mut custom_host = EngineTransportHost::new(FailingOnSecondInitFactory { calls: 0 });
    let first_hash = match custom_host.handle_request(EngineTransportRequest::InitMatch {
        abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        source: ScenarioLoadSource::OpenHexArchiveBase64 {
            openhex_base64: valid_base64.clone(),
        },
        match_seed: MatchSeedHex::from_u64(44),
    }) {
        EngineTransportResponse::StateSummary { summary } => summary.state_hash,
        other => panic!("first custom factory InitMatch must succeed, got {other:?}"),
    };

    // Second InitMatch fails in factory -> prior session must remain intact atomically!
    match custom_host.handle_request(EngineTransportRequest::InitMatch {
        abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        source: ScenarioLoadSource::OpenHexArchiveBase64 {
            openhex_base64: valid_base64.clone(),
        },
        match_seed: MatchSeedHex::from_u64(99),
    }) {
        EngineTransportResponse::Error { error } => {
            assert!(matches!(
                error.code,
                EngineTransportErrorCode::TacticalError
                    | EngineTransportErrorCode::EngineError
                    | EngineTransportErrorCode::ScenarioLoadFailed
            ));
        }
        other => panic!("failing second factory InitMatch must return Error, got {other:?}"),
    }
    assert_eq!(
        custom_host
            .engine()
            .expect("prior engine preserved")
            .state_hash()
            .to_hex(),
        first_hash.to_hex()
    );
    // Failing factory InitMatch must also preserve `session_match_seed` (44 succeeds, failed 99 rejected).
    match custom_host.handle_request(EngineTransportRequest::ExecuteTheaterPlan {
        request: uk_west_request(99, None, FallbackPolicyMode::Hold, None),
    }) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::InvalidRequest);
        }
        other => {
            panic!("failed factory seed 99 must not replace session_match_seed, got {other:?}")
        }
    }
    assert!(matches!(
        custom_host.handle_request(EngineTransportRequest::ExecuteTheaterPlan {
            request: uk_west_request(44, None, FallbackPolicyMode::Hold, None),
        }),
        EngineTransportResponse::TheaterPlanExecuted { .. }
    ));

    // `from_engine` uses `NoEngineFactory` (`UnsupportedOperation` on InitMatch).
    let engine = GroundSliceEngine::from_scenario(sandbox_bundle(), 44).expect("engine");
    let mut wrapped_host = EngineTransportHost::from_engine(engine, MatchSeedHex::from_u64(44));
    match wrapped_host.handle_request(EngineTransportRequest::InitMatch {
        abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        source: ScenarioLoadSource::OpenHexArchiveBase64 {
            openhex_base64: valid_base64,
        },
        match_seed: MatchSeedHex::from_u64(99),
    }) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::UnsupportedOperation);
        }
        other => panic!("expected UnsupportedOperation for NoEngineFactory, got {other:?}"),
    }

    // `with_executor` maps halted Ok -> TheaterPlanExecuted, StageViolation -> TacticalError,
    // and TacticalErrorCode::Fow(code) -> TacticalError { fow_error_code: Some(code) }.
    let mut halted_host = wrapped_host.with_executor(ScriptedExecutor::Halted);
    match halted_host.handle_request(EngineTransportRequest::ExecuteTheaterPlan {
        request: uk_west_request(44, None, FallbackPolicyMode::Hold, None),
    }) {
        EngineTransportResponse::TheaterPlanExecuted { result } => {
            assert_eq!(
                result.halted_error,
                Some(TacticalHaltError {
                    code: TacticalHaltCode::FowError,
                    fow_error_code: Some(FowErrorCode::IntegerOverflow),
                })
            );
        }
        other => panic!("halted Ok must map to TheaterPlanExecuted, got {other:?}"),
    }

    let mut stage_error_host =
        halted_host.with_executor(ScriptedExecutor::Error(TacticalErrorCode::StageViolation));
    match stage_error_host.handle_request(EngineTransportRequest::ExecuteTheaterPlan {
        request: uk_west_request(44, None, FallbackPolicyMode::Hold, None),
    }) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::TacticalError);
            assert_eq!(error.fow_error_code, None);
        }
        other => panic!("expected TacticalError, got {other:?}"),
    }

    let mut fow_error_host = stage_error_host.with_executor(ScriptedExecutor::Error(
        TacticalErrorCode::Fow(FowErrorCode::IntegerOverflow),
    ));
    match fow_error_host.handle_request(EngineTransportRequest::ExecuteTheaterPlan {
        request: uk_west_request(44, None, FallbackPolicyMode::Hold, None),
    }) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::TacticalError);
            assert_eq!(error.fow_error_code, Some(FowErrorCode::IntegerOverflow));
        }
        other => panic!("expected TacticalError carrying FowErrorCode, got {other:?}"),
    }
}

/// Verifies atomic `InitMatch` on bad base64, oversized base64 (`FramingLimitExceeded`), corrupt
/// ZIP (`ScenarioLoadFailed`), empty/NUL/nonexistent `DirectoryPath`, `session_match_seed` parity,
/// and zero reflection of untrusted input (`G-6`, `INV-2`).
#[test]
fn transport_host_init_match_handles_errors_without_reflection_and_enforces_seed_parity() {
    let valid_base64 = sandbox_openhex_base64();
    let mut host = EngineTransportHost::for_ground_slice();

    let initial_summary = match host.handle_request(EngineTransportRequest::InitMatch {
        abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        source: ScenarioLoadSource::OpenHexArchiveBase64 {
            openhex_base64: valid_base64,
        },
        match_seed: MatchSeedHex::from_u64(0x1122_3344_5566_7788),
    }) {
        EngineTransportResponse::StateSummary { summary } => summary,
        other => panic!("InitMatch must return StateSummary, got {other:?}"),
    };
    assert_eq!(initial_summary.active_power, slug("uk"));
    assert_eq!(initial_summary.stage, TurnExecutionStage::TurnStart);

    // `session_match_seed` mismatch returns InvalidRequest.
    match host.handle_request(EngineTransportRequest::ExecuteTheaterPlan {
        request: uk_west_request(0x9999, None, FallbackPolicyMode::Hold, None),
    }) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::InvalidRequest);
        }
        other => panic!("mismatched match_seed must return InvalidRequest, got {other:?}"),
    }

    // Syntactically invalid base64 with valid ABI maps to ScenarioLoadFailed with zero reflection.
    match host.handle_request(EngineTransportRequest::InitMatch {
        abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        source: ScenarioLoadSource::OpenHexArchiveBase64 {
            openhex_base64: "not!valid!BASE64_CANARY_55".to_owned(),
        },
        match_seed: MatchSeedHex::from_u64(5),
    }) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::ScenarioLoadFailed);
            assert!(!error.message.contains("BASE64_CANARY_55"));
        }
        other => panic!("invalid base64 must return ScenarioLoadFailed, got {other:?}"),
    }

    // Oversized base64 maps strictly to `FramingLimitExceeded` without reflecting input.
    let oversized_len = (MAX_OPENHEX_BASE64_DECODED_BYTES / 3) * 4 + 8;
    match host.handle_request(EngineTransportRequest::InitMatch {
        abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        source: ScenarioLoadSource::OpenHexArchiveBase64 {
            openhex_base64: "A".repeat(oversized_len),
        },
        match_seed: MatchSeedHex::from_u64(2),
    }) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::FramingLimitExceeded);
        }
        other => panic!("oversized base64 must return FramingLimitExceeded, got {other:?}"),
    }

    // Valid base64 of corrupt ZIP bytes maps to ScenarioLoadFailed with zero reflection.
    let secret_corrupt = b"NOT_A_ZIP_SECRET_CANARY_887766";
    match host.handle_request(EngineTransportRequest::InitMatch {
        abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        source: ScenarioLoadSource::OpenHexArchiveBase64 {
            openhex_base64: encode_base64(secret_corrupt),
        },
        match_seed: MatchSeedHex::from_u64(3),
    }) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::ScenarioLoadFailed);
            assert!(!error.message.contains("SECRET_CANARY_887766"));
        }
        other => panic!("corrupt ZIP must return ScenarioLoadFailed, got {other:?}"),
    }

    // Empty, NUL-containing, and nonexistent `DirectoryPath` fail without reflecting sentinel.
    let secret_nul_path = "C:/secret_canary_nul_path\0/scenario".to_owned();
    let secret_missing_path = "C:/secret_canary_missing_dir_998877/nonexistent".to_owned();
    for (bad_path, expected_code) in [
        (String::new(), EngineTransportErrorCode::InvalidRequest),
        (secret_nul_path, EngineTransportErrorCode::InvalidRequest),
        (
            secret_missing_path,
            EngineTransportErrorCode::ScenarioLoadFailed,
        ),
    ] {
        match host.handle_request(EngineTransportRequest::InitMatch {
            abi_version: PROTOCOL_ABI_VERSION.to_owned(),
            source: ScenarioLoadSource::DirectoryPath { path: bad_path },
            match_seed: MatchSeedHex::from_u64(4),
        }) {
            EngineTransportResponse::Error { error } => {
                #[cfg(not(target_arch = "wasm32"))]
                assert_eq!(error.code, expected_code);
                #[cfg(target_arch = "wasm32")]
                {
                    let _ = expected_code;
                    assert_eq!(error.code, EngineTransportErrorCode::UnsupportedOperation);
                }
                assert!(!error.message.contains("secret_canary"));
            }
            other => panic!("bad DirectoryPath must return Error, got {other:?}"),
        }
    }

    // Prior session AND `session_match_seed` remain completely intact after all failed InitMatch attempts.
    assert_eq!(
        host.handle_request(EngineTransportRequest::GetStateSummary),
        EngineTransportResponse::StateSummary {
            summary: initial_summary,
        }
    );
    match host.handle_request(EngineTransportRequest::ExecuteTheaterPlan {
        request: uk_west_request(2, None, FallbackPolicyMode::Hold, None),
    }) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::InvalidRequest);
        }
        other => panic!("failed InitMatch seed must be rejected, got {other:?}"),
    }
    assert!(matches!(
        host.handle_request(EngineTransportRequest::ExecuteTheaterPlan {
            request: uk_west_request(0x1122_3344_5566_7788, None, FallbackPolicyMode::Hold, None,),
        }),
        EngineTransportResponse::TheaterPlanExecuted { .. }
    ));
}

/// Verifies native `ScenarioLoadSource::DirectoryPath` produces byte-identical `scenario_bundle_hash`
/// and `state_hash` to `OpenHexArchiveBase64` (`G-6`).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn transport_host_directory_path_matches_openhex_base64_bundle_hash() {
    let temporary_directory = common::native_fs::TempTestDir::new("host-dir-load");
    let pack_files = bundle_to_pack_files(&sandbox_bundle());
    common::native_fs::write_pack_files_to_dir(temporary_directory.path(), &pack_files);

    let mut host = EngineTransportHost::for_ground_slice();
    let archive_summary = match host.handle_request(EngineTransportRequest::InitMatch {
        abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        source: ScenarioLoadSource::OpenHexArchiveBase64 {
            openhex_base64: sandbox_openhex_base64(),
        },
        match_seed: MatchSeedHex::from_u64(77),
    }) {
        EngineTransportResponse::StateSummary { summary } => summary,
        other => panic!("archive InitMatch must succeed, got {other:?}"),
    };
    let directory_summary = match host.handle_request(EngineTransportRequest::InitMatch {
        abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        source: ScenarioLoadSource::DirectoryPath {
            path: temporary_directory.path().to_string_lossy().into_owned(),
        },
        match_seed: MatchSeedHex::from_u64(77),
    }) {
        EngineTransportResponse::StateSummary { summary } => summary,
        other => panic!("native DirectoryPath InitMatch must succeed, got {other:?}"),
    };
    assert_eq!(
        directory_summary.scenario_bundle_hash,
        archive_summary.scenario_bundle_hash
    );
    assert_eq!(directory_summary.state_hash, archive_summary.state_hash);
}

/// Verifies wire defaults (`side_id: None`, `ao_margin_hexes: None`), explicit overrides
/// (`side_id: Some("axis")`, `ao_margin_hexes: Some(0)`), and zero-mutation `ValidateAction` (`G-6`).
#[test]
fn transport_host_enforces_wire_defaults_explicit_overrides_and_validate_action() {
    let engine = GroundSliceEngine::from_scenario(sandbox_bundle(), 105).expect("engine");
    let initial_hash = engine.state_hash();
    let mut host = EngineTransportHost::from_engine(engine, MatchSeedHex::from_u64(105));

    // `side_id: None` defaults to `allies`; `side_id: Some("axis")` projects Axis view & logs.
    match host.handle_request(EngineTransportRequest::GetFowView { side_id: None }) {
        EngineTransportResponse::FowView { view } => {
            assert_eq!(view.viewing_side, slug("allies"));
        }
        other => panic!("expected Allies FowView, got {other:?}"),
    }
    match host.handle_request(EngineTransportRequest::GetFowView {
        side_id: Some(slug("axis")),
    }) {
        EngineTransportResponse::FowView { view } => {
            assert_eq!(view.viewing_side, slug("axis"));
        }
        other => panic!("expected explicit Axis FowView, got {other:?}"),
    }
    match host.handle_request(EngineTransportRequest::GetTurnLogs {
        side_id: Some(slug("axis")),
    }) {
        EngineTransportResponse::TurnLogs {
            turn_event_log,
            combat_reports,
        } => {
            assert_eq!(turn_event_log.viewing_side, slug("axis"));
            assert_eq!(combat_reports.viewing_side, slug("axis"));
        }
        other => panic!("expected explicit Axis TurnLogs, got {other:?}"),
    }

    // `ao_margin_hexes: Some(0)` yields tighter AO bounds than `ao_margin_hexes: None` (default margin).
    let default_slice = match host.handle_request(EngineTransportRequest::GetTheaterFowSlice {
        side_id: None,
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        ao_margin_hexes: None,
    }) {
        EngineTransportResponse::TheaterFowSlice { slice } => slice,
        other => panic!("expected default TheaterFowSlice, got {other:?}"),
    };
    let tight_slice = match host.handle_request(EngineTransportRequest::GetTheaterFowSlice {
        side_id: Some(slug("allies")),
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        ao_margin_hexes: Some(0),
    }) {
        EngineTransportResponse::TheaterFowSlice { slice } => slice,
        other => panic!("expected tight TheaterFowSlice, got {other:?}"),
    };
    let default_bounds = default_slice.ao_bounds.expect("default AO bounds");
    let tight_bounds = tight_slice.ao_bounds.expect("tight AO bounds");
    assert!(
        tight_bounds.max_x.saturating_sub(tight_bounds.min_x)
            <= default_bounds.max_x.saturating_sub(default_bounds.min_x)
    );
    assert!(tight_slice.hexes.len() < default_slice.hexes.len());

    // `ValidateAction`: valid -> ValidationOk, invalid -> ValidationFailed; zero world mutation.
    assert_eq!(
        host.handle_request(EngineTransportRequest::ValidateAction {
            action: TurnAction::Ground {
                action: GroundAction::EntrenchUnit {
                    unit_id: slug("uk_infantry_1"),
                },
            },
        }),
        EngineTransportResponse::ValidationOk
    );
    match host.handle_request(EngineTransportRequest::ValidateAction {
        action: TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("nonexistent_unit"),
            },
        },
    }) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::ValidationFailed);
            assert!(error.validation_error.is_some());
        }
        other => panic!("invalid ValidateAction must return ValidationFailed, got {other:?}"),
    }
    assert_eq!(host.engine().expect("engine").state_hash(), initial_hash);
}

/// Verifies `stage2_committed_actions` increments strictly on `Ok` Stage 2 actions, never on
/// failed Stage 2 validations, and is NOT reset by a failed duplicate `BeginStage2` (`G-5`, `G-6`).
#[test]
fn transport_host_tracks_stage2_committed_actions_across_valid_and_failed_calls() {
    let mut stage2_world = sandbox_world(107);
    let mut stage2_economy = stage2_world.economy().stockpiles["uk"].clone();
    stage2_economy.available_ic = 80;
    stage2_world
        .set_power_economy(&slug("uk"), stage2_economy)
        .expect("seed UK IC");
    let mut host = EngineTransportHost::from_engine(
        ReferenceEngine::new(stage2_world),
        MatchSeedHex::from_u64(107),
    );

    match host.handle_request(EngineTransportRequest::BeginStage2) {
        EngineTransportResponse::Stage2Started { summary } => {
            assert_eq!(summary.stage, TurnExecutionStage::Stage2Strategic);
        }
        other => panic!("BeginStage2 must return Stage2Started, got {other:?}"),
    }
    match host.handle_request(EngineTransportRequest::ApplyAction {
        action: TurnAction::Economy {
            action: EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: SafeI64::new(15).expect("safe"),
            },
        },
    }) {
        EngineTransportResponse::ActionApplied { result } => {
            assert_eq!(
                result.state_hash.to_hex(),
                host.engine().expect("engine").state_hash().to_hex()
            );
        }
        other => panic!("Stage 2 InvestResearch must return ActionApplied, got {other:?}"),
    }

    // Failed Stage 2 action (ground movement banned in Stage 2) must NOT increment counter.
    match host.handle_request(EngineTransportRequest::ApplyAction {
        action: TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
        },
    }) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::ValidationFailed);
            assert_eq!(
                error.validation_error.expect("validation error").code(),
                ValidationErrorCode::WrongTurnPhase
            );
        }
        other => panic!("ground move in Stage 2 must fail validation, got {other:?}"),
    }

    // Failed duplicate `BeginStage2` must NOT reset `stage2_committed_actions` (stays 1).
    match host.handle_request(EngineTransportRequest::BeginStage2) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::EngineError);
            assert!(error.fow_error_code.is_some());
        }
        other => panic!("duplicate BeginStage2 must return EngineError, got {other:?}"),
    }

    let expected_delta = {
        let engine = host.engine().expect("engine");
        compute_stage2a_delta_summary(
            engine.active_fow_view().expect("frozen before"),
            engine.stage2_validation_view().expect("after"),
            &slug("uk"),
            1,
        )
        .expect("expected delta")
    };
    assert_eq!(
        host.handle_request(EngineTransportRequest::GetStage2DeltaSummary),
        EngineTransportResponse::Stage2Delta {
            delta: expected_delta.clone(),
        }
    );
    match host.handle_request(EngineTransportRequest::FinishStage2) {
        EngineTransportResponse::Stage2Finished { delta, .. } => {
            assert_eq!(delta, expected_delta);
        }
        other => panic!("FinishStage2 must return Stage2Finished, got {other:?}"),
    }
}

/// Verifies `stage2_committed_actions` resets cleanly after `EndTurn` (including after live-phase
/// `ApplyAction`) and after mid-Stage-2 `InitMatch` re-initialization (`G-5`, `G-6`).
#[test]
fn transport_host_resets_stage2_committed_actions_on_end_turn_and_re_init_match() {
    let mut host = EngineTransportHost::for_ground_slice();
    let archive_base64 = sandbox_openhex_base64();
    assert!(matches!(
        host.handle_request(EngineTransportRequest::InitMatch {
            abi_version: PROTOCOL_ABI_VERSION.to_owned(),
            source: ScenarioLoadSource::OpenHexArchiveBase64 {
                openhex_base64: archive_base64.clone(),
            },
            match_seed: MatchSeedHex::from_u64(201),
        }),
        EngineTransportResponse::StateSummary { .. }
    ));

    // Commit 1 Stage 2 action, exit Stage 2, apply a live MoveUnit capturing (4, 1) (emitting
    // HexCaptured), EndTurn -> USA Stage 2 starts strictly at 0.
    match host.handle_request(EngineTransportRequest::BeginStage2) {
        EngineTransportResponse::Stage2Started { summary } => {
            assert_eq!(summary.stage, TurnExecutionStage::Stage2Strategic);
        }
        other => panic!("BeginStage2 must return Stage2Started, got {other:?}"),
    }
    match host.handle_request(EngineTransportRequest::ApplyAction {
        action: TurnAction::Ground {
            action: GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_armor_1"),
                },
                new_command_node_id: slug("uk_hq_west"),
            },
        },
    }) {
        EngineTransportResponse::ActionApplied { result } => {
            assert_eq!(
                result.state_hash.to_hex(),
                host.engine().expect("engine").state_hash().to_hex()
            );
        }
        other => panic!("Stage 2 ReassignCommand must return ActionApplied, got {other:?}"),
    }
    assert!(matches!(
        host.handle_request(EngineTransportRequest::FinishStage2),
        EngineTransportResponse::Stage2Finished { .. }
    ));
    match host.handle_request(EngineTransportRequest::ApplyAction {
        action: TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 0), HexCoord::new(4, 1)],
            },
        },
    }) {
        EngineTransportResponse::ActionApplied { result } => {
            assert_eq!(
                result.state_hash.to_hex(),
                host.engine().expect("engine").state_hash().to_hex()
            );
            assert!(
                !result.events.is_empty(),
                "capturing unowned hex (4, 1) must surface HexCaptured in ApplyActionWireResult::events"
            );
        }
        other => panic!("live MoveUnit must return ActionApplied, got {other:?}"),
    }
    assert!(matches!(
        host.handle_request(EngineTransportRequest::EndTurn),
        EngineTransportResponse::TurnEnded { .. }
    ));
    assert!(matches!(
        host.handle_request(EngineTransportRequest::BeginStage2),
        EngineTransportResponse::Stage2Started { .. }
    ));
    match host.handle_request(EngineTransportRequest::GetStage2DeltaSummary) {
        EngineTransportResponse::Stage2Delta { delta } => {
            assert_eq!(delta.committed_action_count, 0);
        }
        other => panic!("fresh USA Stage 2 must report 0 committed actions, got {other:?}"),
    }

    // Re-initialize mid-Stage-2 after committing an action -> counter resets back to 0.
    assert!(matches!(
        host.handle_request(EngineTransportRequest::InitMatch {
            abi_version: PROTOCOL_ABI_VERSION.to_owned(),
            source: ScenarioLoadSource::OpenHexArchiveBase64 {
                openhex_base64: archive_base64.clone(),
            },
            match_seed: MatchSeedHex::from_u64(202),
        }),
        EngineTransportResponse::StateSummary { .. }
    ));
    assert!(matches!(
        host.handle_request(EngineTransportRequest::BeginStage2),
        EngineTransportResponse::Stage2Started { .. }
    ));
    assert!(matches!(
        host.handle_request(EngineTransportRequest::ApplyAction {
            action: TurnAction::Ground {
                action: GroundAction::ReassignCommand {
                    target: CommandableEntityRef::GroundUnit {
                        id: slug("uk_armor_1"),
                    },
                    new_command_node_id: slug("uk_hq_west"),
                },
            },
        }),
        EngineTransportResponse::ActionApplied { .. }
    ));
    assert!(matches!(
        host.handle_request(EngineTransportRequest::InitMatch {
            abi_version: PROTOCOL_ABI_VERSION.to_owned(),
            source: ScenarioLoadSource::OpenHexArchiveBase64 {
                openhex_base64: archive_base64,
            },
            match_seed: MatchSeedHex::from_u64(203),
        }),
        EngineTransportResponse::StateSummary { .. }
    ));
    assert!(matches!(
        host.handle_request(EngineTransportRequest::BeginStage2),
        EngineTransportResponse::Stage2Started { .. }
    ));
    match host.handle_request(EngineTransportRequest::GetStage2DeltaSummary) {
        EngineTransportResponse::Stage2Delta { delta } => {
            assert_eq!(delta.committed_action_count, 0);
        }
        other => panic!("re-InitMatch must reset Stage 2 counter to 0, got {other:?}"),
    }
}
