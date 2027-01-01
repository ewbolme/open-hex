//! A whole AI-versus-AI game on the released pack.

use sim_core::{SimError, StaticScenario};
use standard_ai::{MatchJob, MatchOptions, MatchSummary, StandardAiErrorCode, run_match};

use crate::loaded_pack::{LoadedPack, PackLoadError, pack_directory};

/// Identifier of the released pack, for the summary of a game whose pack could not be loaded.
const RELEASED_SCENARIO_ID: &str = "europe_atlantic";

/// Why the released pack could not be turned into a game.
#[derive(Debug, thiserror::Error)]
enum GameSetupError {
    /// The pack could not be loaded from disk.
    #[error(transparent)]
    Pack(#[from] PackLoadError),
    /// `sim_core` refused the content of the pack.
    #[error(transparent)]
    Scenario(#[from] SimError),
}

/// Loads the released pack from disk and plays it with match seed `seed` and the Standard AI for
/// every power.
///
/// Never panics: a pack that cannot be loaded gives a summary whose outcome is `Failed` with the
/// code `ScenarioLoad`, and a failed game gives the summary of [`standard_ai::run_match`].
pub fn play_released_pack(seed: u64, options: &MatchOptions) -> MatchSummary {
    match released_pack_job(seed) {
        Ok(job) => run_match(&job, options),
        Err(failure) => MatchSummary::failed_before_start(
            RELEASED_SCENARIO_ID.to_owned(),
            seed,
            StandardAiErrorCode::ScenarioLoad,
            failure.to_string(),
        ),
    }
}

/// Builds the job that plays the pack on disk with match seed `seed`.
fn released_pack_job(seed: u64) -> Result<MatchJob, GameSetupError> {
    let pack = LoadedPack::load(&pack_directory())?;
    Ok(MatchJob {
        scenario_id: pack.bundle.meta.scenario_id.clone(),
        scenario: StaticScenario::from_bundle(pack.bundle)?,
        seed,
    })
}
