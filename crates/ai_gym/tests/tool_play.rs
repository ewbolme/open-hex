//! `ai-gym play`: output forms, records and exit codes (design §2.2.5).

#![cfg(all(unix, not(target_arch = "wasm32")))]

mod common;

use ai_gym::{GameOutcome, PlayResult, SeatFaultKind, load_record};
use common::games::{forfeit, job};
use common::milestones::BORDER_MILESTONES;
use common::scenario::small_war;
use common::scratch::path_text;
use common::seat_programs::{write_dead_seat, write_program, write_reacting_seat};
use common::tool::{ToolBench, ToolRun, assert_tells};
use sim_core::PlayableSide;

/// Arguments of a game between two seats of this build.
const TWO_SEATS: [&str; 4] = ["--allies", "red=self", "--axis", "blue=self"];

/// Plays with [`TWO_SEATS`] and further `arguments`.
fn play_two_seats(bench: &ToolBench, arguments: &[&str]) -> ToolRun {
    bench.play(&[&TWO_SEATS, arguments].concat())
}

/// Reads the results from a run with `--format json`.
fn results(run: &ToolRun) -> Vec<PlayResult> {
    serde_json::from_str(&run.output).expect("the output is the list of results")
}

/// One game per seed is played with the asked seating, and the JSON output is the list of results.
#[test]
fn json_output_holds_one_result_per_seed() {
    let run = play_two_seats(
        &ToolBench::new(),
        &["--seeds", "1940,1938..1939", "--format", "json"],
    );
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    let results = results(&run);
    let seeds: Vec<_> = results.iter().map(|result| result.record.seed).collect();
    assert_eq!(seeds, [1938, 1939, 1940]);
    for result in results {
        assert_eq!(result.record.allies_entry, "red");
        assert_eq!(result.record.axis_entry, "blue");
        assert_eq!(result.history, None);
        assert_eq!(result.record.steps, None);
        assert_eq!(result.record.baseline_commit, None);
    }
}

/// The text output tells each game's seats, seed, last round and totals, and standard error gets a
/// line of its own per game.
#[test]
fn text_output_tells_each_game() {
    let bench = ToolBench::new();
    let limits = ["--seeds", "1938..1939", "--round-limit", "1"];
    let run = play_two_seats(&bench, &limits);
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    let json_run = play_two_seats(&bench, &[&limits[..], &["--format", "json"]].concat());
    for result in results(&json_run) {
        let record = result.record;
        let seed = record.seed.to_string();
        let line = run.output.lines().find(|line| line.contains(&seed));
        let line = line.expect("every game has a line");
        let totals = [
            record.allies_final_victory_points,
            record.axis_final_victory_points,
        ]
        .map(|total| total.expect("a finished game has totals").to_string());
        assert_tells(line, &["red", "blue", &totals[0], &totals[1]]);
        assert_tells(&run.diagnostics, &[&seed]);
    }
}

/// The Markdown output tells the games in a table.
#[test]
fn markdown_output_is_a_table() {
    let run = play_two_seats(
        &ToolBench::new(),
        &[
            "--seeds",
            "1938",
            "--round-limit",
            "1",
            "--format",
            "markdown",
        ],
    );
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    let row = run.output.lines().find(|line| line.contains("1938"));
    let row = row.expect("the game has a row");
    assert!(row.starts_with('|'), "{row}");
    assert_tells(row, &["red", "blue"]);
}

/// A milestone file adds the history score and sets the two values used in play.
#[test]
fn milestone_file_adds_the_history_score() {
    let bench = ToolBench::new();
    let text = format!("{BORDER_MILESTONES}land_contact_reach = 3\n");
    let milestones = bench.directory.write("milestones.toml", &text);
    let run = play_two_seats(
        &bench,
        &[
            "--seeds",
            "1938",
            "--format",
            "json",
            "--milestones",
            path_text(&milestones),
        ],
    );
    let result = results(&run).remove(0);
    let history = result.history.expect("the milestones were judged");
    assert_eq!((history.met, history.total), (1, 2));
    assert_eq!(result.record.land_contact_reach, 3);
}

/// The flags for limits and kept parts reach the game.
#[test]
fn flags_shape_the_record() {
    let run = play_two_seats(
        &ToolBench::new(),
        &[
            "--seeds",
            "1938",
            "--format",
            "json",
            "--round-limit",
            "2",
            "--snapshot-every",
            "2",
            "--keep-steps",
        ],
    );
    let record = results(&run).remove(0).record;
    assert_eq!(record.outcome, GameOutcome::RoundLimitReached);
    assert_eq!(record.final_round, 2);
    assert_eq!(record.snapshots.map(|snapshots| snapshots.len()), Some(1));
    assert!(record.steps.is_some_and(|steps| !steps.is_empty()));
}

/// Records are written where asked, hold the printed record, and the text says where they are.
#[test]
fn records_are_written_to_the_asked_directory() {
    let bench = ToolBench::new();
    let record_dir = bench.directory.path().join("new/records");
    let arguments = ["--seeds", "1938", "--record-dir", path_text(&record_dir)];
    let run = play_two_seats(&bench, &arguments);
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    assert_tells(&run.output, &[path_text(&record_dir)]);
    let record = load_record(&record_dir.join("red+blue+1938.json"));
    let json_run = play_two_seats(&bench, &[&arguments[..], &["--format", "json"]].concat());
    assert_eq!(record, Ok(results(&json_run).remove(0).record));
}

/// A record that cannot be written gives exit code 1, and the results are printed all the same.
#[test]
fn unwritten_record_gives_exit_code_one() {
    let bench = ToolBench::new();
    bench
        .directory
        .write("records/red+blue+1938.json/occupied", "");
    let record_dir = bench.directory.path().join("records");
    let run = play_two_seats(
        &bench,
        &[
            "--seeds",
            "1938",
            "--format",
            "json",
            "--record-dir",
            path_text(&record_dir),
        ],
    );
    assert_eq!(run.exit_code, Some(1));
    assert_eq!(results(&run).len(), 1);
    assert_tells(&run.diagnostics, &["red+blue+1938"]);
}

/// A forfeit that a repetition need not show is marked, and the run exits with code 1.
#[test]
fn forfeit_that_may_not_recur_is_marked() {
    let bench = ToolBench::new();
    let seat = format!("corpse={}", path_text(&write_dead_seat(&bench.directory)));
    let run = bench.play(&["--seeds", "1938", "--allies", "self", "--axis", &seat]);
    assert_eq!(run.exit_code, Some(1));
    assert_tells(&run.output, &["corpse", "Start", "may not recur"]);
}

/// A forfeit that every repetition shows is told with its code and message, and is not marked.
#[test]
fn repeatable_forfeit_is_told_without_the_mark() {
    let bench = ToolBench::new();
    let answer = r#"{"type":"failed","code":"STUCK","message":"out of ideas","steps":[]}"#;
    let reaction = format!("printf '%s\\n' '{answer}'");
    let program = write_reacting_seat(&bench.directory, "stuck", &job(small_war()), &reaction);
    let seat = path_text(&program);
    let run = bench.play(&["--seeds", "1939", "--allies", seat, "--axis", "self"]);
    assert_eq!(run.exit_code, Some(1));
    assert_tells(&run.output, &["stuck", "AiError", "STUCK", "out of ideas"]);
    assert!(!run.output.contains("may not recur"), "{}", run.output);
}

/// The time limit of an exchange is the asked one.
#[test]
fn silent_seat_is_given_up_after_the_asked_time() {
    let bench = ToolBench::new();
    let program = write_reacting_seat(&bench.directory, "silent", &job(small_war()), "sleep 300");
    let run = bench.play(&[
        "--seeds",
        "1939",
        "--format",
        "json",
        "--turn-timeout-seconds",
        "2",
        "--allies",
        path_text(&program),
        "--axis",
        "self",
    ]);
    assert_eq!(run.exit_code, Some(1));
    let record = results(&run).remove(0).record;
    assert_eq!(
        forfeit(&record),
        (PlayableSide::Allies, SeatFaultKind::Timeout)
    );
}

/// An entry that cannot be built leaves nothing to play and gives exit code 1.
#[test]
fn entry_that_cannot_be_built_leaves_nothing_to_play() {
    let bench = ToolBench::new();
    let record_dir = bench.directory.path().join("records");
    let run = bench.play(&[
        "--seeds",
        "1938",
        "--allies",
        "self",
        "--axis",
        "rev:no-such-branch",
        "--record-dir",
        path_text(&record_dir),
    ]);
    assert_eq!(run.exit_code, Some(1));
    assert!(!run.diagnostics.is_empty());
    assert!(
        !record_dir
            .join("self+rev-no-such-branch+1938.json")
            .exists()
    );
    let played = std::fs::read_dir(&record_dir).map_or(0, Iterator::count);
    assert_eq!(played, 0, "no game was played");
}

/// What a seat writes to standard error is passed on with its entry's name before each line.
#[test]
fn diagnostics_of_a_seat_carry_its_name() {
    let bench = ToolBench::new();
    let script = format!(
        "echo 'first complaint' >&2\necho 'second complaint' >&2\nexec '{}' \"$@\"",
        env!("CARGO_BIN_EXE_ai-gym")
    );
    let program = write_program(&bench.directory, "program", &script);
    let seat = format!("grumbler={}", path_text(&program));
    let run = bench.play(&[
        "--seeds",
        "1938",
        "--round-limit",
        "1",
        "--allies",
        &seat,
        "--axis",
        "self",
    ]);
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    for complaint in ["first complaint", "second complaint"] {
        let line = run
            .diagnostics
            .lines()
            .find(|line| line.contains(complaint));
        let line = line.expect("the line is passed on");
        assert!(line.starts_with("grumbler"), "{line}");
    }
}

/// A program without a given name is called after its file, made to fit the pattern of names.
#[test]
fn unnamed_program_is_called_after_its_file() {
    let bench = ToolBench::new();
    let script = format!("exec '{}' \"$@\"", env!("CARGO_BIN_EXE_ai-gym"));
    let cases: [(&str, Option<&str>); 2] =
        [("my-seat.v2", Some("my-seat.v2")), (".odd + seat", None)];
    for (file_name, expected) in cases {
        let program = write_program(&bench.directory, file_name, &script);
        let run = bench.play(&[
            "--seeds",
            "1938",
            "--round-limit",
            "1",
            "--format",
            "json",
            "--allies",
            path_text(&program),
            "--axis",
            "self",
        ]);
        assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
        let name = results(&run).remove(0).record.allies_entry;
        let is_permitted =
            |character: char| character.is_ascii_alphanumeric() || "._-".contains(character);
        assert!(name.chars().all(is_permitted), "{name}");
        assert!(
            !name.starts_with('.') && (1..=64).contains(&name.len()),
            "{name}"
        );
        if let Some(expected) = expected {
            assert_eq!(name, expected);
        }
    }
}
