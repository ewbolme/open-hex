//! The repository that revisions come from. Nothing here writes to it (design §2.6, INV-6).

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::build_lock::BuildLock;
use super::command::{build_error, prepare, run_successfully};
use crate::error::GymError;

/// Time limit of each call of `git` and `tar`.
const GIT_AND_TAR_TIME_LIMIT: Duration = Duration::from_secs(2 * 60);
/// Directory of the AI's crate in the repository.
const AI_CRATE: &str = "crates/standard_ai";
/// Directory of the AI's sources, the only part of a seat that comes from its entry's commit.
pub(super) const AI_SOURCES: &str = "crates/standard_ai/src";

/// What a seat takes from the baseline: the crates and the files at the root that decide how they
/// are built.
const BASELINE_PATHS: [&str; 6] = [
    ":(top)crates",
    ":(top)Cargo.toml",
    ":(top)Cargo.lock",
    ":(top)rust-toolchain",
    ":(top)rust-toolchain.toml",
    ":(top).cargo",
];

/// A git repository with a working tree.
pub(super) struct Repository {
    /// Top directory of the working tree.
    top: PathBuf,
}

impl Repository {
    /// Finds the repository that holds `directory`.
    ///
    /// # Errors
    ///
    /// Returns `SeatBuild` when there is none.
    pub(super) fn find(directory: &Path) -> Result<Self, GymError> {
        let mut command = git_in(directory);
        command.args(["rev-parse", "--show-toplevel"]);
        let purpose = format!("find the repository that holds {}", directory.display());
        let output = run_successfully(&mut command, GIT_AND_TAR_TIME_LIMIT, &purpose)?;
        Ok(Self {
            top: PathBuf::from(text_line(&output)),
        })
    }

    /// Returns the top directory of the working tree.
    pub(super) fn top(&self) -> &Path {
        &self.top
    }

    /// Resolves `revision` to the identifier of a commit.
    ///
    /// # Errors
    ///
    /// Returns `SeatBuild`, naming the revision, when it is none.
    pub(super) fn resolve(&self, revision: &str) -> Result<String, GymError> {
        let mut command = self.git();
        command
            .args(["rev-parse", "--verify", "--end-of-options"])
            .arg(format!("{revision}^{{commit}}"));
        let purpose = format!("resolve the revision {revision} to a commit");
        let output = run_successfully(&mut command, GIT_AND_TAR_TIME_LIMIT, &purpose)?;
        Ok(text_line(&output))
    }

    /// Tells whether everything that a seat takes from the baseline is committed.
    ///
    /// # Errors
    ///
    /// Returns `SeatBuild` when git fails.
    pub(super) fn is_clean(&self) -> Result<bool, GymError> {
        let mut command = self.git();
        command
            .args(["status", "--porcelain", "--untracked-files=all", "--"])
            .args(BASELINE_PATHS)
            .arg(format!(":(top,exclude){AI_SOURCES}"));
        let output = run_successfully(
            &mut command,
            GIT_AND_TAR_TIME_LIMIT,
            "look for uncommitted changes",
        )?;
        Ok(output.is_empty())
    }

    /// Writes the tree of `commit`, or only what it has under `path`, into `directory`. The programs
    /// that do it keep `lock` until they end.
    ///
    /// # Errors
    ///
    /// Returns `SeatBuild` when the commit has no such path or a file cannot be written.
    pub(super) fn export(
        &self,
        commit: &str,
        path: Option<&str>,
        directory: &Path,
        lock: &BuildLock,
    ) -> Result<(), GymError> {
        let archive = directory.with_extension("tar");
        let purpose = match path {
            Some(path) => format!("export {path} of commit {commit}"),
            None => format!("export commit {commit}"),
        };
        let unpacked = self
            .write_archive(commit, path, &archive, lock, &purpose)
            .and_then(|()| unpack_archive(&archive, directory, lock, &purpose));
        // The archive goes whether or not it was unpacked, so that a failed export leaves none.
        let removed = fs::remove_file(&archive);
        unpacked?;
        removed.map_err(|error| build_error(format!("cannot {purpose}: {error}")))
    }

    /// Has git write the tree of `commit`, or only what it has under `path`, into `archive`.
    fn write_archive(
        &self,
        commit: &str,
        path: Option<&str>,
        archive: &Path,
        lock: &BuildLock,
        purpose: &str,
    ) -> Result<(), GymError> {
        let mut output_argument = std::ffi::OsString::from("--output=");
        output_argument.push(archive);
        let mut command = self.git();
        command
            .args(["archive", "--format=tar"])
            .arg(output_argument)
            .arg(commit)
            .args(path);
        lock.share_with(&mut command)?;
        run_successfully(&mut command, GIT_AND_TAR_TIME_LIMIT, purpose)?;
        Ok(())
    }

    /// Lists the files of the AI's crate outside its sources in which the two commits differ.
    /// Git keeps `lock` until it ends.
    ///
    /// # Errors
    ///
    /// Returns `SeatBuild` when git fails.
    pub(super) fn changed_outside_sources(
        &self,
        baseline_commit: &str,
        entry_commit: &str,
        lock: &BuildLock,
    ) -> Result<Vec<String>, GymError> {
        let mut command = self.git();
        command
            .args(["diff-tree", "-r", "-z", "--no-renames", "--name-only"])
            .args([baseline_commit, entry_commit, "--", AI_CRATE])
            .arg(format!(":(exclude){AI_SOURCES}"));
        lock.share_with(&mut command)?;
        let output = run_successfully(
            &mut command,
            GIT_AND_TAR_TIME_LIMIT,
            "compare the two commits",
        )?;
        Ok(output
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .map(|path| String::from_utf8_lossy(path).into_owned())
            .collect())
    }

    /// Prepares git for this repository.
    fn git(&self) -> Command {
        git_in(&self.top)
    }
}

/// Has tar unpack `archive` into `directory`, which lies beside it.
///
/// Tar runs where the two lie and gets their names without a directory. A GNU tar on Windows reads
/// the drive letter and colon of a full path as the name of another machine.
fn unpack_archive(
    archive: &Path,
    directory: &Path,
    lock: &BuildLock,
    purpose: &str,
) -> Result<(), GymError> {
    let names = (archive.parent(), archive.file_name(), directory.file_name());
    let (Some(parent), Some(archive_name), Some(directory_name)) = names else {
        let message = format!("cannot {purpose}: {} has no name", directory.display());
        return Err(build_error(message));
    };
    let mut unpack = prepare("tar");
    unpack
        .current_dir(parent)
        .args([OsStr::new("-xf"), archive_name])
        .args([OsStr::new("-C"), directory_name]);
    lock.share_with(&mut unpack)?;
    run_successfully(&mut unpack, GIT_AND_TAR_TIME_LIMIT, purpose)?;
    Ok(())
}

/// Prepares git for the repository that holds `directory`. It takes no lock that it can do
/// without, so that `git status` does not write a refreshed index.
fn git_in(directory: &Path) -> Command {
    let mut command = prepare("git");
    command
        .arg("-C")
        .arg(directory)
        .args(["--no-optional-locks", "-c", "core.fsmonitor=false"]);
    command
}

/// Returns the one line that git printed.
fn text_line(output: &[u8]) -> String {
    String::from_utf8_lossy(output)
        .trim_end_matches(['\n', '\r'])
        .to_owned()
}
