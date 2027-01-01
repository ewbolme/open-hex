//! `ai-gym score`: saved records against a milestone file (design §2.2.3, §2.2.5; G-4, G-5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::path::{Path, PathBuf};

use ai_gym::{GameRecord, ScoreResult};
use common::games::{ALLIED_ENTRY, AXIS_ENTRY, plain_options, play_script};
use common::milestones::BORDER_MILESTONES;
use common::records::quiet_record;
use common::scenario::{MATCH_SEED, small_war, static_scenario};
use common::scratch::path_text;
use common::tool::{ToolBench, ToolRun, assert_refused, assert_tells};

/// The milestones of [`BORDER_MILESTONES`] without its thresholds.
fn milestones_only() -> &'static str {
    let (milestones, _) = BORDER_MILESTONES
        .split_once("[competence]")
        .expect("fixture: the table is there");
    milestones
}

/// Saves `record` as the file `name`.
fn save(bench: &ToolBench, name: &str, record: &GameRecord) -> PathBuf {
    let text = serde_json::to_string(record).expect("a record has a JSON form");
    bench.directory.write(name, &text)
}

/// Saves the record of the small war without any order, which the Allies win in round 4.
fn save_idle_game(bench: &ToolBench) -> PathBuf {
    let record = play_script(small_war(), Vec::new(), &plain_options());
    save(bench, "idle.json", &record)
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

/// Reads the results from a run with `--format json`.
fn results(run: &ToolRun) -> Vec<ScoreResult> {
    serde_json::from_str(&run.output).expect("the output is the list of results")
}

/// The JSON output names the record's file and game and holds its history, measures and checks.
#[test]
fn json_output_holds_history_measures_and_checks() {
    let bench = ToolBench::new();
    let record = save_idle_game(&bench);
    let run = score(&bench, BORDER_MILESTONES, &record, "json");
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    let result = results(&run).remove(0);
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
    let second = save(&bench, "other.json", &record);
    let milestones = bench.directory.write("milestones.toml", BORDER_MILESTONES);
    let run = bench.score(&[
        "--milestones",
        path_text(&milestones),
        "--format",
        "json",
        path_text(&second),
        path_text(&first),
    ]);
    let seeds: Vec<_> = results(&run).iter().map(|result| result.seed).collect();
    assert_eq!(seeds, [7, MATCH_SEED]);
}

/// Text and Markdown tell each milestone with its note and each failed check.
#[test]
fn text_and_markdown_tell_milestones_and_failed_checks() {
    let bench = ToolBench::new();
    let record = save_idle_game(&bench);
    let json_run = score(&bench, BORDER_MILESTONES, &record, "json");
    let history = results(&json_run).remove(0).history;
    for format in ["text", "markdown"] {
        let run = score(&bench, BORDER_MILESTONES, &record, format);
        assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
        assert_tells(
            &run.output,
            &[ALLIED_ENTRY, AXIS_ENTRY, "rear_idle_units", "33"],
        );
        for milestone in &history.milestones {
            assert_tells(&run.output, &[&milestone.id, &milestone.note]);
        }
    }
}

/// Without thresholds no check runs, and the values used in play are not compared.
#[test]
fn file_without_thresholds_runs_and_compares_nothing() {
    let bench = ToolBench::new();
    let mut options = plain_options();
    options.land_contact_reach = 11;
    let record = play_script(small_war(), Vec::new(), &options);
    let record = save(&bench, "far.json", &record);
    let run = score(&bench, milestones_only(), &record, "json");
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    assert_eq!(results(&run).remove(0).checks, None);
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
    let record = save(&bench, "foreign.json", &record);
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
