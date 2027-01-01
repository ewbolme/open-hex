//! Which saved records belong to one tournament (design §2.2.4, "A table from saved records").

use std::collections::BTreeMap;
use std::collections::btree_map::Entry as Slot;

use super::schedule::ScheduledGame;
use crate::entry::{check_name, name_rule};
use crate::error::{GymError, GymErrorCode};
use crate::record::{GameRecord, refuse_record};
use crate::seat::SeatDescription;

/// A record with the words that name it in a message.
pub(crate) struct SavedRecord<'records> {
    /// Its file, or its place among the records of the caller.
    pub(crate) label: String,
    /// The record.
    pub(crate) record: &'records GameRecord,
}

/// Which AI an entry name stands for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct EntryIdentity<'records> {
    /// Version of the AI.
    pub(super) ai_version: u32,
    /// Commit of an entry built from a revision.
    pub(super) entry_commit: Option<&'records str>,
}

/// Builds the error of two records that cannot stand in one table because of `problem`.
fn refuse_pair(first: &SavedRecord<'_>, second: &SavedRecord<'_>, problem: &str) -> GymError {
    let message = format!(
        "the records {} and {} do not belong together: {problem}",
        first.label, second.label
    );
    GymError::new(GymErrorCode::BadArguments, message)
}

/// Checks that both entry names of every record fit the pattern of names, since a file can hold any
/// text.
///
/// # Errors
///
/// Returns `BadArguments` with the first record at fault. The message does not repeat the name,
/// which may hold control characters.
pub(super) fn check_entry_names(records: &[SavedRecord<'_>]) -> Result<(), GymError> {
    for saved in records {
        for (side, name) in [
            ("Allied", &saved.record.allies_entry),
            ("Axis", &saved.record.axis_entry),
        ] {
            check_name(name).map_err(|_| {
                let problem = format!(
                    "the name of its {side} entry is not accepted: {}",
                    name_rule()
                );
                refuse_record(&saved.label, &problem)
            })?;
        }
    }
    Ok(())
}

/// Checks that every record is of the scenario with `bundle_hash`.
///
/// # Errors
///
/// Returns `BadArguments` with the first record of another scenario.
pub(super) fn check_scenarios(
    records: &[SavedRecord<'_>],
    bundle_hash: &str,
) -> Result<(), GymError> {
    records.iter().try_for_each(|saved| {
        saved
            .record
            .check_scenario(bundle_hash)
            .map_err(|problem| refuse_record(&saved.label, &problem))
    })
}

/// Returns the baseline commit that all records name. A record without one differs from a record
/// with one.
///
/// # Errors
///
/// Returns `BadArguments` with two records whose baseline commits differ.
pub(super) fn common_baseline<'records>(
    records: &[SavedRecord<'records>],
) -> Result<Option<&'records str>, GymError> {
    let Some(first) = records.first() else {
        return Ok(None);
    };
    let baseline_of = |saved: &SavedRecord<'records>| saved.record.baseline_commit.as_deref();
    let baseline = baseline_of(first);
    match records.iter().find(|saved| baseline_of(saved) != baseline) {
        None => Ok(baseline),
        Some(other) => {
            let problem = format!(
                "the first has the baseline commit {}, the second {}",
                commit_words(baseline),
                commit_words(baseline_of(other))
            );
            Err(refuse_pair(first, other, &problem))
        }
    }
}

/// Returns every entry name in `records` with the AI that its seats described, or with `None` when
/// no seat of it ever started.
///
/// # Errors
///
/// Returns `BadArguments` with two records in which one name stands for different AIs.
pub(super) fn entry_identities<'records>(
    records: &[SavedRecord<'records>],
) -> Result<BTreeMap<&'records str, Option<EntryIdentity<'records>>>, GymError> {
    let mut entries = BTreeMap::<&str, Option<(EntryIdentity<'_>, &SavedRecord<'_>)>>::new();
    for saved in records {
        for (name, seat) in [
            (&saved.record.allies_entry, &saved.record.allies),
            (&saved.record.axis_entry, &saved.record.axis),
        ] {
            let known = entries.entry(name).or_insert(None);
            let Some(identity) = seat.as_ref().map(EntryIdentity::of) else {
                continue;
            };
            let (first_identity, first) = *known.get_or_insert((identity, saved));
            if first_identity != identity {
                let problem = format!(
                    "the entry `{name}` is {} in the first and {} in the second",
                    first_identity.words(),
                    identity.words()
                );
                return Err(refuse_pair(first, saved, &problem));
            }
        }
    }
    Ok(entries
        .into_iter()
        .map(|(name, known)| (name, known.map(|(identity, _)| identity)))
        .collect())
}

/// Returns one record of each game, by Allied entry, Axis entry and seed.
///
/// # Errors
///
/// Returns `BadArguments` with two records of one game that differ.
pub(super) fn distinct_games<'list, 'records>(
    records: &'list [SavedRecord<'records>],
) -> Result<BTreeMap<ScheduledGame<'records>, &'list SavedRecord<'records>>, GymError> {
    let mut games = BTreeMap::new();
    for saved in records {
        match games.entry(ScheduledGame::of(saved.record)) {
            Slot::Vacant(slot) => {
                slot.insert(saved);
            }
            Slot::Occupied(slot) => {
                let first: &SavedRecord<'_> = slot.get();
                if first.record != saved.record {
                    let problem = "they are of the same game and differ";
                    return Err(refuse_pair(first, saved, problem));
                }
            }
        }
    }
    Ok(games)
}

/// Writes a commit for a message.
fn commit_words(commit: Option<&str>) -> &str {
    commit.unwrap_or("unknown")
}

impl<'records> EntryIdentity<'records> {
    /// Reads the identity from what a seat said about itself.
    fn of(seat: &'records SeatDescription) -> Self {
        Self {
            ai_version: seat.ai_version,
            entry_commit: seat.entry_commit.as_deref(),
        }
    }

    /// Writes the identity for a message.
    fn words(self) -> String {
        format!(
            "AI version {} of commit {}",
            self.ai_version,
            commit_words(self.entry_commit)
        )
    }
}
