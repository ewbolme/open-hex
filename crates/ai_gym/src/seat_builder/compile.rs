//! Compiles the seat program in an exported source tree.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;

use super::build_lock::BuildLock;
use super::command::{build_error, prepare, run, run_successfully};
use crate::error::GymError;

/// Time limit of each call of `cargo`.
const CARGO_TIME_LIMIT: Duration = Duration::from_secs(30 * 60);
/// Crate that holds the seat program.
const GYM_CRATE: &str = "ai_gym";
/// Crate that a seat is built for.
const AI_CRATE: &str = "standard_ai";
/// Name of the seat program without the system's suffix.
pub(super) const PROGRAM_NAME: &str = "ai-gym";

/// The part of a message of Cargo that tells where a program is.
#[derive(Deserialize)]
struct CargoMessage {
    /// The program that was built, in a message about one.
    executable: Option<PathBuf>,
}

/// Compiles the seat program of the tree at `source_dir` with `target_dir` as Cargo's target
/// directory and returns where Cargo put it. Cargo keeps `lock` until it ends.
///
/// # Errors
///
/// Returns `SeatBuild` with the compiler's first error.
pub(super) fn compile_seat(
    source_dir: &Path,
    target_dir: &Path,
    lock: &BuildLock,
) -> Result<PathBuf, GymError> {
    forget_compiled_ai(source_dir, target_dir, lock)?;
    let mut build = cargo("build", source_dir, target_dir, lock)?;
    build.args(["--package", GYM_CRATE, "--bin", PROGRAM_NAME]);
    build.arg("--message-format=json-render-diagnostics");
    let output = run(&mut build, CARGO_TIME_LIMIT)?;
    if !output.status.success() {
        let diagnostics = String::from_utf8_lossy(&output.stderr);
        let first_error = first_error(&diagnostics);
        return Err(build_error(format!(
            "the seat does not build: {first_error}"
        )));
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<CargoMessage>(line).ok())
        .find_map(|message| message.executable)
        .ok_or_else(|| build_error("cargo does not tell where it put the seat program"))
}

/// Removes what was compiled of the AI and of the gym, which depends on it.
///
/// An exported file has the time of its commit, so an older AI would look unchanged to Cargo after
/// a newer one was compiled.
fn forget_compiled_ai(
    source_dir: &Path,
    target_dir: &Path,
    lock: &BuildLock,
) -> Result<(), GymError> {
    let mut clean = cargo("clean", source_dir, target_dir, lock)?;
    clean.args(["--package", AI_CRATE, "--package", GYM_CRATE]);
    run_successfully(
        &mut clean,
        CARGO_TIME_LIMIT,
        "remove the compiled AI of an earlier build",
    )
    .map(drop)
}

/// Prepares a command of Cargo for the release build of the tree at `source_dir`. It keeps `lock`
/// until it ends.
fn cargo(
    command_name: &str,
    source_dir: &Path,
    target_dir: &Path,
    lock: &BuildLock,
) -> Result<Command, GymError> {
    let mut command = prepare("cargo");
    command
        .current_dir(source_dir)
        .env("CARGO_TERM_COLOR", "never")
        // Another directory for intermediate output would mix the crates of different baselines.
        .env("CARGO_BUILD_BUILD_DIR", target_dir)
        // The seat has to run on this machine.
        .env_remove("CARGO_BUILD_TARGET")
        .args([command_name, "--release", "--locked", "--target-dir"])
        .arg(target_dir);
    lock.share_with(&mut command)?;
    Ok(command)
}

/// Returns the first error in what Cargo and the compiler wrote, with its cause, or everything
/// when no line reads like an error.
fn first_error(diagnostics: &str) -> String {
    let lines = diagnostics
        .lines()
        .skip_while(|line| !line.starts_with("error"));
    let mut error_lines: Vec<&str> = Vec::new();
    let mut is_after_gap = false;
    for line in lines {
        if is_after_gap && !line.starts_with("Caused by") {
            break;
        }
        is_after_gap = line.is_empty();
        error_lines.push(line);
    }
    let text = if error_lines.is_empty() {
        diagnostics.to_owned()
    } else {
        error_lines.join("\n")
    };
    text.trim().to_owned()
}
