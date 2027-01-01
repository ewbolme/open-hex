//! The figures of a pairing from its games (design §2.2.4).

use std::collections::BTreeMap;

use super::assembly::{FinishedGame, incomplete_games};
use super::schedule::Schedule;
use super::table::{GameLine, MissingGame, PairingResult, SeedMargin};
use crate::count::count;
use crate::record::GameOutcome;

/// Works out every pairing of `schedule` from its finished `games` and its `missing` ones.
pub(super) fn pairing_results(
    schedule: &Schedule<'_>,
    games: &[FinishedGame],
    missing: &[MissingGame],
) -> Vec<PairingResult> {
    schedule
        .pairs()
        .iter()
        .map(|[first, second]| {
            let is_between_them = |allies: &str, axis: &str| {
                [allies, axis] == [*first, *second] || [allies, axis] == [*second, *first]
            };
            let pairing_games: Vec<&FinishedGame> = games
                .iter()
                .filter(|game| is_between_them(&game.line.allies, &game.line.axis))
                .collect();
            let pairing_missing = missing
                .iter()
                .filter(|game| is_between_them(&game.allies, &game.axis))
                .cloned()
                .collect();
            pairing_result(first, second, &pairing_games, pairing_missing)
        })
        .collect()
}

/// Works out the pairing of `first` and `second` from the finished `games` between them and the
/// `missing` ones.
fn pairing_result(
    first: &str,
    second: &str,
    games: &[&FinishedGame],
    missing: Vec<MissingGame>,
) -> PairingResult {
    let complete: Vec<&GameLine> = games
        .iter()
        .map(|game| &game.line)
        .filter(|line| line.outcome.is_complete())
        .collect();
    let seed_margins = seed_margins(first, &complete);
    let margins = || seed_margins.iter().map(|seed_margin| seed_margin.margin);
    let wins_of = |entry: &str| {
        count(
            complete
                .iter()
                .filter(|line| line.winner().map(|side| line.entry_of(side)) == Some(entry)),
        )
    };
    let incomplete = incomplete_games(games);
    PairingResult {
        first: first.to_owned(),
        second: second.to_owned(),
        games: count(complete.iter()),
        pairing_margin: margins().fold(0, i64::saturating_add),
        wins_first: wins_of(first),
        wins_second: wins_of(second),
        forfeits_first: forfeits_of(first, games),
        forfeits_second: forfeits_of(second, games),
        seeds_won_first: count(margins().filter(|margin| *margin > 0)),
        seeds_won_second: count(margins().filter(|margin| *margin < 0)),
        seed_margin_min: margins().min(),
        seed_margin_max: margins().max(),
        seed_margins,
        valid: incomplete.is_empty() && missing.is_empty(),
        incomplete,
        missing,
    }
}

/// Adds up the lead of `first` over both seatings of each seed with a complete game. Totals from a
/// record file can be any number, so a sum beyond the range of the type stays at its limit.
fn seed_margins(first: &str, complete: &[&GameLine]) -> Vec<SeedMargin> {
    let mut margins = BTreeMap::<u64, i64>::new();
    for line in complete {
        let allied_lead = line.allied_lead().unwrap_or_default();
        let lead_of_first = if line.allies == first {
            allied_lead
        } else {
            allied_lead.saturating_neg()
        };
        let margin = margins.entry(line.seed).or_default();
        *margin = margin.saturating_add(lead_of_first);
    }
    margins
        .into_iter()
        .map(|(seed, margin)| SeedMargin { seed, margin })
        .collect()
}

/// Counts the `games` that `entry` forfeited.
fn forfeits_of(entry: &str, games: &[&FinishedGame]) -> u32 {
    count(games.iter().filter(|game| {
        matches!(
            game.line.outcome,
            GameOutcome::Forfeit { side, .. } if game.line.entry_of(side) == entry
        )
    }))
}
