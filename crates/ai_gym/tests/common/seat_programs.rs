//! Seat programs written as shell scripts, for faults that only a process can have.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ai_gym::GameJob;
use fog_of_war::SimulationEngine;
use turn_engine::TurnEngine;

use super::scratch::{ScratchDirectory, path_text};

/// Writes an executable shell script and returns its path.
///
/// The file is written by a child process. If this process wrote it, a seat that another test
/// starts at the same moment could inherit the open file, and the system refuses to run a program
/// that is open for writing.
pub fn write_program(directory: &ScratchDirectory, name: &str, script: &str) -> PathBuf {
    let path = directory.path().join(name);
    let mut writer = Command::new("sh")
        .args(["-c", "cat > \"$0\" && chmod 755 \"$0\"", path_text(&path)])
        .stdin(Stdio::piped())
        .spawn()
        .expect("fixture: a shell");
    let mut input = writer.stdin.take().expect("fixture: a piped input");
    input
        .write_all(format!("#!/bin/sh\n{script}\n").as_bytes())
        .expect("fixture: the shell reads the script");
    drop(input);
    let status = writer.wait().expect("fixture: the shell ends");
    assert!(status.success(), "fixture: the program is written");
    path
}

/// Builds the `ready` answer of a sound seat of `job`.
pub fn ready_line(job: &GameJob) -> String {
    format!(
        r#"{{"type":"ready","protocol":1,"ai_version":1,"scenario_bundle_hash":"{}","state_hash":"{}"}}"#,
        job.scenario.bundle_hash().to_hex(),
        starting_hash(job)
    )
}

/// Returns the state hash of `job` before any step.
pub fn starting_hash(job: &GameJob) -> String {
    TurnEngine::from_static_scenario(job.scenario.clone(), job.seed)
        .expect("fixture: the scenario starts a game")
        .state_hash()
        .to_hex()
}

/// Writes a seat of `job` that completes the `hello` exchange, reads one request more and then runs
/// the shell commands `reaction`.
pub fn write_reacting_seat(
    directory: &ScratchDirectory,
    name: &str,
    job: &GameJob,
    reaction: &str,
) -> PathBuf {
    let ready = ready_line(job);
    let script =
        format!("IFS= read -r request\nprintf '%s\\n' '{ready}'\nIFS= read -r request\n{reaction}");
    write_program(directory, name, &script)
}

/// Writes a seat whose AI never gives an order. It passes every request to a real seat of this
/// build, but asks that one for its state hash instead of a turn.
pub fn write_idle_seat(directory: &ScratchDirectory) -> PathBuf {
    let script = format!(
        r#"pipes=$(mktemp -d)
mkfifo "$pipes/requests" "$pipes/answers"
'{program}' "$@" < "$pipes/requests" > "$pipes/answers" &
exec 3> "$pipes/requests" 4< "$pipes/answers"
rm -r "$pipes"
while IFS= read -r request; do
  case "$request" in
    '{{"type":"stop"}}')
      printf '%s\n' "$request" >&3
      exit 0 ;;
    '{{"type":"play"}}')
      printf '%s\n' '{{"type":"observe","steps":[]}}' >&3
      IFS= read -r answer <&4
      hash=$(printf '%s' "$answer" | sed 's/.*"state_hash":"\([0-9a-f]*\)".*/\1/')
      printf '{{"type":"played","steps":[],"diagnostics":{{}},"state_hash":"%s"}}\n' "$hash" ;;
    *)
      printf '%s\n' "$request" >&3
      IFS= read -r answer <&4
      printf '%s\n' "$answer" ;;
  esac
done"#,
        program = env!("CARGO_BIN_EXE_ai-gym")
    );
    write_program(directory, "idle-seat", &script)
}

/// Writes a seat that ends before it has said a word.
pub fn write_dead_seat(directory: &ScratchDirectory) -> PathBuf {
    write_program(directory, "dead-seat", "exit 3")
}

/// Waits up to ten seconds for the process whose identifier is in `identifier_file` to end.
pub fn ends_soon(identifier_file: &Path) -> bool {
    let identifier = std::fs::read_to_string(identifier_file).expect("the program noted its child");
    let is_running = || {
        // A process that has ended but was not waited for still takes signals, so its state counts.
        let state = Command::new("ps")
            .args(["-o", "stat=", "-p", identifier.trim()])
            .output()
            .expect("fixture: the ps program");
        let state = String::from_utf8_lossy(&state.stdout);
        !state.trim().is_empty() && !state.trim().starts_with('Z')
    };
    for _ in 0..100 {
        if !is_running() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}
