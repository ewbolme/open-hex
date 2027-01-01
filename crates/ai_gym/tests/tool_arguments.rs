//! Arguments of `ai-gym` that are refused with exit code 2, and entry names (design §2.2.5, §2.8).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::PlayResult;
use common::scratch::path_text;
use common::tool::{ToolBench, assert_refused, run_tool};

/// A command line that lacks a command or a required argument is refused.
#[test]
fn incomplete_command_line_is_refused() {
    let bench = ToolBench::new();
    let scenario = path_text(&bench.scenario);
    let cases: [(&str, &[&str]); 8] = [
        ("no command", &[]),
        ("unknown command", &["conquer"]),
        (
            "play without seeds",
            &[
                "play",
                "--scenario",
                scenario,
                "--allies",
                "self",
                "--axis",
                "self",
            ],
        ),
        (
            "play without an Axis entry",
            &[
                "play",
                "--scenario",
                scenario,
                "--seeds",
                "1",
                "--allies",
                "self",
            ],
        ),
        (
            "tournament without an entry",
            &["tournament", "--scenario", scenario, "--seeds", "1"],
        ),
        (
            "score without milestones",
            &["score", "--scenario", scenario, "record.json"],
        ),
        (
            "score without a record",
            &["score", "--scenario", scenario, "--milestones", "m.toml"],
        ),
        ("build without a revision", &["build"]),
    ];
    for (case, arguments) in cases {
        assert_refused(&run_tool(arguments), case);
    }
}

/// A value that no run can use is refused before any game.
#[test]
fn unusable_value_is_refused() {
    let bench = ToolBench::new();
    let malformed_file = bench.directory.write("malformed.toml", "surprise = 1\n");
    let occupied = bench.directory.write("file", "").join("records");
    let missing = bench.directory.path().join("nothing");
    let cases = [
        ("no number", "--seeds", "first"),
        ("descending range", "--seeds", "3..1"),
        ("repeated seed", "--seeds", "1,1"),
        ("no worker", "--workers", "0"),
        ("unknown format", "--format", "xml"),
        (
            "malformed milestones",
            "--milestones",
            path_text(&malformed_file),
        ),
        ("missing milestones", "--milestones", path_text(&missing)),
        (
            "blocked record directory",
            "--record-dir",
            path_text(&occupied),
        ),
    ];
    for (case, flag, value) in cases {
        let mut arguments = vec!["--entry", "self", flag, value];
        if flag != "--seeds" {
            arguments.extend(["--seeds", "1"]);
        }
        assert_refused(&bench.tournament(&arguments), case);
    }
}

/// A scenario that does not exist is refused.
#[test]
fn missing_scenario_is_refused() {
    let mut bench = ToolBench::new();
    bench.scenario = bench.directory.path().join("nothing");
    let run = bench.play(&["--seeds", "1", "--allies", "self", "--axis", "self"]);
    assert_refused(&run, "missing scenario");
}

/// A name outside the pattern, a name given twice and an unknown candidate are refused.
#[test]
fn unusable_entry_names_are_refused() {
    let bench = ToolBench::new();
    let too_long = format!("{}=self", "a".repeat(65));
    let cases: [(&str, &[&str]); 7] = [
        ("a space", &["--entry", "a b=self"]),
        ("a plus sign", &["--entry", "a+b=self"]),
        ("a leading dot", &["--entry", ".a=self"]),
        ("an empty name", &["--entry", "=self"]),
        ("65 characters", &["--entry", &too_long]),
        (
            "one name twice",
            &["--entry", "a=self", "--entry", "a=self"],
        ),
        (
            "unknown candidate",
            &["--entry", "a=self", "--candidate", "b"],
        ),
    ];
    for (case, entries) in cases {
        let arguments = [&["--seeds", "1"], entries].concat();
        assert_refused(&bench.tournament(&arguments), case);
    }
}

/// Two different entries of one name are refused, also as the two sides of a game.
#[test]
fn sides_with_one_name_and_different_sources_are_refused() {
    let bench = ToolBench::new();
    let program = format!("a={}", env!("CARGO_BIN_EXE_ai-gym"));
    let run = bench.play(&["--seeds", "1", "--allies", "a=self", "--axis", &program]);
    assert_refused(&run, "one name for two sources");
}

/// Plays one round between the two entries and returns their names in the record.
fn recorded_names(bench: &ToolBench, allies: &str, axis: &str) -> (String, String) {
    let run = bench.play(&[
        "--seeds",
        "1",
        "--round-limit",
        "1",
        "--format",
        "json",
        "--allies",
        allies,
        "--axis",
        axis,
    ]);
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    let mut results: Vec<PlayResult> = serde_json::from_str(&run.output).expect("JSON results");
    let record = results.remove(0).record;
    (record.allies_entry, record.axis_entry)
}

/// A name may have 64 characters of every permitted kind, and the gym's own seat is called `self`.
#[test]
fn names_are_taken_as_given_and_self_is_the_default() {
    let bench = ToolBench::new();
    let longest = format!("A-1_b.{}", "c".repeat(58));
    let names = recorded_names(&bench, &format!("{longest}=self"), "self");
    assert_eq!(names, (longest, "self".to_owned()));
}

/// One entry may play both sides.
#[test]
fn one_entry_may_play_both_sides() {
    let names = recorded_names(&ToolBench::new(), "a=self", "a=self");
    assert_eq!(names, ("a".to_owned(), "a".to_owned()));
}
