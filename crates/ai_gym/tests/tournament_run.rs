//! What a tournament settles around its games: the record files, the baseline of the run and the
//! entries it leaves out (design §2.2.4; G-6, INV-5, INV-9).

#![cfg(all(unix, not(target_arch = "wasm32")))]

mod common;

use std::fs;
use std::path::PathBuf;

use ai_gym::{
    GameOutcome, GameRecord, GymErrorCode, SeatFaultKind, TournamentPlan, TournamentTable,
    build_seat, load_expectations, load_record, resolve_baseline, run_tournament,
};
use common::milestones::BORDER_MILESTONES;
use common::scenario::{small_war, static_scenario};
use common::scratch::ScratchDirectory;
use common::scratch_repository::{RULES_SOURCE, ScratchRepository, rules_source};
use common::seat_programs::write_program;
use common::tournaments::{plan, program, revision, run, standard};

/// Plans one game of the AI of this build against itself, with its record in `records`.
fn plan_with_records(directory: &ScratchDirectory) -> TournamentPlan {
    let mut plan = plan(directory, &small_war(), vec![standard("anvil")]);
    plan.seeds = vec![1939];
    plan.record_dir = Some(directory.path().join("records"));
    plan
}

/// Reads the record that [`plan_with_records`] leaves.
fn written_record(directory: &ScratchDirectory) -> GameRecord {
    let path = directory.path().join("records/anvil+anvil+1939.json");
    load_record(&path).expect("the record was written")
}

/// Every game leaves its record under the names of its entries and its seed.
#[test]
fn records_are_named_after_entries_and_seed() {
    let directory = ScratchDirectory::new();
    let mut plan = plan_with_records(&directory);
    plan.seeds = vec![1939, 1940];
    let table = run(&plan, 2);
    let mut names: Vec<_> = fs::read_dir(directory.path().join("records"))
        .expect("the record directory was made")
        .map(|entry| entry.expect("a readable directory").file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["anvil+anvil+1939.json", "anvil+anvil+1940.json"]);
    assert_eq!(written_record(&directory).outcome, table.games[0].outcome);
    assert!(table.unwritten_records.is_empty());
}

/// A record replaces the one of an earlier run.
#[test]
fn record_replaces_an_older_file() {
    let directory = ScratchDirectory::new();
    directory.write("records/anvil+anvil+1939.json", "an older record");
    run(&plan_with_records(&directory), 1);
    assert_eq!(written_record(&directory).seed, 1939);
}

/// A record that cannot be written is listed, and the run goes on.
#[test]
fn unwritten_record_is_listed() {
    let directory = ScratchDirectory::new();
    // A directory that holds something stands where the record belongs.
    directory.write("records/anvil+anvil+1939.json/occupied", "");
    let mut plan = plan_with_records(&directory);
    plan.seeds = vec![1939, 1940];
    let table = run(&plan, 2);
    assert_eq!(table.games.len(), 2);
    let [unwritten] = table.unwritten_records.as_slice() else {
        panic!("one record is unwritten: {:?}", table.unwritten_records);
    };
    assert!(unwritten.contains("anvil+anvil+1939"), "{unwritten}");
}

/// A record directory that cannot be made stops the run before any game.
#[test]
fn record_directory_that_cannot_be_made_is_an_error() {
    let directory = ScratchDirectory::new();
    let file = directory.write("file", "");
    let mut plan = plan_with_records(&directory);
    plan.record_dir = Some(file.join("records"));
    let error = run_tournament(&plan, std::num::NonZeroUsize::MIN).expect_err("no directory");
    assert_eq!(error.code, GymErrorCode::RecordWrite);
}

/// The games use the reach and the wing value of the milestone file.
#[test]
fn games_use_the_values_of_the_milestone_file() {
    let directory = ScratchDirectory::new();
    let text =
        format!("{BORDER_MILESTONES}land_contact_reach = 3\nsupport_wing_min_ground_attack = 5\n");
    let path = directory.write("milestones.toml", &text);
    let mut plan = plan_with_records(&directory);
    let expectations = load_expectations(&path, &static_scenario(small_war()));
    plan.expectations = Some(expectations.expect("fixture: a sound file"));
    run(&plan, 1);
    let record = written_record(&directory);
    assert_eq!(record.land_contact_reach, 3);
    assert_eq!(record.support_wing_min_ground_attack, 5);
}

/// Returns the entry and the reason of the only entry that `table` left out.
fn only_exclusion(table: &TournamentTable) -> (&str, &str) {
    let [excluded] = table.excluded.as_slice() else {
        panic!("one entry is left out: {:?}", table.excluded);
    };
    (&excluded.entry, &excluded.reason)
}

/// Without a repository the run has no baseline; a revision is left out and the others play.
#[test]
fn run_without_a_repository_leaves_revisions_out() {
    let directory = ScratchDirectory::new();
    let mut plan = plan_with_records(&directory);
    plan.entries.push(revision("branch", "main"));
    let table = run(&plan, 1);
    assert_eq!((table.baseline_commit, table.baseline_clean), (None, None));
    assert_eq!(table.excluded.len(), 1);
    assert_eq!(table.excluded[0].entry, "branch");
    assert!(!table.excluded[0].reason.is_empty());
    assert_eq!(table.games.len(), 1);
}

/// A repository with uncommitted changes keeps its commit as the baseline of the run and leaves
/// every revision out.
#[test]
fn run_on_uncommitted_changes_keeps_its_commit_and_leaves_revisions_out() {
    let repository = ScratchRepository::new();
    let commit = repository.git(&["rev-parse", "HEAD"]).trim().to_owned();
    repository.write(RULES_SOURCE, &rules_source(9));
    let directory = ScratchDirectory::new();
    let mut plan = plan_with_records(&directory);
    plan.entries.push(revision("branch", "main"));
    plan.repository = repository.path().to_owned();
    let table = run(&plan, 1);
    assert_eq!(table.baseline_commit.as_ref(), Some(&commit));
    assert_eq!(table.baseline_clean, Some(false));
    assert_eq!(only_exclusion(&table).0, "branch");
    let record = written_record(&directory);
    assert_eq!(record.baseline_commit, Some(commit));
    assert_eq!(record.baseline_clean, Some(false));
}

/// A revision that does not build is left out with the error of the compiler, and a sound one is
/// built and listed with its version and commit.
#[test]
fn revisions_are_built_or_left_out_with_the_compiler_error() {
    let repository = ScratchRepository::new();
    repository.git(&["switch", "--quiet", "--create", "broken"]);
    repository.write(
        common::scratch_repository::AI_SOURCE,
        "pub const SOMETHING_ELSE: u32 = 1;\n",
    );
    repository.commit("no version");
    repository.git(&["switch", "--quiet", "--create", "sound", "main"]);
    let sound_commit = repository.commit_ai_version(2);
    repository.git(&["switch", "--quiet", "main"]);
    let directory = ScratchDirectory::new();
    let mut plan = plan_with_records(&directory);
    plan.entries = vec![revision("bad", "broken"), revision("good", "sound")];
    plan.repository = repository.path().to_owned();
    let table = run(&plan, 1);
    let (entry, reason) = only_exclusion(&table);
    assert_eq!(entry, "bad");
    assert!(reason.contains("AI_VERSION"), "{reason}");
    let good = table.entries.iter().find(|entry| entry.name == "good");
    let good = good.expect("the built entry is listed");
    assert_eq!(good.ai_version, Some(2));
    assert_eq!(good.entry_commit.as_ref(), Some(&sound_commit));
    assert!(table.games.iter().all(|game| game.allies == "good"));
}

/// A candidate that cannot be built leaves no game to play.
#[test]
fn candidate_that_cannot_be_built_leaves_no_game() {
    let directory = ScratchDirectory::new();
    let mut plan = plan_with_records(&directory);
    plan.entries.push(revision("branch", "main"));
    plan.candidate = Some("branch".to_owned());
    let table = run(&plan, 1);
    assert!(table.games.is_empty());
    assert_eq!(table.excluded.len(), 1);
}

/// Puts the program of this build into `directory` with the identity file of a seat that was built
/// on the checked-out commit of `repository`.
fn seat_with_identity(directory: &ScratchDirectory, repository: &ScratchRepository) -> PathBuf {
    let script = format!("exec '{}' \"$@\"", env!("CARGO_BIN_EXE_ai-gym"));
    let seat_program = write_program(directory, "seat", &script);
    let baseline = resolve_baseline(repository.path()).expect("the repository has a commit");
    let work_dir = directory.path().join("identity-work");
    let built =
        build_seat(repository.path(), &work_dir, &baseline, "HEAD").expect("the revision builds");
    fs::copy(
        built.identity_file,
        directory.path().join("seat.identity.json"),
    )
    .expect("fixture: the identity file is copied");
    seat_program
}

/// A program with an identity file beside it plays when its baseline is that of the run, and is
/// listed with its commit.
#[test]
fn program_with_the_identity_of_this_baseline_plays() {
    let repository = ScratchRepository::new();
    let directory = ScratchDirectory::new();
    let seat_program = seat_with_identity(&directory, &repository);
    let commit = repository.git(&["rev-parse", "HEAD"]).trim().to_owned();
    let mut plan = plan_with_records(&directory);
    plan.entries = vec![program("seat", seat_program)];
    plan.repository = repository.path().to_owned();
    let table = run(&plan, 1);
    assert!(matches!(
        table.games[0].outcome,
        GameOutcome::Victory { .. }
    ));
    assert_eq!(table.entries[0].entry_commit, Some(commit));
}

/// A program whose identity file names another baseline is refused before the first turn, and the
/// message names both commits.
#[test]
fn program_with_the_identity_of_another_baseline_is_refused() {
    let repository = ScratchRepository::new();
    let directory = ScratchDirectory::new();
    let seat_program = seat_with_identity(&directory, &repository);
    let old_commit = repository.git(&["rev-parse", "HEAD"]).trim().to_owned();
    repository.write("README.md", "Changed.\n");
    let new_commit = repository.commit("another baseline");
    let mut plan = plan_with_records(&directory);
    plan.entries = vec![program("seat", seat_program)];
    plan.repository = repository.path().to_owned();
    let table = run(&plan, 1);
    let GameOutcome::Forfeit { fault, .. } = &table.games[0].outcome else {
        panic!("the seat is refused: {:?}", table.games[0]);
    };
    assert_eq!(fault.kind, SeatFaultKind::Mismatch);
    assert!(fault.message.contains(&old_commit), "{}", fault.message);
    assert!(fault.message.contains(&new_commit), "{}", fault.message);
    assert_eq!(table.games[0].final_round, 0);
}
