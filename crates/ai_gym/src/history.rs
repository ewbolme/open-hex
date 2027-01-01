//! Scores a record against history milestones.

mod game_story;
mod verdict;

use serde::{Deserialize, Serialize};

use self::verdict::{Verdict, judge};
use crate::expectations::{Expectations, Milestone};
use crate::record::GameRecord;

/// Which milestones a game met.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryScore {
    /// One result per milestone, in the order of the file.
    pub milestones: Vec<MilestoneResult>,
    /// Milestones met.
    pub met: u32,
    /// Milestones in the file.
    pub total: u32,
}

/// Whether one milestone was met.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MilestoneResult {
    /// Identifier of the milestone.
    pub id: String,
    /// Whether all its conditions were met.
    pub met: bool,
    /// The round that decided it, when one did.
    pub round: Option<u32>,
    /// One plain sentence.
    pub note: String,
}

/// Judges every milestone of `expectations` from `record` alone.
pub fn score_history(record: &GameRecord, expectations: &Expectations) -> HistoryScore {
    let milestones: Vec<MilestoneResult> = expectations
        .milestones
        .iter()
        .map(|milestone| score_milestone(record, milestone))
        .collect();
    let met = milestones.iter().filter(|result| result.met).count();
    HistoryScore {
        met: u32::try_from(met).unwrap_or(u32::MAX),
        total: u32::try_from(milestones.len()).unwrap_or(u32::MAX),
        milestones,
    }
}

/// Judges one milestone: its first condition that is not met decides it, or else all of them.
fn score_milestone(record: &GameRecord, milestone: &Milestone) -> MilestoneResult {
    let verdicts: Vec<Verdict> = milestone
        .conditions
        .iter()
        .map(|condition| judge(record, condition))
        .collect();
    let first_failed = verdicts.iter().find(|verdict| !verdict.met);
    let (met, round, note) = match first_failed {
        Some(failed) => (false, failed.round, failed.note.clone()),
        None => {
            let notes: Vec<&str> = verdicts
                .iter()
                .map(|verdict| verdict.note.as_str())
                .collect();
            let latest_round = verdicts.iter().filter_map(|verdict| verdict.round).max();
            (true, latest_round, notes.join("; "))
        }
    };
    MilestoneResult {
        id: milestone.id.clone(),
        met,
        round,
        note,
    }
}
