//! Repeatable games and seats of both kinds that play alike (design §2.5; G-3, INV-1).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GameJob, GameOptions, GameRecord, InProcessSeat, SeatSlot, play_game};
use common::games::{ALLIED_ENTRY, AXIS_ENTRY, job, plain_options};
use common::pack::write_pack;
use common::scenario::{MATCH_SEED, small_war};
use common::scratch::ScratchDirectory;
use common::tool::spawn_build_seat;
use turn_engine::replay_from_static_scenario;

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

/// A game through two process seats gives the record of the game in process.
#[test]
fn process_seats_give_the_record_of_the_game_in_process() {
    let directory = ScratchDirectory::new();
    let scenario = write_pack(&directory, "pack", &small_war());
    let mut allies = spawn_build_seat(ALLIED_ENTRY, &scenario, MATCH_SEED);
    let mut axis = spawn_build_seat(AXIS_ENTRY, &scenario, MATCH_SEED);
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
