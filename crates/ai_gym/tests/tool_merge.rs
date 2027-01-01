//! `ai-gym merge`: directories of records, output forms and exit codes (goal G-6, design §2.2.4,
//! §2.2.5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::path::Path;

use ai_gym::{GameRecord, TournamentTable};
use common::milestones::BORDER_MILESTONES;
use common::records::{
    forfeited, save_record, tournament_record, tournament_records, tournament_records_without,
};
use common::scratch::path_text;
use common::tool::{
    ToolBench, ToolRun, assert_line_of_game, assert_refused, assert_tells, parse_output, run_tool,
    words_about_line,
};
use turn_engine::ReplayStep;

/// Runs `ai-gym merge` on the pack of `bench` with further `arguments`.
fn merge(bench: &ToolBench, arguments: &[&str]) -> ToolRun {
    let line = ["merge", "--scenario", path_text(&bench.scenario)];
    run_tool(&[&line[..], arguments].concat())
}

/// Saves `records` in the new directory `name`, each under its place in the list, and returns the
/// directory as text.
fn save_records(bench: &ToolBench, name: &str, records: &[GameRecord]) -> String {
    for (number, record) in records.iter().enumerate() {
        save_record(&bench.directory, &format!("{name}/{number}.json"), record);
    }
    path_text(&bench.directory.path().join(name)).to_owned()
}

/// Saves the records of two machines that played a seed each, and returns their directories. The
/// second did not play the game of `bugle` as the Allies against `anvil`.
fn save_two_machines(bench: &ToolBench) -> [String; 2] {
    let second_records = tournament_records_without(&["anvil", "bugle"], 1940, ["bugle", "anvil"]);
    [
        save_records(
            bench,
            "first",
            &tournament_records(&["anvil", "bugle"], 1939),
        ),
        save_records(bench, "second", &second_records),
    ]
}

/// A directory stands for the `.json` files in it and for nothing else.
#[test]
fn directory_stands_for_its_json_files() {
    let bench = ToolBench::new();
    let directory = save_records(&bench, "records", &tournament_records(&["anvil"], 1939));
    bench.directory.write("records/notes.txt", "no record");
    bench.directory.write("records/older/0.json", "no record");
    let run = merge(&bench, &["--format", "json", &directory]);
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    assert_eq!(parse_output::<TournamentTable>(&run).games.len(), 1);
}

/// A directory named like a record file inside a record directory is not read as a record.
#[test]
fn directory_named_like_a_record_is_not_read() {
    let bench = ToolBench::new();
    let directory = save_records(&bench, "records", &tournament_records(&["anvil"], 1939));
    bench
        .directory
        .write("records/old.json/notes.txt", "no record");
    let run = merge(&bench, &["--format", "json", &directory]);
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    assert_eq!(parse_output::<TournamentTable>(&run).games.len(), 1);
}

/// Two records of one game count once when only one of them has kept steps and map snapshots.
#[test]
fn kept_steps_and_snapshots_do_not_make_records_differ() {
    let bench = ToolBench::new();
    let plain_record = tournament_record("anvil", "anvil", 1939);
    let full_record = GameRecord {
        steps: Some(vec![ReplayStep::EndTurn]),
        snapshots: Some(Vec::new()),
        ..plain_record.clone()
    };
    let directory = save_records(&bench, "records", &[plain_record, full_record]);
    let run = merge(&bench, &["--format", "json", &directory]);
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    assert_eq!(parse_output::<TournamentTable>(&run).games.len(), 1);
}

/// Text and Markdown tell every game of the JSON table, and the missing game on a line of its own
/// under a margin that proves nothing.
#[test]
fn every_form_tells_the_games_and_the_missing_one() {
    let bench = ToolBench::new();
    let [first, second] = save_two_machines(&bench);
    let json_run = merge(&bench, &["--format", "json", &first, &second]);
    let table: TournamentTable = parse_output(&json_run);
    assert_eq!((table.games.len(), table.pairings[0].missing.len()), (7, 1));
    for format in ["text", "markdown"] {
        let run = merge(&bench, &["--format", format, &first, &second]);
        let lines: Vec<_> = run.output.lines().collect();
        for game in &table.games {
            assert_line_of_game(&lines, &words_about_line(game));
        }
        let missing_lines: Vec<_> = lines
            .iter()
            .filter(|line| line.contains("missing"))
            .collect();
        let [missing_line] = missing_lines.as_slice() else {
            panic!("{format}: one line for the missing game:\n{}", run.output);
        };
        assert_tells(missing_line, &["bugle (allies)", "anvil (axis)", "1940"]);
        assert_tells(&run.output, &["proves nothing"]);
    }
}

/// A milestone file adds the milestones and the checks to the self-play.
#[test]
fn milestone_file_adds_milestones_and_checks() {
    let bench = ToolBench::new();
    let directory = save_records(&bench, "records", &tournament_records(&["anvil"], 1939));
    let milestones = bench.directory.write("milestones.toml", BORDER_MILESTONES);
    let run = merge(
        &bench,
        &["--milestones", path_text(&milestones), &directory],
    );
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    assert_tells(&run.output, &["B-1", "B-2", "checks: 4 applied"]);
}

/// The exit code is 0 for a complete table and 1 for one without a game of a pairing, without a
/// game of a self-play or with a forfeited game.
#[test]
fn exit_code_tells_whether_the_table_is_complete() {
    let bench = ToolBench::new();
    let complete = save_records(&bench, "complete", &tournament_records(&["anvil"], 1939));
    let save_without = |name, missing_game| {
        let records = tournament_records_without(&["anvil", "bugle"], 1939, missing_game);
        save_records(&bench, name, &records)
    };
    let no_pairing_game = save_without("no-pairing-game", ["bugle", "anvil"]);
    let no_self_play = save_without("no-self-play", ["bugle", "bugle"]);
    let forfeited_game = [forfeited(tournament_record("anvil", "anvil", 1939))];
    let forfeit = save_records(&bench, "forfeit", &forfeited_game);
    for (directory, expected) in [
        (complete, 0),
        (no_pairing_game, 1),
        (no_self_play, 1),
        (forfeit, 1),
    ] {
        let run = merge(&bench, &[&directory]);
        assert_eq!(run.exit_code, Some(expected), "{directory}: {}", run.output);
    }
}

/// Input that gives no table is refused with exit code 2 and a message that names the file or the
/// argument at fault.
#[test]
fn unusable_input_is_refused() {
    let bench = ToolBench::new();
    let directory = save_records(&bench, "records", &tournament_records(&["anvil"], 1939));
    let mut foreign_record = tournament_record("anvil", "anvil", 1939);
    foreign_record.scenario_bundle_hash = "ab".repeat(32);
    let foreign = save_records(&bench, "foreign", &[foreign_record]);
    let mut far_reaching_record = tournament_record("anvil", "anvil", 1939);
    far_reaching_record.land_contact_reach = 7;
    let far_reaching = save_records(&bench, "far", &[far_reaching_record]);
    let milestones = bench.directory.write("milestones.toml", BORDER_MILESTONES);
    bench.directory.write("empty/notes.txt", "no record");
    let empty = path_text(&bench.directory.path().join("empty")).to_owned();
    let broken = path_text(&bench.directory.write("broken.json", "{}")).to_owned();
    // The message names a file with the separator of the system.
    let [foreign_file, far_reaching_file] =
        ["foreign", "far"].map(|directory| Path::new(directory).join("0.json"));
    for (case, arguments, named) in [
        (
            "another scenario",
            vec![&*foreign],
            path_text(&foreign_file),
        ),
        (
            "played with another value than the thresholds ask for",
            vec!["--milestones", path_text(&milestones), &*far_reaching],
            path_text(&far_reaching_file),
        ),
        ("no record in a directory", vec![&*empty], "empty"),
        ("a file that is no record", vec![&*broken], "broken.json"),
        (
            "an unknown candidate",
            vec!["--candidate", "nobody", &*directory],
            "nobody",
        ),
    ] {
        let run = merge(&bench, &arguments);
        assert_refused(&run, case);
        assert_tells(&run.diagnostics, &[named]);
    }
}
