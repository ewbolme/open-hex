//! What `ai-gym play` and `ai-gym score` print as JSON.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::competence::{CompetenceResult, PowerCompetence, check_competence, measure_competence};
use crate::error::{GymError, GymErrorCode};
use crate::expectations::Expectations;
use crate::history::{HistoryScore, score_history};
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

impl ScoreResult {
    /// Scores `record`, which was read from `file` and has to be of the scenario with
    /// `scenario_bundle_hash`, against `expectations`.
    ///
    /// # Errors
    ///
    /// Returns `BadArguments`, naming the file, for a record of another scenario or one that was
    /// played with other values than the thresholds ask for.
    pub(crate) fn new(
        file: &Path,
        record: GameRecord,
        scenario_bundle_hash: &str,
        expectations: &Expectations,
    ) -> Result<Self, GymError> {
        let refuse = |problem: String| {
            let message = format!("record {}: {problem}", file.display());
            GymError::new(GymErrorCode::BadArguments, message)
        };
        if record.scenario_bundle_hash != scenario_bundle_hash {
            return Err(refuse(format!(
                "it is of another scenario, {} with the bundle hash {}, while --scenario has \
                 {scenario_bundle_hash}",
                record.scenario_id, record.scenario_bundle_hash
            )));
        }
        let checks = expectations
            .competence
            .as_ref()
            .map(|thresholds| check_competence(&record, thresholds))
            .transpose()
            .map_err(|error| refuse(error.message))?;
        Ok(Self {
            file: file.display().to_string(),
            history: score_history(&record, expectations),
            measures: measure_competence(&record),
            checks,
            allies: record.allies_entry,
            axis: record.axis_entry,
            seed: record.seed,
            outcome: record.outcome,
            final_round: record.final_round,
            allies_final_victory_points: record.allies_final_victory_points,
            axis_final_victory_points: record.axis_final_victory_points,
        })
    }
}
