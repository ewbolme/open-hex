//! What `ai-gym play` and `ai-gym score` print as JSON.

use serde::{Deserialize, Serialize};

use crate::competence::{CompetenceResult, PowerCompetence};
use crate::history::HistoryScore;
use crate::record::{GameOutcome, GameRecord};

/// One game of `ai-gym play`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayResult {
    /// The game's record.
    pub record: GameRecord,
    /// Its history score, with a milestone file.
    pub history: Option<HistoryScore>,
}

/// One record scored by `ai-gym score`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScoreResult {
    /// File of the record as it was named.
    pub file: String,
    /// Entry that played the Allies.
    pub allies: String,
    /// Entry that played the Axis.
    pub axis: String,
    /// Match seed.
    pub seed: u64,
    /// How the game ended.
    pub outcome: GameOutcome,
    /// Last round that was played.
    pub final_round: u32,
    /// Last Allied victory points.
    pub allies_final_victory_points: Option<i64>,
    /// Last Axis victory points.
    pub axis_final_victory_points: Option<i64>,
    /// The history score.
    pub history: HistoryScore,
    /// The measures of every major power.
    pub measures: Vec<PowerCompetence>,
    /// The checks, when the milestone file has a `[competence]` table.
    pub checks: Option<Vec<CompetenceResult>>,
}
