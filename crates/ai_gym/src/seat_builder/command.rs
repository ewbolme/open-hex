//! Runs of the `git`, `cargo` and `tar` programs, always with an argument list and never through a
//! shell.

use std::process::{Command, Output, Stdio};
use std::time::Duration;

use crate::child_program::run_within;
use crate::error::{GymError, GymErrorCode};

/// Variables that tell git to use another repository than the one it is given. Git sets some of
/// them for its hooks, from which the gym may have been started.
const GIT_LOCATION_VARIABLES: [&str; 11] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
    "GIT_CEILING_DIRECTORIES",
    "GIT_DISCOVERY_ACROSS_FILESYSTEM",
    "GIT_SHALLOW_FILE",
];

/// Builds the error of a seat or baseline that cannot be had.
pub(super) fn build_error(message: impl Into<String>) -> GymError {
    GymError::new(GymErrorCode::SeatBuild, message)
}

/// Prepares `program`, which will find a repository only by directory.
pub(super) fn prepare(program: &str) -> Command {
    let mut command = Command::new(program);
    for variable in GIT_LOCATION_VARIABLES {
        command.env_remove(variable);
    }
    command.stdin(Stdio::null());
    command
}

/// Runs `command` to its end, whether or not it succeeds, for `time_limit` at most.
///
/// # Errors
///
/// Returns `SeatBuild`, naming the program, when it cannot be run or passed the limit.
pub(super) fn run(command: &mut Command, time_limit: Duration) -> Result<Output, GymError> {
    run_within(command, time_limit).map_err(|failure| {
        let program = command.get_program().to_string_lossy();
        build_error(format!("the program {program} {failure}"))
    })
}

/// Runs `command` for `time_limit` at most. It must succeed, and its standard output is returned.
/// `purpose` completes the sentence "cannot ..." of the error.
///
/// # Errors
///
/// Returns `SeatBuild` with what the program wrote to standard error, or the error of [`run`].
pub(super) fn run_successfully(
    command: &mut Command,
    time_limit: Duration,
    purpose: &str,
) -> Result<Vec<u8>, GymError> {
    let output = run(command, time_limit)?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    Err(build_error(format!(
        "cannot {purpose}: {}",
        diagnostics.trim()
    )))
}
