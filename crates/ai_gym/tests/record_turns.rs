//! Figures of a power turn that the referee counts (design §2.3.1): forces, losses, attacks and
//! air support, and the round rows that hold them.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GameOptions, GameRecord, SeatDiagnostics, measure_competence};
use common::catalog::{BOMBER, FIGHTER, STORM_ZONE};
use common::games::{
    ALLIED_ENTRY, AXIS_ENTRY, find_power_round, job, play_script, play_seats, power_round,
    stop_after,
};
use common::orders::{attack, march, reinforce, support_from_the_air};
use common::scenario::{
    BELGIUM, GERMANY, LONDON, MATCH_SEED, UK, add_air_wing, add_allied_belgium, add_convoy,
    add_event, add_ground_unit, at, border_bundle, flood_columns, hex_mut, minor, slug,
};
use common::scripted_seat::{ScriptedSeat, script};
use sim_core::{EventEffect, HexCoord, ScenarioBundle};
use turn_engine::{ReplayStep, TurnEngine, replay_steps};

/// Where the German unit of [`battle_bundle`] stands.
const GERMAN_HEX: HexCoord = at(10, 1);

/// Builds a battle: two British units beside a German one of `german_strength_bps`.
fn battle_bundle(german_strength_bps: u16) -> ScenarioBundle {
    let mut bundle = border_bundle();
    add_ground_unit(&mut bundle, "uk_first", UK, at(9, 0), 9_000);
    add_ground_unit(&mut bundle, "uk_second", UK, at(9, 1), 10_000);
    add_ground_unit(
        &mut bundle,
        "german",
        GERMANY,
        GERMAN_HEX,
        german_strength_bps,
    );
    bundle
}

/// Plays one round on `bundle` in which Britain takes `steps`.
fn play_british_turn(bundle: ScenarioBundle, steps: Vec<ReplayStep>) -> GameRecord {
    play_script(bundle, vec![(1, UK, steps)], &stop_after(1))
}

/// Sums the strength of the ground units of `power` in the world of `engine`.
fn strength_of(engine: &TurnEngine, power: &str) -> u64 {
    let world = engine.world().expect("fixture: a sound engine");
    world
        .entities()
        .ground_units
        .values()
        .filter(|unit| unit.owner_nation == common::scenario::major(power))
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

/// An attack is supported only while a wing on close air support covers its target in weather that
/// lets it fly.
#[test]
fn attack_is_supported_only_under_a_wing_that_can_fly() {
    let attack = || attack("uk_first", GERMAN_HEX);
    let cases = [
        (
            "the wing covers the target",
            false,
            vec![support_from_the_air("uk_wing", GERMAN_HEX, 1), attack()],
            1,
        ),
        (
            "the target is at the edge of the sector",
            false,
            vec![support_from_the_air("uk_wing", at(11, 1), 1), attack()],
            1,
        ),
        ("the wing has no order", false, vec![attack()], 0),
        (
            "the sector lies elsewhere",
            false,
            vec![support_from_the_air("uk_wing", at(10, 3), 0), attack()],
            0,
        ),
        (
            "the order comes after the attack",
            false,
            vec![attack(), support_from_the_air("uk_wing", GERMAN_HEX, 1)],
            0,
        ),
        (
            "a storm hides the target at the edge of the sector",
            true,
            vec![support_from_the_air("uk_wing", at(11, 1), 1), attack()],
            0,
        ),
    ];
    for (case, is_stormy, steps, supported) in cases {
        let mut bundle = battle_bundle(10_000);
        add_air_wing(&mut bundle, "uk_wing", BOMBER, UK, LONDON);
        if is_stormy {
            hex_mut(&mut bundle, GERMAN_HEX).weather_zone_id = Some(slug(STORM_ZONE));
        }
        let record = play_british_turn(bundle, steps);
        let turn = power_round(&record, 1, UK);
        assert_eq!(turn.ground_attacks, 1, "{case}");
        assert_eq!(turn.supported_ground_attacks, supported, "{case}");
    }
}

/// Only wings whose type reaches the asked ground-attack value count as ground-attack wings.
#[test]
fn ground_attack_wings_are_counted_from_the_asked_value() {
    for (least_value, wings) in [(1, 2), (2, 2), (3, 1), (20, 1), (21, 0)] {
        let mut bundle = border_bundle();
        add_air_wing(&mut bundle, "uk_fighter", FIGHTER, UK, LONDON);
        add_air_wing(&mut bundle, "uk_bomber", BOMBER, UK, LONDON);
        let options = GameOptions {
            support_wing_min_ground_attack: least_value,
            ..stop_after(1)
        };
        let record = play_script(bundle, Vec::new(), &options);
        let turn = power_round(&record, 1, UK);
        assert_eq!(turn.air_wings, 2);
        assert_eq!(turn.ground_attack_air_wings, wings, "from {least_value}");
    }
}

/// Forces of an allied minor count for the power that controls it, and ships at sea count one by
/// one.
#[test]
fn forces_of_a_controlled_minor_count_for_the_power() {
    let mut bundle = border_bundle();
    flood_columns(&mut bundle, &[3]);
    add_allied_belgium(&mut bundle);
    add_ground_unit(&mut bundle, "uk_guard", UK, at(1, 1), 7_000);
    add_ground_unit(&mut bundle, "belgian_guard", UK, at(6, 3), 3_000);
    let belgian = bundle.oob.ground_units.get_mut("belgian_guard");
    belgian.expect("fixture: the unit was added").owner_nation = minor(BELGIUM);
    add_convoy(&mut bundle, at(3, 1));
    let record = play_script(bundle, Vec::new(), &stop_after(1));
    let turn = power_round(&record, 1, UK);
    assert_eq!(turn.ground_units, 2);
    assert_eq!(turn.ground_strength, 10_000);
    assert_eq!(turn.ships, 1);
    assert_eq!(power_round(&record, 1, GERMANY).ground_units, 0);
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
    common::scenario::add_third_power(&mut bundle, "italy", at(15, 3));
    let collapse = EventEffect::AdjustMorale {
        nation: common::scenario::major("italy"),
        delta_bps: -10_000,
    };
    add_event(&mut bundle, "collapse", 2, vec![collapse]);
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
    let take_ostend = vec![march("german", &[common::scenario::OSTEND])];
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
        let turns = script(vec![(1, UK, vec![attack("uk_first", GERMAN_HEX)])]);
        let mut allies = ScriptedSeat::new(ALLIED_ENTRY, &job, turns.clone());
        let mut axis = ScriptedSeat::new(AXIS_ENTRY, &job, turns);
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
