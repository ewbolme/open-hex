//! Tournaments: many games between entries and the table that compares them (design §2.2.4).

mod assembly;
mod merge;
mod pairing;
mod saved_records;
mod schedule;
mod self_play;
mod table;

use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::time::Duration;

use self::assembly::{FinishedGame, TableHeader, ai_version, assemble_table};
pub(crate) use self::merge::merge_records;
pub use self::merge::table_from_records;
pub(crate) use self::saved_records::SavedRecord;
use self::schedule::{Schedule, check_candidate};
pub use self::table::{
    CompetenceFailure, CompetenceTally, ExcludedEntry, ForfeitCount, GameLine, HistoryCount,
    IncompleteGame, MilestoneTally, MissingGame, PairingResult, SeedMargin, SelfPlayResult,
    TournamentEntry, TournamentTable,
};
use crate::contestant::Contestant;
use crate::entry::Entry;
use crate::error::GymError;
use crate::expectations::Expectations;
use crate::game::GameOptions;
use crate::playable_scenario::{PlayableScenario, load_scenario};
use crate::run::{Run, Seating};

/// What to play.
#[derive(Debug, Clone)]
pub struct TournamentPlan {
    /// Scenario directory or archive.
    pub scenario_path: PathBuf,
    /// Match seeds.
    pub seeds: Vec<u64>,
    /// The contestants.
    pub entries: Vec<Entry>,
    /// Name of the one entry whose games are played, when only those are wanted.
    pub candidate: Option<String>,
    /// Options of every game; the run fills in the baseline and the values of `expectations`.
    pub options: GameOptions,
    /// Milestones and thresholds.
    pub expectations: Option<Expectations>,
    /// Time limit of each exchange with a process seat.
    pub turn_timeout: Duration,
    /// Where to write each game's record.
    pub record_dir: Option<PathBuf>,
    /// Repository that revisions and the baseline come from.
    pub repository: PathBuf,
    /// Where seats are built and kept.
    pub work_dir: PathBuf,
}

impl TournamentPlan {
    /// Checks that the candidate is one of the entries.
    fn check_candidate(&self) -> Result<(), GymError> {
        let names: Vec<&str> = self
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        check_candidate(self.candidate.as_deref(), &names)
    }
}

/// Plays the games of `plan` on `worker_count` threads and returns the table.
///
/// # Errors
///
/// Returns [`GymError`] only for a failure before the first game: `BadArguments` for a candidate
/// that is no entry or an unusable or repeated entry name, `ScenarioLoad`, or `RecordWrite` for a
/// record directory that cannot be made.
pub fn run_tournament(
    plan: &TournamentPlan,
    worker_count: NonZeroUsize,
) -> Result<TournamentTable, GymError> {
    plan.check_candidate()?;
    run_on_scenario(plan, load_scenario(&plan.scenario_path)?, worker_count)
}

/// Plays the games of `plan` on `scenario`, which was loaded from its path.
///
/// # Errors
///
/// Returns the errors of [`run_tournament`] but for `ScenarioLoad`.
pub(crate) fn run_on_scenario(
    plan: &TournamentPlan,
    scenario: PlayableScenario,
    worker_count: NonZeroUsize,
) -> Result<TournamentTable, GymError> {
    plan.check_candidate()?;
    let run = Run::prepare(plan, scenario)?;
    let names: Vec<&str> = run.contestants().iter().map(Contestant::name).collect();
    let schedule = Schedule::new(&names, &plan.seeds, plan.candidate.as_deref());
    let games = run.play(
        &seatings(&schedule, run.contestants()),
        worker_count,
        FinishedGame::from_played,
    );
    let header = TableHeader {
        scenario_id: run.scenario().scenario_id.clone(),
        scenario_bundle_hash: run.scenario().scenario.bundle_hash().to_hex(),
        baseline_commit: run.options().baseline_commit.clone(),
        baseline_clean: run.options().baseline_clean,
        entries: run
            .contestants()
            .iter()
            .map(|contestant| table_entry(contestant, &games))
            .collect(),
    };
    let table = assemble_table(header, &schedule, games, plan.expectations.as_ref());
    Ok(TournamentTable {
        excluded: run.into_excluded(),
        ..table
    })
}

/// Finds the contestant of both seats of every game of `schedule`, which is made of the names of
/// `contestants`.
fn seatings<'run>(schedule: &Schedule<'_>, contestants: &'run [Contestant]) -> Vec<Seating<'run>> {
    let find = |name: &str| {
        contestants
            .iter()
            .find(|contestant| contestant.name() == name)
    };
    schedule
        .games()
        .iter()
        .filter_map(|game| {
            Some(Seating {
                allies: find(game.allies)?,
                axis: find(game.axis)?,
                seed: game.seed,
            })
        })
        .collect()
}

/// Describes a contestant in the table.
fn table_entry(contestant: &Contestant, games: &[FinishedGame]) -> TournamentEntry {
    TournamentEntry {
        name: contestant.name().to_owned(),
        source: contestant.source().to_string(),
        ai_version: ai_version(contestant.name(), games),
        entry_commit: contestant.entry_commit().map(str::to_owned),
    }
}
