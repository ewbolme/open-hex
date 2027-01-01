//! What `standard-ai-batch` prints and its exit codes 0 and 1 (design §2.2.6, invariant INV-8).
//! Only the tokens that the design names are checked, never whole sentences.

#![cfg(feature = "cli")]
#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::scenario::{SCENARIO_ID, match_job, small_war, unplayable_scenario};
use common::tool::{run_tool, write_pack};
use scenario_schema::pack_dir_to_openhex;
use standard_ai::{MatchOptions, MatchSummary, run_match};

/// Plays the small war directly, as the tool should for each seed.
fn expected_records(seeds: &[u64], options: &MatchOptions) -> Vec<MatchSummary> {
    seeds
        .iter()
        .map(|&seed| run_match(&match_job(small_war(), seed), options))
        .collect()
}

/// Splits text output into the lines of the games and the closing line; indented lines are
/// digests and are left out.
fn game_lines_and_closing_line(output: &str) -> (Vec<&str>, &str) {
    let mut lines: Vec<&str> = output
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with(char::is_whitespace))
        .collect();
    let closing_line = lines.pop().expect("the output has a closing line");
    (lines, closing_line)
}

/// The JSON output is an array of the same records that the library gives, without step logs.
#[test]
fn json_output_is_an_array_of_match_summaries() {
    let pack = write_pack("json_output", &small_war());

    let run = run_tool(
        &pack,
        &[
            "--seeds",
            "8,5",
            "--format",
            "json",
            "--verify-replay",
            "--round-digests",
        ],
    );

    assert_eq!(run.exit_code, 0, "{}", run.diagnostics);
    let records: Vec<MatchSummary> = serde_json::from_str(&run.output).expect("summaries");
    let options = MatchOptions {
        verify_replay: true,
        record_rounds: true,
        ..MatchOptions::default()
    };
    assert_eq!(records, expected_records(&[5, 8], &options));
    let raw_records: Vec<serde_json::Value> =
        serde_json::from_str(&run.output).expect("a JSON array");
    assert!(
        raw_records
            .iter()
            .all(|record| record.get("steps").is_none())
    );
}

/// Each game has one line with its scenario, seed, winner, scores, hash and replay result.
#[test]
fn text_output_has_one_line_per_game_and_a_closing_line() {
    let pack = write_pack("text_output", &small_war());

    let run = run_tool(&pack, &["--seeds", "5,8", "--verify-replay"]);

    assert_eq!(run.exit_code, 0, "{}", run.diagnostics);
    let (game_lines, closing_line) = game_lines_and_closing_line(&run.output);
    assert!(closing_line.contains('2'), "two games: {closing_line}");
    let records = expected_records(&[5, 8], &MatchOptions::default());
    assert_eq!(game_lines.len(), records.len(), "{}", run.output);
    for (line, record) in game_lines.iter().zip(records) {
        let outcome = serde_json::to_value(&record.outcome).expect("serializable");
        let winner = outcome["side"].as_str().expect("the game has a victor");
        let allied_points = record.allied_victory_points.expect("a score").to_string();
        let axis_points = record.axis_victory_points.expect("a score").to_string();
        let hash = record.final_state_hash.expect("a hash");
        let tokens = [
            SCENARIO_ID,
            &record.seed.to_string(),
            winner,
            &allied_points,
            &axis_points,
            &hash,
            "replay ok",
        ];
        for token in tokens {
            assert!(line.contains(token), "{token} is missing in: {line}");
        }
    }
}

/// A game that reached the requested limit says so and is no failure.
#[test]
fn a_game_stopped_at_the_limit_is_no_failure() {
    let pack = write_pack("round_limit", &small_war());

    let run = run_tool(&pack, &["--seeds", "5", "--round-limit", "2"]);

    assert_eq!(run.exit_code, 0, "{}", run.diagnostics);
    let (game_lines, _) = game_lines_and_closing_line(&run.output);
    assert!(
        game_lines[0].contains("round limit reached"),
        "{}",
        run.output
    );
    assert!(!game_lines[0].contains("replay"), "no replay was requested");
}

/// The digests of a game are indented lines under it, one per round.
#[test]
fn round_digests_are_indented_lines_under_their_game() {
    let pack = write_pack("digest_lines", &small_war());

    let run = run_tool(
        &pack,
        &["--seeds", "5,8", "--round-limit", "3", "--round-digests"],
    );

    assert_eq!(run.exit_code, 0, "{}", run.diagnostics);
    let indented: Vec<bool> = run
        .output
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.starts_with(char::is_whitespace))
        .collect();
    let (game, digest) = (false, true);
    assert_eq!(
        indented,
        [
            game, digest, digest, digest, game, digest, digest, digest, false
        ]
    );
}

/// A game that cannot start gives exit code 1, and its record is still printed.
#[test]
fn a_failed_game_gives_exit_code_1_and_is_still_printed() {
    let pack = write_pack("failed_game", &unplayable_scenario());

    let text = run_tool(&pack, &["--seeds", "5"]);
    assert_eq!(text.exit_code, 1);
    let (game_lines, _) = game_lines_and_closing_line(&text.output);
    assert_eq!(game_lines.len(), 1, "{}", text.output);
    for token in [SCENARIO_ID, "5", "failed", "no result"] {
        assert!(game_lines[0].contains(token), "{token}: {}", text.output);
    }

    let json = run_tool(&pack, &["--seeds", "5", "--format", "json"]);
    assert_eq!(json.exit_code, 1);
    let records: Vec<MatchSummary> = serde_json::from_str(&json.output).expect("summaries");
    assert_eq!(records.len(), 1);
}

/// Timings name scenario and seed on standard error and leave the results unchanged.
#[test]
fn timings_go_to_standard_error_only() {
    let pack = write_pack("timings", &small_war());
    let arguments = [
        "--seeds",
        "4100417,8700871",
        "--round-limit",
        "1",
        "--timings",
    ];

    let timed = run_tool(&pack, &arguments);
    let plain = run_tool(&pack, &arguments[..4]);

    assert_eq!(timed.exit_code, 0, "{}", timed.diagnostics);
    assert_eq!(timed.output, plain.output);
    for seed in ["4100417", "8700871"] {
        let names_game = |line: &str| line.contains(SCENARIO_ID) && line.contains(seed);
        assert_eq!(
            timed
                .diagnostics
                .lines()
                .filter(|line| names_game(line))
                .count(),
            1,
            "seed {seed}: {}",
            timed.diagnostics
        );
    }
}

/// An `.openhex` archive gives the same games as the directory it was made from.
#[test]
fn an_archive_is_played_like_its_directory() {
    let pack = write_pack("archive_source", &small_war());
    let archive = pack.with_extension("openhex");
    pack_dir_to_openhex(&pack, &archive).expect("fixture: the pack can be archived");
    let arguments = ["--seeds", "5", "--round-limit", "1", "--format", "json"];

    let from_archive = run_tool(&archive, &arguments);

    assert_eq!(from_archive.exit_code, 0, "{}", from_archive.diagnostics);
    assert_eq!(from_archive.output, run_tool(&pack, &arguments).output);
}

/// The number of workers does not change the output.
#[test]
fn the_number_of_workers_does_not_change_the_output() {
    let pack = write_pack("worker_counts", &small_war());
    let run_with = |workers| {
        run_tool(
            &pack,
            &[
                "--seeds",
                "1..4",
                "--round-limit",
                "1",
                "--workers",
                workers,
            ],
        )
    };

    let with_one_worker = run_with("1");

    assert_eq!(with_one_worker.exit_code, 0);
    assert_eq!(run_with("3").output, with_one_worker.output);
}
