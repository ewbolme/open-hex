//! Builds the seat program of a revision on the baseline commit (design §2.6).

mod build_lock;
mod command;
mod compile;
mod repository;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use self::build_lock::{BuildLock, wait_for_build_lock};
use self::command::build_error;
use self::compile::{PROGRAM_NAME, compile_seat};
use self::repository::{AI_SOURCES, Repository};
use crate::error::GymError;
use crate::identity::{SeatIdentity, identity_path};
use crate::standard_error::report;
use crate::whole_file::write_whole_file;

/// The commit that every seat of a run is built on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Baseline {
    /// Commit checked out in the repository.
    pub commit: String,
    /// Whether the crates and root manifests have no uncommitted change outside the AI's sources.
    /// It is false as well when that could not be checked.
    pub clean: bool,
}

/// A seat program built from a revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltSeat {
    /// The seat program.
    pub program: PathBuf,
    /// The identity file beside it.
    pub identity_file: PathBuf,
    /// Commit the rule crates and the tooling come from.
    pub baseline_commit: String,
    /// Commit the AI's sources come from.
    pub entry_commit: String,
    /// Files in `crates/standard_ai` outside `src` that differ from the baseline.
    pub paths_not_applied: Vec<String>,
    /// Whether the seat was there already.
    pub reused: bool,
}

/// Resolves the commit checked out in `repository` and checks it for uncommitted changes.
///
/// When that check cannot be made, the baseline is not clean and standard error tells the reason.
/// Each call of `git` may take two minutes.
///
/// # Errors
///
/// Returns `SeatBuild` when the repository has no checked-out commit, or when the calls of `git`
/// that look for it cannot be run or pass their time limit.
pub fn resolve_baseline(repository: &Path) -> Result<Baseline, GymError> {
    let repository = Repository::find(repository)?;
    let commit = repository.resolve("HEAD")?;
    let clean = repository.is_clean().unwrap_or_else(|error| {
        report(&format!(
            "the baseline {commit} counts as not clean: {}",
            error.message
        ));
        false
    });
    Ok(Baseline { commit, clean })
}

/// Returns the top directory of the repository that holds `directory`.
///
/// # Errors
///
/// Returns `SeatBuild` when there is none.
pub(crate) fn find_repository(directory: &Path) -> Result<PathBuf, GymError> {
    Repository::find(directory).map(|repository| repository.top().to_owned())
}

/// Resolves `revision` in the repository that holds `repository` to a commit.
///
/// # Errors
///
/// Returns `SeatBuild`, naming the revision, when it is no commit.
pub(crate) fn resolve_revision(repository: &Path, revision: &str) -> Result<String, GymError> {
    Repository::find(repository)?.resolve(revision)
}

/// Builds the seat of `revision` on `baseline` under `work_dir`, or reuses the one that is there.
///
/// Builds under one work directory run one at a time. This call waits, without a limit, until no
/// other one runs there, and says on standard error that it is waiting. Each call of `git` and
/// `tar` may then take two minutes and each call of `cargo` thirty.
///
/// # Errors
///
/// Returns `SeatBuild` when `baseline` is not clean, the revision is unknown or does not build, a
/// program cannot be run or passes its time limit, or a file under `work_dir` cannot be written.
pub fn build_seat(
    repository: &Path,
    work_dir: &Path,
    baseline: &Baseline,
    revision: &str,
) -> Result<BuiltSeat, GymError> {
    let repository = Repository::find(repository)?;
    let entry_commit = repository.resolve(revision)?;
    if !baseline.clean {
        return Err(build_error(format!(
            "the seat of {revision} is built from commits only, and the crates or manifests of the \
             repository have uncommitted changes or could not be checked for them: commit first"
        )));
    }
    let workshop = Workshop::open(work_dir, &baseline.commit, &entry_commit)?;
    if let Some(identity) = workshop.existing_identity() {
        warn_of_paths_not_applied(revision, &identity);
        return Ok(workshop.built_seat(identity, true));
    }
    report(&format!(
        "building the seat of {revision} (commit {entry_commit}) on baseline {}",
        baseline.commit
    ));
    let identity = SeatIdentity {
        paths_not_applied: repository.changed_outside_sources(
            &baseline.commit,
            &entry_commit,
            &workshop.lock,
        )?,
        baseline_commit: baseline.commit.clone(),
        entry_commit,
    };
    warn_of_paths_not_applied(revision, &identity);
    workshop.export_sources(&repository, &identity)?;
    let compiled = compile_seat(&workshop.source_dir, &workshop.target_dir, &workshop.lock)?;
    workshop.publish(&compiled, &identity)?;
    Ok(workshop.built_seat(identity, false))
}

/// Tells on standard error which changes of the revision are not in its seat.
fn warn_of_paths_not_applied(revision: &str, identity: &SeatIdentity) {
    if !identity.paths_not_applied.is_empty() {
        report(&format!(
            "warning: the seat of {revision} has the baseline's version of {}",
            identity.paths_not_applied.join(", ")
        ));
    }
}

/// The places in the work directory that one seat is built in, held for this build alone.
struct Workshop {
    /// Exported sources of the baseline with the AI of the entry.
    source_dir: PathBuf,
    /// Compiled output of the baseline.
    target_dir: PathBuf,
    /// Directory of the finished seat.
    seat_dir: PathBuf,
    /// The seat program.
    program: PathBuf,
    /// The identity file beside it.
    identity_file: PathBuf,
    /// Commit of the rule crates and the tooling.
    baseline_commit: String,
    /// Commit of the AI's sources.
    entry_commit: String,
    /// Keeps other builds out.
    lock: BuildLock,
}

/// Converts a failure to write the file or directory at `path`.
fn file_error(path: &Path) -> impl Fn(io::Error) -> GymError + '_ {
    move |error| build_error(format!("{}: {error}", path.display()))
}

/// Makes `directory` anew, without anything in it.
fn make_empty(directory: &Path) -> Result<(), GymError> {
    let removed = fs::remove_dir_all(directory);
    if let Err(error) = removed
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(file_error(directory)(error));
    }
    fs::create_dir_all(directory).map_err(file_error(directory))
}

impl Workshop {
    /// Waits until no other build runs under `work_dir` and takes it for the seat of the two
    /// commits.
    fn open(work_dir: &Path, baseline_commit: &str, entry_commit: &str) -> Result<Self, GymError> {
        fs::create_dir_all(work_dir).map_err(file_error(work_dir))?;
        // Cargo and git run in other directories, where a relative path would be another place.
        // The path is made absolute without `canonicalize`, which on Windows gives the `\\?\` form
        // that git does not take as the place of its archive.
        let work_dir = std::path::absolute(work_dir).map_err(file_error(work_dir))?;
        let lock = wait_for_build_lock(&work_dir)?;
        let build_dir = work_dir.join("baselines").join(baseline_commit);
        let seat_dir = work_dir
            .join("seats")
            .join(format!("{baseline_commit}-{entry_commit}"));
        let program = seat_dir.join(format!("{PROGRAM_NAME}{}", std::env::consts::EXE_SUFFIX));
        Ok(Self {
            source_dir: build_dir.join("source"),
            target_dir: build_dir.join("target"),
            identity_file: identity_path(&program),
            program,
            seat_dir,
            baseline_commit: baseline_commit.to_owned(),
            entry_commit: entry_commit.to_owned(),
            lock,
        })
    }

    /// Returns the identity of the seat that is there, if it is that of the two commits.
    fn existing_identity(&self) -> Option<SeatIdentity> {
        let identity = SeatIdentity::load(&self.identity_file).ok()?;
        let is_current = self.program.is_file()
            && identity.baseline_commit == self.baseline_commit
            && identity.entry_commit == self.entry_commit;
        is_current.then_some(identity)
    }

    /// Writes the sources of the seat: everything from the baseline but the AI's own sources.
    fn export_sources(
        &self,
        repository: &Repository,
        identity: &SeatIdentity,
    ) -> Result<(), GymError> {
        make_empty(&self.source_dir)?;
        repository.export(
            &identity.baseline_commit,
            None,
            &self.source_dir,
            &self.lock,
        )?;
        let ai_sources = self.source_dir.join(AI_SOURCES);
        make_empty(&ai_sources)?;
        repository.export(
            &identity.entry_commit,
            Some(AI_SOURCES),
            &self.source_dir,
            &self.lock,
        )
    }

    /// Moves the `compiled` program and its identity file into their place.
    fn publish(&self, compiled: &Path, identity: &SeatIdentity) -> Result<(), GymError> {
        // A program without an identity file is never reused, so a build that is interrupted from
        // here on leaves nothing that could be taken for a finished seat.
        make_empty(&self.seat_dir)?;
        fs::rename(compiled, &self.program).map_err(file_error(&self.program))?;
        let text = serde_json::to_string(identity)
            .map_err(|error| build_error(format!("the identity has no JSON form: {error}")))?;
        write_whole_file(&self.identity_file, &text).map_err(file_error(&self.identity_file))
    }

    /// Describes the finished seat.
    fn built_seat(&self, identity: SeatIdentity, reused: bool) -> BuiltSeat {
        BuiltSeat {
            program: self.program.clone(),
            identity_file: self.identity_file.clone(),
            baseline_commit: identity.baseline_commit,
            entry_commit: identity.entry_commit,
            paths_not_applied: identity.paths_not_applied,
            reused,
        }
    }
}
