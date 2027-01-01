//! The `--seeds` and `--scenario` arguments of `standard-ai-batch`: accepted lists and both forms of
//! a scenario, and exit code 2 for a list or a scenario at fault (design §2.2.6).

#![cfg(feature = "cli")]
#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::path::Path;
use std::process::Command;

use common::scenario::small_war;
use common::tool::{ToolRun, run_tool, write_pack};
use scenario_schema::pack_dir_to_openhex;
use standard_ai::MatchSummary;

/// Runs the tool for one round per game on the small war with the given seed list.
fn run_with_seeds(label: &str, seeds: &str) -> ToolRun {
    let pack = write_pack(label, &small_war());
    run_tool(
        &pack,
        &["--seeds", seeds, "--round-limit", "1", "--format", "json"],
    )
}

/// Single seeds and inclusive ranges may be mixed; every seed gives one game.
#[test]
fn a_list_of_seeds_and_ranges_gives_one_game_per_seed() {
    let cases = [
        ("12", vec![12]),
        ("12,7", vec![7, 12]),
        ("3..5", vec![3, 4, 5]),
        ("6..6", vec![6]),
        ("1939..1941,7", vec![7, 1939, 1940, 1941]),
    ];
    for (seeds, expected) in cases {
        let run = run_with_seeds("accepted_seed_lists", seeds);

        assert_eq!(run.exit_code, 0, "{seeds}: {}", run.diagnostics);
        let games: Vec<MatchSummary> = serde_json::from_str(&run.output).expect("summaries");
        let played: Vec<u64> = games.iter().map(|game| game.seed).collect();
        assert_eq!(played, expected, "{seeds}");
    }
}

/// A list at fault plays no game, and the message names the entry to correct.
#[test]
fn a_bad_seed_list_gives_exit_code_2_and_names_the_entry() {
    let cases = [
        ("duplicate seed", "41,4217,4217", "4217"),
        ("seed inside a range", "4215..4219,4217", "4217"),
        ("descending range", "3,1946..1939", "1946..1939"),
        ("one game too many", "0..4096", "0..4096"),
        ("one game too many in two entries", "1..4096,9001", "9001"),
        (
            "range too long to expand",
            "0..18446744073709551615",
            "0..18446744073709551615",
        ),
        ("not a number", "12,19x9", "19x9"),
        ("range without end", "12,1939..", "1939.."),
    ];
    for (case, seeds, named_entry) in cases {
        let run = run_with_seeds("refused_seed_lists", seeds);

        assert_eq!(run.exit_code, 2, "{case}");
        assert!(
            run.diagnostics.contains(named_entry),
            "{case}: {}",
            run.diagnostics
        );
        assert!(
            seeds == named_entry || !run.diagnostics.contains(seeds),
            "{case}: the message repeats the whole list: {}",
            run.diagnostics
        );
        assert_eq!(run.output, "", "{case}");
    }
}

/// A path without a scenario gives exit code 2 and a message with the path. The list of 4,096
/// games is as long as allowed, so the scenario is the only fault.
#[test]
fn a_scenario_that_cannot_be_loaded_gives_exit_code_2() {
    let empty_directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("no_scenario_here");
    std::fs::create_dir_all(&empty_directory).expect("fixture: an empty directory");
    for path in [empty_directory.clone(), empty_directory.join("missing")] {
        let run = run_tool(&path, &["--seeds", "1..4096"]);

        assert_eq!(run.exit_code, 2, "{}", path.display());
        assert!(
            run.diagnostics.contains("no_scenario_here"),
            "{}",
            run.diagnostics
        );
        assert_eq!(run.output, "");
    }
}

/// An `.openhex` archive gives the same games as the directory it was made from.
#[test]
fn an_archive_is_played_like_its_directory() {
    let pack = write_pack("archive_source", &small_war());
    let archive = pack.with_extension("openhex");
    if archive.exists() {
        std::fs::remove_file(&archive).expect("fixture: the old archive can be removed");
    }
    pack_dir_to_openhex(&pack, &archive).expect("fixture: the pack can be archived");
    let arguments = ["--seeds", "5", "--round-limit", "1", "--format", "json"];

    let from_archive = run_tool(&archive, &arguments);

    assert_eq!(from_archive.exit_code, 0, "{}", from_archive.diagnostics);
    assert_eq!(from_archive.output, run_tool(&pack, &arguments).output);
}

/// The built program passes the exit code and the message on to its caller.
#[test]
fn the_program_reports_a_missing_scenario_to_the_shell() {
    let result = Command::new(env!("CARGO_BIN_EXE_standard-ai-batch"))
        .args(["--scenario", "/no_such_scenario", "--seeds", "1"])
        .output()
        .expect("the program starts");

    assert_eq!(result.status.code(), Some(2));
    let diagnostics = String::from_utf8_lossy(&result.stderr);
    assert!(diagnostics.contains("no_such_scenario"), "{diagnostics}");
}
