//! The table of a tournament from its finished games, whether they were just played or come from
//! saved records (design §2.2.4).

use std::collections::{BTreeMap, BTreeSet};

use super::pairing::pairing_results;
use super::schedule::{Schedule, ScheduledGame};
use super::self_play::self_play_results;
use super::table::{
    ForfeitCount, GameLine, IncompleteGame, MissingGame, TournamentEntry, TournamentTable,
};
use crate::competence::CompetenceResult;
use crate::expectations::Expectations;
use crate::history::HistoryScore;
use crate::record::{GameOutcome, GameRecord};
use crate::run::PlayedGame;
use crate::seat::{SeatDescription, SeatFaultKind};

/// What the table tells about the run as a whole.
pub(super) struct TableHeader {
    /// Identifier of the scenario.
    pub(super) scenario_id: String,
    /// Bundle hash of the scenario in lower-case hex.
    pub(super) scenario_bundle_hash: String,
    /// Baseline commit of every game.
    pub(super) baseline_commit: Option<String>,
    /// Whether that baseline was clean; absent without a baseline commit.
    pub(super) baseline_clean: Option<bool>,
    /// The entries that the schedule is about, in its order.
    pub(super) entries: Vec<TournamentEntry>,
}

/// What the table needs of a game; the record itself is not kept, since it can be large.
pub(super) struct FinishedGame {
    /// Its line in the table.
    pub(super) line: GameLine,
    /// AI versions of the Allied and the Axis seat, where they started.
    ai_versions: [Option<u32>; 2],
    /// Its milestones, when the run has some.
    pub(super) history: Option<HistoryScore>,
    /// Its competence checks, when the run has thresholds.
    pub(super) checks: Option<Vec<CompetenceResult>>,
    /// Name of its record file with the reason why it could not be written.
    unwritten_record: Option<String>,
}

impl FinishedGame {
    /// Takes from a game that was just played what the table needs.
    pub(super) fn from_played(game: PlayedGame) -> Self {
        Self {
            unwritten_record: game.unwritten_record,
            ..Self::from_record(&game.record, game.history, game.checks)
        }
    }

    /// Takes from `record` what the table needs. Its milestones gave `history` and its competence
    /// checks `checks`.
    pub(super) fn from_record(
        record: &GameRecord,
        history: Option<HistoryScore>,
        checks: Option<Vec<CompetenceResult>>,
    ) -> Self {
        let version = |seat: &Option<SeatDescription>| {
            seat.as_ref().map(|description| description.ai_version)
        };
        Self {
            line: GameLine::new(record, history.as_ref()),
            ai_versions: [version(&record.allies), version(&record.axis)],
            history,
            checks,
            unwritten_record: None,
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

/// Builds the table of `games`, which stand in the order of `schedule` and are all called for by
/// it. Its games that are not among them are told as missing. No entry is listed as excluded.
pub(super) fn assemble_table(
    header: TableHeader,
    schedule: &Schedule<'_>,
    games: Vec<FinishedGame>,
    expectations: Option<&Expectations>,
) -> TournamentTable {
    let missing = missing_games(schedule, &games);
    TournamentTable {
        scenario_id: header.scenario_id,
        scenario_bundle_hash: header.scenario_bundle_hash,
        baseline_commit: header.baseline_commit,
        baseline_clean: header.baseline_clean,
        seeds: schedule.seeds().to_vec(),
        entries: header.entries,
        pairings: pairing_results(schedule, &games, &missing),
        self_play: self_play_results(schedule, &games, &missing, expectations),
        excluded: Vec::new(),
        forfeits: count_forfeits(&games),
        unwritten_records: games
            .iter()
            .filter_map(|game| game.unwritten_record.clone())
            .collect(),
        games: games.into_iter().map(|game| game.line).collect(),
    }
}

/// Lists the games of `schedule` that are not among `games`, in its order.
fn missing_games(schedule: &Schedule<'_>, games: &[FinishedGame]) -> Vec<MissingGame> {
    let finished: BTreeSet<ScheduledGame<'_>> = games
        .iter()
        .map(|game| ScheduledGame {
            allies: &game.line.allies,
            axis: &game.line.axis,
            seed: game.line.seed,
        })
        .collect();
    schedule
        .games()
        .iter()
        .filter(|game| !finished.contains(game))
        .map(|game| MissingGame {
            seed: game.seed,
            allies: game.allies.to_owned(),
            axis: game.axis.to_owned(),
        })
        .collect()
}

/// Returns the AI version of `entry`, when a seat of it was started in any of `games`.
pub(super) fn ai_version(entry: &str, games: &[FinishedGame]) -> Option<u32> {
    games.iter().find_map(|game| game.ai_version_of(entry))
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
pub(super) fn incomplete_games(games: &[&FinishedGame]) -> Vec<IncompleteGame> {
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
