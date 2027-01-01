//! Seat programs written as shell scripts, for faults that only a process can have.
//!
//! Only Unix has this module, so every test that uses it is marked `#[cfg(unix)]`, alone or with
//! its whole file.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ai_gym::GameJob;
use fog_of_war::SimulationEngine;
use turn_engine::TurnEngine;

use super::scratch::{ScratchDirectory, path_text};
use super::tool::PROGRAM;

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
fn starting_hash(job: &GameJob) -> String {
    TurnEngine::from_static_scenario(job.scenario.clone(), job.seed)
        .expect("fixture: the scenario starts a game")
        .state_hash()
        .to_hex()
}

/// Builds the shell command that prints `line`.
pub fn print_command(line: &str) -> String {
    format!("printf '%s\\n' '{line}'")
}

/// Writes a seat of this build that first runs the shell commands `preamble`.
pub fn write_forwarding_seat(directory: &ScratchDirectory, name: &str, preamble: &str) -> PathBuf {
    write_program(
        directory,
        name,
        &format!("{preamble}\nexec '{PROGRAM}' \"$@\""),
    )
}

/// Writes a seat of `job` whose every turn fails with the code `STUCK` and the message "out of
/// ideas".
pub fn write_stuck_seat(directory: &ScratchDirectory, job: &GameJob) -> PathBuf {
    let answer = r#"{"type":"failed","code":"STUCK","message":"out of ideas","steps":[]}"#;
    write_reacting_seat(directory, "stuck", job, &print_command(answer))
}

/// Builds the shell commands that read the `hello` and answer it with `ready_line`.
pub fn greeting_commands(ready_line: &str) -> String {
    format!("IFS= read -r request\n{}", print_command(ready_line))
}

/// Writes a seat of `job` that completes the `hello` exchange, reads one request more and then runs
/// the shell commands `reaction`.
pub fn write_reacting_seat(
    directory: &ScratchDirectory,
    name: &str,
    job: &GameJob,
    reaction: &str,
) -> PathBuf {
    let greeting = greeting_commands(&ready_line(job));
    let script = format!("{greeting}\nIFS= read -r request\n{reaction}");
    write_program(directory, name, &script)
}

/// Writes a seat whose AI never gives an order.
pub fn write_idle_seat(directory: &ScratchDirectory) -> PathBuf {
    write_idle_seat_with(directory, "idle-seat", "")
}

/// Writes an idle seat that ends when it is asked for its second turn in a game with the seed
/// `seed`, so that such a game has one whole round.
pub fn write_idle_seat_that_quits_on_seed(directory: &ScratchDirectory, seed: u64) -> PathBuf {
    let reflex = format!(
        r#"case "$* $request" in *--seed?{seed}*'"play"'*)
    turns=$((turns + 1))
    [ "$turns" -lt 2 ] || exit 3 ;;
  esac"#
    );
    write_idle_seat_with(directory, "seedless-seat", &reflex)
}

/// Writes an idle seat that ends as soon as it learns that it plays the Axis in a game with one of
/// `seeds`: its first request after the greeting is then not to play but to observe.
pub fn write_idle_seat_that_quits_as_axis(directory: &ScratchDirectory, seeds: &[u64]) -> PathBuf {
    let first_requests = seeds
        .iter()
        .map(|seed| format!(r#"*--seed?{seed}*" request 2 "*'"observe"'*"#));
    let reflex = format!(
        r#"requests=$((requests + 1))
  case "$* request $requests $request" in
    {patterns}) exit 3 ;;
  esac"#,
        patterns = first_requests.collect::<Vec<_>>().join("|")
    );
    write_idle_seat_with(directory, "one-sided-seat", &reflex)
}

/// Writes an idle seat that runs the shell commands `reflex` on every request, before it acts on
/// it. It passes every request to a real seat of this build, but asks that one for its state hash
/// instead of a turn.
fn write_idle_seat_with(directory: &ScratchDirectory, name: &str, reflex: &str) -> PathBuf {
    let script = format!(
        r#"pipes=$(mktemp -d)
mkfifo "$pipes/requests" "$pipes/answers"
'{program}' "$@" < "$pipes/requests" > "$pipes/answers" &
exec 3> "$pipes/requests" 4< "$pipes/answers"
rm -r "$pipes"
while IFS= read -r request; do
  {reflex}
  case "$request" in
    *'"stop"'*)
      printf '%s\n' "$request" >&3
      exit 0 ;;
    *'"play"'*)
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
        program = PROGRAM
    );
    write_program(directory, name, &script)
}

/// Writes a seat that ends before it has said a word.
pub fn write_dead_seat(directory: &ScratchDirectory) -> PathBuf {
    write_program(directory, "dead-seat", "exit 3")
}

/// Waits up to ten seconds for the process whose identifier is in `identifier_file` to end.
pub fn ends_soon(identifier_file: &Path) -> bool {
    let identifier =
        std::fs::read_to_string(identifier_file).expect("the program noted the process");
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
