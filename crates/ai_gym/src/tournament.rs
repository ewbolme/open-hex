//! Tournaments: many games between entries and the table that compares them (design §2.2.4).
#![expect(clippy::unimplemented, reason = "stub of the red phase")]

use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sim_core::MajorPowerId;

use crate::entry::Entry;
use crate::error::GymError;
use crate::expectations::Expectations;
use crate::game::GameOptions;
use crate::record::GameOutcome;
use crate::seat::SeatFaultKind;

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

/// Result of a tournament. It is the same for every worker count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TournamentTable {
    /// Identifier of the scenario.
    pub scenario_id: String,
    /// Bundle hash of the scenario in lower-case hex.
    pub scenario_bundle_hash: String,
    /// Baseline commit of the run.
    pub baseline_commit: Option<String>,
    /// Whether that baseline was clean; absent without a baseline commit.
    pub baseline_clean: Option<bool>,
    /// The seeds.
    pub seeds: Vec<u64>,
    /// The contestants in the order of the plan.
    pub entries: Vec<TournamentEntry>,
    /// Every pairing, in the order of the entries.
    pub pairings: Vec<PairingResult>,
    /// Self-play of each entry that had any.
    pub self_play: Vec<SelfPlayResult>,
    /// Every game, by Allied entry, Axis entry and seed.
    pub games: Vec<GameLine>,
    /// Entries that could not be built.
    pub excluded: Vec<ExcludedEntry>,
    /// Forfeited games by entry, fault kind and code.
    pub forfeits: Vec<ForfeitCount>,
    /// Records that could not be written.
    pub unwritten_records: Vec<String>,
}

/// A contestant in the table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TournamentEntry {
    /// Its name.
    pub name: String,
    /// Its source as the command line writes it.
    pub source: String,
    /// Version of its AI, when a seat of it was started.
    pub ai_version: Option<u32>,
    /// Commit of an entry built from a revision.
    pub entry_commit: Option<String>,
}

/// Games between two entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairingResult {
    /// The entry listed first.
    pub first: String,
    /// The entry listed second.
    pub second: String,
    /// Complete games.
    pub games: u32,
    /// Victory points of the first entry's sides minus those of the second's.
    pub pairing_margin: i64,
    /// Games the first entry won.
    pub wins_first: u32,
    /// Games the second entry won.
    pub wins_second: u32,
    /// Games the first entry forfeited.
    pub forfeits_first: u32,
    /// Games the second entry forfeited.
    pub forfeits_second: u32,
    /// The margin of each seed with a complete game.
    pub seed_margins: Vec<SeedMargin>,
    /// Seeds whose margin favours the first entry.
    pub seeds_won_first: u32,
    /// Seeds whose margin favours the second entry.
    pub seeds_won_second: u32,
    /// Lowest seed margin.
    pub seed_margin_min: Option<i64>,
    /// Highest seed margin.
    pub seed_margin_max: Option<i64>,
    /// Games that are not complete.
    pub incomplete: Vec<IncompleteGame>,
    /// Whether every game was complete; otherwise the margin proves nothing.
    pub valid: bool,
}

/// The part of a pairing margin that comes from one seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeedMargin {
    /// The seed.
    pub seed: u64,
    /// First entry minus second entry.
    pub margin: i64,
}

/// Games of an entry against itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelfPlayResult {
    /// The entry.
    pub entry: String,
    /// Version of its AI, when a seat of it was started.
    pub ai_version: Option<u32>,
    /// Complete games.
    pub games: u32,
    /// Complete games the Allies won.
    pub allied_wins: u32,
    /// Complete games the Axis won.
    pub axis_wins: u32,
    /// In how many complete games each milestone was met.
    pub milestones_met: Vec<MilestoneTally>,
    /// How the competence checks went, when the run has thresholds.
    pub competence_checks: Option<CompetenceTally>,
    /// Checks that applied and did not pass.
    pub competence_failures: Vec<CompetenceFailure>,
    /// Games that are not complete.
    pub incomplete: Vec<IncompleteGame>,
}

/// Counts of competence checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompetenceTally {
    /// Checks that applied.
    pub applied: u32,
    /// Checks that applied and passed.
    pub passed: u32,
    /// Checks that did not apply.
    pub not_applicable: u32,
}

/// A game that is not complete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IncompleteGame {
    /// Match seed.
    pub seed: u64,
    /// Entry that played the Allies.
    pub allies: String,
    /// Entry that played the Axis.
    pub axis: String,
    /// How the game ended.
    pub outcome: GameOutcome,
}

/// In how many games a milestone was met.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MilestoneTally {
    /// Identifier of the milestone.
    pub id: String,
    /// Its text.
    pub text: String,
    /// Complete games that met it.
    pub games_met: u32,
}

/// A competence check that applied and did not pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompetenceFailure {
    /// Match seed.
    pub seed: u64,
    /// The power.
    pub major_power_id: MajorPowerId,
    /// Name of the check.
    pub check: String,
    /// The measured value.
    pub value: Option<i64>,
    /// The threshold.
    pub limit: Option<i64>,
}

/// One game in the table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameLine {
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
    /// Milestones met, with a milestone file.
    pub history: Option<HistoryCount>,
}

/// Milestones met out of the total.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryCount {
    /// Milestones met.
    pub met: u32,
    /// Milestones in the file.
    pub total: u32,
}

/// An entry that could not be built.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExcludedEntry {
    /// The entry.
    pub entry: String,
    /// The compiler's first error, or the error that stopped the build before the compiler ran.
    pub reason: String,
}

/// How often an entry forfeited in one way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForfeitCount {
    /// The entry.
    pub entry: String,
    /// Kind of the fault.
    pub kind: SeatFaultKind,
    /// Code of the fault, when it has one.
    pub code: Option<String>,
    /// Games.
    pub games: u32,
}

/// Plays the games of `plan` on `worker_count` threads and returns the table.
///
/// # Errors
///
/// Returns [`GymError`] only for a failure before the first game: `BadArguments` for a candidate
/// that is no entry, `ScenarioLoad`, or `RecordWrite` for a record directory that cannot be made.
pub fn run_tournament(
    plan: &TournamentPlan,
    worker_count: NonZeroUsize,
) -> Result<TournamentTable, GymError> {
    let _ = (plan, worker_count);
    unimplemented!()
}
