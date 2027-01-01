//! Capitulations, control changes and undefended losses in the record (design §2.3.1; INV-8).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GameRecord, HexSide, measure_competence};
use common::games::{play_script, power_round, stop_after};
use common::orders::{accept, attack, entrench, march};
use common::scenario::{
    AACHEN, BELGIUM, BERLIN, BRUSSELS, GERMANY, OSTEND, UK, add_allied_belgium, add_belgium,
    add_british_decision, add_event, add_ground_unit, at, berlin_falls_bundle, border_bundle,
    major, minor, slug,
};
use sim_core::{EventEffect, HexCoord, ScenarioBundle};

/// A control change without the name of its hex.
type Change = (HexCoord, u32, HexSide, HexSide);

/// Lists the control changes of `record`.
fn changes(record: &GameRecord) -> Vec<Change> {
    record
        .control_changes
        .iter()
        .map(|change| (change.hex, change.round, change.from_side, change.to_side))
        .collect()
}

/// Lists the undefended losses of `record` as hex, round, power and idle units.
fn undefended_losses(record: &GameRecord) -> Vec<(HexCoord, u32, &str, u32)> {
    record
        .lost_undefended
        .iter()
        .map(|loss| {
            (
                loss.hex,
                loss.round,
                loss.major_power_id.as_str(),
                loss.rear_idle_ground_units,
            )
        })
        .collect()
}

/// Lists the capitulations of `record`.
fn falls(record: &GameRecord) -> Vec<(sim_core::NationId, u32)> {
    record
        .capitulations
        .iter()
        .map(|fall| (fall.nation.clone(), fall.round))
        .collect()
}

/// A nation that capitulates when the engine is created fell in round 1.
#[test]
fn nation_that_falls_at_the_start_fell_in_round_one() {
    let mut bundle = border_bundle();
    add_allied_belgium(&mut bundle);
    let collapse = EventEffect::AdjustMorale {
        nation: minor(BELGIUM),
        delta_bps: -10_000,
    };
    add_event(&mut bundle, "collapse", 1, vec![collapse]);
    let record = play_script(bundle, Vec::new(), &stop_after(2));
    assert_eq!(falls(&record), [(minor(BELGIUM), 1)]);
}

/// What `end_turn` does on the way into the next round belongs to the round that just ended.
#[test]
fn changes_of_the_rollover_belong_to_the_round_that_ended() {
    let mut bundle = border_bundle();
    add_allied_belgium(&mut bundle);
    let collapse = EventEffect::AdjustMorale {
        nation: minor(BELGIUM),
        delta_bps: -10_000,
    };
    let transfer = EventEffect::TransferHexes {
        hexes: vec![AACHEN],
        new_owner: major(UK),
    };
    add_event(&mut bundle, "turning_point", 3, vec![collapse, transfer]);
    let record = play_script(bundle, Vec::new(), &stop_after(3));
    assert_eq!(falls(&record), [(minor(BELGIUM), 2)]);
    assert!(changes(&record).contains(&(AACHEN, 2, HexSide::Axis, HexSide::Allies)));
}

/// Builds the border war in which a German unit stands beside Ostend and a British one is in the
/// rear; `garrison_bps` is the strength of the British unit in Ostend, if there is one.
fn ostend_bundle(garrison_bps: Option<u16>) -> ScenarioBundle {
    let mut bundle = border_bundle();
    add_ground_unit(&mut bundle, "german", GERMANY, at(11, 1), 10_000);
    add_ground_unit(&mut bundle, "uk_rear", UK, at(1, 1), 10_000);
    if let Some(strength_bps) = garrison_bps {
        add_ground_unit(&mut bundle, "uk_garrison", UK, OSTEND, strength_bps);
    }
    bundle
}

/// An empty victory hex that falls while a unit digs in far behind it is an undefended loss that
/// the measure counts.
#[test]
fn empty_victory_hex_lost_with_an_idle_unit_is_counted() {
    let turns = vec![
        (1, UK, vec![entrench("uk_rear")]),
        (1, GERMANY, vec![march("german", &[at(10, 1), OSTEND])]),
    ];
    let record = play_script(ostend_bundle(None), turns, &stop_after(1));
    assert_eq!(
        changes(&record),
        [(OSTEND, 1, HexSide::Allies, HexSide::Axis)]
    );
    assert_eq!(undefended_losses(&record), [(OSTEND, 1, UK, 1)]);
    let british = measure_competence(&record)
        .into_iter()
        .find(|measures| measures.major_power_id == slug(UK));
    assert_eq!(
        british.map(|measures| measures.victory_hexes_lost_undefended_with_rear_idle_units),
        Some(1)
    );
}

/// The idle units of a loss are those of the owner's last turn, not of an earlier one.
#[test]
fn undefended_loss_holds_the_idle_units_of_the_last_own_turn() {
    let turns = vec![
        (2, UK, vec![march("uk_rear", &[at(2, 1)])]),
        (2, GERMANY, vec![march("german", &[at(10, 1), OSTEND])]),
    ];
    let record = play_script(ostend_bundle(None), turns, &stop_after(2));
    assert_eq!(power_round(&record, 1, UK).rear_idle_ground_units, 1);
    assert_eq!(undefended_losses(&record), [(OSTEND, 2, UK, 0)]);
}

/// A victory hex that falls although a unit stood on it when the turn began is no undefended loss.
#[test]
fn defended_victory_hex_is_no_undefended_loss() {
    let turns = vec![(
        1,
        GERMANY,
        vec![march("german", &[at(10, 1)]), attack("german", OSTEND)],
    )];
    let record = play_script(ostend_bundle(Some(200)), turns, &stop_after(1));
    assert_eq!(
        changes(&record),
        [(OSTEND, 1, HexSide::Allies, HexSide::Axis)]
    );
    assert_eq!(undefended_losses(&record), []);
}

/// An empty victory hex that a capitulation hands over changes control and is no undefended loss;
/// the capital that fell before it is one, with no idle unit before its owner's first turn.
#[test]
fn victory_hex_handed_over_by_a_capitulation_is_no_undefended_loss() {
    let turns = vec![(1, UK, vec![march("uk_spearhead", &[BERLIN])])];
    let record = play_script(berlin_falls_bundle(), turns, &stop_after(1));
    let mut all_changes = changes(&record);
    all_changes.sort();
    assert_eq!(
        all_changes,
        [
            (AACHEN, 1, HexSide::Axis, HexSide::Allies),
            (BERLIN, 1, HexSide::Axis, HexSide::Allies),
        ]
    );
    assert_eq!(undefended_losses(&record), [(BERLIN, 1, GERMANY, 0)]);
}

/// A neutral's victory hex that joins a side during a turn changes control and is no loss.
#[test]
fn neutral_victory_hex_that_joins_a_side_is_no_undefended_loss() {
    let mut bundle = border_bundle();
    add_belgium(&mut bundle);
    let alliance = EventEffect::AlignMinor {
        minor_nation: slug(BELGIUM),
        controlling_major_power: slug(UK),
    };
    add_british_decision(&mut bundle, "alliance", vec![alliance]);
    let turns = vec![(1, UK, vec![accept("alliance")])];
    let record = play_script(bundle, turns, &stop_after(1));
    assert_eq!(
        changes(&record),
        [(BRUSSELS, 1, HexSide::Neutral, HexSide::Allies)]
    );
    assert_eq!(undefended_losses(&record), []);
}

/// A control change names the city of its hex.
#[test]
fn control_change_names_its_city() {
    let turns = vec![(1, GERMANY, vec![march("german", &[at(10, 1), OSTEND])])];
    let record = play_script(ostend_bundle(None), turns, &stop_after(1));
    let names: Vec<_> = record
        .control_changes
        .iter()
        .map(|change| change.name.as_deref())
        .collect();
    assert_eq!(names, [Some("Ostend")]);
}
