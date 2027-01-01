//! Loading of the scenario that `--scenario` names.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;

use scenario_schema::{
    LoadedScenario, MAX_ARCHIVE_COMPRESSED_BYTES, ScenarioError, load_from_dir, load_from_zip_bytes,
};
use sim_core::{SimError, StaticScenario};

use crate::error::{StandardAiError, StandardAiErrorCode};
use crate::failure::failure;

/// A scenario that is ready to be played.
pub(super) struct PlayableScenario {
    /// Identifier from the scenario's metadata.
    pub(super) scenario_id: String,
    /// The scenario, shared between the games of the batch.
    pub(super) scenario: Arc<StaticScenario>,
}

/// Why a path gives no playable scenario.
#[derive(Debug, thiserror::Error)]
enum ScenarioSourceError {
    /// The archive could not be read.
    #[error("the file cannot be read: {0}")]
    Read(#[from] io::Error),
    /// `scenario_schema` rejected the pack.
    #[error(transparent)]
    Pack(#[from] ScenarioError),
    /// `sim_core` rejected the content of the pack.
    #[error(transparent)]
    Content(#[from] SimError),
}

impl ScenarioSourceError {
    /// Says what the operator should correct: the path, or the pack that the path names.
    fn advice(&self) -> &'static str {
        match self {
            Self::Read(_) => "name a scenario directory or an .openhex archive",
            Self::Pack(_) | Self::Content(_) => "correct the pack",
        }
    }
}

/// Loads the scenario directory or `.openhex` archive at `path`.
///
/// # Errors
///
/// Returns `ScenarioLoad` with a message that names the path and what is wrong there.
pub(super) fn load_scenario(path: &Path) -> Result<PlayableScenario, StandardAiError> {
    read_scenario(path).map_err(|error| {
        failure(
            StandardAiErrorCode::ScenarioLoad,
            format!(
                "--scenario: cannot load {}: {error}; {}",
                path.display(),
                error.advice()
            ),
        )
    })
}

/// Reads and validates the pack at `path`.
fn read_scenario(path: &Path) -> Result<PlayableScenario, ScenarioSourceError> {
    let bundle = if path.is_dir() {
        load_from_dir(path)?.bundle
    } else {
        load_archive(path)?.bundle
    };
    Ok(PlayableScenario {
        scenario_id: bundle.meta.scenario_id.clone(),
        scenario: StaticScenario::from_bundle(bundle)?,
    })
}

/// Loads an archive. One byte more than the size limit is read at most, which is enough for
/// `scenario_schema` to refuse a file that is too large.
fn load_archive(path: &Path) -> Result<LoadedScenario, ScenarioSourceError> {
    let read_limit = u64::try_from(MAX_ARCHIVE_COMPRESSED_BYTES)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    // Anything else, such as a named pipe without a writer, could block the read for ever.
    if !fs::metadata(path)?.is_file() {
        let no_regular_file = "it is neither a directory nor a regular file";
        return Err(io::Error::new(io::ErrorKind::InvalidInput, no_regular_file).into());
    }
    let mut archive = Vec::new();
    File::open(path)?
        .take(read_limit)
        .read_to_end(&mut archive)?;
    Ok(load_from_zip_bytes(&archive)?)
}
