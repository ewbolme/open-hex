//! Games that end because the gym itself fails: the engine breaks down in play, or a seat panics
//! (design §2.2.2, §2.3.1; INV-3).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{
    GameOutcome, GameRecord, Seat, SeatDescription, SeatFault, SeatSlot, SeatTurn, play_game,
};
use common::games::{idle_seats, job, plain_options, play_seats};
use common::scenario::{GERMANY, UK, add_event, at, hex_mut, major, small_war, unplayable_bundle};
use common::scripted_seat::ScriptedSeat;
use sim_core::{EventEffect, ScenarioBundle};
use turn_engine::{ReplayStep, replay_from_static_scenario};

/// Builds a game whose engine breaks down at the start of the second round: only the British
/// industry of [`unplayable_bundle`] leaves the range of the engine's numbers, and Britain is given
/// most of it then. Until then Germany holds it.
fn war_that_breaks_the_engine() -> ScenarioBundle {
    let mut bundle = unplayable_bundle();
    let industry: Vec<_> = (0..4)
        .flat_map(|y| (1..10).map(move |x| at(x, y)))
        .collect();
    for &hex in &industry {
        hex_mut(&mut bundle, hex).initial_owner = Some(major(GERMANY));
    }
    let gift = EventEffect::TransferHexes {
        hexes: industry,
        new_owner: major(UK),
    };
    add_event(&mut bundle, "gift", 2, vec![gift]);
    bundle
}

/// Asserts that `record` ended in an engine failure.
fn assert_engine_failure(record: &GameRecord) {
    let is_failure = matches!(record.outcome, GameOutcome::EngineFailure { .. });
    assert!(is_failure, "{:?}", record.outcome);
}

/// An engine that breaks down at the end of the first round leaves the last hash that could be
/// read: that after the British turn, which the idle Axis did not change.
#[test]
fn engine_failure_in_play_keeps_the_last_state_hash() {
    let job = job(war_that_breaks_the_engine());
    let (mut allies, mut axis) = idle_seats(&job);
    let record = play_seats(&job, &mut allies, &mut axis, &plain_options());
    assert_engine_failure(&record);
    assert_eq!(record.final_round, 1);
    let (_, british_turn) =
        replay_from_static_scenario(job.scenario.clone(), job.seed, &[ReplayStep::EndTurn])
            .expect("the British turn can be replayed");
    let last_hash = british_turn.final_state_hash.to_hex();
    assert_eq!(record.final_state_hash, Some(last_hash));
}

/// Seat that panics instead of playing its turn.
struct PanickingSeat(ScriptedSeat);

impl Seat for PanickingSeat {
    fn describe(&self) -> SeatDescription {
        self.0.describe()
    }

    fn observe(&mut self, steps: &[ReplayStep]) -> Result<String, SeatFault> {
        self.0.observe(steps)
    }

    fn play_power_turn(&mut self) -> Result<SeatTurn, SeatFault> {
        panic!("made by the test")
    }

    fn stop(&mut self) {
        self.0.stop();
    }
}

/// A seat that panics ends the game as an engine failure, and both seats are stopped once.
#[test]
fn panicking_seat_gives_an_engine_failure_and_both_seats_are_stopped() {
    let job = job(small_war());
    let (mut allies, axis) = idle_seats(&job);
    let mut axis = PanickingSeat(axis);
    let record = play_game(
        &job,
        SeatSlot::Ready(&mut allies),
        SeatSlot::Ready(&mut axis),
        &plain_options(),
    );
    assert_engine_failure(&record);
    assert_eq!((allies.stops, axis.0.stops), (1, 1));
}
