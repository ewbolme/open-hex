//! Milestones of several conditions and the score of a whole record (design §2.2.3, §2.4; G-4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{Expectations, GameRecord, MilestoneCondition, score_history};
use common::milestones::{judge_all, milestone};
use common::records::{add_capitulation, quiet_record};
use common::scenario::{BELGIUM, GERMANY, LONDON, UK, major, minor};
use sim_core::{NationId, PlayableSide::Allies};

/// Builds a war in which Belgium falls in round 3 and Germany in round 8.
fn two_falls() -> GameRecord {
    let mut record = quiet_record(8);
    add_capitulation(&mut record, minor(BELGIUM), 3);
    add_capitulation(&mut record, major(GERMANY), 8);
    record
}

/// Builds the fall of `nation` in a window.
fn capitulates(nation: NationId, from_round: u32, to_round: u32) -> MilestoneCondition {
    MilestoneCondition::Capitulates {
        nations: vec![nation],
        from_round,
        to_round,
    }
}

/// A milestone with all conditions met has the latest of their rounds, whatever their order.
#[test]
fn met_milestone_has_the_latest_round_of_its_conditions() {
    let conditions = vec![
        capitulates(major(GERMANY), 1, 8),
        capitulates(minor(BELGIUM), 1, 8),
        MilestoneCondition::Victor { side: Allies },
    ];
    let result = judge_all(&two_falls(), conditions);
    assert_eq!((result.met, result.round), (true, Some(8)));
}

/// A milestone fails with its first failed condition, whose round and nation it reports.
#[test]
fn unmet_milestone_reports_its_first_failed_condition() {
    let conditions = vec![
        capitulates(minor(BELGIUM), 1, 8),
        capitulates(major(GERMANY), 1, 5),
        capitulates(minor(BELGIUM), 1, 2),
    ];
    let result = judge_all(&two_falls(), conditions);
    assert_eq!((result.met, result.round), (false, Some(8)));
    assert!(
        result.note.to_lowercase().contains(GERMANY),
        "{}",
        result.note
    );
}

/// Builds two milestones that [`two_falls`] meets around one that it does not.
fn expectations() -> Expectations {
    let british_fall = capitulates(major(UK), 1, 8);
    let london_held = MilestoneCondition::SideHolds {
        side: Allies,
        hexes: vec![LONDON],
        at_round: 2,
    };
    Expectations {
        milestones: vec![
            milestone("M-1", vec![capitulates(minor(BELGIUM), 1, 3)]),
            milestone("M-2", vec![british_fall]),
            milestone("M-3", vec![london_held]),
        ],
        competence: None,
    }
}

/// The score has one result per milestone in the order of the file and counts the met ones.
#[test]
fn score_counts_the_met_milestones_in_file_order() {
    let score = score_history(&two_falls(), &expectations());
    let results: Vec<_> = score
        .milestones
        .iter()
        .map(|result| (result.id.as_str(), result.met))
        .collect();
    assert_eq!(results, [("M-1", true), ("M-2", false), ("M-3", true)]);
    assert_eq!((score.met, score.total), (2, 3));
}

/// Scoring a record twice gives the same report.
#[test]
fn scoring_twice_gives_the_same_score() {
    let record = two_falls();
    assert_eq!(
        score_history(&record, &expectations()),
        score_history(&record, &expectations())
    );
}
