//! Seats at fault in a game (design §2.2.2; G-2, INV-2, INV-3, INV-5): every fault forfeits, and
//! the record names the seat and the fault.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{
    GameOptions, GameRecord, Seat, SeatDescription, SeatFault, SeatFaultKind, SeatSlot, SeatTurn,
    play_game,
};
use common::games::{
    ALLIED_ENTRY, AXIS_ENTRY, fault, find_power_round, forfeit, forfeit_fault, idle_seats, job,
    not_started, plain_options, play_seats, scripted_seats, stop_after,
};
use common::orders::{attack, entrench};
use common::pack::write_pack;
use common::scenario::{
    GERMANY, MATCH_SEED, STARTING_VICTORY_POINTS, UK, border_bundle, small_war,
};
use common::scratch::ScratchDirectory;
use common::scripted_seat::{ScriptedSeat, script};
use common::tool::spawn_build_seat;
use sim_core::PlayableSide::{self, Allies, Axis};
use turn_engine::{ReplayStep, replay_from_static_scenario};

/// Turns a sound seat into one at fault.
type Sabotage = fn(&mut ScriptedSeat);

/// Plays the small war without orders, with the seat of `side` changed by `sabotage`.
fn play_sabotaged(side: PlayableSide, sabotage: Sabotage, options: &GameOptions) -> GameRecord {
    let job = job(small_war());
    let (mut allies, mut axis) = idle_seats(&job);
    match side {
        Allies => sabotage(&mut allies),
        Axis => sabotage(&mut axis),
    }
    play_seats(&job, &mut allies, &mut axis, options)
}

/// Names the unit that the side of `entry_name` has far behind the front.
fn rear_unit_of(entry_name: &str) -> &'static str {
    match entry_name {
        ALLIED_ENTRY => "uk_rear",
        _ => "germany_rear",
    }
}

/// A seat of either side that breaks a rule of the turn forfeits with the fault of that rule.
#[test]
fn fault_during_the_game_forfeits_with_its_kind() {
    let cases: [(&str, SeatFaultKind, Sabotage); 9] = [
        (
            "an attack on a hex that is out of reach",
            SeatFaultKind::RefusedStep,
            |seat| {
                let unit = rear_unit_of(&seat.description.entry_name);
                seat.unplayed_steps = Some(vec![attack(unit, common::scenario::AACHEN)]);
            },
        ),
        (
            "an order to a unit that does not exist",
            SeatFaultKind::RefusedStep,
            |seat| seat.unplayed_steps = Some(vec![entrench("nobody")]),
        ),
        ("the end of the turn", SeatFaultKind::ForeignStep, |seat| {
            seat.unplayed_steps = Some(vec![ReplayStep::EndTurn]);
        }),
        (
            "an order to a unit of the other side",
            SeatFaultKind::RefusedStep,
            |seat| {
                let enemy_unit = match seat.description.entry_name.as_str() {
                    ALLIED_ENTRY => rear_unit_of(AXIS_ENTRY),
                    _ => rear_unit_of(ALLIED_ENTRY),
                };
                seat.unplayed_steps = Some(vec![entrench(enemy_unit)]);
            },
        ),
        (
            "a strategic stage left open",
            SeatFaultKind::UnfinishedTurn,
            |seat| {
                let turns = (1..=2).flat_map(|round| {
                    ["uk", "germany"].map(|power| (round, power, vec![ReplayStep::BeginStage2]))
                });
                let description = seat.description.clone();
                *seat = ScriptedSeat::new(
                    &description.entry_name,
                    &job(small_war()),
                    script(turns.collect()),
                );
            },
        ),
        (
            "a wrong hash after its own turn",
            SeatFaultKind::HashMismatch,
            |seat| seat.played_hash = Some("0".repeat(64)),
        ),
        (
            "a wrong hash after steps of others",
            SeatFaultKind::Diverged,
            |seat| seat.observe_answer = Some(Ok("0".repeat(64))),
        ),
        (
            "steps of others that it cannot apply",
            SeatFaultKind::Diverged,
            |seat| seat.observe_answer = Some(Err(fault(SeatFaultKind::Diverged))),
        ),
        ("a failed turn", SeatFaultKind::AiError, |seat| {
            seat.play_fault = Some(fault(SeatFaultKind::AiError));
        }),
    ];
    for (case, kind, sabotage) in cases {
        for side in [Allies, Axis] {
            let record = play_sabotaged(side, sabotage, &plain_options());
            assert_eq!(forfeit(&record), (side, kind), "{case}");
        }
    }
}

/// A seat whose description does not fit the game is refused before the first turn, and the
/// message names both values.
#[test]
fn mismatched_description_is_refused_before_the_first_turn() {
    let baseline = "1".repeat(40);
    let options = GameOptions {
        baseline_commit: Some(baseline.clone()),
        baseline_clean: Some(true),
        ..plain_options()
    };
    let job = job(small_war());
    let sound = idle_seats(&job).1.description;
    let wrong_hash = "f".repeat(64);
    let other_baseline = "2".repeat(40);
    let cases: [(&str, SeatDescription, [&str; 2]); 4] = [
        (
            "protocol",
            SeatDescription {
                protocol: 77,
                ..sound.clone()
            },
            ["77", "1"],
        ),
        (
            "scenario",
            SeatDescription {
                scenario_bundle_hash: wrong_hash.clone(),
                ..sound.clone()
            },
            [&wrong_hash, &sound.scenario_bundle_hash],
        ),
        (
            "starting state",
            SeatDescription {
                state_hash: wrong_hash.clone(),
                ..sound.clone()
            },
            [&wrong_hash, &sound.state_hash],
        ),
        (
            "baseline commit",
            SeatDescription {
                baseline_commit: Some(other_baseline.clone()),
                entry_commit: Some("3".repeat(40)),
                ..sound.clone()
            },
            [&other_baseline, &baseline],
        ),
    ];
    for (case, description, values) in cases {
        let (mut allies, mut axis) = idle_seats(&job);
        axis.description = description;
        let record = play_seats(&job, &mut allies, &mut axis, &options);
        assert_eq!(forfeit(&record), (Axis, SeatFaultKind::Mismatch), "{case}");
        let message = &forfeit_fault(&record).1.message;
        assert!(
            values.iter().all(|value| message.contains(value)),
            "{case}: {message}"
        );
        assert_eq!(record.final_round, 0, "{case}");
        assert!(record.rounds.is_empty(), "{case}");
        assert!(allies.played.is_empty(), "{case}: no turn was played");
    }
}

/// A real seat that was started on another scenario or with another seed is refused before its
/// first turn.
#[test]
fn seat_of_another_game_is_refused() {
    let directory = ScratchDirectory::new();
    let other_scenario = write_pack(&directory, "other", &border_bundle());
    let same_scenario = write_pack(&directory, "same", &small_war());
    let job = job(small_war());
    for (scenario, seed) in [
        (other_scenario, MATCH_SEED),
        (same_scenario, MATCH_SEED + 1),
    ] {
        let (mut allies, _) = idle_seats(&job);
        let mut axis = spawn_build_seat(AXIS_ENTRY, &scenario, seed);
        let record = play_game(
            &job,
            SeatSlot::Ready(&mut allies),
            SeatSlot::Ready(&mut axis),
            &plain_options(),
        );
        assert_eq!(forfeit(&record), (Axis, SeatFaultKind::Mismatch));
        assert_eq!(record.final_round, 0);
    }
}

/// A seat without an identity file is not held to the baseline commit of the run.
#[test]
fn seat_without_commits_is_not_held_to_the_baseline() {
    let options = GameOptions {
        baseline_commit: Some("1".repeat(40)),
        baseline_clean: Some(false),
        ..stop_after(1)
    };
    let record = play_sabotaged(Axis, |_| {}, &options);
    assert_eq!(record.outcome, ai_gym::GameOutcome::RoundLimitReached);
}

/// A built seat is compared with the run's baseline also when that baseline is not clean.
#[test]
fn built_seat_is_held_to_a_baseline_that_is_not_clean() {
    let options = GameOptions {
        baseline_commit: Some("1".repeat(40)),
        baseline_clean: Some(false),
        ..stop_after(1)
    };
    let record = play_sabotaged(
        Allies,
        |seat| {
            seat.description.baseline_commit = Some("2".repeat(40));
            seat.description.entry_commit = Some("3".repeat(40));
        },
        &options,
    );
    assert_eq!(forfeit(&record), (Allies, SeatFaultKind::Mismatch));
}

/// A seat that did not start forfeits for its side, and the record still names its entry.
#[test]
fn seat_that_did_not_start_forfeits() {
    let job = job(small_war());
    let (mut allies, _) = idle_seats(&job);
    let record = play_game(
        &job,
        SeatSlot::Ready(&mut allies),
        not_started(AXIS_ENTRY),
        &plain_options(),
    );
    assert_eq!(forfeit(&record), (Axis, SeatFaultKind::Start));
    assert_eq!(record.axis_entry, AXIS_ENTRY);
    assert_eq!(record.axis, None);
    assert_eq!(record.allies, Some(allies.description.clone()));
    assert_eq!(allies.stops, 1, "the started seat is stopped");
}

/// The Allied side is checked first, so it forfeits when neither seat started.
#[test]
fn allied_side_forfeits_when_neither_seat_started() {
    let record = play_game(
        &job(small_war()),
        not_started(ALLIED_ENTRY),
        not_started(AXIS_ENTRY),
        &plain_options(),
    );
    assert_eq!(forfeit(&record), (Allies, SeatFaultKind::Start));
}

/// A forfeit before any step keeps the totals and the hash of the fresh engine as final values.
#[test]
fn forfeit_before_any_step_keeps_the_starting_values() {
    let job = job(border_bundle());
    let record = play_game(
        &job,
        not_started(ALLIED_ENTRY),
        not_started(AXIS_ENTRY),
        &plain_options(),
    );
    let (_, start) = replay_from_static_scenario(job.scenario.clone(), job.seed, &[])
        .expect("fixture: the game starts");
    assert_eq!(
        record.final_state_hash,
        Some(start.final_state_hash.to_hex())
    );
    assert_eq!(
        record.allies_final_victory_points,
        Some(STARTING_VICTORY_POINTS.0)
    );
    assert_eq!(
        record.axis_final_victory_points,
        Some(STARTING_VICTORY_POINTS.1)
    );
}

/// What a failed turn reported is kept in the fault and is not applied to the game.
#[test]
fn steps_of_a_failed_turn_are_kept_but_not_applied() {
    let reported = SeatFault {
        code: Some("ENGINE_FAULT".to_owned()),
        steps: vec![entrench("uk_rear")],
        ..fault(SeatFaultKind::AiError)
    };
    let job = job(small_war());
    let (mut allies, mut axis) = idle_seats(&job);
    allies.play_fault = Some(reported.clone());
    let starting_hash = allies.description.state_hash.clone();
    let record = play_seats(&job, &mut allies, &mut axis, &plain_options());
    assert_eq!(forfeit_fault(&record), (Allies, &reported));
    assert_eq!(record.final_state_hash, Some(starting_hash));
}

/// A game stopped at the round limit still completes the exchange after the last power turn, and a
/// fault there forfeits.
#[test]
fn fault_in_the_exchange_after_the_last_round_forfeits() {
    let job = job(small_war());
    // With a British step only the end of the Axis's own turn is told as a lone end of a turn.
    let (mut allies, axis) = scripted_seats(&job, vec![(1, UK, vec![entrench("uk_rear")])]);
    let mut axis = DivergingAtRoundEnd(axis);
    let record = play_game(
        &job,
        SeatSlot::Ready(&mut allies),
        SeatSlot::Ready(&mut axis),
        &stop_after(1),
    );
    assert_eq!(forfeit(&record), (Axis, SeatFaultKind::Diverged));
    assert_eq!(record.final_round, 1);
    assert!(find_power_round(&record, 1, GERMANY).is_some());
}

/// Seat that gives a wrong hash once it is told the end of its own turn.
struct DivergingAtRoundEnd(ScriptedSeat);

impl Seat for DivergingAtRoundEnd {
    fn describe(&self) -> SeatDescription {
        self.0.describe()
    }

    fn observe(&mut self, steps: &[ReplayStep]) -> Result<String, SeatFault> {
        let true_hash = self.0.observe(steps)?;
        Ok(if steps == [ReplayStep::EndTurn] {
            "0".repeat(64)
        } else {
            true_hash
        })
    }

    fn play_power_turn(&mut self) -> Result<SeatTurn, SeatFault> {
        self.0.play_power_turn()
    }

    fn stop(&mut self) {
        self.0.stop();
    }
}

/// Only the faults that a busy machine can cause are marked as not repeatable.
#[test]
fn only_process_and_time_faults_are_not_repeatable() {
    let cases = [
        (SeatFaultKind::Timeout, false),
        (SeatFaultKind::Exited, false),
        (SeatFaultKind::Start, false),
        (SeatFaultKind::AiError, true),
        (SeatFaultKind::Protocol, true),
        (SeatFaultKind::ForbiddenQuery, true),
    ];
    let job = job(small_war());
    for (kind, repeatable) in cases {
        let (mut allies, mut axis) = idle_seats(&job);
        allies.play_fault = Some(fault(kind));
        let allied_slot = if kind == SeatFaultKind::Start {
            not_started(ALLIED_ENTRY)
        } else {
            SeatSlot::Ready(&mut allies)
        };
        let record = play_game(
            &job,
            allied_slot,
            SeatSlot::Ready(&mut axis),
            &plain_options(),
        );
        assert_eq!(forfeit(&record), (Allies, kind));
        assert_eq!(record.repeatable, repeatable, "{kind:?}");
    }
}

/// A built seat is refused before the first turn in a run whose baseline commit is not known, and
/// the message says so.
#[test]
fn built_seat_is_refused_in_a_run_without_a_baseline() {
    let name_a_baseline: Sabotage = |seat| {
        seat.description.baseline_commit = Some("2".repeat(40));
        seat.description.entry_commit = Some("3".repeat(40));
    };
    let record = play_sabotaged(Axis, name_a_baseline, &plain_options());
    assert_eq!(forfeit(&record), (Axis, SeatFaultKind::Mismatch));
    let message = &forfeit_fault(&record).1.message;
    assert!(message.contains("unknown"), "{message}");
    assert_eq!(record.final_round, 0);
}
