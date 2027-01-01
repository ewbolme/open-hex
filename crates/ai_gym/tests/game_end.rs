//! How a game ends without a fault (design §2.2.2; G-2, INV-8): by a victory in a seat's steps, by
//! one in `end_turn`, before the first turn, at the round limit, or not at all.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GameOutcome, GameRecord, HexSide, SeatFaultKind};
use common::games::{
    ALLIED_ENTRY, AXIS_ENTRY, falls, fault, idle_seats, job, not_started, plain_options,
    play_script, play_seats, power_round, scripted_seats, stop_after,
};
use common::orders::{accept, entrench, march};
use common::scenario::{
    AACHEN, BERLIN, GERMANY, STARTING_VICTORY_POINTS, UK, add_british_decision, add_event,
    add_ground_unit, at, berlin_falls_bundle, border_bundle, major, small_war, unplayable_bundle,
};
use common::scripted_seat::ScriptedSeat;
use sim_core::{EventEffect, PlayableSide, ScenarioBundle};
use turn_engine::ReplayStep;

/// A victory of the Allies.
const ALLIED_VICTORY: GameOutcome = GameOutcome::Victory {
    side: PlayableSide::Allies,
};

/// Builds the war in which accepting the decision `peace_offer` wins the game for the Allies.
fn decided_by_decision() -> ScenarioBundle {
    let mut bundle = border_bundle();
    let victory = EventEffect::TriggerVictory {
        winner: PlayableSide::Allies,
    };
    add_british_decision(&mut bundle, "peace_offer", vec![victory]);
    add_ground_unit(&mut bundle, "uk_guard", UK, at(1, 1), 10_000);
    bundle
}

/// The British turn that wins [`decided_by_decision`] and then goes on.
fn winning_turn() -> Vec<ReplayStep> {
    vec![accept("peace_offer"), entrench("uk_guard")]
}

/// Plays [`decided_by_decision`] with the Allied seat changed by `change` and returns the record
/// and both seats.
fn play_decided_game(
    change: impl FnOnce(&mut ScriptedSeat),
) -> (GameRecord, ScriptedSeat, ScriptedSeat) {
    let job = job(decided_by_decision());
    let (mut allies, mut axis) = scripted_seats(&job, vec![(1, UK, winning_turn())]);
    change(&mut allies);
    let options = ai_gym::GameOptions {
        keep_steps: true,
        ..plain_options()
    };
    let record = play_seats(&job, &mut allies, &mut axis, &options);
    (record, allies, axis)
}

/// What the winning turn changed on the map is recorded in its round, as after any other turn.
#[test]
fn winning_turn_records_its_control_changes() {
    let mut bundle = border_bundle();
    let transfer = EventEffect::TransferHexes {
        hexes: vec![AACHEN],
        new_owner: major(UK),
    };
    let victory = EventEffect::TriggerVictory {
        winner: PlayableSide::Allies,
    };
    add_british_decision(&mut bundle, "peace_offer", vec![transfer, victory]);
    let turns = vec![(1, UK, vec![accept("peace_offer")])];
    let record = play_script(bundle, turns, &plain_options());
    assert_eq!(record.outcome, ALLIED_VICTORY);
    let changes: Vec<_> = record
        .control_changes
        .iter()
        .map(|change| (change.hex, change.round, change.from_side, change.to_side))
        .collect();
    assert_eq!(changes, [(AACHEN, 1, HexSide::Axis, HexSide::Allies)]);
}

/// Once a step has decided the game, a wrong hash and a dead seat change nothing.
#[test]
fn seat_that_fails_after_the_deciding_step_still_gives_a_victory() {
    let (record, _, _) = play_decided_game(|seat| {
        seat.played_hash = Some("0".repeat(64));
        seat.observe_answer = Some(Err(fault(SeatFaultKind::Exited)));
    });
    assert_eq!(record.outcome, ALLIED_VICTORY);
    assert!(record.repeatable);
}

/// The steps after the deciding one are not applied.
#[test]
fn steps_after_the_deciding_one_are_not_applied() {
    let (record, _, _) = play_decided_game(|_| {});
    assert_eq!(record.steps, Some(vec![accept("peace_offer")]));
}

/// After a victory in a turn's steps both seats are stopped and told nothing more.
#[test]
fn seats_are_only_stopped_after_a_victory_in_the_steps() {
    let (_, allies, axis) = play_decided_game(|_| {});
    assert!(allies.observed.is_empty() && axis.observed.is_empty());
    assert_eq!((allies.stops, axis.stops), (1, 1));
}

/// A turn that wins the game has a row in the record, without the capacity figures that only
/// `end_turn` settles.
#[test]
fn winning_turn_has_a_row_without_capacity_figures() {
    let (record, _, _) = play_decided_game(|_| {});
    let turn = power_round(&record, 1, UK);
    assert_eq!(turn.capacity_available, None);
    assert_eq!(turn.capacity_unspent, None);
    assert_eq!(record.final_round, 1);
}

/// A game won in the strategic stage, in which the engine shows no scores, keeps the last ones.
#[test]
fn victory_in_the_strategic_stage_keeps_the_last_totals() {
    let turn = vec![ReplayStep::BeginStage2, accept("peace_offer")];
    let record = play_script(decided_by_decision(), vec![(1, UK, turn)], &plain_options());
    assert_eq!(record.outcome, ALLIED_VICTORY);
    assert_eq!(
        (
            record.allies_final_victory_points,
            record.axis_final_victory_points
        ),
        (
            Some(STARTING_VICTORY_POINTS.0),
            Some(STARTING_VICTORY_POINTS.1)
        )
    );
}

/// The British turn that takes the empty Berlin.
fn berlin_falls() -> Vec<ReplayStep> {
    vec![march("uk_spearhead", &[BERLIN])]
}

/// A game that `end_turn` decides has the capitulation that decided it in its own round and the
/// totals after it.
#[test]
fn victory_in_end_turn_records_the_last_capitulation_and_totals() {
    let record = play_script(
        berlin_falls_bundle(),
        vec![(1, UK, berlin_falls())],
        &plain_options(),
    );
    assert_eq!(record.outcome, ALLIED_VICTORY);
    assert_eq!(record.final_round, 1);
    assert_eq!(falls(&record), [(major(GERMANY), 1)]);
    assert_eq!(
        (
            record.allies_final_victory_points,
            record.axis_final_victory_points
        ),
        (Some(28), Some(0))
    );
}

/// After a victory in `end_turn` both seats are stopped and told nothing more.
#[test]
fn seats_are_only_stopped_after_a_victory_in_end_turn() {
    let job = job(berlin_falls_bundle());
    let (mut allies, mut axis) = scripted_seats(&job, vec![(1, UK, berlin_falls())]);
    play_seats(&job, &mut allies, &mut axis, &plain_options());
    assert!(allies.observed.is_empty() && axis.observed.is_empty());
    assert_eq!((allies.stops, axis.stops), (1, 1));
}

/// A game that is won before the first turn is a victory in round 0, whatever the seats are like.
#[test]
fn game_won_at_the_start_ends_before_the_seats_are_checked() {
    let mut bundle = border_bundle();
    let victory = EventEffect::TriggerVictory {
        winner: PlayableSide::Axis,
    };
    add_event(&mut bundle, "surrender", 1, vec![victory]);
    let job = job(bundle);
    let (mut allies, mut axis) = idle_seats(&job);
    allies.description.protocol = 77;
    let record = play_seats(&job, &mut allies, &mut axis, &plain_options());
    assert_eq!(
        record.outcome,
        GameOutcome::Victory {
            side: PlayableSide::Axis
        }
    );
    assert_eq!(record.final_round, 0);
    assert!(record.rounds.is_empty());
}

/// A game at the round limit stops after the last turn of that round.
#[test]
fn round_limit_stops_the_game_after_the_whole_round() {
    let record = play_script(small_war(), Vec::new(), &stop_after(2));
    assert_eq!(record.outcome, GameOutcome::RoundLimitReached);
    assert_eq!(record.final_round, 2);
    let turns: Vec<_> = record
        .rounds
        .iter()
        .map(|row| (row.round, row.powers.len()))
        .collect();
    assert_eq!(turns, [(1, 2), (2, 2)]);
    assert!(record.repeatable);
}

/// The engine's own last round comes before a later round limit.
#[test]
fn victory_in_the_last_round_comes_before_the_round_limit() {
    let record = play_script(small_war(), Vec::new(), &stop_after(4));
    assert_eq!(record.outcome, ALLIED_VICTORY);
    assert_eq!(record.final_round, 4);
}

/// A scenario on which no engine can be created gives an engine failure and no figures.
#[test]
fn engine_that_cannot_be_created_is_an_engine_failure() {
    let record = ai_gym::play_game(
        &job(unplayable_bundle()),
        not_started(ALLIED_ENTRY),
        not_started(AXIS_ENTRY),
        &plain_options(),
    );
    assert!(
        matches!(&record.outcome, GameOutcome::EngineFailure { message } if !message.is_empty()),
        "{:?}",
        record.outcome
    );
    assert!(record.victory_hexes.is_empty());
    assert_eq!(record.allies_starting_victory_points, None);
    assert_eq!(record.axis_starting_victory_points, None);
    assert_eq!(record.final_state_hash, None);
    assert_eq!(record.allies_final_victory_points, None);
    assert_eq!(record.axis_final_victory_points, None);
}
