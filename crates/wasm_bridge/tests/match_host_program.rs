//! The native program `open-hex-match-host` (design §2.3.5): a short script over its standard input
//! and output, its arguments and its exit codes.

#![cfg(feature = "match-host")]

mod common;

use std::io::{Write, pipe};
use std::process::{Command, Output, Stdio};

use common::bridge::{MATCH_SEED_HEX, error_codes};
use common::executor_fixtures::bundle_to_pack_files;
use common::executor_fixtures::native_fs::{TempTestDir, write_pack_files_to_dir};
use common::orders::winning_answer;
use common::protocol_fixtures::mid_turn_victory_bundle;
use common::scenario::{overflowing_economy, small_war};
use serde_json::{Value, json};
use sim_core::ScenarioBundle;
use tactical_executor::{MAX_STDIO_LINE_BYTES, PROTOCOL_ABI_VERSION};

/// Line that asks for the version.
const VERSION_REQUEST: &[u8] = b"{\"op\":\"abi_version\"}\n";

/// Runs the program with `arguments`, writes `input` to it, closes its input and waits for its end.
fn run_program(arguments: &[&str], input: &[u8]) -> Output {
    let mut program = Command::new(env!("CARGO_BIN_EXE_open-hex-match-host"))
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program starts");
    let mut program_input = program.stdin.take().expect("a piped input");
    // The program may end before it has read everything; its exit code tells what happened.
    let _ = program_input.write_all(input);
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
    let output = run_program(&[], script.as_bytes());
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
    let output = run_program(&[], VERSION_REQUEST);
    let expected = json!({ "kind": "abi_version", "abi_version": PROTOCOL_ABI_VERSION });
    assert_eq!(answers(&output), [expected]);
    assert_eq!(output.status.code(), Some(0));
}

/// The version can be asked for without a request.
#[test]
fn version_argument_prints_the_version() {
    let output = run_program(&["--abi-version"], b"");
    assert_eq!(
        output.stdout,
        format!("{PROTOCOL_ABI_VERSION}\n").into_bytes()
    );
    assert_eq!(output.status.code(), Some(0));
}

/// Arguments that the program does not know end it with code 2 before it reads anything.
#[test]
fn unknown_argument_ends_the_program_with_code_2() {
    let output = run_program(&["--no-such-option"], VERSION_REQUEST);
    assert!(output.stdout.is_empty());
    assert_eq!(output.status.code(), Some(2));
}

/// Runs the program with `input` while nobody can read its standard output.
fn run_program_without_a_reader(input: &[u8]) -> Output {
    let mut program = Command::new(env!("CARGO_BIN_EXE_open-hex-match-host"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program starts");
    // Closed before the program has a request, so that its first answer meets the closed pipe.
    drop(program.stdout.take());
    let mut program_input = program.stdin.take().expect("a piped input");
    program_input.write_all(input).expect("the input is read");
    drop(program_input);
    program.wait_with_output().expect("the program ends")
}

/// An answer that cannot be written ends the program with code 1 and a text on standard error.
#[test]
fn failed_standard_output_ends_the_program_with_code_1() {
    let output = run_program_without_a_reader(VERSION_REQUEST);
    assert_eq!(output.status.code(), Some(1));
    assert!(!output.stderr.is_empty());
}

/// Opens an output whose reader is already gone, so that every write to it fails.
fn output_without_a_reader() -> Stdio {
    let (reader, writer) = pipe().expect("a pipe opens");
    drop(reader);
    Stdio::from(writer)
}

/// Runs the program while nobody can read its standard output or error and returns its exit code.
fn exit_code_without_any_reader(arguments: &[&str], input: &[u8]) -> Option<i32> {
    let mut program = Command::new(env!("CARGO_BIN_EXE_open-hex-match-host"))
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(output_without_a_reader())
        .stderr(output_without_a_reader())
        .spawn()
        .expect("the program starts");
    let mut program_input = program.stdin.take().expect("a piped input");
    program_input.write_all(input).expect("the input is taken");
    drop(program_input);
    program.wait().expect("the program ends").code()
}

/// A failure that cannot be told on standard error keeps its exit code 1: the program does not
/// panic over the text.
#[test]
fn failed_standard_output_and_error_end_the_program_with_code_1() {
    assert_eq!(exit_code_without_any_reader(&[], VERSION_REQUEST), Some(1));
}

/// Invalid arguments that cannot be told on standard error keep their exit code 2.
#[test]
fn unknown_argument_with_a_closed_standard_error_ends_the_program_with_code_2() {
    assert_eq!(
        exit_code_without_any_reader(&["--no-such-option"], b""),
        Some(2)
    );
}

/// A line that cannot be a request is refused alone: the line after it is answered.
#[test]
fn unreadable_line_is_refused_and_the_next_one_answered() {
    let cases = [
        ("no UTF-8", vec![0xFF], "INVALID_REQUEST"),
        (
            "over the limit",
            vec![b'x'; MAX_STDIO_LINE_BYTES + 1],
            "FRAMING_LIMIT_EXCEEDED",
        ),
    ];
    for (case, line, expected_code) in cases {
        let output = run_program(&[], &[&line, &b"\n"[..], VERSION_REQUEST].concat());
        let answers = answers(&output);
        assert_eq!(answers.len(), 2, "{case}");
        assert_eq!(error_codes(&answers[0])[0], expected_code, "{case}");
        assert_eq!(answers[1]["kind"], "abi_version", "{case}");
    }
}

/// Starts a match on `bundle`, ends its first turn and lets the program end by itself.
fn run_first_turn(bundle: &ScenarioBundle) -> Output {
    let (_directory, init_request) = pack_and_init_request(bundle);
    let script = format!("{init_request}\n{{\"op\":\"end_turn\"}}\n");
    run_program(&[], script.as_bytes())
}

/// A turn that an engine fault has cost is refused and told in one line on standard error; the
/// program goes on to its normal end.
#[test]
fn discarded_turn_is_told_on_standard_error() {
    let output = run_first_turn(&overflowing_economy("germany"));
    let answers = answers(&output);
    assert_eq!(answers.len(), 2);
    assert_eq!(answers[0]["kind"], "state_summary");
    assert_eq!(error_codes(&answers[1])[0], "ENGINE_ERROR");
    assert_eq!(output.status.code(), Some(0));
    let error_text = String::from_utf8(output.stderr).expect("the text is UTF-8");
    assert_eq!(error_text.lines().count(), 1, "{error_text}");
}

/// A turn that ends normally writes nothing to standard error.
#[test]
fn ended_turn_leaves_standard_error_empty() {
    let output = run_first_turn(&small_war());
    let answers = answers(&output);
    assert_eq!(answers.len(), 2);
    assert_eq!(answers[1]["kind"], "turn_ended");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}
