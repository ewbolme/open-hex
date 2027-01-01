//! `ai-gym merge`: one tournament table from saved records, without playing.

use std::io;
use std::path::{Path, PathBuf};

use clap::Args;

use super::arguments::{OutputFormat, load_milestones};
use super::tournament_command::print_table;
use crate::error::{GymError, GymErrorCode};
use crate::playable_scenario::load_scenario;
use crate::record::load_record;
use crate::tournament::{SavedRecord, merge_records};

/// Arguments of `ai-gym merge`.
#[derive(Debug, Args)]
pub(super) struct MergeArguments {
    /// Scenario directory or .openhex archive that the games were played on.
    #[arg(long, value_name = "PATH")]
    scenario: PathBuf,
    /// Milestone file: adds the history score and the competence checks.
    #[arg(long, value_name = "FILE")]
    milestones: Option<PathBuf>,
    /// Call only for the games of the entry with this name.
    #[arg(long, value_name = "NAME")]
    candidate: Option<String>,
    /// Form of the results.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    format: OutputFormat,
    /// Record files, and directories that stand for every .json file in them.
    #[arg(required = true, value_name = "RECORD_OR_DIRECTORY")]
    records: Vec<PathBuf>,
}

/// Merges the records and prints their table.
pub(super) fn run(arguments: &MergeArguments) -> Result<u8, GymError> {
    let scenario = load_scenario(&arguments.scenario)?.scenario;
    let expectations = load_milestones(arguments.milestones.as_deref(), &scenario)?;
    let mut files = Vec::new();
    for path in &arguments.records {
        files.extend(record_files(path)?);
    }
    let records = files
        .iter()
        .map(|file| load_record(file))
        .collect::<Result<Vec<_>, _>>()?;
    let saved_records: Vec<SavedRecord<'_>> = files
        .iter()
        .zip(&records)
        .map(|(file, record)| SavedRecord {
            label: file.display().to_string(),
            record,
        })
        .collect();
    let table = merge_records(
        &scenario,
        &saved_records,
        arguments.candidate.as_deref(),
        expectations.as_ref(),
    )?;
    Ok(print_table(&table, arguments.format, None))
}

/// Lists the record files that `path` stands for: itself, or the `.json` files of a directory in
/// the order of their names.
///
/// # Errors
///
/// Returns `RecordLoad` for a directory that cannot be read and `BadArguments` for one without a
/// `.json` file, which is most likely not the one that was meant.
fn record_files(path: &Path) -> Result<Vec<PathBuf>, GymError> {
    if !path.is_dir() {
        return Ok(vec![path.to_owned()]);
    }
    let files = json_files(path).map_err(|error| {
        let message = format!("record directory {}: {error}", path.display());
        GymError::new(GymErrorCode::RecordLoad, message)
    })?;
    if files.is_empty() {
        let message = format!(
            "record directory {}: it holds no .json file; name a directory with records",
            path.display()
        );
        return Err(GymError::new(GymErrorCode::BadArguments, message));
    }
    Ok(files)
}

/// Lists everything in `directory` but directories that is named `.json`, by name.
fn json_files(directory: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for directory_entry in directory.read_dir()? {
        let path = directory_entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
            && !path.is_dir()
        {
            files.push(path);
        }
    }
    files.sort_unstable();
    Ok(files)
}
