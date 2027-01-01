//! `ai-gym score`: saved records against a milestone file (design §2.2.3, §2.2.5; G-4, G-5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::path::{Path, PathBuf};

use ai_gym::ScoreResult;
use common::games::{ALLIED_ENTRY, AXIS_ENTRY, plain_options, play_script};
use common::milestones::BORDER_MILESTONES;
use common::records::{quiet_record, save_record};
use common::scenario::{MATCH_SEED, small_war, static_scenario};
use common::scratch::path_text;
use common::tool::{
    ToolBench, ToolRun, assert_line_of_game, assert_line_with_words, assert_refused, assert_tells,
    assert_tells_idle_powers, lines_with_words, parse_output, words_about_game,
};

/// The milestones of [`BORDER_MILESTONES`] without its thresholds.
fn milestones_only() -> &'static str {
    let (milestones, _) = BORDER_MILESTONES
        .split_once("[competence]")
        .expect("fixture: the table is there");
    milestones
}

/// Saves the record of the small war without any order, which the Allies win in round 4.
fn save_idle_game(bench: &ToolBench) -> PathBuf {
    let record = play_script(small_war(), Vec::new(), &plain_options());
    save_record(&bench.directory, "idle.json", &record)
}

/// Scores the record at `record` with the milestone file `milestones`.
fn score(bench: &ToolBench, milestones: &str, record: &Path, format: &str) -> ToolRun {
    let milestones = bench.directory.write("milestones.toml", milestones);
    bench.score(&[
        "--milestones",
        path_text(&milestones),
        "--format",
        format,
        path_text(record),
    ])
}

/// The JSON output names the record's file and game and holds its history, measures and checks.
#[test]
fn json_output_holds_history_measures_and_checks() {
    let bench = ToolBench::new();
    let record = save_idle_game(&bench);
    let run = score(&bench, BORDER_MILESTONES, &record, "json");
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    let result = parse_output::<Vec<ScoreResult>>(&run).remove(0);
    assert!(result.file.ends_with("idle.json"), "{}", result.file);
    assert_eq!((&*result.allies, &*result.axis), (ALLIED_ENTRY, AXIS_ENTRY));
    assert_eq!((result.seed, result.final_round), (MATCH_SEED, 4));
    assert_eq!(result.allies_final_victory_points, Some(15));
    assert_eq!((result.history.met, result.history.total), (1, 2));
    assert_eq!(result.measures.len(), 2);
    assert_eq!(result.checks.map(|checks| checks.len()), Some(14));
}

/// Several records are scored in the order they were named.
#[test]
fn records_are_scored_in_the_given_order() {
    let bench = ToolBench::new();
    let first = save_idle_game(&bench);
    let mut record = play_script(small_war(), Vec::new(), &plain_options());
    record.seed = 7;
    let second = save_record(&bench.directory, "other.json", &record);
    let milestones = bench.directory.write("milestones.toml", BORDER_MILESTONES);
    let run = bench.score(&[
        "--milestones",
        path_text(&milestones),
        "--format",
        "json",
        path_text(&second),
        path_text(&first),
    ]);
    let seeds: Vec<_> = parse_output::<Vec<ScoreResult>>(&run)
        .iter()
        .map(|result| result.seed)
        .collect();
    assert_eq!(seeds, [7, MATCH_SEED]);
}

/// Text and Markdown tell the scored game on one line with its values.
#[test]
fn text_and_markdown_tell_the_game_with_its_values() {
    let bench = ToolBench::new();
    let record = save_idle_game(&bench);
    let json_run = score(&bench, BORDER_MILESTONES, &record, "json");
    let game = parse_output::<Vec<ScoreResult>>(&json_run).remove(0);
    let words = words_about_game(
        [&game.allies, &game.axis],
        game.seed,
        &game.outcome,
        game.final_round,
        [
            game.allies_final_victory_points,
            game.axis_final_victory_points,
        ],
    );
    for format in ["text", "markdown"] {
        let run = score(&bench, BORDER_MILESTONES, &record, format);
        let lines: Vec<_> = run.output.lines().collect();
        assert_line_of_game(&lines, &words);
    }
}

/// Text and Markdown tell each milestone with its text and note, and each failed check with its
/// power, value and limit.
#[test]
fn text_and_markdown_tell_milestones_and_failed_checks() {
    let bench = ToolBench::new();
    let record = save_idle_game(&bench);
    let json_run = score(&bench, BORDER_MILESTONES, &record, "json");
    let history = parse_output::<Vec<ScoreResult>>(&json_run)
        .remove(0)
        .history;
    for format in ["text", "markdown"] {
        let run = score(&bench, BORDER_MILESTONES, &record, format);
        assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
        assert_tells(
            &run.output,
            &[
                ALLIED_ENTRY,
                AXIS_ENTRY,
                "The Allies hold London after the first round",
                "Germany capitulates at once",
                "rear_idle_units",
                "33",
            ],
        );
        for milestone in &history.milestones {
            assert_tells(&run.output, &[&milestone.id, &milestone.note]);
        }
        let lines: Vec<_> = run.output.lines().collect();
        assert_tells_idle_powers(&lines);
    }
}

/// Without thresholds no check runs, and the values used in play are not compared.
#[test]
fn file_without_thresholds_runs_and_compares_nothing() {
    let bench = ToolBench::new();
    let mut options = plain_options();
    options.land_contact_reach = 11;
    let record = play_script(small_war(), Vec::new(), &options);
    let record = save_record(&bench.directory, "far.json", &record);
    let run = score(&bench, milestones_only(), &record, "json");
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    assert_eq!(
        parse_output::<Vec<ScoreResult>>(&run).remove(0).checks,
        None
    );
}

/// A record that was played with other values than the file's is refused by its file name.
#[test]
fn record_played_with_other_values_is_refused_by_name() {
    let bench = ToolBench::new();
    let record = save_idle_game(&bench);
    let milestones = format!("{BORDER_MILESTONES}land_contact_reach = 11\n");
    let run = score(&bench, &milestones, &record, "text");
    assert_refused(&run, "another reach");
    assert_tells(&run.diagnostics, &["idle.json", "land_contact_reach"]);
}

/// A record of another scenario is refused by its file name.
#[test]
fn record_of_another_scenario_is_refused_by_name() {
    let bench = ToolBench::new();
    let record = quiet_record(2);
    let own_hash = static_scenario(small_war()).bundle_hash().to_hex();
    assert_ne!(record.scenario_bundle_hash, own_hash, "fixture");
    let record = save_record(&bench.directory, "foreign.json", &record);
    let run = score(&bench, BORDER_MILESTONES, &record, "text");
    assert_refused(&run, "another scenario");
    assert_tells(&run.diagnostics, &["foreign.json"]);
}

/// A file that is no record is refused.
#[test]
fn file_that_is_no_record_is_refused() {
    let bench = ToolBench::new();
    let record = bench.directory.write("empty.json", "{}");
    let run = score(&bench, BORDER_MILESTONES, &record, "text");
    assert_refused(&run, "no record");
}

/// Land contact that never came fails its check in plain words: the value `none` would read as if
/// nothing had been measured.
#[test]
fn land_contact_that_never_came_is_told_in_plain_words() {
    let bench = ToolBench::new();
    let mut record = quiet_record(4);
    record.scenario_bundle_hash = static_scenario(small_war()).bundle_hash().to_hex();
    for turn in record.rounds.iter_mut().flat_map(|row| &mut row.powers) {
        turn.land_contact = false;
    }
    let record = save_record(&bench.directory, "apart.json", &record);
    let milestones = format!(
        "{}[competence]\nmax_rounds_to_land_contact = 2\nmin_rounds_at_war_for_land_contact = 1\n",
        milestones_only()
    );
    let failed_check = ["uk", "land", "contact", "2"].map(str::to_owned);
    for format in ["text", "markdown"] {
        let run = score(&bench, &milestones, &record, format);
        let lines: Vec<_> = run.output.lines().collect();
        assert_line_with_words(&lines, &failed_check);
        for line in lines_with_words(&lines, &failed_check) {
            assert!(!line.contains("none"), "{format}: {line}");
        }
    }
}
