//! Tournaments: many games between entries and the table that compares them (design §2.2.4).

mod pairing;
mod schedule;
mod self_play;
mod table;

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::time::Duration;

use self::pairing::pairing_results;
use self::schedule::{Schedule, check_candidate};
use self::self_play::self_play_results;
pub use self::table::{
    CompetenceFailure, CompetenceTally, ExcludedEntry, ForfeitCount, GameLine, HistoryCount,
    IncompleteGame, MilestoneTally, PairingResult, SeedMargin, SelfPlayResult, TournamentEntry,
    TournamentTable,
};
use crate::competence::{CompetenceResult, check_competence};
use crate::contestant::Contestant;
use crate::entry::Entry;
use crate::error::GymError;
use crate::expectations::Expectations;
use crate::game::GameOptions;
use crate::history::HistoryScore;
use crate::playable_scenario::{PlayableScenario, load_scenario};
use crate::record::GameOutcome;
use crate::run::{PlayedGame, Run};
use crate::seat::{SeatDescription, SeatFaultKind};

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

/// Plays the games of `plan` on `worker_count` threads and returns the table.
///
/// # Errors
///
/// Returns [`GymError`] only for a failure before the first game: `BadArguments` for a candidate
/// that is no entry or an unusable or repeated entry name, `ScenarioLoad`, or `RecordWrite` for a record directory that cannot be made.
pub fn run_tournament(
    plan: &TournamentPlan,
    worker_count: NonZeroUsize,
) -> Result<TournamentTable, GymError> {
    check_candidate(plan)?;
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
    check_candidate(plan)?;
    let run = Run::prepare(plan, scenario)?;
    let schedule = Schedule::new(plan, run.contestants());
    let games = run.play(schedule.games(), worker_count, |game| {
        FinishedGame::new(game, plan.expectations.as_ref())
    });
    Ok(TournamentTable {
        scenario_id: run.scenario().scenario_id.clone(),
        scenario_bundle_hash: run.scenario().scenario.bundle_hash().to_hex(),
        baseline_commit: run.options().baseline_commit.clone(),
        baseline_clean: run.options().baseline_clean,
        seeds: schedule.seeds().to_vec(),
        entries: run
            .contestants()
            .iter()
            .map(|contestant| table_entry(contestant, &games))
            .collect(),
        pairings: pairing_results(&schedule, &games),
        self_play: self_play_results(&schedule, &games, plan.expectations.as_ref()),
        forfeits: count_forfeits(&games),
        unwritten_records: games
            .iter()
            .filter_map(|game| game.unwritten_record.clone())
            .collect(),
        excluded: run.into_excluded(),
        games: games.into_iter().map(|game| game.line).collect(),
    })
}

/// What the table needs of a game; the record itself is not kept, since it can be large.
struct FinishedGame {
    /// Its line in the table.
    line: GameLine,
    /// AI versions of the Allied and the Axis seat, where they started.
    ai_versions: [Option<u32>; 2],
    /// Its milestones, when the run has some.
    history: Option<HistoryScore>,
    /// Its competence checks, when the run has thresholds.
    checks: Option<Vec<CompetenceResult>>,
    /// Name of its record file with the reason why it could not be written.
    unwritten_record: Option<String>,
}

impl FinishedGame {
    /// Takes from `game` what the table needs.
    fn new(game: PlayedGame, expectations: Option<&Expectations>) -> Self {
        let PlayedGame {
            record,
            history,
            unwritten_record,
        } = game;
        let thresholds = expectations.and_then(|expectations| expectations.competence.as_ref());
        let version = |seat: &Option<SeatDescription>| {
            seat.as_ref().map(|description| description.ai_version)
        };
        Self {
            line: GameLine::new(&record, history.as_ref()),
            ai_versions: [version(&record.allies), version(&record.axis)],
            // The run played with the values of these thresholds, so the checks are never refused.
            checks: thresholds
                .map(|thresholds| check_competence(&record, thresholds).unwrap_or_default()),
            history,
            unwritten_record,
        }
    }

    /// Returns the AI version that a seat of `entry` reported in this game.
    fn ai_version_of(&self, entry: &str) -> Option<u32> {
        [&self.line.allies, &self.line.axis]
            .into_iter()
            .zip(self.ai_versions)
            .find_map(|(name, version)| version.filter(|_| name == entry))
    }
}

/// Returns the AI version of `entry`, when a seat of it was started in any of `games`.
fn ai_version(entry: &str, games: &[FinishedGame]) -> Option<u32> {
    games.iter().find_map(|game| game.ai_version_of(entry))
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

/// Counts the forfeited games by entry, fault kind and code.
fn count_forfeits(games: &[FinishedGame]) -> Vec<ForfeitCount> {
    let mut counts = BTreeMap::<(String, SeatFaultKind, Option<String>), u32>::new();
    for game in games {
        if let GameOutcome::Forfeit { side, fault } = &game.line.outcome {
            let entry = game.line.entry_of(*side).to_owned();
            *counts
                .entry((entry, fault.kind, fault.code.clone()))
                .or_default() += 1;
        }
    }
    counts
        .into_iter()
        .map(|((entry, kind, code), games)| ForfeitCount {
            entry,
            kind,
            code,
            games,
        })
        .collect()
}

/// Lists those of `games` that are not complete.
fn incomplete_games(games: &[&FinishedGame]) -> Vec<IncompleteGame> {
    games
        .iter()
        .map(|game| &game.line)
        .filter(|line| !line.outcome.is_complete())
        .map(|line| IncompleteGame {
            seed: line.seed,
            allies: line.allies.clone(),
            axis: line.axis.clone(),
            outcome: line.outcome.clone(),
        })
        .collect()
}

/// Counts the items of an iterator as the table does.
fn count(items: impl Iterator) -> u32 {
    u32::try_from(items.count()).unwrap_or(u32::MAX)
}
