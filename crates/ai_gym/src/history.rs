//! Scores a record against history milestones.
#![expect(clippy::unimplemented, reason = "stub of the red phase")]

use serde::{Deserialize, Serialize};

use crate::expectations::Expectations;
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
    let _ = (record, expectations);
    unimplemented!()
}
