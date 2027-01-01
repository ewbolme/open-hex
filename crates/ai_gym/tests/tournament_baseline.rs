//! The baseline of a tournament's run, the revisions it leaves out and the identity of its seats
//! (design §2.2.4, §2.6; G-6, G-7, INV-5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

#[cfg(unix)]
use std::{fs, path::PathBuf};

use ai_gym::TournamentTable;
#[cfg(unix)]
use ai_gym::{GameOutcome, SeatFaultKind, build_seat, resolve_baseline};
use common::scratch::ScratchDirectory;
use common::scratch_repository::{AI_SOURCE, RULES_SOURCE, ScratchRepository, rules_source};
#[cfg(unix)]
use common::seat_programs::write_forwarding_seat;
#[cfg(unix)]
use common::tournaments::program;
use common::tournaments::{plan_with_records, revision, run, written_record};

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
    let commit = repository.head_commit();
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
    repository.write(AI_SOURCE, "pub const SOMETHING_ELSE: u32 = 1;\n");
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
#[cfg(unix)]
fn seat_with_identity(directory: &ScratchDirectory, repository: &ScratchRepository) -> PathBuf {
    let seat_program = write_forwarding_seat(directory, "seat", "");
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
#[cfg(unix)]
#[test]
fn program_with_the_identity_of_this_baseline_plays() {
    let repository = ScratchRepository::new();
    let directory = ScratchDirectory::new();
    let seat_program = seat_with_identity(&directory, &repository);
    let commit = repository.head_commit();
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
#[cfg(unix)]
#[test]
fn program_with_the_identity_of_another_baseline_is_refused() {
    let repository = ScratchRepository::new();
    let directory = ScratchDirectory::new();
    let seat_program = seat_with_identity(&directory, &repository);
    let old_commit = repository.head_commit();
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

/// A program with a broken identity file beside it does not start; it is not taken for a program
/// without one.
#[cfg(unix)]
#[test]
fn program_with_a_broken_identity_file_does_not_start() {
    let directory = ScratchDirectory::new();
    let seat_program = write_forwarding_seat(&directory, "seat", "");
    directory.write("seat.identity.json", "{ broken");
    let mut plan = plan_with_records(&directory);
    plan.entries = vec![program("seat", seat_program)];
    let table = run(&plan, 1);
    let GameOutcome::Forfeit { fault, .. } = &table.games[0].outcome else {
        panic!("the seat does not start: {:?}", table.games[0]);
    };
    assert_eq!(fault.kind, SeatFaultKind::Start);
}
