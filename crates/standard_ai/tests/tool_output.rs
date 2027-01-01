//! What `standard-ai-batch` prints and its exit codes 0 and 1 (design §2.2.6, invariant INV-8).
//! Only the tokens that the design names are checked, never whole sentences.

#![cfg(feature = "cli")]
#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::path::Path;

use common::scenario::{
    SCENARIO_ID, match_job, overflowing_economy, short_war, small_war, unplayable_scenario,
};
use common::tool::{parse_arguments, run_tool, write_pack};
use sim_core::{NationId, PlayableSide};
use standard_ai::cli::run;
use standard_ai::{MatchOptions, MatchOutcome, MatchSummary, RoundDigest, run_match};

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

/// Lists the numbers in `text`, whole or with a decimal point, in order.
fn numbers_in(text: &str) -> Vec<&str> {
    text.split(|character: char| !character.is_ascii_digit() && character != '.')
        .map(|number| number.trim_matches('.'))
        .filter(|number| !number.is_empty())
        .collect()
}

/// Takes `expected` out of the numbers in `text`, each as often as it is listed, and returns the
/// numbers that are left. Fails when one of them is missing.
fn numbers_besides<'a>(text: &'a str, expected: &[String]) -> Vec<&'a str> {
    let mut numbers = numbers_in(text);
    for number in expected {
        let position = numbers.iter().position(|shown| shown == number);
        let position = position.unwrap_or_else(|| panic!("{number} is missing in: {text}"));
        numbers.remove(position);
    }
    numbers
}

/// Checks that `line` shows every one of `numbers`, each as often as it is listed. Other numbers may
/// stand beside them.
fn assert_shows_numbers(line: &str, numbers: &[String]) {
    numbers_besides(line, numbers);
}

/// Checks that the figures directly behind the name of each side in `line` are those of the side, in
/// the same order. The name of the winner has no figure behind it and does not count.
fn assert_labels_figures(line: &str, allied_figures: &[String], axis_figures: &[String]) {
    for (side, figures) in [("allies ", allied_figures), ("axis ", axis_figures)] {
        let labelled: Vec<String> = line
            .split(side)
            .skip(1)
            .map(|rest| rest.chars().take_while(char::is_ascii_digit).collect())
            .filter(|figure: &String| !figure.is_empty())
            .collect();
        assert_eq!(labelled, figures, "figures labelled `{side}` in: {line}");
    }
}

/// Checks that the closing line counts exactly `counts`; a count of zero may be shown or left out.
fn assert_closing_counts(closing_line: &str, counts: &[usize]) {
    let counts: Vec<String> = counts.iter().map(usize::to_string).collect();
    let others = numbers_besides(closing_line, &counts);
    assert!(others.iter().all(|number| *number == "0"), "{closing_line}");
}

/// Checks that the part of `closing_line` between commas that holds `side_name` shows `victories`; a
/// side without a victory may be left out.
fn assert_victories_of_side(closing_line: &str, side_name: &str, victories: usize) {
    let mut parts = closing_line.split(',');
    let is_shown = parts
        .find(|part| part.contains(side_name))
        .map_or(victories == 0, |part| {
            numbers_in(part).contains(&victories.to_string().as_str())
        });
    assert!(is_shown, "{victories} for `{side_name}` in: {closing_line}");
}

/// Converts the final scores of `record` to text.
fn final_scores(record: &MatchSummary) -> [String; 2] {
    [record.allied_victory_points, record.axis_victory_points]
        .map(|points| points.expect("a score").to_string())
}

/// Each game has one line with its scenario, seed, winner, final round, scores, hash and replay
/// result, each score behind the name of its side. Seeds of seven digits and a line without the hash
/// keep the numbers apart.
#[test]
fn text_output_has_one_line_per_finished_game() {
    let pack = write_pack("text_output", &small_war());

    let run = run_tool(&pack, &["--seeds", "4100417,8700871", "--verify-replay"]);

    assert_eq!(run.exit_code, 0, "{}", run.diagnostics);
    let (game_lines, _) = game_lines_and_closing_line(&run.output);
    let records = expected_records(&[4_100_417, 8_700_871], &MatchOptions::default());
    assert_eq!(game_lines.len(), records.len(), "{}", run.output);
    for (line, record) in game_lines.iter().zip(records) {
        let outcome = serde_json::to_value(&record.outcome).expect("serializable");
        let winner = outcome["side"].as_str().expect("the game has a victor");
        let hash = record.final_state_hash.as_deref().expect("a hash");
        for token in [SCENARIO_ID, winner, hash, "replay ok"] {
            assert!(line.contains(token), "{token} is missing in: {line}");
        }
        let final_round = record.final_turn.expect("a final round").to_string();
        let [allied_points, axis_points] = final_scores(&record);
        let seed = record.seed.to_string();
        let numbers = [
            seed,
            final_round,
            allied_points.clone(),
            axis_points.clone(),
        ];
        assert_shows_numbers(&line.replace(hash, ""), &numbers);
        assert_labels_figures(line, &[allied_points], &[axis_points]);
    }
}

/// Runs the tool on `pack` with the seeds 1 to 5 and returns the closing line.
fn closing_line_of_five_games(pack: &Path, options: &[&str]) -> String {
    let run = run_tool(pack, &[&["--seeds", "1..5"], options].concat());
    let (game_lines, closing_line) = game_lines_and_closing_line(&run.output);
    assert_eq!(game_lines.len(), 5, "{}", run.output);
    closing_line.to_owned()
}

/// The closing line counts the games and the victories of each side. Five games cannot be won evenly,
/// so exchanged counts show. `allie` is in both "allies" and "allied".
#[test]
fn the_closing_line_counts_the_victories() {
    let pack = write_pack("closing_line", &small_war());
    let is_allied_victory = |record: &MatchSummary| {
        let side = PlayableSide::Allies;
        record.outcome == MatchOutcome::Victory { side }
    };
    let records = expected_records(&[1, 2, 3, 4, 5], &MatchOptions::default());
    let allied_victories = records.into_iter().filter(is_allied_victory).count();
    let mut counts = vec![5, allied_victories, 5 - allied_victories];
    counts.retain(|count| *count > 0);

    let closing_line = closing_line_of_five_games(&pack, &[]);

    assert_closing_counts(&closing_line, &counts);
    assert_victories_of_side(&closing_line, "allie", allied_victories);
    assert_victories_of_side(&closing_line, "axis", 5 - allied_victories);
}

/// Games stopped at the limit and failed games are counted apart: five of each give two different
/// closing lines.
#[test]
fn the_closing_line_tells_stopped_games_from_failed_ones() {
    let playable = write_pack("closing_line_stopped", &small_war());
    let unplayable = write_pack("closing_line_failed", &unplayable_scenario());

    let stopped = closing_line_of_five_games(&playable, &["--round-limit", "1"]);
    let failed = closing_line_of_five_games(&unplayable, &[]);

    assert_closing_counts(&stopped, &[5, 5]);
    assert_closing_counts(&failed, &[5, 5]);
    assert_ne!(stopped, failed);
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

/// Checks that `line` shows the round, both scores, both attack counts and the fallen nations, and
/// that each score and attack count stands behind the name of its side.
fn assert_shows_digest(line: &str, digest: &RoundDigest) {
    let numbers = [
        digest.turn.to_string(),
        digest.allied_victory_points.to_string(),
        digest.axis_victory_points.to_string(),
        digest.allied_ground_attacks.to_string(),
        digest.axis_ground_attacks.to_string(),
    ];
    assert_shows_numbers(line, &numbers);
    for nation in &digest.capitulations {
        let name = match nation {
            NationId::Major { id } => id.as_str(),
            NationId::Minor { id } => id.as_str(),
        };
        assert!(line.contains(name), "{name} is missing in: {line}");
    }
    let [_, allied_points, axis_points, allied_attacks, axis_attacks] = numbers;
    assert_labels_figures(
        line,
        &[allied_points, allied_attacks],
        &[axis_points, axis_attacks],
    );
}

/// The digests of a game are indented lines under it, one per round, each with the values of its
/// round. The short war ends with the fall of Germany, which its last digest names.
#[test]
fn round_digests_are_indented_lines_under_their_game() {
    let pack = write_pack("digest_lines", &short_war());
    let options = MatchOptions {
        record_rounds: true,
        ..MatchOptions::default()
    };

    let run = run_tool(&pack, &["--seeds", "5,8", "--round-digests"]);

    assert_eq!(run.exit_code, 0, "{}", run.diagnostics);
    let mut lines = run.output.lines().filter(|line| !line.is_empty());
    for seed in [5, 8] {
        let record = run_match(&match_job(short_war(), seed), &options);
        let digests = record.rounds.expect("the digests are kept");
        assert!(
            digests
                .iter()
                .any(|digest| !digest.capitulations.is_empty())
        );
        let game_line = lines.next().expect("a line of the game");
        assert!(!game_line.starts_with(char::is_whitespace), "{game_line}");
        for digest in &digests {
            let line = lines.next().expect("a line of the round");
            assert!(line.starts_with(char::is_whitespace), "{line}");
            assert_shows_digest(line, digest);
        }
    }
    assert_eq!(lines.count(), 1, "only the closing line is left");
}

/// A game that cannot start gives exit code 1 and its JSON record is still printed.
#[test]
fn a_failed_game_gives_exit_code_1_and_keeps_its_record() {
    let pack = write_pack("failed_json", &unplayable_scenario());

    let run = run_tool(&pack, &["--seeds", "5", "--format", "json"]);

    assert_eq!(run.exit_code, 1);
    let records: Vec<MatchSummary> = serde_json::from_str(&run.output).expect("summaries");
    assert_eq!(records.len(), 1);
}

/// The text line of a game that cannot start names the error code, in any spelling of its words,
/// and the message, and says that there is no result.
#[test]
fn a_failed_game_is_printed_with_code_and_message() {
    let pack = write_pack("failed_text", &unplayable_scenario());
    let record = run_match(
        &match_job(unplayable_scenario(), 4_100_417),
        &MatchOptions::default(),
    );
    let MatchOutcome::Failed { message, .. } = record.outcome else {
        panic!("no game can start: {:?}", record.outcome);
    };

    let run = run_tool(&pack, &["--seeds", "4100417"]);

    assert_eq!(run.exit_code, 1);
    let (game_lines, _) = game_lines_and_closing_line(&run.output);
    assert_eq!(game_lines.len(), 1, "{}", run.output);
    for token in [SCENARIO_ID, "4100417", "failed", &message, "no result"] {
        assert!(game_lines[0].contains(token), "{token}: {}", run.output);
    }
    let letters = game_lines[0].replace(['_', ' '], "").to_lowercase();
    assert!(letters.contains("enginefault"), "{}", run.output);
}

/// The text line of a game that breaks in the middle names the round and the power of the failure
/// outside the message, which may name them as well.
#[test]
fn a_game_that_fails_in_the_middle_is_printed_with_round_and_power() {
    let pack = write_pack("failed_in_the_middle", &overflowing_economy("germany"));
    let record = run_match(
        &match_job(overflowing_economy("germany"), 4_100_417),
        &MatchOptions::default(),
    );
    let MatchOutcome::Failed { message, .. } = record.outcome else {
        panic!("the game breaks: {:?}", record.outcome);
    };

    let run = run_tool(&pack, &["--seeds", "4100417"]);

    assert_eq!(run.exit_code, 1);
    let (game_lines, _) = game_lines_and_closing_line(&run.output);
    let (before, after) = game_lines[0]
        .split_once(&message)
        .expect("the line holds the message");
    let line_without_message = [before, after].concat();
    assert!(line_without_message.contains("uk"), "{}", run.output);
    assert_shows_numbers(
        &line_without_message,
        &["4100417".to_owned(), "1".to_owned()],
    );
}

/// An output without room for the results gives exit code 1 and a message, although the game is played.
#[test]
fn results_that_cannot_be_written_give_exit_code_1() {
    let pack = write_pack("full_output", &small_war());
    let arguments = parse_arguments(&pack, &["--seeds", "1", "--round-limit", "1"]);
    let mut full_output: &mut [u8] = &mut [];
    let mut diagnostics = Vec::new();

    let exit_code = run(&arguments, &mut full_output, &mut diagnostics);

    assert_eq!(exit_code, 1);
    assert!(!diagnostics.is_empty(), "the failure is explained");
}

/// The times of each game, at least three numbers in a line with its scenario and seed, go to
/// standard error and leave the results unchanged.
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
        let names_game = |line: &&str| line.contains(SCENARIO_ID) && line.contains(seed);
        let lines: Vec<&str> = timed.diagnostics.lines().filter(names_game).collect();
        let [line] = lines.as_slice() else {
            panic!("one line for seed {seed}: {}", timed.diagnostics);
        };
        let times = numbers_in(&line.replace(SCENARIO_ID, "").replace(seed, "")).len();
        assert!(times >= 3, "median, worst and total time: {line}");
    }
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
