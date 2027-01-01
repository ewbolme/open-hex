//! What the referee tells the seats (design §2.2.2, INV-4): nothing but steps that were applied.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GameOptions, GameRecord};
use common::games::{ALLIED_ENTRY, AXIS_ENTRY, job, play_seats, stop_after};
use common::orders::{entrench, march};
use common::scenario::{GERMANY, UK, at, small_war};
use common::scripted_seat::{ScriptedSeat, script};
use turn_engine::ReplayStep;

/// The British turn of the first round.
fn british_turn() -> Vec<ReplayStep> {
    vec![
        ReplayStep::BeginStage2,
        ReplayStep::FinishStage2,
        entrench("uk_rear"),
    ]
}

/// The German turn of the first round.
fn german_turn() -> Vec<ReplayStep> {
    vec![march("germany_rear", &[at(17, 0)])]
}

/// Plays one round and returns the record with both seats.
fn play_one_round() -> (GameRecord, ScriptedSeat, ScriptedSeat) {
    let job = job(small_war());
    let turns = script(vec![(1, UK, british_turn()), (1, GERMANY, german_turn())]);
    let mut allies = ScriptedSeat::new(ALLIED_ENTRY, &job, turns.clone());
    let mut axis = ScriptedSeat::new(AXIS_ENTRY, &job, turns);
    let options = GameOptions {
        keep_steps: true,
        ..stop_after(1)
    };
    let record = play_seats(&job, &mut allies, &mut axis, &options);
    (record, allies, axis)
}

/// Appends the end of the turn to the steps of a turn.
fn ended(mut steps: Vec<ReplayStep>) -> Vec<ReplayStep> {
    steps.push(ReplayStep::EndTurn);
    steps
}

/// The seat that waited is told the whole turn of the other with its end, and the seat that played
/// only the end.
#[test]
fn seats_are_told_only_the_steps_they_have_not_played() {
    let (_, allies, axis) = play_one_round();
    assert_eq!(
        allies.observed,
        [vec![ReplayStep::EndTurn], ended(german_turn())]
    );
    assert_eq!(
        axis.observed,
        [ended(british_turn()), vec![ReplayStep::EndTurn]]
    );
}

/// The kept steps are those of both turns with their ends, in the order of play.
#[test]
fn kept_steps_are_the_applied_steps_in_order() {
    let (record, _, _) = play_one_round();
    let all_steps = [ended(british_turn()), ended(german_turn())].concat();
    assert_eq!(record.steps, Some(all_steps));
}

/// Each seat plays only the turns of its side, and is stopped once.
#[test]
fn each_seat_plays_its_own_turns_and_is_stopped_once() {
    let (_, allies, axis) = play_one_round();
    assert_eq!(allies.played, [british_turn()]);
    assert_eq!(axis.played, [german_turn()]);
    assert_eq!((allies.stops, axis.stops), (1, 1));
}
