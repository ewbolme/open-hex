//! What the runs of `ai-gym` tell on standard error (design §2.2.5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::tool::{ToolBench, assert_tells};
#[cfg(unix)]
use common::{scratch::path_text, seat_programs::write_forwarding_seat};

/// A line of a seat reaches standard error behind the entry's name and without the control
/// characters that could overwrite that name or imitate other lines; a tab is kept.
#[cfg(unix)]
#[test]
fn control_characters_of_a_seat_do_not_reach_standard_error() {
    let bench = ToolBench::new();
    let noise = r"printf 'first\rsecond\033[2Kthird\tfourth\n' >&2";
    let noisy_seat = write_forwarding_seat(&bench.directory, "noisy-seat", noise);
    let noisy = format!("noisy={}", path_text(&noisy_seat));
    let limits = ["--seeds", "1938", "--round-limit", "1"];
    let run = bench.play(&[&limits[..], &["--allies", &noisy, "--axis", "self"]].concat());
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    let line = run
        .diagnostics
        .split('\n')
        .find(|line| line.contains("first"));
    let line = line.expect("the line of the seat is passed on");
    assert!(line.starts_with("noisy: "), "{line:?}");
    assert_tells(line, &["second", "third\tfourth"]);
    assert!(!line.contains(['\r', '\u{1b}']), "{line:?}");
}

/// Outside a repository the gym's own seat still plays, and standard error says why the baseline is
/// not known.
#[test]
fn unknown_baseline_is_explained_on_standard_error() {
    let limits = ["--seeds", "1938", "--round-limit", "1"];
    let run = ToolBench::new().tournament(&[&limits[..], &["--entry", "self"]].concat());
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    assert_tells(&run.diagnostics.to_lowercase(), &["baseline", "repository"]);
}
