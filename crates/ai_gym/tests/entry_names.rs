//! Names of entries on the command line of `ai-gym` (design §2.2.5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::PlayResult;
use common::scratch::path_text;
use common::scratch_repository::ScratchRepository;
use common::tool::{PROGRAM, ToolBench, assert_refused, assert_tells, parse_output};

/// A name outside the pattern, a name given twice and an unknown candidate are refused, and the
/// message quotes the name.
#[test]
fn unusable_entry_names_are_refused() {
    let bench = ToolBench::new();
    let too_long = "a".repeat(65);
    let too_long_entry = format!("{too_long}=self");
    let cases: [(&str, &str, &[&str]); 7] = [
        ("a space", "a b", &["--entry", "a b=self"]),
        ("a plus sign", "a+b", &["--entry", "a+b=self"]),
        ("a leading dot", ".hidden", &["--entry", ".hidden=self"]),
        ("an empty name", "name", &["--entry", "=self"]),
        ("65 characters", &too_long, &["--entry", &too_long_entry]),
        (
            "one name twice",
            "twin",
            &["--entry", "twin=self", "--entry", "twin=self"],
        ),
        (
            "unknown candidate",
            "nobody",
            &["--entry", "somebody=self", "--candidate", "nobody"],
        ),
    ];
    for (case, name, entries) in cases {
        let arguments = [&["--seeds", "1"], entries].concat();
        let run = bench.tournament(&arguments);
        assert_refused(&run, case);
        assert_tells(&run.diagnostics, &[name]);
    }
}

/// Two different entries of one name are refused, also as the two sides of a game.
#[test]
fn sides_with_one_name_and_different_sources_are_refused() {
    let bench = ToolBench::new();
    let program = format!("twin={PROGRAM}");
    let run = bench.play(&["--seeds", "1", "--allies", "twin=self", "--axis", &program]);
    assert_refused(&run, "one name for two sources");
    assert_tells(&run.diagnostics, &["twin"]);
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
    let record = parse_output::<Vec<PlayResult>>(&run).remove(0).record;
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

/// A revision that resolves may not be named as it is written, since that is no usable name.
#[test]
fn resolved_revision_may_not_be_named_as_written() {
    let repository = ScratchRepository::new();
    let run = ToolBench::new().tournament(&[
        "--seeds",
        "1",
        "--repository",
        path_text(repository.path()),
        "--entry",
        "rev:main=rev:main",
    ]);
    assert_refused(&run, "a revision as the name");
    assert_tells(&run.diagnostics, &["rev:main"]);
}
