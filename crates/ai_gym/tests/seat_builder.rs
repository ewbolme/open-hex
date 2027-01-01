//! Building of seats from the revisions of a scratch repository (design §2.6; G-7, INV-5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ai_gym::{
    Baseline, BuiltSeat, GymErrorCode, ProcessSeat, Seat, SeatDescription, build_seat,
    resolve_baseline,
};
use common::scratch::ScratchDirectory;
use common::scratch_repository::{
    AI_MANIFEST, AI_SOURCE, RULES_SOURCE, ScratchRepository, ai_source, library_manifest,
    rules_source,
};
use serde_json::Value;

/// A scratch repository and the directory where its seats are built.
struct Workshop {
    repository: ScratchRepository,
    work_dir: ScratchDirectory,
}

impl Workshop {
    /// Makes the repository with version 1 of the AI.
    fn new() -> Self {
        Self {
            repository: ScratchRepository::new(),
            work_dir: ScratchDirectory::new(),
        }
    }

    /// Resolves the checked-out commit as the baseline.
    fn baseline(&self) -> Baseline {
        resolve_baseline(self.repository.path()).expect("the repository has a commit")
    }

    /// Builds `revision` on `baseline`.
    fn build_on(&self, baseline: &Baseline, revision: &str) -> Result<BuiltSeat, ai_gym::GymError> {
        build_seat(
            self.repository.path(),
            self.work_dir.path(),
            baseline,
            revision,
        )
    }

    /// Builds `revision` on the checked-out commit.
    fn build(&self, revision: &str) -> BuiltSeat {
        self.build_on(&self.baseline(), revision)
            .expect("the revision builds")
    }

    /// Starts a built seat and returns what it says about itself. The miniature reads no scenario;
    /// it reports the version of its rules as its state hash.
    fn description(&self, seat: &BuiltSeat) -> SeatDescription {
        ProcessSeat::spawn(
            "built",
            &seat.program,
            Some(&seat.identity_file),
            self.repository.path(),
            1,
            Duration::from_secs(60),
        )
        .expect("the seat starts")
        .describe()
    }
}

/// The state hash that a miniature seat with version `version` of the rules reports.
fn rules_hash(version: u32) -> String {
    format!("{version:064x}")
}

/// A revision other than the checked-out one is built with its own AI and both its commits.
#[test]
fn revision_is_built_with_its_ai_and_commits() {
    let workshop = Workshop::new();
    let entry_commit = workshop.repository.commit_ai_version(2);
    let baseline_commit = workshop.repository.commit_ai_version(3);
    let seat = workshop.build("HEAD~1");
    assert!(!seat.reused);
    assert!(seat.paths_not_applied.is_empty());
    assert_eq!(seat.baseline_commit, baseline_commit);
    assert_eq!(seat.entry_commit, entry_commit);
    let description = workshop.description(&seat);
    assert_eq!(description.ai_version, 2);
    assert_eq!(description.baseline_commit, Some(baseline_commit));
    assert_eq!(description.entry_commit, Some(entry_commit));
}

/// Seats and their identity files lie side by side under the work directory.
#[test]
fn seat_and_identity_file_lie_under_the_work_directory() {
    let workshop = Workshop::new();
    let seat = workshop.build("HEAD");
    assert!(seat.program.starts_with(workshop.work_dir.path()));
    let mut identity_file = seat.program.into_os_string();
    identity_file.push(".identity.json");
    assert_eq!(seat.identity_file.into_os_string(), identity_file);
}

/// A seat that exists is reused without a build, whatever name its revision is given.
#[test]
fn existing_seat_is_reused() {
    let workshop = Workshop::new();
    let first = workshop.build("HEAD");
    let written = |seat: &BuiltSeat| {
        let metadata = fs::metadata(&seat.program).expect("the program exists");
        metadata.modified().expect("fixture: a file time")
    };
    let first_written = written(&first);
    let second = workshop.build("main");
    assert!(second.reused);
    assert_eq!(second.program, first.program);
    assert_eq!(written(&second), first_written);
}

/// A seat whose identity file does not name its commits is built again.
#[test]
fn seat_without_its_identity_is_built_again() {
    let workshop = Workshop::new();
    let seat = workshop.build("HEAD");
    fs::write(&seat.identity_file, "{}").expect("fixture: the file is writable");
    let rebuilt = workshop.build("HEAD");
    assert!(!rebuilt.reused);
    assert_eq!(workshop.description(&rebuilt).ai_version, 1);
}

/// A seat whose identity file names another baseline or another entry commit is built again.
#[test]
fn seat_of_other_commits_is_built_again() {
    let workshop = Workshop::new();
    workshop.repository.commit_ai_version(2);
    for field in ["baseline_commit", "entry_commit"] {
        let seat = workshop.build("HEAD~1");
        let text = fs::read_to_string(&seat.identity_file).expect("the file exists");
        let mut identity: Value = serde_json::from_str(&text).expect("the file is JSON");
        assert!(identity[field].is_string(), "{text}");
        identity[field] = Value::from("1".repeat(40));
        fs::write(&seat.identity_file, identity.to_string()).expect("fixture: a writable file");
        assert!(!workshop.build("HEAD~1").reused, "{field}");
    }
}

/// An older AI that is built after a newer one is not mistaken for it, although its files are
/// older than the compiled ones.
#[test]
fn older_revision_built_after_a_newer_one_has_its_own_version() {
    let workshop = Workshop::new();
    workshop.repository.commit_ai_version(2);
    let newer = workshop.build("HEAD");
    let older = workshop.build("HEAD~1");
    assert_eq!(workshop.description(&newer).ai_version, 2);
    assert_eq!(workshop.description(&older).ai_version, 1);
}

/// A commit between two builds of one run changes neither seat's baseline nor its rules.
#[test]
fn commit_between_two_builds_leaves_both_on_the_first_baseline() {
    let workshop = Workshop::new();
    let baseline = workshop.baseline();
    let first = workshop.build_on(&baseline, "HEAD").expect("it builds");
    workshop.repository.write(RULES_SOURCE, &rules_source(2));
    workshop.repository.write(AI_SOURCE, &ai_source(2));
    workshop.repository.commit("new rules and a new AI");
    let second = workshop.build_on(&baseline, "HEAD").expect("it builds");
    for (seat, ai_version) in [(first, 1), (second, 2)] {
        assert_eq!(seat.baseline_commit, baseline.commit);
        let description = workshop.description(&seat);
        assert_eq!(description.ai_version, ai_version);
        assert_eq!(description.state_hash, rules_hash(1));
    }
}

/// One AI built on two baselines gives two seats, each with the rules of its own baseline.
#[test]
fn seat_holds_the_rules_of_its_own_baseline() {
    let workshop = Workshop::new();
    let old_seat = workshop.build("HEAD");
    workshop.repository.write(RULES_SOURCE, &rules_source(2));
    workshop.repository.commit("new rules");
    let new_seat = workshop.build("HEAD~1");
    assert_eq!(new_seat.entry_commit, old_seat.entry_commit);
    assert_eq!(workshop.description(&new_seat).state_hash, rules_hash(2));
    assert_eq!(workshop.description(&old_seat).state_hash, rules_hash(1));
}

/// A branch fetched from another repository can be built.
#[test]
fn fetched_remote_branch_is_built() {
    let workshop = Workshop::new();
    let commit = workshop.repository.commit_ai_version(2);
    let remote_branch = "refs/remotes/origin/ai-v2";
    workshop
        .repository
        .git(&["update-ref", remote_branch, &commit]);
    workshop
        .repository
        .git(&["reset", "--quiet", "--hard", "HEAD~1"]);
    let seat = workshop.build("origin/ai-v2");
    assert_eq!(seat.entry_commit, commit);
}

/// Makes a workshop whose commit before the checked-out one has another manifest of the AI.
fn workshop_with_an_older_manifest() -> Workshop {
    let workshop = Workshop::new();
    let manifest = library_manifest("standard_ai");
    let changed = format!("{manifest}description = \"Changed\"\n");
    workshop.repository.write(AI_MANIFEST, &changed);
    workshop.repository.commit("a new manifest");
    workshop.repository.write(AI_MANIFEST, &manifest);
    workshop.repository.commit("the old manifest");
    workshop
}

/// Changes of the AI's crate outside its sources stay out of the seat and are reported.
#[test]
fn changes_outside_the_sources_are_reported_as_not_applied() {
    let workshop = workshop_with_an_older_manifest();
    let seat = workshop.build("HEAD~1");
    let [path] = seat.paths_not_applied.as_slice() else {
        panic!("one file differs: {:?}", seat.paths_not_applied);
    };
    assert!(path.ends_with("Cargo.toml"), "{path}");
}

/// The identity file keeps the files that were not applied, so a reused seat still reports them.
#[test]
fn identity_file_keeps_the_files_that_were_not_applied() {
    let workshop = workshop_with_an_older_manifest();
    let built = workshop.build("HEAD~1");
    let text = fs::read_to_string(&built.identity_file).expect("the file exists");
    let identity: Value = serde_json::from_str(&text).expect("the file is JSON");
    assert_eq!(built.paths_not_applied.len(), 1);
    assert_eq!(
        identity["paths_not_applied"],
        Value::from(built.paths_not_applied.clone())
    );
    let reused = workshop.build("HEAD~1");
    assert!(reused.reused);
    assert_eq!(reused.paths_not_applied, built.paths_not_applied);
}

/// A build leaves the index, the refs, the worktrees, the stashes and the files of the repository
/// as they were.
#[test]
fn build_leaves_the_repository_untouched() {
    let workshop = Workshop::new();
    workshop.repository.commit_ai_version(2);
    workshop.repository.write("README.md", "Set aside.\n");
    workshop.repository.git(&["stash", "--quiet"]);
    workshop.repository.write("README.md", "Not committed.\n");
    workshop.repository.write("notes.txt", "Not tracked.\n");
    let state_before = workshop.repository.state();
    workshop.build("HEAD~1");
    assert_eq!(workshop.repository.state(), state_before);
}

/// Two builds of one revision at the same time wait for each other: one builds, one reuses.
#[test]
fn simultaneous_builds_share_one_seat() {
    let workshop = Workshop::new();
    let baseline = workshop.baseline();
    let build = || workshop.build_on(&baseline, "HEAD").expect("it builds");
    let seats = std::thread::scope(|scope| {
        let builds = [scope.spawn(build), scope.spawn(build)];
        builds.map(|build| build.join().expect("no build panics"))
    });
    assert_eq!(seats.iter().filter(|seat| seat.reused).count(), 1);
    assert_eq!(seats[0].program, seats[1].program);
}

/// A baseline with uncommitted changes is refused with the advice to commit them.
#[test]
fn baseline_that_is_not_clean_is_refused() {
    let workshop = Workshop::new();
    let baseline = Baseline {
        clean: false,
        ..workshop.baseline()
    };
    let error = workshop.build_on(&baseline, "HEAD").expect_err("not clean");
    assert_eq!(error.code, GymErrorCode::SeatBuild);
    assert!(error.message.contains("commit"), "{}", error.message);
}

/// A revision whose AI does not compile is refused with the error of the compiler.
#[test]
fn revision_that_does_not_compile_is_refused_with_the_compiler_error() {
    let workshop = Workshop::new();
    workshop
        .repository
        .write(AI_SOURCE, "pub const SOMETHING_ELSE: u32 = 1;\n");
    workshop.repository.commit("no version");
    let baseline = workshop.baseline();
    let error = workshop
        .build_on(&baseline, "HEAD")
        .expect_err("no version");
    assert_eq!(error.code, GymErrorCode::SeatBuild);
    assert!(error.message.contains("AI_VERSION"), "{}", error.message);
}

/// Lists the tar archives below `directory`, at any depth.
fn archives_below(directory: &Path) -> Vec<PathBuf> {
    let (directories, files): (Vec<_>, Vec<_>) = fs::read_dir(directory)
        .expect("a readable directory")
        .map(|entry| entry.expect("a readable directory").path())
        .partition(|path| path.is_dir());
    let is_archive = |file: &PathBuf| file.extension().is_some_and(|extension| extension == "tar");
    let deeper = directories.iter().flat_map(|path| archives_below(path));
    files.into_iter().filter(is_archive).chain(deeper).collect()
}

/// A build that cannot export the AI's sources, because their commit has none, leaves no archive.
#[test]
fn failed_export_leaves_no_archive() {
    let workshop = Workshop::new();
    let baseline = workshop.baseline();
    let ai_sources = "crates/standard_ai/src";
    workshop
        .repository
        .git(&["rm", "-r", "--quiet", ai_sources]);
    workshop.repository.commit("no sources");
    let error = workshop
        .build_on(&baseline, "HEAD")
        .expect_err("no sources");
    assert_eq!(error.code, GymErrorCode::SeatBuild);
    assert!(error.message.contains(ai_sources), "{}", error.message);
    let archives = archives_below(workshop.work_dir.path());
    assert!(archives.is_empty(), "{archives:?}");
}

/// A revision that the repository does not know, or that looks like an option, is refused by name.
#[test]
fn unknown_revision_is_refused_by_name() {
    let workshop = Workshop::new();
    for revision in ["no-such-branch", "--all"] {
        let error = workshop
            .build_on(&workshop.baseline(), revision)
            .expect_err(revision);
        assert_eq!(error.code, GymErrorCode::SeatBuild, "{revision}");
        assert!(error.message.contains(revision), "{}", error.message);
    }
}
