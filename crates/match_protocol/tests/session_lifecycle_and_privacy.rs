//! Contract tests for live [`MatchSession`] privacy, `CINV-2`-safe read forwarders,
//! `recording_engine_mut` step recording and unkeyed `end_turn()` rejection, typed `fog_of_war`
//! error preservation, `victory_points()` mapping, mid-turn victory and `seal_terminal_turn`,
//! poisoned/post-victory locks, and `FowTracker` `state_revision` resets (`G-5`, `G-7`, `INV-2`,
//! `INV-4`, `INV-5`).

mod common;

use common::{
    allies_side, build_genuinely_poisoned_session, mid_turn_victory_action,
    mid_turn_victory_bundle, sandbox_bundle, sandbox_viewport, slug,
};
use fog_of_war::{
    ApplyActionError, FowErrorCode, SimulationEngine, TurnExecutionStage, ValidationErrorCode,
};
use match_protocol::{
    DEFAULT_REPLAY_CACHE_BYTES, ImportBundleOutcome, MatchProtocolErrorCode, MatchSession,
    ProtocolReplayStep, ReplaySession,
};
use sim_core::{GroundAction, HexCoord, PlayableSide, StaticScenario, TurnAction};

/// Verifies `recording_engine_mut` records successful `begin_stage2`, `finish_stage2`, and
/// `apply_action` steps (ignoring failed calls), rejects unkeyed `end_turn()` with
/// `FowErrorCode::StageViolation`, and preserves typed `fog_of_war` `ValidationErrorCode`s
/// (`G-5`, `G-7`, `INV-2`).
#[test]
fn recording_engine_mut_records_ok_steps_rejects_unkeyed_end_turn_and_preserves_validation_codes() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario, "recording-adapter", 760).expect("new session");

    // Exercise CINV-2-safe read forwarders at TurnStart.
    assert_eq!(session.turn(), 1);
    assert_eq!(session.active_side(), PlayableSide::Allies);
    assert_eq!(session.active_side_id(), &allies_side());
    assert_eq!(session.active_power(), &slug("uk"));
    assert_eq!(session.victor(), None);
    assert_eq!(session.stage(), TurnExecutionStage::TurnStart);
    assert!(!session.is_poisoned());
    assert!(session.victory_points().is_ok());
    assert!(!session.role_topology().major_powers.is_empty());
    assert!(session.active_fow_view().is_ok());
    assert!(session.fow_view(&allies_side()).is_ok());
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
    assert!(session.turn_event_log(&allies_side()).is_ok());
    assert!(session.combat_reports(&allies_side()).is_ok());
    assert_eq!(
        session
            .stage2_validation_view()
            .expect_err("Stage2 view unavailable at TurnStart")
            .code,
        FowErrorCode::StageViolation
    );
    assert_eq!(
        session
            .observer_view()
            .expect_err("observer_view blocked before sealed victory")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    assert_eq!(
        session
            .observer_render_slice(sandbox_viewport())
            .expect_err("observer_render_slice blocked before sealed victory")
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
            .expect_err("non-active power unit must preserve NotOwnedByActivePower")
            .code(),
        ValidationErrorCode::NotOwnedByActivePower
    );

    // Record via scoped SimulationEngine adapter.
    {
        let mut recording = session.recording_engine_mut();
        recording.begin_stage2().expect("begin Stage 2");
        assert_eq!(
            recording
                .observer_view()
                .expect_err("pre-terminal observer_view via adapter")
                .code,
            FowErrorCode::ObserverNotAllowed
        );
        assert_eq!(
            recording
                .observer_render_slice(sandbox_viewport())
                .expect_err("pre-terminal observer_render_slice via adapter")
                .code,
            FowErrorCode::ObserverNotAllowed
        );
        // Live tactical action during Stage 2 fails with WrongTurnPhase and must NOT be recorded.
        let stage2_error = recording
            .apply_action(&entrench_uk)
            .expect_err("entrench disallowed in Stage 2");
        assert!(matches!(
            stage2_error,
            ApplyActionError::Validation(ref validation)
                if validation.code() == ValidationErrorCode::WrongTurnPhase
        ));
        let _ = recording.finish_stage2().expect("finish Stage 2");
        let _ = recording
            .apply_action(&entrench_uk)
            .expect("live entrench must succeed");
        // Unkeyed SimulationEngine::end_turn() must fail closed with StageViolation.
        assert_eq!(
            recording
                .end_turn()
                .expect_err("unkeyed end_turn must be rejected")
                .code,
            FowErrorCode::StageViolation
        );
    }

    // Victory points unavailable during Stage 2 maps Fow(StageViolation) -> InvalidBoundary.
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

    session.begin_stage2().expect("enter Stage 2 on USA turn");
    assert!(session.stage2_validation_view().is_ok());
    assert_eq!(
        session
            .victory_points()
            .expect_err("victory_points in Stage 2 must map to InvalidBoundary")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
}

/// Verifies mid-turn victory enforces the post-victory mutation lock during the unsealed window,
/// seals without trailing `EndTurn` via `seal_terminal_turn`, unlocks observer/cross-side/replay
/// APIs strictly after sealing, and rejects double-sealing (`G-5`, `INV-2`, `INV-5`).
#[test]
fn mid_turn_victory_locks_mutations_until_seal_terminal_turn_and_unlocks_observer_apis() {
    let scenario =
        StaticScenario::from_bundle(mid_turn_victory_bundle()).expect("mid-turn victory scenario");
    let mut session =
        MatchSession::new(scenario.clone(), "mid-turn-victory", 761).expect("new session");

    let winning_action = mid_turn_victory_action();
    let _ = session
        .apply_action(&winning_action)
        .expect("trigger mid-turn victory");
    assert_eq!(session.victor(), Some(PlayableSide::Allies));

    let probe_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    let unsealed_hash = session.state_hash();

    // Post-victory mutation lock during unsealed mid-turn victory window.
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
    {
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
            Err(ApplyActionError::Engine(ref fow_error))
                if fow_error.code == FowErrorCode::MatchEnded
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
    }

    // Sealed-victory gate blocks observer and ReplaySession::from_completed_session while unsealed.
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
    assert_eq!(session.state_hash(), unsealed_hash);

    // Seal terminal turn: omits trailing EndTurn and unlocks sealed-victory APIs.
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

    assert_eq!(
        session
            .observer_view()
            .expect("sealed observer_view")
            .victor,
        Some(PlayableSide::Allies)
    );
    assert!(session.observer_render_slice(sandbox_viewport()).is_ok());
    assert!(session.recording_engine_mut().observer_view().is_ok());
    assert!(ReplaySession::from_completed_session(&session, DEFAULT_REPLAY_CACHE_BYTES).is_ok());

    // Peer session imports terminal bundle and reaches identical sealed victory state.
    let mut peer = MatchSession::new(scenario, "mid-turn-victory", 761).expect("peer session");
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
}

/// Verifies rebuilding `TurnEngine` resets `FowTracker` `state_revision` to `1` on
/// `from_save_bytes` and `import_turn_bundle` (`Applied`), while `AlreadyApplied` leaves
/// `state_revision` unchanged (`G-5`, `§2.2.5`).
#[test]
fn fow_state_revision_resets_to_1_on_load_and_applied_import_but_not_on_duplicate() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut sender = MatchSession::new(scenario.clone(), "rev-reset", 763).expect("sender");
    let mut receiver = MatchSession::new(scenario.clone(), "rev-reset", 763).expect("receiver");

    // Advance sender's allies state_revision above 1 before saving.
    let initial_rev = sender
        .fow_view(&allies_side())
        .expect("rev 1")
        .state_revision;
    assert_eq!(initial_rev, 1);
    let _ = sender
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
        })
        .expect("move uk unit");
    let bumped_rev = sender
        .fow_view(&allies_side())
        .expect("rev 2")
        .state_revision;
    assert!(bumped_rev > 1);
    let (_, turn_one_bundle) = sender.end_turn("rev-turn-1").expect("seal turn 1");

    // Reloading from save resets state_revision to 1.
    let save_bytes = sender.to_save_bytes().expect("save");
    let reloaded = MatchSession::from_save_bytes(scenario, &save_bytes).expect("reload");
    assert_eq!(
        reloaded
            .fow_view(&allies_side())
            .expect("reloaded rev")
            .state_revision,
        1
    );

    // On receiver, bump revision before importing Turn 1 -> Applied resets revision to 1.
    assert_eq!(
        receiver
            .fow_view(&allies_side())
            .expect("receiver rev 1")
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
            .expect("post-import rev 1")
            .state_revision,
        1
    );

    // Bump receiver revision on USA turn, then re-import duplicate Turn 1 -> AlreadyApplied
    // preserves receiver's live revision without rebuilding the engine.
    let _ = receiver
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("usa_infantry_1"),
            },
        })
        .expect("entrench usa");
    let mid_turn_rev = receiver
        .fow_view(&allies_side())
        .expect("bumped mid-turn rev")
        .state_revision;
    assert!(mid_turn_rev > 1);
    assert_eq!(
        receiver
            .import_turn_bundle(&turn_one_bundle)
            .expect("duplicate turn 1 mid-turn"),
        ImportBundleOutcome::AlreadyApplied
    );
    assert_eq!(
        receiver
            .fow_view(&allies_side())
            .expect("unchanged rev after AlreadyApplied")
            .state_revision,
        mid_turn_rev
    );
}
