//! Arguments of `ai-gym` that are refused with exit code 2 (design §2.2.5, §2.8).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::milestones::BORDER_MILESTONES;
use common::records::{quiet_record, save_record};
use common::scratch::path_text;
use common::tool::{ToolBench, ToolRun, assert_refused, run_tool};

/// Asserts that `run` was refused with a message that holds one of `clues` in any case of letters.
fn assert_refused_with(run: &ToolRun, case: &str, clues: &[&str]) {
    assert_refused(run, case);
    let message = run.diagnostics.to_lowercase();
    assert!(
        clues
            .iter()
            .any(|clue| message.contains(&clue.to_lowercase())),
        "{case}: none of {clues:?} in:\n{}",
        run.diagnostics
    );
}

/// A command line that lacks a command or a required argument is refused, and the message says
/// which one.
#[test]
fn incomplete_command_line_is_refused() {
    let bench = ToolBench::new();
    let scenario = path_text(&bench.scenario);
    let milestones = bench.directory.write("milestones.toml", BORDER_MILESTONES);
    let milestones = path_text(&milestones);
    let record = save_record(&bench.directory, "record.json", &quiet_record(1));
    let record = path_text(&record);
    let cases: [(&str, &str, &[&str]); 8] = [
        ("no command", "tournament", &[]),
        ("unknown command", "conquer", &["conquer"]),
        (
            "play without seeds",
            "--seeds",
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
            "--axis",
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
            "--entry",
            &["tournament", "--scenario", scenario, "--seeds", "1"],
        ),
        (
            "score without milestones",
            "--milestones",
            &["score", "--scenario", scenario, record],
        ),
        (
            "score without a record",
            "record",
            &["score", "--scenario", scenario, "--milestones", milestones],
        ),
        ("build without a revision", "--rev", &["build"]),
    ];
    for (case, clue, arguments) in cases {
        assert_refused_with(&run_tool(arguments), case, &[clue]);
    }
}

/// A value that no run can use is refused before any game, and the message names it or its
/// flag.
#[test]
fn unusable_value_is_refused() {
    let bench = ToolBench::new();
    let occupied = bench.directory.write("file", "").join("records");
    let missing = bench.directory.path().join("nothing");
    let cases = [
        ("no number", "--seeds", "first"),
        ("descending range", "--seeds", "3..1"),
        ("repeated seed", "--seeds", "1,1"),
        ("unknown format", "--format", "xml"),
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
        assert_refused_with(&bench.tournament(&arguments), case, &[flag, value]);
    }
}

/// A run without a worker is refused, and the message names the workers: a `0` alone would not tell
/// what is wrong.
#[test]
fn zero_workers_are_refused_by_name() {
    let arguments = ["--entry", "self", "--seeds", "1", "--workers", "0"];
    let run = ToolBench::new().tournament(&arguments);
    assert_refused_with(&run, "no worker", &["worker"]);
}

/// A milestone file with an unknown key is refused by that key.
#[test]
fn malformed_milestone_file_is_refused() {
    let bench = ToolBench::new();
    let malformed_file = bench.directory.write("malformed.toml", "surprise = 1\n");
    let milestones = path_text(&malformed_file);
    let run = bench.tournament(&[
        "--entry",
        "self",
        "--seeds",
        "1",
        "--milestones",
        milestones,
    ]);
    assert_refused_with(&run, "malformed milestones", &["surprise"]);
}

/// A scenario that does not exist is refused by its path.
#[test]
fn missing_scenario_is_refused() {
    let mut bench = ToolBench::new();
    bench.scenario = bench.directory.path().join("nothing");
    let run = bench.play(&["--seeds", "1", "--allies", "self", "--axis", "self"]);
    let missing = path_text(&bench.scenario);
    assert_refused_with(&run, "missing scenario", &["--scenario", missing]);
}

/// A range of more games than a run can have is refused before it is expanded, by the range.
#[test]
fn endless_seed_range_is_refused() {
    let every_seed = "0..18446744073709551615";
    let run = ToolBench::new().tournament(&["--entry", "self", "--seeds", every_seed]);
    assert_refused_with(&run, "too many games", &[every_seed]);
}
