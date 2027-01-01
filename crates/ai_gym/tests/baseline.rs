//! The baseline of a run and its check for uncommitted changes (design §2.2.1, §2.6; G-7, INV-6).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::fs::File;
use std::time::{Duration, SystemTime};

use ai_gym::resolve_baseline;
use common::scratch::ScratchDirectory;
use common::scratch_repository::{
    AI_MANIFEST, AI_SOURCE, RULES_SOURCE, ScratchRepository, rules_source,
};

/// The baseline is the checked-out commit, whatever is not committed.
#[test]
fn baseline_is_the_checked_out_commit() {
    let repository = ScratchRepository::new();
    let commit = repository.commit_ai_version(2);
    repository.write(RULES_SOURCE, &rules_source(2));
    let baseline = resolve_baseline(repository.path()).expect("there is a commit");
    assert_eq!(baseline.commit, commit);
}

/// Only changes that a seat would take from the baseline make it unclean.
#[test]
fn only_changes_outside_the_ai_sources_make_a_baseline_unclean() {
    let cases = [
        ("nothing", None, true),
        ("sources of the AI", Some(AI_SOURCE), true),
        (
            "new source of the AI",
            Some("crates/standard_ai/src/new.rs"),
            true,
        ),
        ("a document", Some("README.md"), true),
        ("rules", Some(RULES_SOURCE), false),
        (
            "new source of the rules",
            Some("crates/rules/src/new.rs"),
            false,
        ),
        ("manifest of the AI", Some(AI_MANIFEST), false),
        ("root manifest", Some("Cargo.toml"), false),
    ];
    for (case, changed_file, clean) in cases {
        let repository = ScratchRepository::new();
        if let Some(name) = changed_file {
            repository.write(name, "# changed\n");
        }
        let baseline = resolve_baseline(repository.path()).expect("there is a commit");
        assert_eq!(baseline.clean, clean, "{case}");
    }
}

/// A change that is staged but not committed makes the baseline unclean as well.
#[test]
fn staged_change_makes_a_baseline_unclean() {
    let repository = ScratchRepository::new();
    repository.write(RULES_SOURCE, &rules_source(2));
    repository.git(&["add", RULES_SOURCE]);
    let baseline = resolve_baseline(repository.path()).expect("there is a commit");
    assert!(!baseline.clean);
}

/// The check does not refresh the index, although a file has another time than the index notes for
/// it.
#[test]
fn check_for_changes_leaves_the_index_alone() {
    let repository = ScratchRepository::new();
    let rules = File::options()
        .write(true)
        .open(repository.path().join(RULES_SOURCE))
        .expect("fixture: the rules exist");
    // An old time, because git does not trust the index about files as new as the index itself.
    rules
        .set_modified(SystemTime::now() - Duration::from_secs(3_600))
        .expect("fixture: a file time");
    let state_before = repository.state();
    let baseline = resolve_baseline(repository.path()).expect("there is a commit");
    assert!(baseline.clean);
    assert_eq!(repository.state(), state_before);
}

/// A directory outside any repository, and a repository without a commit, have no baseline.
#[test]
fn directory_without_a_commit_has_no_baseline() {
    let directory = ScratchDirectory::new();
    assert!(resolve_baseline(directory.path()).is_err());
    let status = std::process::Command::new("git")
        .current_dir(directory.path())
        .args(["init", "--quiet"])
        .status()
        .expect("fixture: the git program");
    assert!(status.success(), "fixture: a repository without a commit");
    assert!(resolve_baseline(directory.path()).is_err());
}
