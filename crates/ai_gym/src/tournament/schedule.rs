//! Which games a tournament plays (design §2.2.4).

use crate::contestant::Contestant;
use crate::error::{GymError, GymErrorCode};
use crate::run::Seating;
use crate::tournament::TournamentPlan;

/// The games of a tournament and how they belong together.
pub(super) struct Schedule<'run> {
    /// The seeds in ascending order.
    seeds: Vec<u64>,
    /// Pairs of different entries, in the order of the plan.
    pairs: Vec<[&'run Contestant; 2]>,
    /// Entries that play against themselves, in the order of the plan.
    self_players: Vec<&'run Contestant>,
    /// Every game by Allied entry, Axis entry and seed.
    games: Vec<Seating<'run>>,
}

/// Checks that the candidate of `plan` is one of its entries.
///
/// # Errors
///
/// Returns `BadArguments` with the name of the candidate.
pub(super) fn check_candidate(plan: &TournamentPlan) -> Result<(), GymError> {
    let Some(candidate) = &plan.candidate else {
        return Ok(());
    };
    if plan.entries.iter().any(|entry| entry.name == *candidate) {
        return Ok(());
    }
    let names: Vec<&str> = plan
        .entries
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    let message = format!(
        "--candidate: no entry is named `{candidate}`; the entries are {}",
        names.join(", ")
    );
    Err(GymError::new(GymErrorCode::BadArguments, message))
}

impl<'run> Schedule<'run> {
    /// Lists the games of `plan` between `contestants`, its entries that could be built.
    pub(super) fn new(plan: &TournamentPlan, contestants: &'run [Contestant]) -> Self {
        let is_wanted = |contestant: &Contestant| {
            plan.candidate
                .as_ref()
                .is_none_or(|candidate| contestant.name() == candidate)
        };
        let pairs: Vec<[&Contestant; 2]> = (1..)
            .zip(contestants)
            .flat_map(|(next, first)| {
                contestants
                    .iter()
                    .skip(next)
                    .map(move |second| [first, second])
            })
            .filter(|pair| pair.iter().any(|contestant| is_wanted(contestant)))
            .collect();
        let self_players: Vec<&Contestant> = contestants
            .iter()
            .filter(|contestant| is_wanted(contestant))
            .collect();
        let mut seeds = plan.seeds.clone();
        seeds.sort_unstable();
        seeds.dedup();

        let both_seatings = pairs
            .iter()
            .flat_map(|[first, second]| [(*first, *second), (*second, *first)]);
        let mirrored = self_players.iter().map(|player| (*player, *player));
        let mut games: Vec<Seating<'_>> = both_seatings
            .chain(mirrored)
            .flat_map(|(allies, axis)| {
                seeds.iter().map(move |seed| Seating {
                    allies,
                    axis,
                    seed: *seed,
                })
            })
            .collect();
        games.sort_by_key(|game| (game.allies.name(), game.axis.name(), game.seed));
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
    pub(super) fn pairs(&self) -> impl Iterator<Item = [&str; 2]> {
        self.pairs
            .iter()
            .map(|pair| pair.map(|contestant| contestant.name()))
    }

    /// Returns the names of the entries that play against themselves.
    pub(super) fn self_players(&self) -> impl Iterator<Item = &str> {
        self.self_players.iter().map(|player| player.name())
    }

    /// Returns every game by Allied entry, Axis entry and seed.
    pub(super) fn games(&self) -> &[Seating<'run>] {
        &self.games
    }
}
