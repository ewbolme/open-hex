//! The in-process seat: its description, its own turn, and what it makes of an AI that oversteps
//! or fails (design §2.2.1, §2.7; G-2, G-3, INV-4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{
    AiTurn, InProcessSeat, RestrictedEngine, Seat, SeatDiagnostics, SeatFault, SeatFaultKind,
    SeatSlot, play_game,
};
use common::games::{ALLIED_ENTRY, fault, forfeit, forfeit_fault, idle_seats, job, plain_options};
use common::orders::entrench;
use common::scenario::{slug, small_war};
use fog_of_war::SimulationEngine;
use sim_core::{PlayableSide::Allies, TurnAction};
use turn_engine::{ReplayStep, replay_from_static_scenario, replay_steps};

/// Plays one power turn in place of the Standard AI.
type TestAi = fn(&mut RestrictedEngine<'_>) -> Result<AiTurn, SeatFault>;

/// Plays the small war with `test_ai` in the Allied seat and returns its record.
fn play_with(test_ai: TestAi) -> ai_gym::GameRecord {
    let job = job(small_war());
    let mut allies = InProcessSeat::with_player(
        ALLIED_ENTRY,
        job.scenario.clone(),
        job.seed,
        Box::new(test_ai),
    )
    .expect("the seat starts");
    let (_, mut axis) = idle_seats(&job);
    play_game(
        &job,
        SeatSlot::Ready(&mut allies),
        SeatSlot::Ready(&mut axis),
        &plain_options(),
    )
}

/// Builds the report of a turn without any step.
fn quiet_turn() -> AiTurn {
    AiTurn {
        steps: Vec::new(),
        diagnostics: SeatDiagnostics::default(),
    }
}

/// An AI that asks for the other side's view, or ends its turn, forfeits for that, whether it goes
/// on as if nothing had happened or gives up with an error of its own.
#[test]
fn ai_that_oversteps_its_engine_forfeits_for_the_overstep() {
    let cases: [(&str, SeatFaultKind, TestAi); 4] = [
        (
            "foreign view, then a turn",
            SeatFaultKind::ForbiddenQuery,
            |engine| {
                let _ = engine.fow_view(&slug("axis"));
                Ok(quiet_turn())
            },
        ),
        (
            "foreign view, then an error",
            SeatFaultKind::ForbiddenQuery,
            |engine| {
                let _ = engine.fow_view(&slug("axis"));
                Err(fault(SeatFaultKind::AiError))
            },
        ),
        (
            "end of the turn, then a turn",
            SeatFaultKind::ForeignStep,
            |engine| {
                let _ = engine.end_turn();
                Ok(quiet_turn())
            },
        ),
        (
            "end of the turn, then an error",
            SeatFaultKind::ForeignStep,
            |engine| {
                let _ = engine.end_turn();
                Err(fault(SeatFaultKind::AiError))
            },
        ),
    ];
    for (case, kind, test_ai) in cases {
        assert_eq!(forfeit(&play_with(test_ai)), (Allies, kind), "{case}");
    }
}

/// An AI that fails after a step forfeits with its own code, message and steps.
#[test]
fn failed_ai_forfeits_with_its_code_message_and_steps() {
    let record = play_with(|engine| {
        let steps = vec![entrench("uk_rear")];
        replay_steps(engine, &steps).expect("fixture: the step is legal");
        Err(SeatFault {
            kind: SeatFaultKind::AiError,
            message: "out of ideas".to_owned(),
            code: Some("STUCK".to_owned()),
            steps,
        })
    });
    let (side, fault) = forfeit_fault(&record);
    assert_eq!((side, fault.kind), (Allies, SeatFaultKind::AiError));
    assert_eq!(fault.code.as_deref(), Some("STUCK"));
    assert!(fault.message.contains("out of ideas"), "{fault:?}");
    assert_eq!(fault.steps, [entrench("uk_rear")]);
}

/// An in-process seat reports a turn without its end and the hash of its own engine.
#[test]
fn in_process_seat_plays_a_turn_of_legal_steps() {
    let job = job(small_war());
    let mut seat =
        InProcessSeat::new(ALLIED_ENTRY, job.scenario.clone(), job.seed).expect("the seat starts");
    let turn = seat.play_power_turn().expect("the AI plays");
    let (_, replay) = replay_from_static_scenario(job.scenario, job.seed, &turn.steps)
        .expect("every step is legal");
    assert_eq!(turn.state_hash, replay.final_state_hash.to_hex());
    assert!(!turn.steps.contains(&ReplayStep::EndTurn));
    let is_ground_action =
        |step: &ReplayStep| matches!(step, ReplayStep::Action(TurnAction::Ground { .. }));
    assert!(
        turn.steps.iter().any(is_ground_action),
        "the small war gives the AI something to do"
    );
}

/// A seat says which AI, scenario, protocol and state it has; it was built from no revision.
#[test]
fn seat_describes_its_ai_scenario_and_state() {
    let job = job(small_war());
    let description = InProcessSeat::new(ALLIED_ENTRY, job.scenario.clone(), job.seed)
        .expect("the seat starts")
        .describe();
    let (_, start) = replay_from_static_scenario(job.scenario.clone(), job.seed, &[])
        .expect("fixture: the game starts");
    assert_eq!(description.entry_name, ALLIED_ENTRY);
    assert_eq!(description.ai_version, standard_ai::AI_VERSION);
    assert_eq!(description.protocol, 1);
    assert_eq!(
        description.scenario_bundle_hash,
        job.scenario.bundle_hash().to_hex()
    );
    assert_eq!(description.state_hash, start.final_state_hash.to_hex());
    assert_eq!(description.baseline_commit, None);
    assert_eq!(description.entry_commit, None);
}

/// An AI that panics forfeits with an error of its own and the code `PANIC`.
#[test]
fn panicking_ai_forfeits_with_the_code_panic() {
    let record = play_with(|_| panic!("made by the test"));
    let (side, fault) = forfeit_fault(&record);
    assert_eq!((side, fault.kind), (Allies, SeatFaultKind::AiError));
    assert_eq!(fault.code.as_deref(), Some("PANIC"));
}
