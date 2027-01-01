//! Repeatable games and seats of both kinds that play alike (G-3, INV-1).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::path::Path;
use std::time::Duration;

use ai_gym::{
    GameJob, GameOptions, GameRecord, InProcessSeat, ProcessSeat, Seat, SeatSlot, play_game,
};
use common::games::{ALLIED_ENTRY, AXIS_ENTRY, job, plain_options};
use common::pack::write_pack;
use common::scenario::{MATCH_SEED, small_war};
use common::scratch::ScratchDirectory;
use sim_core::TurnAction;
use turn_engine::{ReplayStep, replay_from_static_scenario};

/// The seat program of this build.
const SEAT_PROGRAM: &str = env!("CARGO_BIN_EXE_ai-gym");

/// Keeps the steps and a snapshot of every round, so that equal records mean equal games.
fn full_options() -> GameOptions {
    GameOptions {
        keep_steps: true,
        snapshot_every: Some(1),
        ..plain_options()
    }
}

/// Plays the small war with `seed` between two in-process seats.
fn play_in_process(seed: u64) -> GameRecord {
    let job = GameJob {
        seed,
        ..job(small_war())
    };
    let seat =
        |name| InProcessSeat::new(name, job.scenario.clone(), job.seed).expect("the seat starts");
    let (mut allies, mut axis) = (seat(ALLIED_ENTRY), seat(AXIS_ENTRY));
    play_game(
        &job,
        SeatSlot::Ready(&mut allies),
        SeatSlot::Ready(&mut axis),
        &full_options(),
    )
}

/// Starts a process seat of this build on the pack at `scenario`.
fn process_seat(name: &str, scenario: &Path) -> ProcessSeat {
    ProcessSeat::spawn(
        name,
        Path::new(SEAT_PROGRAM),
        None,
        scenario,
        MATCH_SEED,
        Duration::from_secs(60),
    )
    .expect("the seat starts")
}

/// A game through two process seats gives the record of the game in process.
#[test]
fn process_seats_give_the_record_of_the_game_in_process() {
    let directory = ScratchDirectory::new();
    let scenario = write_pack(&directory, "pack", &small_war());
    let mut allies = process_seat(ALLIED_ENTRY, &scenario);
    let mut axis = process_seat(AXIS_ENTRY, &scenario);
    let record = play_game(
        &job(small_war()),
        SeatSlot::Ready(&mut allies),
        SeatSlot::Ready(&mut axis),
        &full_options(),
    );
    assert_eq!(record, play_in_process(MATCH_SEED));
}

/// The same game played twice gives the same record.
#[test]
fn repeated_game_gives_the_same_record() {
    assert_eq!(play_in_process(MATCH_SEED), play_in_process(MATCH_SEED));
}

/// The kept steps of an AI game lead a fresh engine to the recorded final state.
#[test]
fn kept_steps_replay_to_the_final_state_hash() {
    let record = play_in_process(MATCH_SEED);
    let steps = record.steps.expect("the steps were kept");
    let (_, replay) = replay_from_static_scenario(job(small_war()).scenario, MATCH_SEED, &steps)
        .expect("every kept step is legal");
    assert_eq!(
        record.final_state_hash,
        Some(replay.final_state_hash.to_hex())
    );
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

/// The AI's own report of its turn reaches the record, one row per turn.
#[test]
fn diagnostics_of_the_standard_ai_are_recorded_for_every_turn() {
    let record = play_in_process(MATCH_SEED);
    let turns: usize = record.rounds.iter().map(|row| row.powers.len()).sum();
    assert_eq!(record.seat_diagnostics.len(), turns);
    for row in &record.seat_diagnostics {
        let diagnostics = row.diagnostics;
        assert!(diagnostics.dropped_candidates.is_some(), "{row:?}");
        assert!(diagnostics.degraded_objectives.is_some(), "{row:?}");
        assert!(diagnostics.units_without_orders.is_some(), "{row:?}");
        assert!(diagnostics.land_contact.is_some(), "{row:?}");
    }
}
