//! What the record and the seats have after a forfeit in the middle of a game (design §2.2.2,
//! §2.3.1; G-2, INV-8).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GameRecord, SeatFaultKind};
use common::games::{find_power_round, forfeit, job, plain_options, play_seats, scripted_seats};
use common::orders::march;
use common::scenario::{AACHEN, STARTING_VICTORY_POINTS, UK, small_war};
use common::scripted_seat::ScriptedSeat;
use sim_core::PlayableSide;
use turn_engine::{ReplayStep, replay_from_static_scenario};

/// Victory points of both sides once Britain has taken Aachen.
const TOTALS_WITH_AACHEN: (i64, i64) = (18, 10);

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
        let job = job(small_war());
        let (_, replay) =
            replay_from_static_scenario(job.scenario, job.seed, &expected.applied_steps)
                .expect("fixture: the steps are legal");
        assert_eq!(
            record.final_state_hash,
            Some(replay.final_state_hash.to_hex()),
            "{:?}",
            expected.kind
        );
        let totals = (
            record.allies_final_victory_points,
            record.axis_final_victory_points,
        );
        let (allies, axis) = expected.final_totals;
        assert_eq!(totals, (Some(allies), Some(axis)), "{:?}", expected.kind);
    }
}

/// Both seats are stopped once, whichever of them was at fault.
#[test]
fn forfeit_stops_each_seat_once() {
    for expected in forfeits() {
        let (_, allies, axis) = play_until(&expected);
        assert_eq!((allies.stops, axis.stops), (1, 1), "{:?}", expected.kind);
    }
}
