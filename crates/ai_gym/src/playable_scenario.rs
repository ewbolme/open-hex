//! Loading of the scenario that a run is played on.
//!
//! A directory or an archive is accepted, as in the Standard AI's tool. The loader is the gym's own
//! for the reason given in `cli::seed_list`: only the stable entry of `standard_ai` may be used.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;

use scenario_schema::{
    LoadedScenario, MAX_ARCHIVE_COMPRESSED_BYTES, ScenarioError, load_from_dir, load_from_zip_bytes,
};
use sim_core::{SimError, StaticScenario};

use crate::error::{GymError, GymErrorCode};

/// A scenario that is ready to be played.
pub(crate) struct PlayableScenario {
    /// Identifier from the scenario's metadata.
    pub(crate) scenario_id: String,
    /// The scenario, shared between the games of a run.
    pub(crate) scenario: Arc<StaticScenario>,
}

/// Why a path gives no playable scenario.
#[derive(Debug, thiserror::Error)]
enum ScenarioSourceError {
    /// The archive cannot be read.
    #[error("the file cannot be read: {0}")]
    Read(#[from] io::Error),
    /// `scenario_schema` refuses the pack.
    #[error(transparent)]
    Pack(#[from] ScenarioError),
    /// `sim_core` refuses the content of the pack.
    #[error(transparent)]
    Content(#[from] SimError),
}

/// Loads the scenario directory or `.openhex` archive at `path`.
///
/// # Errors
///
/// Returns `ScenarioLoad` with a message that names the path and what is wrong there.
pub(crate) fn load_scenario(path: &Path) -> Result<PlayableScenario, GymError> {
    read_scenario(path).map_err(|error| {
        let message = format!(
            "--scenario: cannot load {}: {error}; name a scenario directory or an .openhex archive",
            path.display()
        );
        GymError::new(GymErrorCode::ScenarioLoad, message)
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
    let mut archive = Vec::new();
    File::open(path)?
        .take(read_limit)
        .read_to_end(&mut archive)?;
    Ok(load_from_zip_bytes(&archive)?)
}
