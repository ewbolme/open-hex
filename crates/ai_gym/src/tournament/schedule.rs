//! Which games a tournament calls for (design §2.2.4).

use crate::error::{GymError, GymErrorCode};
use crate::record::GameRecord;

/// The games of a tournament and how they belong together.
pub(super) struct Schedule<'names> {
    /// The seeds in ascending order.
    seeds: Vec<u64>,
    /// Pairs of different entries, in the order of the entries.
    pairs: Vec<[&'names str; 2]>,
    /// Entries that play against themselves, in the order of the entries.
    self_players: Vec<&'names str>,
    /// Every game by Allied entry, Axis entry and seed.
    games: Vec<ScheduledGame<'names>>,
}

/// One game by the names of its entries. Games are ordered by Allied entry, Axis entry and seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ScheduledGame<'names> {
    /// Entry that plays the Allies.
    pub(super) allies: &'names str,
    /// Entry that plays the Axis.
    pub(super) axis: &'names str,
    /// Match seed.
    pub(super) seed: u64,
}

impl<'record> ScheduledGame<'record> {
    /// Names the game of `record`.
    pub(super) fn of(record: &'record GameRecord) -> Self {
        Self {
            allies: &record.allies_entry,
            axis: &record.axis_entry,
            seed: record.seed,
        }
    }
}

/// Checks that the `candidate`, when there is one, is among the entries with `names`.
///
/// # Errors
///
/// Returns `BadArguments` with the name of the candidate.
pub(super) fn check_candidate(candidate: Option<&str>, names: &[&str]) -> Result<(), GymError> {
    match candidate {
        Some(candidate) if !names.contains(&candidate) => {
            let message = format!(
                "--candidate: no entry is named `{candidate}`; the entries are {}",
                names.join(", ")
            );
            Err(GymError::new(GymErrorCode::BadArguments, message))
        }
        _ => Ok(()),
    }
}

impl<'names> Schedule<'names> {
    /// Lists the games between the entries with `names` on `seeds`: all of them, or only those of
    /// the `candidate`.
    pub(super) fn new(names: &[&'names str], seeds: &[u64], candidate: Option<&str>) -> Self {
        let is_wanted = |name: &str| candidate.is_none_or(|candidate| name == candidate);
        let pairs: Vec<[&str; 2]> = (1..)
            .zip(names)
            .flat_map(|(next, first)| names.iter().skip(next).map(move |second| [*first, *second]))
            .filter(|pair| pair.iter().any(|name| is_wanted(name)))
            .collect();
        let self_players: Vec<&str> = names
            .iter()
            .copied()
            .filter(|name| is_wanted(name))
            .collect();
        let mut seeds = seeds.to_vec();
        seeds.sort_unstable();
        seeds.dedup();

        let both_seatings = pairs
            .iter()
            .flat_map(|[first, second]| [(*first, *second), (*second, *first)]);
        let mirrored = self_players.iter().map(|player| (*player, *player));
        let mut games: Vec<ScheduledGame<'_>> = both_seatings
            .chain(mirrored)
            .flat_map(|(allies, axis)| {
                seeds.iter().map(move |seed| ScheduledGame {
                    allies,
                    axis,
                    seed: *seed,
                })
            })
            .collect();
        games.sort_unstable();
        Self {
            seeds,
            pairs,
            self_players,
            games,
        }
    }

    /// Returns the seeds in ascending order.
    pub(super) fn seeds(&self) -> &[u64] {
        &self.seeds
    }

    /// Returns the names of both entries of every pairing.
    pub(super) fn pairs(&self) -> &[[&'names str; 2]] {
        &self.pairs
    }

    /// Returns the names of the entries that play against themselves.
    pub(super) fn self_players(&self) -> &[&'names str] {
        &self.self_players
    }

    /// Returns every game by Allied entry, Axis entry and seed.
    pub(super) fn games(&self) -> &[ScheduledGame<'names>] {
        &self.games
    }
}
