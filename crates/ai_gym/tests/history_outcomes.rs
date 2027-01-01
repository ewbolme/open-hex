//! How games that ended early are judged (design §2.4, "How each outcome is judged"; G-4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GameRecord, HexSide, MilestoneCondition};
use common::milestones::judge;
use common::records::{
    add_capitulation, add_control_change, broken_off, forfeited, quiet_record,
    set_axis_victory_points, stopped_at_round_limit,
};
use common::scenario::{BELGIUM, LONDON, OSTEND, UK, major, minor};
use sim_core::PlayableSide::{Allies, Axis};

/// Builds a war of six rounds. Belgium falls in round 2; Ostend is lost in round 3 and retaken in
/// round 4, in which the Axis score is highest.
fn six_rounds() -> GameRecord {
    let mut record = quiet_record(6);
    add_capitulation(&mut record, minor(BELGIUM), 2);
    add_control_change(&mut record, OSTEND, 3, HexSide::Allies, HexSide::Axis);
    add_control_change(&mut record, OSTEND, 4, HexSide::Axis, HexSide::Allies);
    set_axis_victory_points(&mut record, 4, 120);
    record
}

/// Builds the fall of Belgium in a window.
fn belgium_falls(from_round: u32, to_round: u32) -> MilestoneCondition {
    MilestoneCondition::Capitulates {
        nations: vec![minor(BELGIUM)],
        from_round,
        to_round,
    }
}

/// Builds the Allied retaking of Ostend in a window.
fn ostend_regained(from_round: u32, to_round: u32) -> MilestoneCondition {
    MilestoneCondition::SideRegains {
        side: Allies,
        hex: OSTEND,
        from_round,
        to_round,
    }
}

/// Builds the peak of the Axis score in a window.
fn axis_peaks(from_round: u32, to_round: u32) -> MilestoneCondition {
    MilestoneCondition::ScorePeaks {
        side: Axis,
        from_round,
        to_round,
        at_least_percent_of_start: 110,
    }
}

/// Builds the Allied hold on London at a round.
fn london_held(at_round: u32) -> MilestoneCondition {
    MilestoneCondition::SideHolds {
        side: Allies,
        hexes: vec![LONDON],
        at_round,
    }
}

/// Every kind against a game of six rounds: whether it is met when the game stopped at the round
/// limit, and when it broke off in a forfeit or an engine failure.
fn cases() -> Vec<(&'static str, MilestoneCondition, bool, bool)> {
    let never_capitulates = |nation| MilestoneCondition::NeverCapitulates { nation };
    let never_holds = |hexes| MilestoneCondition::SideNeverHolds { side: Axis, hexes };
    vec![
        ("fall in a played window", belgium_falls(1, 5), true, true),
        ("fall in an open window", belgium_falls(1, 20), true, true),
        (
            "fall outside its window",
            belgium_falls(3, 20),
            false,
            false,
        ),
        ("stood so far", never_capitulates(major(UK)), true, false),
        ("fell", never_capitulates(minor(BELGIUM)), false, false),
        ("held in a played round", london_held(6), true, true),
        ("held in a later round", london_held(7), false, false),
        ("never held so far", never_holds(vec![LONDON]), true, false),
        ("held once", never_holds(vec![OSTEND]), false, false),
        (
            "regained in a played window",
            ostend_regained(4, 6),
            true,
            true,
        ),
        (
            "regained in an open window",
            ostend_regained(4, 9),
            true,
            false,
        ),
        (
            "regained after the end",
            ostend_regained(7, 9),
            false,
            false,
        ),
        ("peak in a played window", axis_peaks(3, 6), true, true),
        ("peak in an open window", axis_peaks(3, 9), true, false),
        ("peak after the end", axis_peaks(7, 9), false, false),
        (
            "victor",
            MilestoneCondition::Victor { side: Allies },
            false,
            false,
        ),
    ]
}

/// A game stopped at the round limit is judged on the rounds played and has no victor.
#[test]
fn round_limit_is_judged_on_the_rounds_played() {
    let record = stopped_at_round_limit(six_rounds());
    for (case, condition, met, _) in cases() {
        let result = judge(&record, condition);
        assert_eq!(result.met, met, "{case}: {}", result.note);
        assert!(!result.note.trim().is_empty(), "{case}: no note");
    }
}

/// A game that broke off meets only what the rounds played had already decided.
#[test]
fn broken_game_meets_only_what_was_decided() {
    for record in [forfeited(six_rounds()), broken_off(six_rounds())] {
        for (case, condition, _, met) in cases() {
            let result = judge(&record, condition);
            assert_eq!(result.met, met, "{case}: {}", result.note);
            assert!(!result.note.trim().is_empty(), "{case}: no note");
        }
    }
}

/// The notes of "never" conditions name the last round played of a game at the round limit.
#[test]
fn notes_at_the_round_limit_name_the_last_round_played() {
    let record = stopped_at_round_limit(six_rounds());
    let conditions = [
        MilestoneCondition::NeverCapitulates { nation: major(UK) },
        MilestoneCondition::SideNeverHolds {
            side: Axis,
            hexes: vec![LONDON],
        },
    ];
    for condition in conditions {
        let note = judge(&record, condition).note;
        assert!(note.contains('6'), "{note}");
    }
}

/// A condition that was broken before the game broke off keeps its round.
#[test]
fn condition_broken_before_a_forfeit_keeps_its_round() {
    let condition = MilestoneCondition::NeverCapitulates {
        nation: minor(BELGIUM),
    };
    assert_eq!(judge(&forfeited(six_rounds()), condition).round, Some(2));
}

/// The record of a game without an engine is judged like any other: nothing in it was decided.
#[test]
fn game_without_any_round_meets_nothing() {
    let mut record = broken_off(quiet_record(0));
    record.victory_hexes.clear();
    record.allies_starting_victory_points = None;
    record.axis_starting_victory_points = None;
    for (case, condition, _, _) in cases() {
        assert!(!judge(&record, condition).met, "{case}");
    }
}
