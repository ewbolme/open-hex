//! Milestone kinds on finished games, decided from the record alone (design §2.4; G-4, INV-8).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GameRecord, HexSide, MilestoneCondition};
use common::milestones::judge;
use common::records::{
    add_capitulation, add_control_change, quiet_record, set_axis_victory_points,
};
use common::scenario::{BELGIUM, BERLIN, BRUSSELS, GERMANY, LONDON, OSTEND, UK, major, minor};
use sim_core::{
    HexCoord, NationId,
    PlayableSide::{self, Allies, Axis},
};

/// A condition with whether the war of [`eventful_record`] meets it and the round that decided it.
type Case = (&'static str, MilestoneCondition, bool, Option<u32>);

/// Builds a war of ten rounds that the Allies win. Belgium falls in round 3 and Britain's Ostend
/// is lost in round 4 and retaken in round 7. Brussels goes over to the Axis in round 3. The Axis
/// has its highest score, 120 after 100 at the start, in the rounds 5 and 6.
fn eventful_record() -> GameRecord {
    let mut record = quiet_record(10);
    add_capitulation(&mut record, minor(BELGIUM), 3);
    add_capitulation(&mut record, major(GERMANY), 10);
    add_control_change(&mut record, BRUSSELS, 3, HexSide::Neutral, HexSide::Axis);
    add_control_change(&mut record, OSTEND, 4, HexSide::Allies, HexSide::Axis);
    add_control_change(&mut record, OSTEND, 7, HexSide::Axis, HexSide::Allies);
    set_axis_victory_points(&mut record, 5, 120);
    set_axis_victory_points(&mut record, 6, 120);
    record
}

/// Checks every case against [`eventful_record`].
fn assert_judged(cases: impl IntoIterator<Item = Case>) {
    let record = eventful_record();
    for (case, condition, met, round) in cases {
        let result = judge(&record, condition);
        assert_eq!((result.met, result.round), (met, round), "{case}");
        assert!(!result.note.trim().is_empty(), "{case}: no note");
    }
}

/// Builds the fall of `nations` in a window.
fn capitulates(nations: &[NationId], from_round: u32, to_round: u32) -> MilestoneCondition {
    MilestoneCondition::Capitulates {
        nations: nations.to_vec(),
        from_round,
        to_round,
    }
}

/// Builds the holding of `hexes` at a round.
fn side_holds(side: PlayableSide, hexes: &[HexCoord], at_round: u32) -> MilestoneCondition {
    MilestoneCondition::SideHolds {
        side,
        hexes: hexes.to_vec(),
        at_round,
    }
}

/// Builds the retaking of `hex` in a window.
fn side_regains(
    side: PlayableSide,
    hex: HexCoord,
    from_round: u32,
    to_round: u32,
) -> MilestoneCondition {
    MilestoneCondition::SideRegains {
        side,
        hex,
        from_round,
        to_round,
    }
}

/// Builds a peak of the Axis score in a window.
fn axis_peaks(
    from_round: u32,
    to_round: u32,
    at_least_percent_of_start: u32,
) -> MilestoneCondition {
    MilestoneCondition::ScorePeaks {
        side: Axis,
        from_round,
        to_round,
        at_least_percent_of_start,
    }
}

/// A capitulation counts only inside its window, and every named nation must fall. A fall outside
/// the window decides the condition.
#[test]
fn capitulation_is_met_inside_its_window() {
    let belgium = [minor(BELGIUM)];
    let both = [minor(BELGIUM), major(GERMANY)];
    assert_judged([
        ("first round", capitulates(&belgium, 3, 5), true, Some(3)),
        ("last round", capitulates(&belgium, 1, 3), true, Some(3)),
        ("fell before", capitulates(&belgium, 4, 9), false, Some(3)),
        ("fell after", capitulates(&belgium, 1, 2), false, Some(3)),
        ("both fall", capitulates(&both, 1, 10), true, Some(10)),
        ("one is late", capitulates(&both, 1, 9), false, Some(10)),
    ]);
}

/// A nation that never falls leaves a capitulation unmet without a deciding round.
#[test]
fn capitulation_of_a_nation_that_stands_has_no_round() {
    let condition = capitulates(&[major(UK)], 1, 10);
    assert_judged([("Britain stands", condition, false, None)]);
}

/// A nation that must never capitulate breaks the condition in the round of its fall.
#[test]
fn nation_that_never_capitulates_meets_its_condition() {
    let never = |nation| MilestoneCondition::NeverCapitulates { nation };
    assert_judged([
        ("Britain stands", never(major(UK)), true, None),
        ("Belgium falls", never(minor(BELGIUM)), false, Some(3)),
    ]);
}

/// A side holds its hexes at the end of the asked round, not at any other time.
#[test]
fn side_holds_all_hexes_at_the_end_of_the_round() {
    assert_judged([
        (
            "never changed",
            side_holds(Allies, &[LONDON], 1),
            true,
            Some(1),
        ),
        (
            "before the loss",
            side_holds(Allies, &[OSTEND], 3),
            true,
            Some(3),
        ),
        (
            "in the round of the loss",
            side_holds(Allies, &[OSTEND], 4),
            false,
            Some(4),
        ),
        (
            "the conqueror in the same round",
            side_holds(Axis, &[OSTEND], 4),
            true,
            Some(4),
        ),
        (
            "one of two is lost",
            side_holds(Allies, &[LONDON, OSTEND], 5),
            false,
            Some(5),
        ),
        (
            "a neutral hex before it changed",
            side_holds(Axis, &[BRUSSELS], 2),
            false,
            Some(2),
        ),
        (
            "a round after the end of the game",
            side_holds(Allies, &[LONDON], 11),
            false,
            None,
        ),
    ]);
}

/// A side that must never hold some hexes breaks the condition with the first one it holds, the
/// start included.
#[test]
fn side_that_never_holds_a_hex_meets_its_condition() {
    let never = |side, hexes: &[HexCoord]| MilestoneCondition::SideNeverHolds {
        side,
        hexes: hexes.to_vec(),
    };
    assert_judged([
        ("never taken", never(Axis, &[LONDON]), true, None),
        ("taken for a while", never(Axis, &[OSTEND]), false, Some(4)),
        (
            "any one breaks it",
            never(Axis, &[LONDON, OSTEND, BRUSSELS]),
            false,
            Some(3),
        ),
    ]);
    let held_at_the_start = judge(&eventful_record(), never(Axis, &[BERLIN]));
    assert!(!held_at_the_start.met);
}

/// A side regains a hex when it holds it to the end of the window after the other side had it.
#[test]
fn side_regains_a_hex_it_had_lost() {
    assert_judged([
        (
            "retaken in the window",
            side_regains(Allies, OSTEND, 5, 9),
            true,
            Some(7),
        ),
        (
            "retaken in its last round",
            side_regains(Allies, OSTEND, 5, 7),
            true,
            Some(7),
        ),
        (
            "the game ends inside the window",
            side_regains(Allies, OSTEND, 5, 30),
            true,
            Some(7),
        ),
    ]);
    let not_met = [
        (
            "retaken after the window",
            side_regains(Allies, OSTEND, 2, 6),
        ),
        ("never lost", side_regains(Allies, LONDON, 1, 10)),
        (
            "lost again before the end",
            side_regains(Axis, OSTEND, 4, 9),
        ),
        (
            "the game ended before",
            side_regains(Allies, OSTEND, 11, 20),
        ),
    ];
    for (case, condition) in not_met {
        assert!(!judge(&eventful_record(), condition).met, "{case}");
    }
}

/// A hex retaken before the window and held through it is regained in the window.
#[test]
fn hex_retaken_before_the_window_and_held_counts_as_regained() {
    assert!(judge(&eventful_record(), side_regains(Allies, OSTEND, 8, 10)).met);
}

/// The first round of the highest total must lie in the window, and the total must be high enough.
#[test]
fn score_peaks_in_the_first_round_of_its_highest_total() {
    assert_judged([
        ("at the limit", axis_peaks(5, 8, 120), true, Some(5)),
        ("below the limit", axis_peaks(5, 8, 121), false, Some(5)),
        ("before the window", axis_peaks(6, 8, 100), false, Some(5)),
        ("after the window", axis_peaks(1, 4, 100), false, Some(5)),
    ]);
    assert!(!judge(&eventful_record(), axis_peaks(11, 20, 100)).met);
}

/// The victor is the side that the outcome names.
#[test]
fn victor_is_the_winner_of_the_game() {
    let victor = |side| MilestoneCondition::Victor { side };
    assert!(judge(&eventful_record(), victor(Allies)).met);
    assert!(!judge(&eventful_record(), victor(Axis)).met);
}
