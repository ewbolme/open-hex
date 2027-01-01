//! What the record and the seats have after a forfeit in the middle of a game (design §2.2.2,
//! §2.3.1; G-2, INV-8).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GameJob, GameOptions, GameRecord, SeatFaultKind};
use common::games::{
    find_power_round, forfeit, idle_seats, job, plain_options, play_seats, scripted_seats,
};
use common::orders::march;
use common::scenario::{AACHEN, BERLIN, OSTEND, STARTING_VICTORY_POINTS, UK, at, small_war};
use common::scripted_seat::ScriptedSeat;
use sim_core::PlayableSide;
use turn_engine::{ReplayStep, replay_from_static_scenario};

/// Victory points of both sides once Britain has taken Aachen.
const TOTALS_WITH_AACHEN: (i64, i64) = (18, 10);
/// Victory points of both sides once Germany has taken Ostend.
const TOTALS_WITHOUT_OSTEND: (i64, i64) = (10, 18);

/// A way for the British seat to forfeit in its first turn, and what the record holds then.
struct Forfeit {
    /// Fault of the seat.
    kind: SeatFaultKind,
    /// Steps of the turn.
    steps: Vec<ReplayStep>,
    /// Makes the seat misbehave.
    sabotage: fn(&mut ScriptedSeat),
    /// Whether the turn counts as taken.
    has_row: bool,
    /// Steps after which the game stands still.
    applied_steps: Vec<ReplayStep>,
    /// Victory points of the Allies and of the Axis at the end.
    final_totals: (i64, i64),
}

/// Lists a forfeit before the turn counts as taken, one at its end and one after it.
fn forfeits() -> [Forfeit; 3] {
    let take_aachen = march("uk_south", &[AACHEN]);
    [
        Forfeit {
            kind: SeatFaultKind::HashMismatch,
            steps: vec![take_aachen.clone()],
            sabotage: |seat| seat.played_hash = Some("0".repeat(64)),
            has_row: false,
            applied_steps: vec![take_aachen.clone()],
            final_totals: TOTALS_WITH_AACHEN,
        },
        Forfeit {
            kind: SeatFaultKind::UnfinishedTurn,
            steps: vec![ReplayStep::BeginStage2],
            sabotage: |_| {},
            has_row: true,
            applied_steps: vec![ReplayStep::BeginStage2],
            final_totals: STARTING_VICTORY_POINTS,
        },
        Forfeit {
            kind: SeatFaultKind::Diverged,
            steps: vec![take_aachen.clone()],
            sabotage: |seat| seat.observe_answer = Some(Ok("0".repeat(64))),
            has_row: true,
            applied_steps: vec![take_aachen, ReplayStep::EndTurn],
            final_totals: TOTALS_WITH_AACHEN,
        },
    ]
}

/// Plays the small war up to `expected` and returns the record with both seats.
fn play_until(expected: &Forfeit) -> (GameRecord, ScriptedSeat, ScriptedSeat) {
    let job = job(small_war());
    let (mut allies, mut axis) = scripted_seats(&job, vec![(1, UK, expected.steps.clone())]);
    (expected.sabotage)(&mut allies);
    let record = play_seats(&job, &mut allies, &mut axis, &plain_options());
    assert_eq!(forfeit(&record), (PlayableSide::Allies, expected.kind));
    (record, allies, axis)
}

/// Returns the state hash of `job` after `steps`.
fn hash_after(job: &GameJob, steps: &[ReplayStep]) -> String {
    let (_, replay) = replay_from_static_scenario(job.scenario.clone(), job.seed, steps)
        .expect("fixture: the steps are legal");
    replay.final_state_hash.to_hex()
}

/// Returns the final victory points of the Allies and of the Axis, if the record has both.
fn final_totals(record: &GameRecord) -> Option<(i64, i64)> {
    record
        .allies_final_victory_points
        .zip(record.axis_final_victory_points)
}

/// A turn has a row once the referee has read the game after its steps, which comes after the
/// comparison of the hashes.
#[test]
fn turn_has_a_row_only_when_it_counts_as_taken() {
    for expected in forfeits() {
        let (record, _, _) = play_until(&expected);
        let has_row = find_power_round(&record, 1, UK).is_some();
        assert_eq!(has_row, expected.has_row, "{:?}", expected.kind);
    }
}

/// The final totals and the final hash are the last ones that the referee could read.
#[test]
fn final_values_are_those_after_the_applied_steps() {
    for expected in forfeits() {
        let (record, _, _) = play_until(&expected);
        assert_eq!(
            record.final_state_hash,
            Some(hash_after(&job(small_war()), &expected.applied_steps)),
            "{:?}",
            expected.kind
        );
        assert_eq!(
            final_totals(&record),
            Some(expected.final_totals),
            "{:?}",
            expected.kind
        );
    }
}

/// The steps of a turn that a fault cuts off show in the final values only: the round row, the
/// control changes and the snapshots agree that Germany has not taken Ostend.
#[test]
fn steps_of_a_cut_off_turn_show_only_in_the_final_values() {
    let job = job(small_war());
    let (mut allies, mut axis) = idle_seats(&job);
    let take_ostend = march("germany_north", &[at(10, 1), OSTEND]);
    let refused_march = march("germany_north", &[BERLIN]);
    axis.unplayed_steps = Some(vec![take_ostend.clone(), refused_march]);
    let options = GameOptions {
        snapshot_every: Some(1),
        ..plain_options()
    };
    let record = play_seats(&job, &mut allies, &mut axis, &options);
    assert_eq!(
        forfeit(&record),
        (PlayableSide::Axis, SeatFaultKind::RefusedStep)
    );
    let round_totals: Vec<_> = record
        .rounds
        .iter()
        .map(|row| (row.allies_victory_points, row.axis_victory_points))
        .collect();
    assert_eq!(round_totals, [STARTING_VICTORY_POINTS]);
    assert_eq!(record.control_changes, []);
    assert_eq!(record.snapshots, Some(Vec::new()));
    assert_eq!(final_totals(&record), Some(TOTALS_WITHOUT_OSTEND));
    assert_eq!(
        record.final_state_hash,
        Some(hash_after(&job, &[ReplayStep::EndTurn, take_ostend]))
    );
}

/// Both seats are stopped once, whichever of them was at fault.
#[test]
fn forfeit_stops_each_seat_once() {
    for expected in forfeits() {
        let (_, allies, axis) = play_until(&expected);
        assert_eq!((allies.stops, axis.stops), (1, 1), "{:?}", expected.kind);
    }
}
