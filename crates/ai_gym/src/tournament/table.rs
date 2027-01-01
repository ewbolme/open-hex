//! The table of a tournament: its types and what single lines of it tell.

use serde::{Deserialize, Serialize};
use sim_core::{MajorPowerId, PlayableSide};

use crate::competence::CompetenceResult;
use crate::history::HistoryScore;
use crate::record::{GameOutcome, GameRecord};
use crate::seat::SeatFaultKind;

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
    /// The contestants: after a run in the order of its plan, in a table from saved records in the
    /// order of their names.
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
    /// Its source as the command line writes it. In a table from saved records it is the word
    /// `records`, which is no source of the command line.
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
    /// Games that were played and are not complete.
    pub incomplete: Vec<IncompleteGame>,
    /// Games that no record holds. A tournament that was just played has none.
    pub missing: Vec<MissingGame>,
    /// Whether every game was complete and none is missing; otherwise the margin proves nothing.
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
    /// Games that were played and are not complete.
    pub incomplete: Vec<IncompleteGame>,
    /// Games that no record holds. A tournament that was just played has none.
    pub missing: Vec<MissingGame>,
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

/// A game that was played and is not complete.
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

/// A game that the entries and seeds of a table call for and no record holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissingGame {
    /// Match seed.
    pub seed: u64,
    /// Entry that was to play the Allies.
    pub allies: String,
    /// Entry that was to play the Axis.
    pub axis: String,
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

impl TournamentTable {
    /// Tells whether the table holds all that was asked for: every entry played, every game is
    /// there and complete, and every record was written.
    pub(crate) fn is_delivered(&self) -> bool {
        self.excluded.is_empty()
            && self.unwritten_records.is_empty()
            && self.games.iter().all(|game| game.outcome.is_complete())
            && self
                .pairings
                .iter()
                .all(|pairing| pairing.missing.is_empty())
            && self
                .self_play
                .iter()
                .all(|result| result.missing.is_empty())
    }
}

impl CompetenceTally {
    /// Counts `checks` by how they went.
    pub(crate) fn of<'check>(checks: impl Iterator<Item = &'check CompetenceResult>) -> Self {
        let mut tally = Self {
            applied: 0,
            passed: 0,
            not_applicable: 0,
        };
        for check in checks {
            let (applies, passed) = (check.applies, check.applies && check.passed);
            tally.applied = tally.applied.saturating_add(u32::from(applies));
            tally.passed = tally.passed.saturating_add(u32::from(passed));
            tally.not_applicable = tally.not_applicable.saturating_add(u32::from(!applies));
        }
        tally
    }
}

impl GameLine {
    /// Describes the game of `record`, whose milestones gave `history`.
    pub(crate) fn new(record: &GameRecord, history: Option<&HistoryScore>) -> Self {
        Self {
            allies: record.allies_entry.clone(),
            axis: record.axis_entry.clone(),
            seed: record.seed,
            outcome: record.outcome.clone(),
            final_round: record.final_round,
            allies_final_victory_points: record.allies_final_victory_points,
            axis_final_victory_points: record.axis_final_victory_points,
            history: history.map(|history| HistoryCount {
                met: history.met,
                total: history.total,
            }),
        }
    }

    /// Returns the entry that played `side`.
    pub(crate) fn entry_of(&self, side: PlayableSide) -> &str {
        match side {
            PlayableSide::Allies => &self.allies,
            PlayableSide::Axis => &self.axis,
        }
    }

    /// Returns the last Allied victory points minus those of the Axis, when the record has both. A
    /// difference beyond the range of the type stays at its limit.
    pub(crate) fn allied_lead(&self) -> Option<i64> {
        let allies = self.allies_final_victory_points?;
        Some(allies.saturating_sub(self.axis_final_victory_points?))
    }

    /// Returns the side that won, which at the round limit is the side ahead. Nobody wins a game
    /// that is level there or not complete.
    pub(crate) fn winner(&self) -> Option<PlayableSide> {
        match self.outcome {
            GameOutcome::Victory { side } => Some(side),
            GameOutcome::RoundLimitReached => match self.allied_lead()?.signum() {
                1 => Some(PlayableSide::Allies),
                -1 => Some(PlayableSide::Axis),
                _ => None,
            },
            GameOutcome::Forfeit { .. } | GameOutcome::EngineFailure { .. } => None,
        }
    }
}
