//! The table of a tournament from saved records: what it shares with the table of the run, missing
//! and repeated games, and records that do not belong together (goal G-6, design §2.2.4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

#[cfg(unix)]
use std::{fs, path::Path};

use ai_gym::{
    Expectations, GameOutcome, GameRecord, GymError, GymErrorCode, MissingGame, SeatFaultKind,
    TournamentEntry, TournamentTable, table_from_records,
};
#[cfg(unix)]
use ai_gym::{TournamentPlan, load_record};
use common::games::fault;
use common::records::{tournament_record, tournament_records, tournament_records_without};
use common::scenario::{small_war, static_scenario};
use common::scratch::ScratchDirectory;
#[cfg(unix)]
use common::seat_programs::write_idle_seat_that_quits_as_axis;
use common::tournaments::{plan, standard, with_border_milestones};
#[cfg(unix)]
use common::tournaments::{program, run};
use sim_core::PlayableSide;

/// Merges `records` of the small war.
fn merge(
    records: &[GameRecord],
    candidate: Option<&str>,
    expectations: Option<&Expectations>,
) -> Result<TournamentTable, GymError> {
    table_from_records(
        &static_scenario(small_war()),
        records,
        candidate,
        expectations,
    )
}

/// Merges `records` that belong together, without milestones.
fn merged(records: &[GameRecord], candidate: Option<&str>) -> TournamentTable {
    merge(records, candidate, None).expect("the records belong together")
}

/// Reads every record in `record_dir`, in no particular order.
#[cfg(unix)]
fn read_records(record_dir: &Path) -> Vec<GameRecord> {
    fs::read_dir(record_dir)
        .expect("the record directory was made")
        .map(|file| file.expect("a readable directory").path())
        .map(|path| load_record(&path).expect("the record was written"))
        .collect()
}

/// Plans two entries, one of which forfeits as the Axis on the seed 1939, with milestones and
/// thresholds.
#[cfg(unix)]
fn plan_with_forfeits(directory: &ScratchDirectory) -> TournamentPlan {
    let quitting_seat = write_idle_seat_that_quits_as_axis(directory, &[1939]);
    let entries = vec![standard("anvil"), program("quitter", quitting_seat)];
    let mut plan = plan(directory, &small_war(), entries);
    with_border_milestones(&mut plan, directory);
    plan
}

/// Plays `plan` on `seeds` and returns its table with the records that it wrote below `directory`.
#[cfg(unix)]
fn run_with_records(
    directory: &ScratchDirectory,
    plan: &TournamentPlan,
    seeds: &[u64],
) -> (TournamentTable, Vec<GameRecord>) {
    let record_dir = directory.path().join(format!("records-{seeds:?}"));
    let plan = TournamentPlan {
        seeds: seeds.to_vec(),
        record_dir: Some(record_dir.clone()),
        ..plan.clone()
    };
    (run(&plan, 4), read_records(&record_dir))
}

/// Gives every entry of `table` the source that a merged table names.
#[cfg(unix)]
fn with_records_as_source(mut table: TournamentTable) -> TournamentTable {
    for entry in &mut table.entries {
        entry.source = "records".to_owned();
    }
    table
}

/// The records of a run give its table again, with its pairings, self-play, milestones, checks and
/// forfeits; only the sources of the entries differ.
#[cfg(unix)]
#[test]
fn records_of_a_run_give_its_table() {
    let directory = ScratchDirectory::new();
    let plan = plan_with_forfeits(&directory);
    let (table, records) = run_with_records(&directory, &plan, &[1939, 1940]);
    assert!(!table.forfeits.is_empty(), "fixture: a run with forfeits");
    let merged = merge(&records, None, plan.expectations.as_ref());
    assert_eq!(merged, Ok(with_records_as_source(table)));
}

/// The records of two runs on a seed each give the table of one run on both seeds.
#[cfg(unix)]
#[test]
fn records_of_two_runs_give_the_table_of_one_run() {
    let directory = ScratchDirectory::new();
    let plan = plan_with_forfeits(&directory);
    let (table, _) = run_with_records(&directory, &plan, &[1939, 1940]);
    let (_, first_records) = run_with_records(&directory, &plan, &[1940]);
    let (_, second_records) = run_with_records(&directory, &plan, &[1939]);
    let records = [first_records, second_records].concat();
    let merged = merge(&records, None, plan.expectations.as_ref());
    assert_eq!(merged, Ok(with_records_as_source(table)));
}

/// A game between two entries that no record holds is listed under their pairing, which is then not
/// valid, and counts as no game.
#[test]
fn missing_game_makes_its_pairing_not_valid() {
    let records = tournament_records_without(&["anvil", "bugle"], 1939, ["bugle", "anvil"]);
    let table = merged(&records, None);
    let pairing = &table.pairings[0];
    let missing = MissingGame {
        seed: 1939,
        allies: "bugle".to_owned(),
        axis: "anvil".to_owned(),
    };
    assert_eq!(pairing.missing, [missing]);
    assert_eq!((pairing.games, pairing.valid), (1, false));
}

/// A game of an entry against itself that no record holds is listed under its self-play.
#[test]
fn missing_game_is_listed_under_its_self_play() {
    let mut records = tournament_records(&["anvil"], 1939);
    records.extend(tournament_records(&["bugle"], 1940));
    let table = merged(&records, None);
    let missing_seeds: Vec<Vec<u64>> = table
        .self_play
        .iter()
        .map(|result| result.missing.iter().map(|game| game.seed).collect())
        .collect();
    assert_eq!(missing_seeds, [[1940], [1939]]);
}

/// With a candidate the games between the other entries are not called for, so none is missing.
#[test]
fn candidate_calls_only_for_its_own_games() {
    let mut records = tournament_records(&["anvil", "bugle", "cello"], 1939);
    records.retain(|record| [&record.allies_entry, &record.axis_entry].contains(&&"bugle".into()));
    let table = merged(&records, Some("bugle"));
    assert_eq!((table.entries.len(), table.games.len()), (3, 5));
    assert_eq!((table.pairings.len(), table.self_play.len()), (2, 1));
    assert!(table.pairings.iter().all(|pairing| pairing.valid));
    assert!(table.self_play[0].missing.is_empty());
}

/// Records of games that a candidate does not call for are not in its table.
#[test]
fn candidate_leaves_out_the_games_of_others() {
    let records = tournament_records(&["anvil", "bugle", "cello"], 1939);
    let table = merged(&records, Some("bugle"));
    assert_eq!(table.games.len(), 5);
}

/// A record of a game between other entries than the candidate is refused too when it was played
/// with another value than the thresholds ask for.
#[test]
fn candidate_does_not_exempt_the_games_of_others_from_the_thresholds() {
    let directory = ScratchDirectory::new();
    let mut plan = plan(&directory, &small_war(), vec![standard("anvil")]);
    with_border_milestones(&mut plan, &directory);
    let mut records = tournament_records(&["anvil", "bugle", "cello"], 1939);
    let record_of_others = records
        .iter_mut()
        .find(|record| [&*record.allies_entry, &*record.axis_entry] == ["anvil", "cello"])
        .expect("fixture: a game without the candidate");
    record_of_others.land_contact_reach = 7;
    let error = merge(&records, Some("bugle"), plan.expectations.as_ref())
        .expect_err("the record does not fit the thresholds");
    assert_eq!(error.code, GymErrorCode::BadArguments);
    let game = "anvil (allies) against cello (axis), seed 1939";
    assert!(error.message.contains(game), "{}", error.message);
}

/// Describes an entry as a merged table does.
fn merged_entry(
    name: &str,
    ai_version: Option<u32>,
    entry_commit: Option<&str>,
) -> TournamentEntry {
    TournamentEntry {
        name: name.to_owned(),
        source: "records".to_owned(),
        ai_version,
        entry_commit: entry_commit.map(str::to_owned),
    }
}

/// The table names the baseline commit of the records and the commit that each entry's seats gave.
#[test]
fn commits_of_the_records_are_in_the_table() {
    let mut records = tournament_records(&["anvil", "bugle"], 1939);
    for record in &mut records {
        record.baseline_commit = Some("3f9a2c1d".to_owned());
        for seat in [&mut record.allies, &mut record.axis].into_iter().flatten() {
            let is_anvil = seat.entry_name == "anvil";
            seat.entry_commit = Some(if is_anvil { "8b1d40e7" } else { "c25e9a10" }.to_owned());
        }
    }
    let table = merged(&records, None);
    assert_eq!(table.baseline_commit.as_deref(), Some("3f9a2c1d"));
    let expected_entries = [
        merged_entry("anvil", Some(1), Some("8b1d40e7")),
        merged_entry("bugle", Some(1), Some("c25e9a10")),
    ];
    assert_eq!(table.entries, expected_entries);
}

/// An entry none of whose seats ever started has no AI version and no commit in the table.
#[test]
fn entry_that_never_started_has_no_version_and_no_commit() {
    let mut records = tournament_records(&["anvil", "bugle"], 1939);
    for record in &mut records {
        for (entry, seat, side) in [
            (
                &record.allies_entry,
                &mut record.allies,
                PlayableSide::Allies,
            ),
            (&record.axis_entry, &mut record.axis, PlayableSide::Axis),
        ] {
            if entry == "bugle" {
                *seat = None;
                let fault = fault(SeatFaultKind::Start);
                record.outcome = GameOutcome::Forfeit { side, fault };
            }
        }
    }
    let expected_entries = [
        merged_entry("anvil", Some(1), None),
        merged_entry("bugle", None, None),
    ];
    assert_eq!(merged(&records, None).entries, expected_entries);
}

/// Equal records of one game count once.
#[test]
fn equal_records_of_a_game_count_once() {
    let records = tournament_records(&["anvil", "bugle"], 1939);
    let repeated = [records.clone(), records.clone()].concat();
    assert_eq!(merged(&repeated, None), merged(&records, None));
}

/// The baseline is clean only when every record says so.
#[test]
fn baseline_is_clean_only_when_it_is_in_every_record() {
    for (last_is_clean, expected) in [(true, Some(true)), (false, Some(false))] {
        let mut records = tournament_records(&["anvil", "bugle"], 1939);
        for record in &mut records {
            record.baseline_commit = Some("3f9a2c1d".to_owned());
            record.baseline_clean = Some(true);
        }
        records[3].baseline_clean = Some(last_is_clean);
        assert_eq!(merged(&records, None).baseline_clean, expected);
    }
}

/// Records that do not belong together or hold an unusable name are refused. The message names
/// those at fault and repeats no control character from a record.
#[test]
fn records_that_do_not_belong_together_are_refused() {
    type Change = fn(&mut GameRecord);
    let first_game = "anvil (allies) against bugle (axis), seed 1939";
    let second_game = "bugle (allies) against anvil (axis), seed 1939";
    let cases: [(&str, Change, &[&str]); 6] = [
        (
            "an entry name with a control character",
            |record| record.axis_entry = "an\u{1b}[31mvil".to_owned(),
            &["record 2:", "Axis entry"],
        ),
        (
            "another scenario",
            |record| record.scenario_bundle_hash = "ab".repeat(32),
            &[second_game],
        ),
        (
            "another baseline commit",
            |record| record.baseline_commit = Some("3f9a2c1d".to_owned()),
            &[first_game, second_game],
        ),
        (
            "another entry commit",
            |record| {
                let seat = record.axis.as_mut().expect("fixture: a started seat");
                seat.entry_commit = Some("8b1d40e7".to_owned());
            },
            &[first_game, second_game],
        ),
        (
            "another AI version",
            |record| {
                let seat = record.axis.as_mut().expect("fixture: a started seat");
                seat.ai_version = 2;
            },
            &[first_game, second_game],
        ),
        (
            "another result of the same game",
            |record| {
                *record = tournament_record("anvil", "bugle", 1939);
                record.final_round = 2;
            },
            &["1 (anvil", "2 (anvil"],
        ),
    ];
    for (case, change, names) in cases {
        let mut second = tournament_record("bugle", "anvil", 1939);
        change(&mut second);
        let records = [tournament_record("anvil", "bugle", 1939), second];
        let error = merge(&records, None, None).expect_err(case);
        assert_eq!(error.code, GymErrorCode::BadArguments, "{case}");
        for name in names {
            assert!(error.message.contains(name), "{case}: {}", error.message);
        }
        assert!(!error.message.contains('\u{1b}'), "{case}");
    }
}
