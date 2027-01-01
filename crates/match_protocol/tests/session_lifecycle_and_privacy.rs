//! Contract tests for live [`MatchSession`] privacy, `CINV-2`-safe read forwarders, full
//! [`RecordingSimulationEngine`] forwarding and step recording, typed `fog_of_war` error
//! preservation, `victory_points()` mapping, `end_turn` and `seal_terminal_turn` guards,
//! poisoned/post-victory locks, and `FowTracker` `state_revision` resets (`G-5`, `G-7`, `INV-2`,
//! `INV-4`, `INV-5`).

mod common;

use common::{
    allies_side, axis_side, build_genuinely_poisoned_session, mid_turn_victory_action,
    mid_turn_victory_bundle, sandbox_bundle, sandbox_viewport, slug, turn_zero_victory_bundle,
};
use fog_of_war::{
    ApplyActionError, FowErrorCode, SimulationEngine, TurnExecutionStage, ValidationErrorCode,
};
use match_protocol::{
    DEFAULT_REPLAY_CACHE_BYTES, ImportBundleOutcome, MatchProtocolErrorCode, MatchSession,
    ProtocolReplayStep, ReplaySession,
};
use sim_core::{GroundAction, HexCoord, PlayableSide, StaticScenario, TurnAction};
use turn_engine::TurnEngine;

/// Verifies `MatchSession` exposes exact `CINV-2`-safe read forwarders (exact `victory_points()`,
/// distinct Allies vs Axis `fow_view`, `UnknownSide` rejection, and typed `validate_action` codes)
/// (`G-5`, `G-7`, `INV-2`).
#[test]
fn cinv2_read_forwarders_and_validate_action_preserve_typed_errors() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let expected_vp = TurnEngine::from_static_scenario(scenario.clone(), 760)
        .expect("oracle engine")
        .victory_points()
        .expect("oracle victory points");
    let session = MatchSession::new(scenario, "read-forwarders", 760).expect("new session");

    assert_eq!(session.turn(), 1);
    assert_eq!(session.active_side(), PlayableSide::Allies);
    assert_eq!(session.active_side_id(), &allies_side());
    assert_eq!(session.active_power(), &slug("uk"));
    assert_eq!(session.victor(), None);
    assert_eq!(session.stage(), TurnExecutionStage::TurnStart);
    assert!(!session.is_poisoned());
    assert_eq!(
        session.victory_points().expect("victory points"),
        expected_vp
    );
    assert!(!session.role_topology().major_powers.is_empty());

    let allies_view = session.fow_view(&allies_side()).expect("allies fow_view");
    let axis_view = session.fow_view(&axis_side()).expect("axis fow_view");
    assert_eq!(allies_view.viewing_side, allies_side());
    assert_eq!(axis_view.viewing_side, axis_side());
    assert!(
        allies_view
            .friendly_ground_units
            .contains_key("uk_infantry_1")
    );
    assert!(
        !allies_view
            .friendly_ground_units
            .contains_key("germany_infantry_1")
    );
    assert!(
        axis_view
            .friendly_ground_units
            .contains_key("germany_infantry_1")
    );
    assert!(
        !axis_view
            .friendly_ground_units
            .contains_key("uk_infantry_1")
    );
    assert_eq!(
        session.active_fow_view().expect("active fow").viewing_side,
        allies_side()
    );

    let unknown_side = slug("unknown_side");
    assert_eq!(
        session
            .fow_view(&unknown_side)
            .expect_err("unknown fow")
            .code,
        FowErrorCode::UnknownSide
    );
    assert_eq!(
        session
            .render_slice(&unknown_side, sandbox_viewport())
            .expect_err("unknown render_slice")
            .code,
        FowErrorCode::UnknownSide
    );
    assert_eq!(
        session
            .turn_event_log(&unknown_side)
            .expect_err("unknown event log")
            .code,
        FowErrorCode::UnknownSide
    );
    assert_eq!(
        session
            .combat_reports(&unknown_side)
            .expect_err("unknown combat reports")
            .code,
        FowErrorCode::UnknownSide
    );

    assert!(
        session
            .theater_fow_slice(&allies_side(), &slug("uk"), &slug("uk_theater_west"), None)
            .is_ok()
    );
    assert!(
        session
            .render_slice(&allies_side(), sandbox_viewport())
            .is_ok()
    );
    assert_eq!(
        session
            .turn_event_log(&allies_side())
            .expect("allies log")
            .viewing_side,
        allies_side()
    );
    assert_eq!(
        session
            .combat_reports(&allies_side())
            .expect("allies reports")
            .viewing_side,
        allies_side()
    );
    assert_eq!(
        session
            .stage2_validation_view()
            .expect_err("Stage2 view at TurnStart")
            .code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        session
            .observer_view()
            .expect_err("pre-terminal observer")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    assert_eq!(
        session
            .observer_render_slice(sandbox_viewport())
            .expect_err("pre-terminal observer_render_slice")
            .code,
        FowErrorCode::ObserverNotAllowed
    );

    let entrench_uk = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    let wrong_owner_entrench = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("usa_infantry_1"),
        },
    };
    assert!(session.validate_action(&entrench_uk).is_ok());
    assert_eq!(
        session
            .validate_action(&wrong_owner_entrench)
            .expect_err("non-active power unit")
            .code(),
        ValidationErrorCode::NotOwnedByActivePower
    );
}

/// Verifies every `SimulationEngine` metadata getter, read projection, `validate_action`, step
/// recording path, and unkeyed `end_turn()` rejection on `RecordingSimulationEngine` (`G-5`,
/// `G-7`, `INV-2`).
#[test]
fn recording_engine_mut_forwards_all_simulation_engine_methods_and_records_ok_steps() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session =
        MatchSession::new(scenario.clone(), "recording-adapter", 760).expect("new session");

    let expected_turn = session.turn();
    let expected_side = session.active_side();
    let expected_side_id = session.active_side_id().clone();
    let expected_power = session.active_power().clone();
    let expected_victor = session.victor();
    let expected_stage = session.stage();
    let expected_hash = session.state_hash();
    let expected_topology = session.role_topology().clone();

    let entrench_uk = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    let wrong_owner_entrench = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("usa_infantry_1"),
        },
    };

    {
        let mut recording = session.recording_engine_mut();
        assert_eq!(
            recording.static_scenario().bundle_hash(),
            scenario.bundle_hash()
        );
        assert_eq!(recording.role_topology(), &expected_topology);
        assert_eq!(recording.turn(), expected_turn);
        assert_eq!(recording.active_side(), expected_side);
        assert_eq!(recording.active_side_id(), &expected_side_id);
        assert_eq!(recording.active_power(), &expected_power);
        assert_eq!(recording.victor(), expected_victor);
        assert_eq!(recording.stage(), expected_stage);
        assert_eq!(recording.state_hash(), expected_hash);

        assert_eq!(
            recording
                .active_fow_view()
                .expect("adapter active fow")
                .viewing_side,
            allies_side()
        );
        let adapter_allies = recording
            .fow_view(&allies_side())
            .expect("adapter allies fow");
        let adapter_axis = recording.fow_view(&axis_side()).expect("adapter axis fow");
        assert_eq!(adapter_allies.viewing_side, allies_side());
        assert_eq!(adapter_axis.viewing_side, axis_side());
        assert!(
            adapter_allies
                .friendly_ground_units
                .contains_key("uk_infantry_1")
        );
        assert!(
            adapter_axis
                .friendly_ground_units
                .contains_key("germany_infantry_1")
        );
        assert!(
            recording
                .theater_fow_slice(&allies_side(), &slug("uk"), &slug("uk_theater_west"), None)
                .is_ok()
        );
        assert!(
            recording
                .render_slice(&allies_side(), sandbox_viewport())
                .is_ok()
        );
        assert_eq!(
            recording
                .turn_event_log(&allies_side())
                .expect("adapter event log")
                .viewing_side,
            allies_side()
        );
        assert_eq!(
            recording
                .combat_reports(&allies_side())
                .expect("adapter combat reports")
                .viewing_side,
            allies_side()
        );
        assert_eq!(
            recording
                .stage2_validation_view()
                .expect_err("adapter stage2 view at TurnStart")
                .code,
            FowErrorCode::StageViolation
        );
        assert!(recording.validate_action(&entrench_uk).is_ok());
        assert_eq!(
            recording
                .validate_action(&wrong_owner_entrench)
                .expect_err("adapter validate_action preserves code")
                .code(),
            ValidationErrorCode::NotOwnedByActivePower
        );

        recording.begin_stage2().expect("adapter begin Stage 2");
        assert!(recording.stage2_validation_view().is_ok());
        assert_eq!(
            recording
                .observer_view()
                .expect_err("pre-terminal adapter observer")
                .code,
            FowErrorCode::ObserverNotAllowed
        );
        assert_eq!(
            recording
                .observer_render_slice(sandbox_viewport())
                .expect_err("pre-terminal adapter observer_render_slice")
                .code,
            FowErrorCode::ObserverNotAllowed
        );
        let stage2_error = recording
            .apply_action(&entrench_uk)
            .expect_err("entrench disallowed in Stage 2");
        assert!(matches!(
            stage2_error,
            ApplyActionError::Validation(ref validation)
                if validation.code() == ValidationErrorCode::WrongTurnPhase
        ));
        let _ = recording.finish_stage2().expect("adapter finish Stage 2");
        let _ = recording
            .apply_action(&entrench_uk)
            .expect("adapter apply_action");
        assert_eq!(
            recording
                .end_turn()
                .expect_err("unkeyed adapter end_turn")
                .code,
            FowErrorCode::StageViolation
        );
    }

    let (_, bundle) = session.end_turn("recorded-turn-1").expect("keyed end_turn");
    assert_eq!(
        bundle.steps,
        vec![
            ProtocolReplayStep::BeginStage2 {},
            ProtocolReplayStep::FinishStage2 {},
            ProtocolReplayStep::ApplyAction {
                action: entrench_uk,
            },
            ProtocolReplayStep::EndTurn {},
        ]
    );
}

/// Verifies `victory_points()` in Stage 2 maps `Fow(StageViolation)` to `InvalidBoundary`, and
/// non-poison direct mutator or `end_turn` failures preserve recorded `pending_steps` (`G-5`,
/// `G-7`, `INV-4`).
#[test]
fn end_turn_and_direct_mutator_failures_preserve_pending_steps_and_stage2_vp_mapping() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario, "non-poison-rollback", 764).expect("new session");

    let entrench_uk = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    session.begin_stage2().expect("enter Stage 2");
    assert!(session.stage2_validation_view().is_ok());
    assert_eq!(
        session
            .victory_points()
            .expect_err("victory_points in Stage 2")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    assert_eq!(
        session
            .begin_stage2()
            .expect_err("nested begin_stage2 fails StageViolation")
            .code,
        FowErrorCode::StageViolation
    );
    assert!(matches!(
        session.apply_action(&entrench_uk),
        Err(ApplyActionError::Validation(ref validation))
            if validation.code() == ValidationErrorCode::WrongTurnPhase
    ));
    assert_eq!(
        session
            .end_turn("stage2-end-turn")
            .expect_err("end_turn in Stage 2 must fail InvalidBoundary")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    let _ = session.finish_stage2().expect("finish Stage 2");
    let _ = session.apply_action(&entrench_uk).expect("entrench live");
    assert_eq!(
        session
            .end_turn("bad space key")
            .expect_err("bad idempotency_key")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );
    assert_eq!(
        session
            .end_turn("https://secret.example/key")
            .expect_err("URL idempotency_key")
            .code,
        MatchProtocolErrorCode::CredentialRejected
    );

    let (_, bundle) = session
        .end_turn("valid-after-errors")
        .expect("end_turn must succeed with preserved pending_steps");
    assert_eq!(
        bundle.steps,
        vec![
            ProtocolReplayStep::BeginStage2 {},
            ProtocolReplayStep::FinishStage2 {},
            ProtocolReplayStep::ApplyAction {
                action: entrench_uk,
            },
            ProtocolReplayStep::EndTurn {},
        ]
    );
}

/// Verifies mid-turn victory enforces post-victory mutation locks and blocks observer and replay
/// APIs across both `MatchSession` and `RecordingSimulationEngine` while unsealed (`G-5`, `INV-2`).
#[test]
fn mid_turn_victory_locks_mutations_and_observer_until_sealed() {
    let scenario =
        StaticScenario::from_bundle(mid_turn_victory_bundle()).expect("mid-turn victory scenario");
    let mut session = MatchSession::new(scenario, "mid-turn-lock", 761).expect("new session");
    let _ = session
        .apply_action(&mid_turn_victory_action())
        .expect("trigger mid-turn victory");
    assert_eq!(session.victor(), Some(PlayableSide::Allies));

    let probe_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    let unsealed_hash = session.state_hash();

    assert_eq!(
        session
            .begin_stage2()
            .expect_err("begin_stage2 locked")
            .code,
        FowErrorCode::MatchEnded
    );
    assert_eq!(
        session
            .finish_stage2()
            .expect_err("finish_stage2 locked")
            .code,
        FowErrorCode::MatchEnded
    );
    assert!(matches!(
        session.apply_action(&probe_action),
        Err(ApplyActionError::Engine(ref fow_error)) if fow_error.code == FowErrorCode::MatchEnded
    ));
    assert_eq!(
        session
            .end_turn("cannot-end")
            .expect_err("end_turn locked")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    assert_eq!(
        session
            .observer_view()
            .expect_err("unsealed observer_view")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    assert_eq!(
        session
            .observer_render_slice(sandbox_viewport())
            .expect_err("unsealed observer_render_slice")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    assert_eq!(
        ReplaySession::from_completed_session(&session, DEFAULT_REPLAY_CACHE_BYTES)
            .expect_err("unsealed from_completed_session")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    let mut recording = session.recording_engine_mut();
    assert_eq!(
        recording
            .begin_stage2()
            .expect_err("adapter begin_stage2")
            .code,
        FowErrorCode::MatchEnded
    );
    assert_eq!(
        recording
            .finish_stage2()
            .expect_err("adapter finish_stage2")
            .code,
        FowErrorCode::MatchEnded
    );
    assert!(matches!(
        recording.apply_action(&probe_action),
        Err(ApplyActionError::Engine(ref fow_error)) if fow_error.code == FowErrorCode::MatchEnded
    ));
    assert_eq!(
        recording.end_turn().expect_err("adapter end_turn").code,
        FowErrorCode::MatchEnded
    );
    assert_eq!(
        recording
            .observer_view()
            .expect_err("adapter unsealed observer")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    assert_eq!(
        recording
            .observer_render_slice(sandbox_viewport())
            .expect_err("adapter unsealed observer_render_slice")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    assert_eq!(recording.state_hash(), unsealed_hash);
}

/// Verifies `seal_terminal_turn` rejects non-terminal, poisoned, Turn-0 instant victory, and
/// invalid/secret `idempotency_key` calls while preserving `pending_steps` and keeping Turn-0
/// victory mutations locked (`G-5`, `INV-4`, `INV-5`).
#[test]
fn seal_terminal_turn_rejects_invalid_boundaries_and_preserves_pending_steps_on_bad_key() {
    let normal_scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut normal_session = MatchSession::new(normal_scenario, "seal-normal", 765).expect("new");
    assert_eq!(
        normal_session
            .seal_terminal_turn("key-1")
            .expect_err("non-terminal seal_terminal_turn")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    let (_, mut poisoned_session, _) =
        build_genuinely_poisoned_session("seal-poison", 766, false, false);
    assert_eq!(
        poisoned_session
            .seal_terminal_turn("key-1")
            .expect_err("poisoned seal_terminal_turn")
            .code,
        MatchProtocolErrorCode::SessionPoisoned
    );

    let turn_zero_scenario =
        StaticScenario::from_bundle(turn_zero_victory_bundle()).expect("turn-0 victory scenario");
    let mut turn_zero_session =
        MatchSession::new(turn_zero_scenario, "seal-t0", 767).expect("t0 victory session");
    let probe_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    assert_eq!(
        turn_zero_session
            .seal_terminal_turn("key-t0")
            .expect_err("Turn-0 instant victory has empty pending_steps")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    assert_eq!(
        turn_zero_session.begin_stage2().expect_err("t0 begin").code,
        FowErrorCode::MatchEnded
    );
    assert!(matches!(
        turn_zero_session.apply_action(&probe_action),
        Err(ApplyActionError::Engine(ref fow_error)) if fow_error.code == FowErrorCode::MatchEnded
    ));
    assert_eq!(
        turn_zero_session
            .end_turn("t0-end")
            .expect_err("t0 end")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    let victory_scenario =
        StaticScenario::from_bundle(mid_turn_victory_bundle()).expect("victory scenario");
    let mut victory_session =
        MatchSession::new(victory_scenario, "seal-bad-key", 768).expect("victory session");
    let winning_action = mid_turn_victory_action();
    let _ = victory_session
        .apply_action(&winning_action)
        .expect("trigger mid-turn victory");
    assert_eq!(
        victory_session
            .seal_terminal_turn("bad space key")
            .expect_err("bad key grammar")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );
    assert_eq!(
        victory_session
            .seal_terminal_turn("sk-badseal1")
            .expect_err("secret key")
            .code,
        MatchProtocolErrorCode::CredentialRejected
    );
    let sealed_bundle = victory_session
        .seal_terminal_turn("valid-seal-key")
        .expect("pending_steps must survive bad seal key attempts");
    assert_eq!(
        sealed_bundle.steps,
        vec![ProtocolReplayStep::ApplyAction {
            action: winning_action,
        }]
    );
}

/// Verifies `seal_terminal_turn` omits trailing `EndTurn`, unlocks observer and replay APIs (on
/// both `MatchSession` and `RecordingSimulationEngine`), keeps mutations locked post-seal, rejects
/// double sealing, and imports cleanly on a peer (`G-5`, `INV-2`, `INV-5`).
#[test]
fn seal_terminal_turn_unlocks_observer_keeps_post_seal_lock_and_imports_on_peer() {
    let scenario =
        StaticScenario::from_bundle(mid_turn_victory_bundle()).expect("mid-turn victory scenario");
    let mut session =
        MatchSession::new(scenario.clone(), "mid-turn-seal", 761).expect("new session");
    let winning_action = mid_turn_victory_action();
    let _ = session
        .apply_action(&winning_action)
        .expect("trigger mid-turn victory");

    let terminal_bundle = session
        .seal_terminal_turn("seal-victory-1")
        .expect("seal_terminal_turn must succeed");
    assert_eq!(session.current_turn_seq(), 1);
    assert_eq!(
        terminal_bundle.steps,
        vec![ProtocolReplayStep::ApplyAction {
            action: winning_action,
        }]
    );
    assert_eq!(
        session
            .seal_terminal_turn("seal-victory-2")
            .expect_err("second seal_terminal_turn must fail")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    // Post-seal mutation lock remains active.
    let probe_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    assert_eq!(
        session.begin_stage2().expect_err("post-seal begin").code,
        FowErrorCode::MatchEnded
    );
    assert_eq!(
        session.finish_stage2().expect_err("post-seal finish").code,
        FowErrorCode::MatchEnded
    );
    assert!(matches!(
        session.apply_action(&probe_action),
        Err(ApplyActionError::Engine(ref fow_error)) if fow_error.code == FowErrorCode::MatchEnded
    ));
    assert_eq!(
        session
            .end_turn("post-seal-end")
            .expect_err("post-seal end")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    // Sealed observer and replay APIs unlock on both session and recording adapter.
    assert_eq!(
        session
            .observer_view()
            .expect("sealed observer_view")
            .victor,
        Some(PlayableSide::Allies)
    );
    assert!(session.observer_render_slice(sandbox_viewport()).is_ok());
    assert!(session.recording_engine_mut().observer_view().is_ok());
    assert!(
        session
            .recording_engine_mut()
            .observer_render_slice(sandbox_viewport())
            .is_ok()
    );
    assert!(ReplaySession::from_completed_session(&session, DEFAULT_REPLAY_CACHE_BYTES).is_ok());

    let mut peer = MatchSession::new(scenario, "mid-turn-seal", 761).expect("peer session");
    assert_eq!(
        peer.import_turn_bundle(&terminal_bundle)
            .expect("peer imports terminal bundle"),
        ImportBundleOutcome::Applied
    );
    assert_eq!(peer.victor(), Some(PlayableSide::Allies));
    assert_eq!(peer.state_hash(), session.state_hash());
    assert!(peer.observer_view().is_ok());
}

/// Verifies poisoned `MatchSession` fails closed with `FowErrorCode::StageViolation` on live
/// mutators and `recording_engine_mut`, `FowErrorCode::ObserverNotAllowed` on observer
/// projections, and `MatchProtocolErrorCode::SessionPoisoned` on `victory_points()` (`G-5`, `G-7`).
#[test]
fn poisoned_session_guards_live_mutators_recording_adapter_observer_and_victory_points() {
    let (_, mut session, _) =
        build_genuinely_poisoned_session("poison-live-guards", 762, false, false);
    let probe_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };

    assert_eq!(
        session
            .victory_points()
            .expect_err("poisoned victory_points")
            .code,
        MatchProtocolErrorCode::SessionPoisoned
    );
    assert_eq!(
        session
            .begin_stage2()
            .expect_err("poisoned begin_stage2")
            .code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        session
            .finish_stage2()
            .expect_err("poisoned finish_stage2")
            .code,
        FowErrorCode::StageViolation
    );
    assert!(matches!(
        session.apply_action(&probe_action),
        Err(ApplyActionError::Engine(ref fow_error))
            if fow_error.code == FowErrorCode::StageViolation
    ));
    assert_eq!(
        session
            .end_turn("poisoned-end")
            .expect_err("poisoned end_turn")
            .code,
        MatchProtocolErrorCode::SessionPoisoned
    );
    assert_eq!(
        session
            .observer_view()
            .expect_err("poisoned observer_view")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    assert_eq!(
        session
            .observer_render_slice(sandbox_viewport())
            .expect_err("poisoned observer_render_slice")
            .code,
        FowErrorCode::ObserverNotAllowed
    );

    let mut recording = session.recording_engine_mut();
    assert_eq!(
        recording
            .begin_stage2()
            .expect_err("adapter poisoned begin")
            .code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        recording
            .finish_stage2()
            .expect_err("adapter poisoned finish")
            .code,
        FowErrorCode::StageViolation
    );
    assert!(matches!(
        recording.apply_action(&probe_action),
        Err(ApplyActionError::Engine(ref fow_error))
            if fow_error.code == FowErrorCode::StageViolation
    ));
    assert_eq!(
        recording
            .end_turn()
            .expect_err("adapter poisoned end_turn")
            .code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        recording
            .observer_view()
            .expect_err("adapter poisoned observer")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    assert_eq!(
        recording
            .observer_render_slice(sandbox_viewport())
            .expect_err("adapter poisoned observer_render_slice")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
}

/// Verifies rebuilding `TurnEngine` resets `FowTracker` `state_revision` to `1` on
/// `from_save_bytes`, while `import_turn_bundle` (`Applied`) applies verified steps to the live
/// engine so `state_revision` advances monotonically, and `AlreadyApplied` leaves `state_revision`
/// unchanged (`G-5`, `§2.2.5`).
#[test]
fn fow_state_revision_resets_to_1_on_load_and_advances_on_applied_import_but_not_on_duplicate() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut sender = MatchSession::new(scenario.clone(), "rev-reset", 763).expect("sender");
    let mut receiver = MatchSession::new(scenario.clone(), "rev-reset", 763).expect("receiver");

    let initial_revision = sender
        .fow_view(&allies_side())
        .expect("rev 1")
        .state_revision;
    assert_eq!(initial_revision, 1);
    let _ = sender
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
        })
        .expect("move uk unit");
    let bumped_revision = sender
        .fow_view(&allies_side())
        .expect("rev 2")
        .state_revision;
    assert!(bumped_revision > 1);
    let (_, turn_one_bundle) = sender.end_turn("rev-turn-1").expect("seal turn 1");

    let save_bytes = sender.to_save_bytes().expect("save");
    let reloaded = MatchSession::from_save_bytes(scenario, &save_bytes).expect("reload");
    assert_eq!(
        reloaded
            .fow_view(&allies_side())
            .expect("reloaded revision")
            .state_revision,
        1
    );

    assert_eq!(
        receiver
            .fow_view(&allies_side())
            .expect("receiver initial revision")
            .state_revision,
        1
    );
    assert_eq!(
        receiver
            .import_turn_bundle(&turn_one_bundle)
            .expect("apply turn 1"),
        ImportBundleOutcome::Applied
    );
    assert_eq!(
        receiver
            .fow_view(&allies_side())
            .expect("post-import revision")
            .state_revision,
        bumped_revision
    );

    let _ = receiver
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("usa_infantry_1"),
            },
        })
        .expect("entrench usa");
    let mid_turn_revision = receiver
        .fow_view(&allies_side())
        .expect("bumped mid-turn revision")
        .state_revision;
    assert!(mid_turn_revision > 1);
    assert_eq!(
        receiver
            .import_turn_bundle(&turn_one_bundle)
            .expect("duplicate turn 1 mid-turn"),
        ImportBundleOutcome::AlreadyApplied
    );
    assert_eq!(
        receiver
            .fow_view(&allies_side())
            .expect("unchanged revision after AlreadyApplied")
            .state_revision,
        mid_turn_revision
    );
}

/// Advances `turn_count` power turns via `end_turn`, verifying the final turn seals victory with
/// trailing `EndTurn`, imports cleanly on a peer, round-trips through `SaveContainer`, and
/// replays cleanly to `latest_turn_seq()`.
fn assert_end_of_turn_victory_round_trip(
    scenario: std::sync::Arc<StaticScenario>,
    match_id: &str,
    match_seed: u64,
    turn_count: u32,
) {
    let mut session =
        MatchSession::new(scenario.clone(), match_id, match_seed).expect("new session");
    let mut peer = MatchSession::new(scenario.clone(), match_id, match_seed).expect("peer session");
    let mut final_bundle = None;

    for turn_index in 1..=turn_count {
        let (_, bundle) = session
            .end_turn(format!("{match_id}-turn-{turn_index}"))
            .expect("end_turn must succeed including end-of-turn victory");
        assert_eq!(
            bundle.steps.last(),
            Some(&ProtocolReplayStep::EndTurn {}),
            "end_turn bundle must end with ProtocolReplayStep::EndTurn"
        );
        if turn_index < turn_count {
            assert_eq!(session.victor(), None, "non-final turn must remain active");
            assert_eq!(
                peer.import_turn_bundle(&bundle)
                    .expect("peer imports non-final turn"),
                ImportBundleOutcome::Applied
            );
        } else {
            final_bundle = Some(bundle);
        }
    }

    let terminal_bundle = final_bundle.expect("final terminal turn bundle");
    assert!(
        session.victor().is_some(),
        "final end_turn must set session.victor()"
    );
    assert!(
        session.all_staff_dispatches().is_ok(),
        "sealed end-of-turn victory must unlock all_staff_dispatches"
    );
    assert_eq!(
        session
            .observer_view()
            .expect("sealed end-of-turn victory must unlock observer_view")
            .victor,
        session.victor()
    );

    assert_eq!(
        peer.import_turn_bundle(&terminal_bundle)
            .expect("peer imports end-of-turn victory bundle"),
        ImportBundleOutcome::Applied
    );
    assert_eq!(peer.state_hash(), session.state_hash());
    assert_eq!(peer.latest_chain_hash(), session.latest_chain_hash());
    assert_eq!(peer.victor(), session.victor());

    let save_bytes = session
        .to_save_bytes()
        .expect("end-of-turn victory session must encode to save bytes");
    let reloaded = MatchSession::from_save_bytes(scenario.clone(), &save_bytes)
        .expect("end-of-turn victory save must reload cleanly");
    assert_eq!(reloaded.state_hash(), session.state_hash());
    assert_eq!(reloaded.latest_chain_hash(), session.latest_chain_hash());
    assert_eq!(reloaded.victor(), session.victor());

    let mut replay =
        ReplaySession::from_save_bytes(scenario, &save_bytes, DEFAULT_REPLAY_CACHE_BYTES)
            .expect("end-of-turn victory save must open in ReplaySession");
    replay
        .jump_to_turn(replay.latest_turn_seq())
        .expect("replay must jump cleanly to end-of-turn victory turn");
    assert_eq!(replay.state_hash(), session.state_hash());
    assert_eq!(replay.victor(), session.victor());
}

/// Verifies `MatchSession::end_turn()` triggering end-of-turn victory via `max_rounds` tiebreak
/// seals with trailing `EndTurn`, imports on a peer, reloads, and replays cleanly (`G-5`, `INV-5`,
/// `CODE-001`).
#[test]
fn end_turn_max_rounds_victory_seals_imports_reloads_and_replays_cleanly() {
    let mut max_rounds_bundle = sandbox_bundle();
    max_rounds_bundle.meta.calendar.max_rounds = 1;
    let scenario = StaticScenario::from_bundle(max_rounds_bundle).expect("max-rounds scenario");
    assert_end_of_turn_victory_round_trip(scenario, "max-rounds-end-victory", 768, 3);
}

/// Verifies `MatchSession::end_turn()` triggering end-of-turn victory via an expired pending
/// `DecisionSpec` default option seals with trailing `EndTurn`, imports on a peer, reloads, and
/// replays cleanly (`G-5`, `INV-5`, `CODE-001`).
#[test]
fn end_turn_expired_pending_decision_victory_seals_imports_reloads_and_replays_cleanly() {
    let scenario =
        StaticScenario::from_bundle(mid_turn_victory_bundle()).expect("expired decision scenario");
    assert_end_of_turn_victory_round_trip(scenario, "expired-decision-end-victory", 769, 1);
}

/// Verifies a genuinely poisoned `MatchSession` returns `ValidationErrorCode::RuleViolation` from
/// both `MatchSession::validate_action` and `RecordingSimulationEngine::validate_action`, while
/// recovering restores normal `Ok(())` validation (`G-5`, `G-7`, `CODE-018`).
#[test]
fn poisoned_session_validate_action_returns_rule_violation_on_session_and_recording_adapter() {
    let (_, mut session, _) =
        build_genuinely_poisoned_session("poison-validate-action", 769, false, false);
    let valid_uk_entrench = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };

    assert_eq!(
        session
            .validate_action(&valid_uk_entrench)
            .expect_err("poisoned MatchSession::validate_action must fail")
            .code(),
        ValidationErrorCode::RuleViolation
    );
    assert_eq!(
        session
            .recording_engine_mut()
            .validate_action(&valid_uk_entrench)
            .expect_err("poisoned RecordingSimulationEngine::validate_action must fail")
            .code(),
        ValidationErrorCode::RuleViolation
    );

    session
        .recover_last_clean_turn()
        .expect("recovering poisoned session restores clean turn");
    assert!(session.validate_action(&valid_uk_entrench).is_ok());
    assert!(
        session
            .recording_engine_mut()
            .validate_action(&valid_uk_entrench)
            .is_ok()
    );
}

/// Verifies `end_turn` rejects reusing a committed `idempotency_key` across turns with
/// `IdempotencyConflict` and leaves session state unchanged (`G-5`, `INV-4`, `§2.2.5`).
#[test]
fn end_turn_rejects_duplicate_idempotency_key_across_turns() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario, "dup-key-local", 770).expect("session");

    let _ = session.end_turn("shared-turn-key").expect("first turn");
    let hash_after_turn_one = session.state_hash();
    let power_after_turn_one = session.active_power().clone();

    let error = session
        .end_turn("shared-turn-key")
        .expect_err("reusing idempotency_key on second turn must fail");
    assert_eq!(error.code, MatchProtocolErrorCode::IdempotencyConflict);
    assert_eq!(session.current_turn_seq(), 1);
    assert_eq!(session.state_hash(), hash_after_turn_one);
    assert_eq!(session.active_power(), &power_after_turn_one);
}

/// Verifies `pending_steps()` exposes the open turn's recorded steps in order so hosts can persist
/// and replay draft orders onto a reloaded session, and clears on `end_turn` and
/// `recover_last_clean_turn` (`G-5`, `§2.2.5`).
#[test]
fn pending_steps_accessor_tracks_open_turn_and_replays_cleanly_after_reload() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario.clone(), "pending-steps-test", 771).expect("new");
    let baseline_save = session.to_save_bytes().expect("clean turn-0 save");
    assert!(session.pending_steps().is_empty());

    let move_action = TurnAction::Ground {
        action: GroundAction::MoveUnit {
            unit_id: slug("uk_infantry_1"),
            path: vec![HexCoord::new(3, 1)],
        },
    };
    let _ = session.apply_action(&move_action).expect("move uk unit");
    let entrench_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    let _ = session
        .apply_action(&entrench_action)
        .expect("entrench uk unit");

    let recorded = session.pending_steps().to_vec();
    assert_eq!(
        recorded,
        vec![
            ProtocolReplayStep::ApplyAction {
                action: move_action,
            },
            ProtocolReplayStep::ApplyAction {
                action: entrench_action,
            },
        ]
    );

    let mut reloaded = MatchSession::from_save_bytes(scenario, &baseline_save).expect("reload");
    for step in &recorded {
        if let ProtocolReplayStep::ApplyAction { action } = step {
            let _ = reloaded.apply_action(action).expect("replay draft action");
        }
    }
    assert_eq!(reloaded.state_hash(), session.state_hash());

    let _ = session.end_turn("pending-end-1").expect("end turn");
    assert!(session.pending_steps().is_empty());

    let (_, mut poisoned, _) =
        build_genuinely_poisoned_session("pending-clear-poison", 772, false, false);
    poisoned
        .recover_last_clean_turn()
        .expect("recover poisoned session");
    assert!(poisoned.pending_steps().is_empty());
}

/// Verifies importing consecutive co-allied `PBEM` turn bundles preserves `fog_of_war`
/// `TurnEventLog` and `CombatReportLog` entries matching the live sender (`G-3`, `G-5`,
/// `DEC-110`).
#[test]
fn pbem_co_allied_imports_preserve_turn_event_log_and_combat_reports() {
    let mut bundle = sandbox_bundle();
    if let Some(german_unit) = bundle.oob.ground_units.get_mut("germany_infantry_1") {
        german_unit.hex = HexCoord::new(3, 1);
    }
    if let Some(hex_override) = bundle.map.hex_overrides.get_mut(&sim_core::HexId(12 + 3)) {
        hex_override.initial_owner = Some(common::major_nation("germany"));
    }
    let scenario = StaticScenario::from_bundle(bundle).expect("adjacent combat scenario");
    let mut sender = MatchSession::new(scenario.clone(), "co-allied-logs", 773).expect("sender");
    let mut receiver = MatchSession::new(scenario, "co-allied-logs", 773).expect("receiver");

    // Turn 1 (UK): attack adjacent German unit so real combat reports and turn events are emitted.
    let _ = sender
        .apply_action(&TurnAction::Ground {
            action: GroundAction::AttackHex {
                attacker_id: slug("uk_infantry_1"),
                target_hex: HexCoord::new(3, 1),
            },
        })
        .expect("uk attacks adjacent germany_infantry_1");
    let (_, uk_bundle) = sender.end_turn("co-allied-uk-1").expect("seal uk turn");
    let sender_after_uk_allies_events = sender
        .turn_event_log(&allies_side())
        .expect("sender after uk allies events");
    let sender_after_uk_allies_reports = sender
        .combat_reports(&allies_side())
        .expect("sender after uk allies combat reports");
    let sender_after_uk_axis_events = sender
        .turn_event_log(&axis_side())
        .expect("sender after uk axis events");
    let sender_after_uk_axis_reports = sender
        .combat_reports(&axis_side())
        .expect("sender after uk axis combat reports");
    assert!(
        !sender_after_uk_allies_reports.reports.is_empty()
            && !sender_after_uk_axis_reports.reports.is_empty(),
        "uk attack must emit combat reports for both sides before preservation check"
    );

    // Turn 2 (USA): co-allied turn immediately following UK, ending the Allies half.
    let _ = sender
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("usa_infantry_1"),
            },
        })
        .expect("usa entrenches");
    let (_, usa_bundle) = sender.end_turn("co-allied-usa-2").expect("seal usa turn");

    assert_eq!(
        receiver
            .import_turn_bundle(&uk_bundle)
            .expect("import uk turn"),
        ImportBundleOutcome::Applied
    );
    assert_eq!(
        receiver
            .turn_event_log(&allies_side())
            .expect("receiver after uk allies events"),
        sender_after_uk_allies_events
    );
    assert_eq!(
        receiver
            .combat_reports(&allies_side())
            .expect("receiver after uk allies combat reports"),
        sender_after_uk_allies_reports
    );
    assert_eq!(
        receiver
            .turn_event_log(&axis_side())
            .expect("receiver after uk axis events"),
        sender_after_uk_axis_events
    );
    assert_eq!(
        receiver
            .combat_reports(&axis_side())
            .expect("receiver after uk axis combat reports"),
        sender_after_uk_axis_reports
    );

    assert_eq!(
        receiver
            .import_turn_bundle(&usa_bundle)
            .expect("import usa turn"),
        ImportBundleOutcome::Applied
    );

    let sender_allies_events = sender
        .turn_event_log(&allies_side())
        .expect("sender allies events");
    let sender_allies_reports = sender
        .combat_reports(&allies_side())
        .expect("sender allies combat reports");
    let sender_axis_events = sender
        .turn_event_log(&axis_side())
        .expect("sender axis events");
    let sender_axis_reports = sender
        .combat_reports(&axis_side())
        .expect("sender axis combat reports");

    assert!(
        !sender_axis_reports.reports.is_empty(),
        "axis must still hold uk combat report after usa finishes the allies half"
    );
    assert_eq!(
        receiver
            .turn_event_log(&allies_side())
            .expect("receiver allies events"),
        sender_allies_events
    );
    assert_eq!(
        receiver
            .combat_reports(&allies_side())
            .expect("receiver allies combat reports"),
        sender_allies_reports
    );
    assert_eq!(
        receiver
            .turn_event_log(&axis_side())
            .expect("receiver axis events"),
        sender_axis_events
    );
    assert_eq!(
        receiver
            .combat_reports(&axis_side())
            .expect("receiver axis combat reports"),
        sender_axis_reports
    );
}
