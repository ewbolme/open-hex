//! The `--seeds` argument: a comma-separated list of seeds and inclusive ranges.
//!
//! The rules are those of the Standard AI's own tool, so one seed list means the same games in
//! both. The gym keeps its own parser because it may use nothing of `standard_ai` beyond the
//! stable entry: the gym is also compiled against older revisions of that crate, whose tool
//! modules are private.

use std::collections::BTreeSet;
use std::num::ParseIntError;
use std::ops::RangeInclusive;

/// Most games that one list may name.
const MAX_GAMES: u128 = 4_096;

/// Why a seed list is refused. Every message names the entry to correct.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(super) enum SeedListError {
    /// An entry is neither a seed nor a range.
    #[error("--seeds: `{entry}` is neither a seed nor a range such as 1939..1946: {reason}")]
    Malformed {
        /// The entry as written.
        entry: String,
        /// What is wrong with the number in it.
        reason: ParseIntError,
    },
    /// The end of a range is below its start.
    #[error("--seeds: the range `{entry}` ends below its start; write the lower seed first")]
    Descending {
        /// The entry as written.
        entry: String,
    },
    /// The entry brings the list over [`MAX_GAMES`].
    #[error("--seeds: `{entry}` brings the list over the limit of {MAX_GAMES} games; shorten it")]
    TooManyGames {
        /// The entry as written.
        entry: String,
    },
    /// The entry names a seed that the list already has.
    #[error("--seeds: `{entry}` repeats the seed {seed}; each seed may be listed once")]
    Duplicate {
        /// The entry as written.
        entry: String,
        /// The repeated seed.
        seed: u64,
    },
}

/// Parses `list` into its seeds in ascending order.
///
/// The games are counted before any range is expanded, so a huge range costs nothing.
///
/// # Errors
///
/// Returns [`SeedListError`] for the first entry at fault.
pub(super) fn parse_seed_list(list: &str) -> Result<BTreeSet<u64>, SeedListError> {
    let mut entries = Vec::new();
    let mut games = 0_u128;
    for entry in list.split(',').map(str::trim) {
        let range = parse_entry(entry)?;
        games = games.saturating_add(games_in(&range));
        if games > MAX_GAMES {
            return Err(SeedListError::TooManyGames {
                entry: entry.to_owned(),
            });
        }
        entries.push((entry, range));
    }

    let mut seeds = BTreeSet::new();
    for (entry, range) in entries {
        for seed in range {
            if !seeds.insert(seed) {
                return Err(SeedListError::Duplicate {
                    entry: entry.to_owned(),
                    seed,
                });
            }
        }
    }
    Ok(seeds)
}

/// Parses one entry; a single seed is a range of one.
fn parse_entry(entry: &str) -> Result<RangeInclusive<u64>, SeedListError> {
    let (first, last) = entry.split_once("..").unwrap_or((entry, entry));
    let parse_seed = |text: &str| {
        text.parse::<u64>()
            .map_err(|reason| SeedListError::Malformed {
                entry: entry.to_owned(),
                reason,
            })
    };
    let (first, last) = (parse_seed(first)?, parse_seed(last)?);
    if last < first {
        return Err(SeedListError::Descending {
            entry: entry.to_owned(),
        });
    }
    Ok(first..=last)
}

/// Counts the seeds of an ascending range in a type that holds even the longest one.
fn games_in(range: &RangeInclusive<u64>) -> u128 {
    u128::from(range.end().saturating_sub(*range.start())).saturating_add(1)
}
