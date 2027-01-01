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

#[cfg(all(test, unix))]
mod tests {
    //! The time limit of the builder's programs (design §2.6; INV-9), with `sh` in the place of
    //! `git`, `cargo` and `tar`.

    use std::time::Instant;
    use std::{env, fs, process, thread};

    use super::*;

    /// Limit that the slow programs below pass.
    const LIMIT: Duration = Duration::from_secs(1);
    /// Most time a call with [`LIMIT`] may take on a busy machine.
    const LONGEST_CALL: Duration = Duration::from_secs(10);

    /// Prepares a shell that runs `script`.
    fn shell(script: &str) -> Command {
        let mut command = prepare("sh");
        command.args(["-c", script]);
        command
    }

    /// A program that outlives its limit is ended, and the error names the program and the limit.
    #[test]
    fn program_that_outlives_its_limit_is_a_build_error() {
        let start = Instant::now();
        let error = run(&mut shell("sleep 30"), LIMIT).expect_err("the limit passes first");
        assert!(start.elapsed() < LONGEST_CALL, "{:?}", start.elapsed());
        assert_eq!(error.code, GymErrorCode::SeatBuild);
        let words: Vec<_> = error.message.split_whitespace().collect();
        assert!(words.contains(&"sh"), "{}", error.message);
        assert!(words.contains(&"1"), "{}", error.message);
    }

    /// A child that keeps the output open after its program has ended is ended at the limit too:
    /// it notes its start in a file, but never the end that it would reach after three seconds.
    #[test]
    fn child_that_holds_the_output_open_is_ended_at_the_limit() {
        let notes = env::temp_dir().join(format!("ai-gym-test-{}-notes", process::id()));
        let script = r#"(echo started > "$NOTES"; sleep 3; echo ended >> "$NOTES") &"#;
        let start = Instant::now();
        let result = run(shell(script).env("NOTES", &notes), LIMIT);
        let elapsed = start.elapsed();
        thread::sleep(Duration::from_secs(5).saturating_sub(elapsed));
        let noted = fs::read_to_string(&notes);
        let _ = fs::remove_file(&notes);
        let error = result.expect_err("the limit passes first");
        assert_eq!(error.code, GymErrorCode::SeatBuild);
        assert!(elapsed < LONGEST_CALL, "{elapsed:?}");
        assert_eq!(noted.expect("the child has started"), "started\n");
    }

    /// A program that finishes in time gives its exit code and both of its outputs unchanged.
    #[test]
    fn program_that_finishes_in_time_gives_its_output() {
        let script = r"printf ' result\n\n'; printf 'problem' >&2; exit 3";
        let output = run(&mut shell(script), LONGEST_CALL).expect("the program finishes");
        assert_eq!(output.status.code(), Some(3));
        assert_eq!(output.stdout, b" result\n\n");
        assert_eq!(output.stderr, b"problem");
    }
}
