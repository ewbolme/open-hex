//! The table of a tournament from saved records, without playing (design §2.2.4, "A table from
//! saved records").

use std::collections::BTreeMap;

use sim_core::StaticScenario;

use super::assembly::{FinishedGame, TableHeader, assemble_table};
use super::saved_records::{
    EntryIdentity, SavedRecord, check_entry_names, check_scenarios, common_baseline,
    distinct_games, entry_identities,
};
use super::schedule::{Schedule, ScheduledGame, check_candidate};
use super::table::{TournamentEntry, TournamentTable};
use crate::competence::check_expected_competence;
use crate::entry::check_name;
use crate::error::GymError;
use crate::expectations::Expectations;
use crate::history::score_history;
use crate::record::{GameRecord, refuse_record};
use crate::wording::game_name;

/// What the table gives as the source of an entry, which a record does not hold.
const RECORDS_SOURCE: &str = "records";

/// Builds the table that [`run_tournament`](crate::run_tournament) gives for the games of
/// `records`, all played on `scenario`, without playing.
///
/// The entries are those that the records name, in the order of their names, and the seeds are
/// those of the records. A game that these call for and no record holds is told as missing, and
/// equal records of one game count once. With a `candidate` only its games are called for; records
/// of other games are checked but are not in the table.
///
/// The `source` of every entry reads `records`, because a record does not hold it, and no entry is
/// listed as excluded.
///
/// # Errors
///
/// Returns `BadArguments`, naming the records at fault by their place in `records` and their game,
/// for a record of another scenario, one with an entry name that the gym does not accept or one
/// played with other values than the thresholds of `expectations` ask for, and for records that do
/// not belong together: different baseline commits, one entry name for different AIs, or two
/// records of one game that differ. A `candidate` that no record names is `BadArguments` too.
pub fn table_from_records(
    scenario: &StaticScenario,
    records: &[GameRecord],
    candidate: Option<&str>,
    expectations: Option<&Expectations>,
) -> Result<TournamentTable, GymError> {
    let labelled: Vec<SavedRecord<'_>> = (1_usize..)
        .zip(records)
        .map(|(number, record)| SavedRecord {
            label: place_label(number, record),
            record,
        })
        .collect();
    merge_records(scenario, &labelled, candidate, expectations)
}

/// Names `record` by its place `number` among the records and its game. The game is left out when
/// an entry name is not accepted, so that no message repeats such a name.
fn place_label(number: usize, record: &GameRecord) -> String {
    let (allies, axis) = (&record.allies_entry, &record.axis_entry);
    if [allies, axis].iter().any(|name| check_name(name).is_err()) {
        return number.to_string();
    }
    format!("{number} ({})", game_name(allies, axis, record.seed))
}

/// Builds the table of [`table_from_records`] from records that carry their own labels.
///
/// # Errors
///
/// Returns the errors of [`table_from_records`], which name the records by their labels.
pub(crate) fn merge_records(
    scenario: &StaticScenario,
    records: &[SavedRecord<'_>],
    candidate: Option<&str>,
    expectations: Option<&Expectations>,
) -> Result<TournamentTable, GymError> {
    let bundle_hash = scenario.bundle_hash().to_hex();
    check_entry_names(records)?;
    check_scenarios(records, &bundle_hash)?;
    let baseline_commit = common_baseline(records)?.map(str::to_owned);
    let identities = entry_identities(records)?;
    let mut judged_games = judge_games(records, expectations)?;

    let names: Vec<&str> = identities.keys().copied().collect();
    check_candidate(candidate, &names)?;
    let seeds: Vec<u64> = records.iter().map(|saved| saved.record.seed).collect();
    let schedule = Schedule::new(&names, &seeds, candidate);
    let games = schedule
        .games()
        .iter()
        .filter_map(|game| judged_games.remove(game))
        .collect();
    let header = TableHeader {
        scenario_id: scenario.meta().scenario_id.clone(),
        scenario_bundle_hash: bundle_hash,
        baseline_clean: baseline_commit.as_ref().map(|_| is_clean(records)),
        baseline_commit,
        entries: table_entries(&identities),
    };
    Ok(assemble_table(header, &schedule, games, expectations))
}

/// Tells whether every record was played on a clean baseline.
fn is_clean(records: &[SavedRecord<'_>]) -> bool {
    records
        .iter()
        .all(|saved| saved.record.baseline_clean == Some(true))
}

/// Judges every game that `records` hold, whether or not the table calls for it.
///
/// # Errors
///
/// Returns the errors of [`distinct_games`] and [`judge`].
fn judge_games<'records>(
    records: &[SavedRecord<'records>],
    expectations: Option<&Expectations>,
) -> Result<BTreeMap<ScheduledGame<'records>, FinishedGame>, GymError> {
    distinct_games(records)?
        .into_iter()
        .map(|(game, saved)| Ok((game, judge(saved, expectations)?)))
        .collect()
}

/// Judges the game of `saved` by `expectations`.
///
/// # Errors
///
/// Returns `BadArguments` for a record that was played with other values than the thresholds ask
/// for: without its checks the tallies of the table would be too small and not say so.
fn judge(
    saved: &SavedRecord<'_>,
    expectations: Option<&Expectations>,
) -> Result<FinishedGame, GymError> {
    let record = saved.record;
    let history = expectations.map(|expectations| score_history(record, expectations));
    let checks = expectations
        .map(|expectations| check_expected_competence(record, expectations))
        .transpose()
        .map_err(|error| refuse_record(&saved.label, &error.message))?
        .flatten();
    Ok(FinishedGame::from_record(record, history, checks))
}

/// Describes the entries with the AIs of `identities`.
fn table_entries(identities: &BTreeMap<&str, Option<EntryIdentity<'_>>>) -> Vec<TournamentEntry> {
    identities
        .iter()
        .map(|(name, identity)| TournamentEntry {
            name: (*name).to_owned(),
            source: RECORDS_SOURCE.to_owned(),
            ai_version: identity.map(|identity| identity.ai_version),
            entry_commit: identity
                .and_then(|identity| identity.entry_commit)
                .map(str::to_owned),
        })
        .collect()
}
