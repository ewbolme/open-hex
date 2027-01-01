//! Engine errors in the middle of `play_power_turn`, injected into a real engine: the error that
//! the caller gets and the state of the session (design §2.2.4 and §2.5, invariant INV-5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::catalog::INFANTRY;
use common::planning::turn_options;
use common::scenario::{
    UK_MAIN, add_city, add_ground_unit, at, engine_in_stage, front_bundle, hex_mut, small_war,
    start,
};
use common::watched_engine::{EngineCall, Fault, WatchedEngine};
use fog_of_war::{SimulationEngine, TurnExecutionStage};
use sim_core::ScenarioBundle;
use standard_ai::{StandardAiError, StandardAiErrorCode, play_power_turn};
use turn_engine::{ReplayStep, TurnEngine, replay_steps};

/// Plays one turn of the small war on an engine with `fault` and returns the engine and the error.
fn play_with_fault(fault: Fault) -> (WatchedEngine, StandardAiError) {
    play_on_with_fault(start(small_war()), fault)
}

/// Plays one turn on `engine` with `fault` and returns the watched engine and the error.
fn play_on_with_fault(engine: TurnEngine, fault: Fault) -> (WatchedEngine, StandardAiError) {
    let mut engine = WatchedEngine::new(engine);
    engine.fault = Some(fault);
    let error =
        play_power_turn(&mut engine, &turn_options()).expect_err("the injected error is returned");
    assert!(
        engine.calls_after_fault().is_some(),
        "the injected error happened: {error}"
    );
    (engine, error)
}

/// A call that fails once in `stage` after `successes` calls.
fn single_fault(call: EngineCall, stage: TurnExecutionStage, successes: usize) -> Fault {
    Fault {
        call,
        stage,
        successes,
        repeats: false,
    }
}

/// An error while the strategic stage is open closes the stage once and makes no other call; the
/// steps say what stays applied, and the turn can be ended.
#[test]
fn an_error_in_the_strategic_stage_leaves_a_usable_session() {
    let strategic = TurnExecutionStage::Stage2Strategic;
    let cases = [
        (
            "first action",
            single_fault(EngineCall::ApplyAction, strategic, 0),
            0,
        ),
        (
            "third action",
            single_fault(EngineCall::ApplyAction, strategic, 2),
            2,
        ),
        (
            "view",
            single_fault(EngineCall::Stage2ValidationView, strategic, 0),
            0,
        ),
    ];
    for (case, fault, actions_before) in cases {
        let (mut engine, error) = play_with_fault(fault);

        assert_eq!(error.code, StandardAiErrorCode::EngineFault, "{case}");
        assert_eq!(
            error.stage_on_return,
            Some(TurnExecutionStage::LiveExecution),
            "{case}"
        );
        assert_eq!(error.steps_applied.len(), actions_before + 2, "{case}");
        assert_eq!(error.steps_applied[0], ReplayStep::BeginStage2, "{case}");
        assert_eq!(
            error.steps_applied.last(),
            Some(&ReplayStep::FinishStage2),
            "{case}"
        );
        assert_eq!(
            engine.calls_after_fault(),
            Some(vec![EngineCall::FinishStage2]),
            "{case}"
        );
        engine.end_turn().expect(case);
    }
}

/// A stage that fails to close once is closed by the one further attempt.
#[test]
fn a_stage_that_closes_at_the_second_attempt_leaves_a_usable_session() {
    let strategic = TurnExecutionStage::Stage2Strategic;
    let (mut engine, error) = play_with_fault(single_fault(EngineCall::FinishStage2, strategic, 0));

    assert_eq!(error.code, StandardAiErrorCode::EngineFault);
    assert_eq!(
        error.stage_on_return,
        Some(TurnExecutionStage::LiveExecution)
    );
    engine.end_turn().expect("the turn ends");
}

/// Every attempt to close the strategic stage fails.
fn stage_never_closes() -> Fault {
    Fault {
        repeats: true,
        ..single_fault(
            EngineCall::FinishStage2,
            TurnExecutionStage::Stage2Strategic,
            0,
        )
    }
}

/// A stage that never closes is tried once more and then left open.
#[test]
fn a_stage_that_never_closes_is_reported() {
    let (engine, error) = play_with_fault(stage_never_closes());

    assert_eq!(error.code, StandardAiErrorCode::EngineFault);
    assert_eq!(error.stage_on_return, None);
    assert!(!error.steps_applied.contains(&ReplayStep::FinishStage2));
    assert_eq!(
        engine.calls_after_fault(),
        Some(vec![EngineCall::FinishStage2])
    );
}

/// A stage that does not open changes nothing, so there is nothing to close.
#[test]
fn an_error_on_opening_the_stage_changes_nothing() {
    let (mut engine, error) = play_with_fault(single_fault(
        EngineCall::BeginStage2,
        TurnExecutionStage::TurnStart,
        0,
    ));

    assert_eq!(error.code, StandardAiErrorCode::EngineFault);
    assert_eq!(error.steps_applied, []);
    assert_eq!(error.stage_on_return, None);
    assert_eq!(engine.calls_after_fault(), Some(vec![]));
    engine.end_turn().expect("the turn ends");
}

/// An engine error under the executor halts it: a tactical fault, no further theatre, and no
/// attempt to close a stage that is not open. The turn can be ended.
#[test]
fn an_error_while_a_theatre_acts_is_a_tactical_fault() {
    let mut bundle = small_war();
    // York without victory points needs no garrison, so every live action is the executor's.
    hex_mut(&mut bundle, at(8, 2)).victory_points = 0;
    let first_order = single_fault(
        EngineCall::ApplyAction,
        TurnExecutionStage::LiveExecution,
        0,
    );

    let (mut engine, error) = play_on_with_fault(start(bundle), first_order);

    assert_eq!(error.code, StandardAiErrorCode::TacticalFault);
    assert_eq!(error.stage_on_return, None);
    let later_calls = engine.calls_after_fault().expect("the fault happened");
    assert!(!later_calls.contains(&EngineCall::FinishStage2));
    assert!(!later_calls.contains(&EngineCall::ApplyAction));
    engine.end_turn().expect("the turn ends");
}

/// Builds a Britain whose only unit is the garrison of York, so that its first live action is the
/// garrison action of the turn player and not one of the executor.
fn lone_garrison() -> ScenarioBundle {
    let mut bundle = front_bundle(16, 4);
    add_city(&mut bundle, at(12, 1), "York", 3);
    add_ground_unit(&mut bundle, "garrison", INFANTRY, UK_MAIN, at(12, 1));
    bundle
}

/// The first live view and the first live action of the turn player fail: an engine fault, after
/// which it makes no call at all, because no stage is open. The turn can be ended. The view fails in
/// a turn that is entered in the live stage, where the player must read it before the executor does.
#[test]
fn an_error_of_the_turn_player_in_the_live_stage_is_an_engine_fault() {
    let live = TurnExecutionStage::LiveExecution;
    for (call, entry_stage) in [
        (EngineCall::ActiveFowView, live),
        (EngineCall::ApplyAction, TurnExecutionStage::TurnStart),
    ] {
        let engine = engine_in_stage(lone_garrison(), entry_stage);

        let (mut engine, error) = play_on_with_fault(engine, single_fault(call, live, 0));

        assert_eq!(error.code, StandardAiErrorCode::EngineFault, "{call:?}");
        assert_eq!(error.stage_on_return, None, "{call:?}");
        assert_eq!(engine.calls_after_fault(), Some(vec![]), "{call:?}");
        engine.end_turn().expect("the turn ends");
    }
}

/// Without a closed stage the message warns that the session may be unusable: the stage did not
/// open, did not close, or was not open.
#[test]
fn an_error_without_a_closed_stage_warns_of_an_unusable_session() {
    let (turn_start, live) = (
        TurnExecutionStage::TurnStart,
        TurnExecutionStage::LiveExecution,
    );
    for (entry_stage, fault) in [
        (
            turn_start,
            single_fault(EngineCall::BeginStage2, turn_start, 0),
        ),
        (turn_start, stage_never_closes()),
        (live, single_fault(EngineCall::ActiveFowView, live, 0)),
    ] {
        let engine = engine_in_stage(small_war(), entry_stage);

        let (_, error) = play_on_with_fault(engine, fault);

        assert_eq!(error.stage_on_return, None, "{fault:?}");
        assert!(error.message.contains("unusable"), "{fault:?}: {error}");
    }
}

/// The steps of an error are complete: replaying them on a fresh engine gives the same state.
#[test]
fn the_steps_of_an_error_reproduce_the_session() {
    for (stage, successes) in [
        (TurnExecutionStage::Stage2Strategic, 2),
        (TurnExecutionStage::LiveExecution, 1),
    ] {
        let (engine, error) =
            play_with_fault(single_fault(EngineCall::ApplyAction, stage, successes));
        let mut fresh_engine = start(small_war());

        let outcome = replay_steps(&mut fresh_engine, &error.steps_applied)
            .expect("the applied steps can be replayed");

        assert_eq!(
            outcome.final_state_hash,
            engine.engine.state_hash(),
            "{stage:?}"
        );
    }
}
