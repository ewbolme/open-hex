//! The native program `open-hex-match-host` (design §2.3.5): a short script over its standard input
//! and output, its arguments and its exit codes.

#![cfg(feature = "match-host")]

mod common;

use std::io::Write;
use std::process::{Command, Output, Stdio};

use common::bridge::{MATCH_SEED_HEX, error_codes};
use common::executor_fixtures::bundle_to_pack_files;
use common::executor_fixtures::native_fs::{TempTestDir, write_pack_files_to_dir};
use common::orders::winning_answer;
use common::protocol_fixtures::mid_turn_victory_bundle;
use common::scenario::overflowing_economy;
use serde_json::{Value, json};
use sim_core::ScenarioBundle;
use tactical_executor::PROTOCOL_ABI_VERSION;

/// Runs the program with `arguments`, writes `input` to it, closes its input and waits for its end.
fn run_program(arguments: &[&str], input: &str) -> Output {
    let mut program = Command::new(env!("CARGO_BIN_EXE_open-hex-match-host"))
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program starts");
    let mut program_input = program.stdin.take().expect("a piped input");
    // The program may end before it has read everything; its exit code tells what happened.
    let _ = program_input.write_all(input.as_bytes());
    drop(program_input);
    program.wait_with_output().expect("the program ends")
}

/// Parses the answers of the program, one JSON text a line.
fn answers(output: &Output) -> Vec<Value> {
    let text = String::from_utf8(output.stdout.clone()).expect("the output is UTF-8");
    let lines = text.lines();
    lines
        .map(|line| serde_json::from_str(line).expect("an answer is JSON"))
        .collect()
}

/// Writes `bundle` as a pack directory and returns it with the request that starts a match on it.
fn pack_and_init_request(bundle: &ScenarioBundle) -> (TempTestDir, Value) {
    let directory = TempTestDir::new("match-host");
    write_pack_files_to_dir(directory.path(), &bundle_to_pack_files(bundle));
    let source = json!({ "kind": "directory_path", "path": directory.path() });
    let request = json!({
        "op": "init_match",
        "abi_version": PROTOCOL_ABI_VERSION,
        "source": source,
        "match_seed": MATCH_SEED_HEX,
    });
    (directory, request)
}

/// The program plays by the rules of the bridge: a pack directory is accepted, a blank line is
/// answered, a won match is over, and after `shutdown` nothing more is read.
#[test]
fn short_script_is_answered_line_by_line_until_shutdown() {
    let (_directory, init_request) = pack_and_init_request(&mid_turn_victory_bundle());
    let end_turn = json!({ "op": "end_turn" });
    let shutdown = json!({ "op": "shutdown" });
    let winning_order = winning_answer();
    let script = format!("{init_request}\n\n{winning_order}\n{end_turn}\n{shutdown}\n{end_turn}\n");
    let output = run_program(&[], &script);
    let answers = answers(&output);
    let kinds: Vec<&Value> = answers.iter().map(|answer| &answer["kind"]).collect();
    assert_eq!(
        kinds,
        [
            "state_summary",
            "error",
            "action_applied",
            "error",
            "shutdown_ack"
        ]
    );
    assert_eq!(error_codes(&answers[1])[0], "INVALID_REQUEST");
    assert_eq!(error_codes(&answers[3])[1], "MATCH_ENDED");
    assert_eq!(output.status.code(), Some(0));
}

/// The end of the input ends the program without an error.
#[test]
fn end_of_the_input_ends_the_program_cleanly() {
    let output = run_program(&[], "{\"op\":\"abi_version\"}\n");
    let expected = json!({ "kind": "abi_version", "abi_version": PROTOCOL_ABI_VERSION });
    assert_eq!(answers(&output), [expected]);
    assert_eq!(output.status.code(), Some(0));
}

/// The version can be asked for without a request.
#[test]
fn version_argument_prints_the_version() {
    let output = run_program(&["--abi-version"], "");
    assert_eq!(
        output.stdout,
        format!("{PROTOCOL_ABI_VERSION}\n").into_bytes()
    );
    assert_eq!(output.status.code(), Some(0));
}

/// Arguments that the program does not know end it with code 2 before it reads anything.
#[test]
fn unknown_argument_ends_the_program_with_code_2() {
    let output = run_program(&["--no-such-option"], "{\"op\":\"abi_version\"}\n");
    assert!(output.stdout.is_empty());
    assert_eq!(output.status.code(), Some(2));
}

/// A turn that an engine fault has cost is told in one line on standard error.
#[test]
fn discarded_turn_is_told_on_standard_error() {
    let (_directory, init_request) = pack_and_init_request(&overflowing_economy("germany"));
    let output = run_program(&[], &format!("{init_request}\n{{\"op\":\"end_turn\"}}\n"));
    let error_text = String::from_utf8(output.stderr).expect("the text is UTF-8");
    assert_eq!(error_text.lines().count(), 1, "{error_text}");
}
