//! `ai-gym score`: saved records against a milestone file.

use std::path::PathBuf;

use clap::Args;

use super::arguments::OutputFormat;
use super::report::render;
use super::score_report::score_report;
use super::{DELIVERED, print_report};
use crate::error::GymError;
use crate::expectations::load_expectations;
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
        .map(|file| ScoreResult::new(file, load_record(file)?, &bundle_hash, &expectations))
        .collect::<Result<Vec<_>, _>>()?;
    let rendered = render(arguments.format, &results, || {
        score_report(&results, &expectations)
    });
    Ok(print_report(rendered, DELIVERED))
}
