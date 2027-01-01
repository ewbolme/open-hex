//! Figures of a power turn that the referee counts (design §2.3.1; INV-3): forces, losses and
//! attacks, and the round rows that hold them.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{SeatDiagnostics, measure_competence};
use common::games::{
    find_power_round, job, play_british_turn, play_script, play_seats, power_round, scripted_seats,
    stop_after,
};
use common::orders::{attack, march, reinforce};
use common::scenario::{
    BELGIUM, GERMAN_HEX, GERMANY, MATCH_SEED, OSTEND, UK, add_allied_belgium, add_british_decision,
    add_convoy, add_event, add_ground_unit, add_third_power, at, battle_bundle, border_bundle,
    collapse, flood_columns, major, minor, slug,
};
use sim_core::ScenarioBundle;
use turn_engine::{ReplayStep, TurnEngine, replay_steps};

/// Sums the strength of the ground units of `power` in the world of `engine`.
fn strength_of(engine: &TurnEngine, power: &str) -> u64 {
    let world = engine.world().expect("fixture: a sound engine");
    world
        .entities()
        .ground_units
        .values()
        .filter(|unit| unit.owner_nation == major(power))
        .map(|unit| u64::from(unit.strength_bps))
        .sum()
}

/// Plays `steps` on a fresh engine and returns the British and German strength after them.
fn strengths_after(bundle: ScenarioBundle, steps: &[ReplayStep]) -> (u64, u64) {
    let mut engine =
        TurnEngine::from_scenario(bundle, MATCH_SEED).expect("fixture: the game starts");
    replay_steps(&mut engine, steps).expect("fixture: the steps are legal");
    (strength_of(&engine, UK), strength_of(&engine, GERMANY))
}

/// One attack costs both sides the strength that their units lose in it.
#[test]
fn losses_of_an_attack_are_counted_for_both_sides() {
    let steps = vec![attack("uk_first", GERMAN_HEX)];
    let (british, german) = strengths_after(battle_bundle(10_000), &steps);
    assert!(british < 19_000, "fixture: the attack costs strength");
    let record = play_british_turn(battle_bundle(10_000), steps);
    let turn = power_round(&record, 1, UK);
    assert_eq!(turn.own_turn_ground_strength_lost, 19_000 - british);
    assert_eq!(
        turn.own_turn_enemy_ground_strength_destroyed,
        10_000 - german
    );
}

/// A destroyed unit counts with all the strength it had.
#[test]
fn destroyed_unit_counts_with_its_whole_strength() {
    let steps = vec![attack("uk_second", GERMAN_HEX)];
    let (_, german) = strengths_after(battle_bundle(300), &steps);
    assert_eq!(german, 0, "fixture: the unit is destroyed");
    let record = play_british_turn(battle_bundle(300), steps);
    let turn = power_round(&record, 1, UK);
    assert_eq!(turn.own_turn_enemy_ground_strength_destroyed, 300);
}

/// Strength that one unit regains in the turn does not hide what another one lost.
#[test]
fn reinforcement_does_not_hide_losses() {
    let attack = attack("uk_second", GERMAN_HEX);
    let (after_attack, _) = strengths_after(battle_bundle(10_000), std::slice::from_ref(&attack));
    let steps = vec![attack, reinforce("uk_first")];
    let (after_both, _) = strengths_after(battle_bundle(10_000), &steps);
    assert!(
        after_both > after_attack,
        "fixture: the unit regains strength"
    );
    let record = play_british_turn(battle_bundle(10_000), steps);
    assert_eq!(
        power_round(&record, 1, UK).own_turn_ground_strength_lost,
        19_000 - after_attack
    );
}

/// What the defender loses in the attacker's turn is no loss of the defender's own turn.
#[test]
fn losses_in_the_turn_of_the_enemy_are_not_own_turn_losses() {
    let record = play_british_turn(battle_bundle(10_000), vec![attack("uk_first", GERMAN_HEX)]);
    let turn = power_round(&record, 1, GERMANY);
    assert_eq!(turn.own_turn_ground_strength_lost, 0);
    assert_eq!(turn.own_turn_enemy_ground_strength_destroyed, 0);
}

/// Every applied attack counts, and a march does not.
#[test]
fn ground_attacks_count_only_attacks() {
    let steps = vec![
        attack("uk_first", GERMAN_HEX),
        attack("uk_second", GERMAN_HEX),
    ];
    let record = play_british_turn(battle_bundle(10_000), steps);
    assert_eq!(power_round(&record, 1, UK).ground_attacks, 2);
    let record = play_british_turn(battle_bundle(10_000), vec![march("uk_first", &[at(8, 0)])]);
    assert_eq!(power_round(&record, 1, UK).ground_attacks, 0);
}

/// Builds the border war with a British unit and one of the Belgium that Britain controls.
fn bundle_with_belgian_guard() -> ScenarioBundle {
    let mut bundle = border_bundle();
    add_allied_belgium(&mut bundle);
    add_ground_unit(&mut bundle, "uk_guard", UK, at(1, 1), 7_000);
    add_ground_unit(&mut bundle, "belgian_guard", UK, at(6, 3), 3_000);
    let belgian = bundle.oob.ground_units.get_mut("belgian_guard");
    belgian.expect("fixture: the unit was added").owner_nation = minor(BELGIUM);
    bundle
}

/// Forces of an allied minor count for the power that controls it.
#[test]
fn forces_of_a_controlled_minor_count_for_the_power() {
    let record = play_british_turn(bundle_with_belgian_guard(), Vec::new());
    let turn = power_round(&record, 1, UK);
    assert_eq!(turn.ground_units, 2);
    assert_eq!(turn.ground_strength, 10_000);
    assert_eq!(power_round(&record, 1, GERMANY).ground_units, 0);
}

/// Ships count one by one, not by task force.
#[test]
fn ships_of_a_task_force_count_one_by_one() {
    let mut bundle = border_bundle();
    flood_columns(&mut bundle, &[3]);
    add_convoy(&mut bundle, at(3, 1));
    let record = play_british_turn(bundle, Vec::new());
    assert_eq!(power_round(&record, 1, UK).ships, 2);
}

/// A unit that `end_turn` takes from its power is no loss of the power's own turn.
#[test]
fn strength_lost_in_end_turn_is_no_own_turn_loss() {
    let mut bundle = bundle_with_belgian_guard();
    add_british_decision(&mut bundle, "mutiny", vec![collapse(minor(BELGIUM))]);
    let mutiny = bundle.events.events.get_mut("mutiny");
    let decision = mutiny.and_then(|event| event.decision_prompt.as_mut());
    // The engine takes the default option when the turn ends without an answer.
    decision
        .expect("fixture: the decision was added")
        .default_option_id = slug("accept");
    let mut engine =
        TurnEngine::from_scenario(bundle.clone(), MATCH_SEED).expect("fixture: the game starts");
    replay_steps(&mut engine, &[ReplayStep::EndTurn]).expect("fixture: the turn ends");
    let world = engine.world().expect("fixture: a sound engine");
    assert_eq!(world.entities().ground_units.len(), 1, "fixture");
    let record = play_british_turn(bundle, Vec::new());
    let turn = power_round(&record, 1, UK);
    assert_eq!(turn.ground_units, 2);
    assert_eq!(turn.own_turn_ground_strength_lost, 0);
}

/// The strength of a row is that of the start of the round, also for the power that moves second.
#[test]
fn ground_strength_is_that_of_the_start_of_the_round() {
    let record = play_british_turn(battle_bundle(10_000), vec![attack("uk_first", GERMAN_HEX)]);
    assert_eq!(power_round(&record, 1, UK).ground_strength, 19_000);
    assert_eq!(power_round(&record, 1, GERMANY).ground_strength, 10_000);
}

/// A power that has capitulated has no row, and the game goes on without it.
#[test]
fn capitulated_power_has_no_row() {
    let mut bundle = border_bundle();
    add_third_power(&mut bundle, "italy", at(15, 3));
    add_event(&mut bundle, "collapse", 2, vec![collapse(major("italy"))]);
    let record = play_script(bundle, Vec::new(), &stop_after(2));
    assert!(find_power_round(&record, 1, "italy").is_some());
    assert!(find_power_round(&record, 2, "italy").is_none());
    assert!(find_power_round(&record, 2, GERMANY).is_some());
}

/// Each round row holds both totals at the end of its round.
#[test]
fn round_rows_hold_the_totals_at_the_end_of_the_round() {
    let mut bundle = border_bundle();
    add_ground_unit(&mut bundle, "german", GERMANY, GERMAN_HEX, 10_000);
    let take_ostend = vec![march("german", &[OSTEND])];
    let record = play_script(bundle, vec![(2, GERMANY, take_ostend)], &stop_after(2));
    let totals: Vec<_> = record
        .rounds
        .iter()
        .map(|row| {
            (
                row.round,
                row.allies_victory_points,
                row.axis_victory_points,
            )
        })
        .collect();
    assert_eq!(totals, [(1, 15, 13), (2, 10, 18)]);
}

/// What a seat says about its turn is kept apart and changes no figure of the referee (INV-3).
#[test]
fn claims_of_a_seat_change_no_figure_of_the_referee() {
    let play_with_claims = |diagnostics: SeatDiagnostics| {
        let job = job(battle_bundle(10_000));
        let turns = vec![(1, UK, vec![attack("uk_first", GERMAN_HEX)])];
        let (mut allies, mut axis) = scripted_seats(&job, turns);
        allies.diagnostics = diagnostics;
        play_seats(&job, &mut allies, &mut axis, &stop_after(1))
    };
    let false_claims = SeatDiagnostics {
        dropped_candidates: Some(1_000),
        degraded_objectives: Some(1_000),
        units_without_orders: Some(1_000),
        land_contact: Some(false),
    };
    let silent = play_with_claims(SeatDiagnostics::default());
    let claimed = play_with_claims(false_claims);
    let british_claims: Vec<_> = claimed
        .seat_diagnostics
        .iter()
        .filter(|row| row.major_power_id == slug(UK))
        .map(|row| (row.round, row.diagnostics))
        .collect();
    assert_eq!(british_claims, [(1, false_claims)]);
    assert_eq!(claimed.rounds, silent.rounds);
    assert_eq!(measure_competence(&claimed), measure_competence(&silent));
}
