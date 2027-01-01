//! Runs of the `git`, `cargo` and `tar` programs, always with an argument list and never through a
//! shell.

use std::process::{Command, Output, Stdio};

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

/// Runs `command` to its end, whether or not it succeeds.
///
/// # Errors
///
/// Returns `SeatBuild` when the program cannot be started.
pub(super) fn run(command: &mut Command) -> Result<Output, GymError> {
    command.output().map_err(|error| {
        let program = command.get_program().to_string_lossy();
        build_error(format!("the program {program} cannot be run: {error}"))
    })
}

/// Runs `command`, which must succeed, and returns its standard output. `purpose` completes the
/// sentence "cannot ..." of the error.
///
/// # Errors
///
/// Returns `SeatBuild` with what the program wrote to standard error.
pub(super) fn run_successfully(command: &mut Command, purpose: &str) -> Result<Vec<u8>, GymError> {
    let output = run(command)?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    Err(build_error(format!(
        "cannot {purpose}: {}",
        diagnostics.trim()
    )))
}
