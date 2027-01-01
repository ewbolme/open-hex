//! The figures of an entry's games against itself (design §2.2.4).

use sim_core::PlayableSide;

use super::assembly::{FinishedGame, ai_version, incomplete_games};
use super::schedule::Schedule;
use super::table::{
    CompetenceFailure, CompetenceTally, MilestoneTally, MissingGame, SelfPlayResult,
};
use crate::competence::CompetenceResult;
use crate::count::count;
use crate::expectations::Expectations;

/// Works out the self-play of every entry of `schedule` that has any from its finished `games` and
/// its `missing` ones.
pub(super) fn self_play_results(
    schedule: &Schedule<'_>,
    games: &[FinishedGame],
    missing: &[MissingGame],
    expectations: Option<&Expectations>,
) -> Vec<SelfPlayResult> {
    schedule
        .self_players()
        .iter()
        .map(|entry| {
            let own_games: Vec<&FinishedGame> = games
                .iter()
                .filter(|game| game.line.allies == *entry && game.line.axis == *entry)
                .collect();
            SelfPlayResult {
                ai_version: ai_version(entry, games),
                missing: missing
                    .iter()
                    .filter(|game| game.allies == *entry && game.axis == *entry)
                    .cloned()
                    .collect(),
                ..self_play_result(entry, &own_games, expectations)
            }
        })
        .collect()
}

/// Works out the self-play of `entry` from its finished `games`, without its AI version and its
/// missing games.
fn self_play_result(
    entry: &str,
    games: &[&FinishedGame],
    expectations: Option<&Expectations>,
) -> SelfPlayResult {
    let complete: Vec<&FinishedGame> = games
        .iter()
        .copied()
        .filter(|game| game.line.outcome.is_complete())
        .collect();
    let wins_of = |side: PlayableSide| {
        count(
            complete
                .iter()
                .filter(|game| game.line.winner() == Some(side)),
        )
    };
    let has_thresholds = expectations.is_some_and(|expectations| expectations.competence.is_some());
    SelfPlayResult {
        entry: entry.to_owned(),
        ai_version: None,
        games: count(complete.iter()),
        allied_wins: wins_of(PlayableSide::Allies),
        axis_wins: wins_of(PlayableSide::Axis),
        milestones_met: tally_milestones(&complete, expectations),
        competence_checks: has_thresholds
            .then(|| CompetenceTally::of(checks_of(&complete).map(|(_, check)| check))),
        competence_failures: failed_checks(&complete),
        incomplete: incomplete_games(games),
        missing: Vec::new(),
    }
}

/// Counts for each milestone the `games` that met it.
fn tally_milestones(
    games: &[&FinishedGame],
    expectations: Option<&Expectations>,
) -> Vec<MilestoneTally> {
    let milestones = expectations.map_or(&[][..], |expectations| &expectations.milestones);
    milestones
        .iter()
        .enumerate()
        .map(|(position, milestone)| MilestoneTally {
            id: milestone.id.clone(),
            text: milestone.text.clone(),
            // A score lists its milestones in the order of the file.
            games_met: count(games.iter().filter(|game| {
                game.history
                    .as_ref()
                    .and_then(|history| history.milestones.get(position))
                    .is_some_and(|result| result.met)
            })),
        })
        .collect()
}

/// Lists the checks of all `games`, each with the seed of its game.
fn checks_of<'games>(
    games: &'games [&FinishedGame],
) -> impl Iterator<Item = (u64, &'games CompetenceResult)> {
    games.iter().flat_map(|game| {
        let checks = game.checks.iter().flatten();
        checks.map(|check| (game.line.seed, check))
    })
}

/// Lists the checks of `games` that applied and did not pass.
fn failed_checks(games: &[&FinishedGame]) -> Vec<CompetenceFailure> {
    checks_of(games)
        .filter(|(_, check)| check.is_failed())
        .map(|(seed, check)| CompetenceFailure {
            seed,
            major_power_id: check.major_power_id.clone(),
            check: check.check.clone(),
            value: check.value,
            limit: check.limit,
        })
        .collect()
}
