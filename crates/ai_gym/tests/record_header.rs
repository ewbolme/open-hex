//! Header of the game record and its optional parts (design §2.3.1).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GameOptions, GameRecord, HexSide, VictoryHex};
use common::games::{ALLIED_ENTRY, AXIS_ENTRY, job, plain_options, play_script, stop_after};
use common::orders::march;
use common::scenario::{
    AACHEN, BELGIUM, BERLIN, BRUSSELS, GERMANY, LONDON, MATCH_SEED, OSTEND, SCENARIO_ID,
    STARTING_VICTORY_POINTS, UK, add_belgium, add_event, add_ground_unit, at, border_bundle, major,
    minor, slug,
};
use sim_core::{EventEffect, HexCoord, ScenarioBundle};

/// Builds the border war with the neutral Belgium and one British unit.
fn border_with_belgium() -> ScenarioBundle {
    let mut bundle = border_bundle();
    add_belgium(&mut bundle);
    add_ground_unit(&mut bundle, "uk_guard", UK, at(1, 1), 10_000);
    bundle
}

/// Plays one round without orders on [`border_with_belgium`].
fn play_one_round(options: &GameOptions) -> GameRecord {
    play_script(border_with_belgium(), Vec::new(), options)
}

/// The header says which game it was and who played it.
#[test]
fn header_names_the_game_and_its_seats() {
    let record = play_one_round(&stop_after(1));
    let job = job(border_with_belgium());
    assert_eq!(record.scenario_id, SCENARIO_ID);
    assert_eq!(
        record.scenario_bundle_hash,
        job.scenario.bundle_hash().to_hex()
    );
    assert_eq!(record.seed, MATCH_SEED);
    assert_eq!(record.gym_protocol, 1);
    assert_eq!(record.allies_entry, ALLIED_ENTRY);
    assert_eq!(record.axis_entry, AXIS_ENTRY);
    let entry_of = |seat: Option<ai_gym::SeatDescription>| seat.map(|seat| seat.entry_name);
    assert_eq!(entry_of(record.allies).as_deref(), Some(ALLIED_ENTRY));
    assert_eq!(entry_of(record.axis).as_deref(), Some(AXIS_ENTRY));
}

/// The nations are in identifier order.
#[test]
fn header_lists_the_nations_in_identifier_order() {
    let record = play_one_round(&stop_after(1));
    assert_eq!(record.nations, [major(GERMANY), major(UK), minor(BELGIUM)]);
}

/// Describes a victory hex.
fn victory_hex(hex: HexCoord, name: &str, victory_points: u16, start_side: HexSide) -> VictoryHex {
    VictoryHex {
        hex,
        name: Some(name.to_owned()),
        victory_points,
        start_side,
    }
}

/// Every hex with victory points is listed with its first holder, a neutral's hex included.
#[test]
fn header_lists_the_starting_holder_of_every_victory_hex() {
    let mut victory_hexes = play_one_round(&stop_after(1)).victory_hexes;
    victory_hexes.sort_by_key(|entry| entry.hex);
    assert_eq!(
        victory_hexes,
        [
            victory_hex(LONDON, "London", 10, HexSide::Allies),
            victory_hex(BRUSSELS, "Brussels", 4, HexSide::Neutral),
            victory_hex(OSTEND, "Ostend", 5, HexSide::Allies),
            victory_hex(AACHEN, "Aachen", 3, HexSide::Axis),
            victory_hex(BERLIN, "Berlin", 10, HexSide::Axis),
        ]
    );
}

/// The starting totals are those of the two sides, without the neutral's points.
#[test]
fn header_holds_the_starting_totals() {
    let record = play_one_round(&stop_after(1));
    assert_eq!(
        (
            record.allies_starting_victory_points,
            record.axis_starting_victory_points
        ),
        (
            Some(STARTING_VICTORY_POINTS.0),
            Some(STARTING_VICTORY_POINTS.1)
        )
    );
}

/// An event of the first round happens before the first turn, so it counts for the start.
#[test]
fn hex_handed_over_by_an_event_of_the_first_round_starts_with_its_new_holder() {
    let mut bundle = border_bundle();
    let transfer = EventEffect::TransferHexes {
        hexes: vec![OSTEND],
        new_owner: major(GERMANY),
    };
    add_event(&mut bundle, "ostend_ceded", 1, vec![transfer]);
    let record = play_script(bundle, Vec::new(), &stop_after(1));
    let ostend = record
        .victory_hexes
        .iter()
        .find(|entry| entry.hex == OSTEND);
    assert_eq!(ostend.map(|entry| entry.start_side), Some(HexSide::Axis));
    assert_eq!(record.allies_starting_victory_points, Some(10));
    assert!(record.control_changes.is_empty());
}

/// The header repeats the options that shaped the figures and the run's baseline.
#[test]
fn header_repeats_the_options_of_the_run() {
    let options = GameOptions {
        baseline_commit: Some("1".repeat(40)),
        baseline_clean: Some(false),
        land_contact_reach: 3,
        support_wing_min_ground_attack: 12,
        ..stop_after(1)
    };
    let record = play_one_round(&options);
    assert_eq!(record.baseline_commit, options.baseline_commit);
    assert_eq!(record.baseline_clean, Some(false));
    assert_eq!(record.land_contact_reach, 3);
    assert_eq!(record.support_wing_min_ground_attack, 12);
}

/// Without the options for them the record holds neither steps nor snapshots.
#[test]
fn steps_and_snapshots_are_absent_unless_asked_for() {
    let record = play_one_round(&stop_after(1));
    assert_eq!(record.steps, None);
    assert_eq!(record.snapshots, None);
}

/// Snapshots are taken after every n-th round.
#[test]
fn snapshots_are_taken_every_n_rounds() {
    let options = GameOptions {
        snapshot_every: Some(2),
        ..stop_after(5)
    };
    let rounds: Vec<_> = play_one_round(&options)
        .snapshots
        .expect("snapshots were asked for")
        .iter()
        .map(|snapshot| snapshot.round)
        .collect();
    assert_eq!(rounds, [2, 4]);
}

/// A snapshot shows owner, controller and ground units at the end of its round.
#[test]
fn snapshot_shows_the_map_at_the_end_of_its_round() {
    let options = GameOptions {
        snapshot_every: Some(1),
        round_limit: Some(1),
        ..plain_options()
    };
    let turns = vec![(1, UK, vec![march("uk_guard", &[at(2, 1)])])];
    let record = play_script(border_with_belgium(), turns, &options);
    let snapshots = record.snapshots.expect("a snapshot was asked for");
    let [snapshot] = snapshots.as_slice() else {
        panic!("one round gives one snapshot: {snapshots:?}");
    };
    let index_of = |hex: HexCoord| usize::from(hex.y) * 20 + usize::from(hex.x);
    assert_eq!(snapshot.owners.len(), 80);
    assert_eq!(snapshot.controllers.len(), 80);
    assert_eq!(snapshot.owners[index_of(BERLIN)], 0, "Germany");
    assert_eq!(snapshot.owners[index_of(BRUSSELS)], 2, "Belgium");
    assert_eq!(snapshot.controllers[index_of(BERLIN)], Some(slug(GERMANY)));
    assert_eq!(snapshot.controllers[index_of(BRUSSELS)], None);
    let units: Vec<_> = snapshot
        .ground_units
        .iter()
        .map(|unit| (unit.hex, unit.nation))
        .collect();
    assert_eq!(units, [(at(2, 1), 1)]);
}
