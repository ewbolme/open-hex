//! The lock that lets builds in one work directory run one at a time (design §2.6).

use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::command::build_error;
use crate::error::GymError;
use crate::standard_error::report;

/// File in the work directory that is locked while a seat is built. It is always empty.
const LOCK_FILE: &str = "build.lock";

/// A taken lock. The system releases it when the gym and every program that it was given to have
/// ended, whatever ended them.
pub(super) struct BuildLock {
    /// The locked file.
    file: File,
    /// Its path, for messages.
    path: PathBuf,
}

/// Takes the lock of `work_dir`. When another build has it, this is said on standard error, and the
/// wait has no limit.
///
/// # Errors
///
/// Returns `SeatBuild` when the lock file cannot be opened or locked.
pub(super) fn wait_for_build_lock(work_dir: &Path) -> Result<BuildLock, GymError> {
    let path = work_dir.join(LOCK_FILE);
    let locked = open_lock_file(&path).and_then(|file| {
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                report(&format!(
                    "waiting for another build in {}",
                    work_dir.display()
                ));
                file.lock()?;
            }
            Err(TryLockError::Error(error)) => return Err(error),
        }
        Ok(file)
    });
    match locked {
        Ok(file) => Ok(BuildLock { file, path }),
        Err(error) => Err(lock_error(&path, &error)),
    }
}

/// Opens the lock file, and creates it when there is none. It can be read, because programs get it
/// as their standard input.
fn open_lock_file(path: &Path) -> io::Result<File> {
    File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

/// Describes a failure with the lock file at `path`.
fn lock_error(path: &Path, error: &io::Error) -> GymError {
    build_error(format!("{}: {error}", path.display()))
}

impl BuildLock {
    /// Makes the program of `command` keep the lock until it ends, also when the gym is interrupted
    /// before that. The program gets the lock file as its standard input, which it finds empty.
    ///
    /// On Unix a lock belongs to the open file, which both processes then share. On Windows it
    /// belongs to the process that took it, so there it still ends with the gym.
    ///
    /// # Errors
    ///
    /// Returns `SeatBuild` when the system gives no second handle of the file.
    pub(super) fn share_with(&self, command: &mut Command) -> Result<(), GymError> {
        let shared_file = self
            .file
            .try_clone()
            .map_err(|error| lock_error(&self.path, &error))?;
        command.stdin(shared_file);
        Ok(())
    }
}
