//! Arguments that several commands share, and the plan that they describe.

use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::thread::available_parallelism;
use std::time::Duration;

use clap::{Args, ValueEnum};
use sim_core::StaticScenario;

use super::seed_list::parse_seed_list;
use crate::entry::Entry;
use crate::error::{GymError, GymErrorCode};
use crate::expectations::{
    Expectations, default_land_contact_reach, default_support_wing_min_ground_attack,
    load_expectations,
};
use crate::game::GameOptions;
use crate::playable_scenario::{PlayableScenario, load_scenario};
use crate::seat_builder::find_repository;
use crate::tournament::TournamentPlan;

/// Form of the results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(super) enum OutputFormat {
    /// Lines and aligned columns.
    Text,
    /// The library's result.
    Json,
    /// Markdown tables, for the versions log.
    Markdown,
}

/// Arguments of the commands that play games.
#[derive(Debug, Args)]
pub(super) struct GameArguments {
    /// Scenario directory or .openhex archive.
    #[arg(long, value_name = "PATH")]
    scenario: PathBuf,
    /// Comma-separated seeds and inclusive ranges, for example 1939..1946,7.
    #[arg(long, value_name = "LIST")]
    seeds: String,
    /// Milestone file: adds the history score and sets the two values used in play.
    #[arg(long, value_name = "FILE")]
    milestones: Option<PathBuf>,
    /// Games played at once, at least 1 [default: the number of processor threads].
    #[arg(long, value_name = "COUNT")]
    workers: Option<NonZeroUsize>,
    /// Stop each game after this round.
    #[arg(long, value_name = "ROUND", value_parser = clap::value_parser!(u32).range(1..))]
    round_limit: Option<u32>,
    /// Seconds that a seat program has for one exchange.
    #[arg(long, value_name = "SECONDS", default_value_t = 300)]
    #[arg(value_parser = clap::value_parser!(u64).range(1..))]
    turn_timeout_seconds: u64,
    /// Write each game's record into this directory.
    #[arg(long, value_name = "DIR")]
    pub(super) record_dir: Option<PathBuf>,
    /// Put a map snapshot into the record every so many rounds.
    #[arg(long, value_name = "ROUNDS", value_parser = clap::value_parser!(u32).range(1..))]
    snapshot_every: Option<u32>,
    /// Keep every applied step in each game's record.
    #[arg(long)]
    keep_steps: bool,
    /// Form of the results.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub(super) format: OutputFormat,
    /// Where seats come from and are built.
    #[command(flatten)]
    pub(super) places: PlaceArguments,
}

/// Arguments of `ai-gym build`.
#[derive(Debug, Args)]
pub(super) struct BuildArguments {
    /// Revision to build: a branch, a tag or a commit.
    #[arg(long, value_name = "REVISION")]
    pub(super) rev: String,
    /// Where the seat comes from and is built.
    #[command(flatten)]
    pub(super) places: PlaceArguments,
}

/// Arguments that say where revisions come from and where their seats are built.
#[derive(Debug, Args)]
pub(super) struct PlaceArguments {
    /// Repository of the revisions and the baseline [default: the one of the current directory].
    #[arg(long, value_name = "DIR")]
    repository: Option<PathBuf>,
    /// Where seats are built and kept [default: target/ai-gym under the repository].
    #[arg(long, value_name = "DIR")]
    work_dir: Option<PathBuf>,
}

/// The repository and the work directory of a command.
pub(super) struct Places {
    /// Repository of the revisions and the baseline.
    pub(super) repository: PathBuf,
    /// Where seats are built and kept.
    pub(super) work_dir: PathBuf,
}

/// Loads the milestone file of a command that takes one but does not need it.
///
/// # Errors
///
/// Returns `ExpectationsLoad` for a file that cannot be read or does not fit `scenario`.
pub(super) fn load_milestones(
    milestones: Option<&Path>,
    scenario: &StaticScenario,
) -> Result<Option<Expectations>, GymError> {
    milestones
        .map(|path| load_expectations(path, scenario))
        .transpose()
}

impl PlaceArguments {
    /// Fills in the defaults. A directory without a repository is kept: a run on it has no
    /// baseline.
    pub(super) fn locate(&self) -> Places {
        let asked = self.repository.as_deref().unwrap_or_else(|| Path::new("."));
        let repository = find_repository(asked).unwrap_or_else(|_| asked.to_owned());
        let work_dir = self
            .work_dir
            .clone()
            .unwrap_or_else(|| repository.join("target").join("ai-gym"));
        Places {
            repository,
            work_dir,
        }
    }
}

impl GameArguments {
    /// Checks the seeds, loads the scenario and the milestone file, and describes the games of
    /// `entries` with them.
    ///
    /// # Errors
    ///
    /// Returns `BadArguments`, `ScenarioLoad` or `ExpectationsLoad`.
    pub(super) fn plan(
        &self,
        places: Places,
        entries: Vec<Entry>,
    ) -> Result<(TournamentPlan, PlayableScenario), GymError> {
        let seeds = parse_seed_list(&self.seeds)
            .map_err(|error| GymError::new(GymErrorCode::BadArguments, error.to_string()))?;
        let scenario = load_scenario(&self.scenario)?;
        let expectations = load_milestones(self.milestones.as_deref(), &scenario.scenario)?;
        let plan = TournamentPlan {
            scenario_path: self.scenario.clone(),
            seeds: seeds.into_iter().collect(),
            entries,
            candidate: None,
            options: self.game_options(),
            expectations,
            turn_timeout: Duration::from_secs(self.turn_timeout_seconds),
            record_dir: self.record_dir.clone(),
            repository: places.repository,
            work_dir: places.work_dir,
        };
        Ok((plan, scenario))
    }

    /// Returns the options of every game, without the baseline that the run finds.
    const fn game_options(&self) -> GameOptions {
        GameOptions {
            round_limit: self.round_limit,
            keep_steps: self.keep_steps,
            snapshot_every: self.snapshot_every,
            baseline_commit: None,
            baseline_clean: None,
            land_contact_reach: default_land_contact_reach(),
            support_wing_min_ground_attack: default_support_wing_min_ground_attack(),
        }
    }

    /// Returns how many games are played at once.
    pub(super) fn worker_count(&self) -> NonZeroUsize {
        self.workers
            .or_else(|| available_parallelism().ok())
            .unwrap_or(NonZeroUsize::MIN)
    }
}
