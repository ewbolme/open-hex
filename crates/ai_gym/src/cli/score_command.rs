//! `ai-gym score`: saved records against a milestone file.

use std::path::{Path, PathBuf};

use clap::Args;

use super::arguments::OutputFormat;
use super::report::render;
use super::score_report::score_report;
use super::{DELIVERED, print_result};
use crate::competence::{check_competence, measure_competence};
use crate::error::{GymError, GymErrorCode};
use crate::expectations::{Expectations, load_expectations};
use crate::history::score_history;
use crate::playable_scenario::load_scenario;
use crate::record::load_record;
use crate::results::ScoreResult;

/// Arguments of `ai-gym score`.
#[derive(Debug, Args)]
pub(super) struct ScoreArguments {
    /// Scenario directory or .openhex archive that the games were played on.
    #[arg(long, value_name = "PATH")]
    scenario: PathBuf,
    /// Milestone file.
    #[arg(long, value_name = "FILE")]
    milestones: PathBuf,
    /// Form of the results.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    format: OutputFormat,
    /// Record files to score.
    #[arg(required = true, value_name = "RECORD")]
    records: Vec<PathBuf>,
}

/// Scores the records in the order in which they are named and prints the results.
pub(super) fn run(arguments: &ScoreArguments) -> Result<u8, GymError> {
    let scenario = load_scenario(&arguments.scenario)?.scenario;
    let expectations = load_expectations(&arguments.milestones, &scenario)?;
    let bundle_hash = scenario.bundle_hash().to_hex();
    let results = arguments
        .records
        .iter()
        .map(|file| score_file(file, &bundle_hash, &expectations))
        .collect::<Result<Vec<_>, _>>()?;
    let text = render(arguments.format, &results, || {
        score_report(&results, &expectations)
    });
    Ok(print_result(&text, DELIVERED))
}

/// Scores the record in `file`, which has to be of the scenario with `bundle_hash`.
fn score_file(
    file: &Path,
    bundle_hash: &str,
    expectations: &Expectations,
) -> Result<ScoreResult, GymError> {
    let refuse = |problem: String| {
        let message = format!("record {}: {problem}", file.display());
        GymError::new(GymErrorCode::BadArguments, message)
    };
    let record = load_record(file)?;
    if record.scenario_bundle_hash != bundle_hash {
        return Err(refuse(format!(
            "it is of another scenario, {} with the bundle hash {}, while --scenario has {bundle_hash}",
            record.scenario_id, record.scenario_bundle_hash
        )));
    }
    let checks = expectations
        .competence
        .as_ref()
        .map(|thresholds| check_competence(&record, thresholds))
        .transpose()
        .map_err(|error| refuse(error.message))?;
    Ok(ScoreResult {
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
