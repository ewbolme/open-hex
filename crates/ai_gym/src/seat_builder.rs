//! Builds the seat program of a revision on the baseline commit (design §2.6).
#![expect(clippy::unimplemented, reason = "stub of the red phase")]

use std::path::{Path, PathBuf};

use crate::error::GymError;

/// The commit that every seat of a run is built on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Baseline {
    /// Commit checked out in the repository.
    pub commit: String,
    /// Whether the crates and root manifests have no uncommitted change outside the AI's sources.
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
/// # Errors
///
/// Returns `SeatBuild` when the repository has no checked-out commit.
pub fn resolve_baseline(repository: &Path) -> Result<Baseline, GymError> {
    let _ = repository;
    unimplemented!()
}

/// Builds the seat of `revision` on `baseline` under `work_dir`, or reuses the one that is there.
///
/// # Errors
///
/// Returns `SeatBuild` when `baseline` is not clean, the revision is unknown or it does not build.
pub fn build_seat(
    repository: &Path,
    work_dir: &Path,
    baseline: &Baseline,
    revision: &str,
) -> Result<BuiltSeat, GymError> {
    let _ = (repository, work_dir, baseline, revision);
    unimplemented!()
}
