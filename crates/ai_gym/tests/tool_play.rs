//! `ai-gym play`: output forms, records and exit codes (design §2.2.5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

#[cfg(unix)]
use ai_gym::SeatFaultKind;
use ai_gym::{GameOutcome, PlayResult, load_record};
#[cfg(unix)]
use common::games::{forfeit, job};
use common::milestones::BORDER_MILESTONES;
#[cfg(unix)]
use common::scenario::small_war;
use common::scratch::path_text;
#[cfg(unix)]
use common::seat_programs::{
    write_dead_seat, write_forwarding_seat, write_reacting_seat, write_stuck_seat,
};
use common::tool::{
    GameWords, ToolBench, ToolRun, assert_line_of_game, assert_tells, parse_output,
    words_about_game,
};
#[cfg(unix)]
use sim_core::PlayableSide;

/// Arguments of a game between two seats of this build.
const TWO_SEATS: [&str; 4] = ["--allies", "red=self", "--axis", "blue=self"];

/// Plays with [`TWO_SEATS`] and further `arguments`.
fn play_two_seats(bench: &ToolBench, arguments: &[&str]) -> ToolRun {
    bench.play(&[&TWO_SEATS, arguments].concat())
}

/// One game per seed is played with the asked seating, and the JSON output is the list of results.
#[test]
fn json_output_holds_one_result_per_seed() {
    let run = play_two_seats(
        &ToolBench::new(),
        &["--seeds", "1940,1938..1939", "--format", "json"],
    );
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    let results = parse_output::<Vec<PlayResult>>(&run);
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

/// Plays two whole games with [`BORDER_MILESTONES`] in the output form `format`.
fn play_with_milestones(bench: &ToolBench, format: &str) -> ToolRun {
    let milestones = bench.directory.write("milestones.toml", BORDER_MILESTONES);
    let milestones = path_text(&milestones);
    let arguments = [
        "--seeds",
        "1938..1939",
        "--milestones",
        milestones,
        "--format",
        format,
    ];
    let run = play_two_seats(bench, &arguments);
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    run
}

/// Lists what the line of a won game must tell, with the milestones met out of those in the file.
fn words_about(result: &PlayResult) -> GameWords {
    let record = &result.record;
    let is_won = matches!(record.outcome, GameOutcome::Victory { .. });
    assert!(is_won, "fixture: a won game: {:?}", record.outcome);
    let totals = [
        record.allies_final_victory_points,
        record.axis_final_victory_points,
    ];
    assert!(!totals.contains(&None), "a finished game has totals");
    let history = result.history.as_ref().expect("the milestones were judged");
    let mut words = words_about_game(
        ["red", "blue"],
        record.seed,
        &record.outcome,
        record.final_round,
        totals,
    );
    words
        .others
        .extend([history.met.to_string(), history.total.to_string()]);
    words
}

/// Text and Markdown tell each game on a line of its own, which is a row of a table in Markdown.
#[test]
fn text_and_markdown_tell_each_game_on_one_line() {
    let bench = ToolBench::new();
    let json_run = play_with_milestones(&bench, "json");
    let results: Vec<PlayResult> = parse_output(&json_run);
    for format in ["text", "markdown"] {
        let run = play_with_milestones(&bench, format);
        let is_row = |line: &&str| format == "text" || line.starts_with('|');
        let lines: Vec<_> = run.output.lines().filter(is_row).collect();
        for result in &results {
            assert_line_of_game(&lines, &words_about(result));
        }
    }
}

/// Standard error gets a line of its own for every game.
#[test]
fn every_game_is_told_on_standard_error() {
    let limits = ["--seeds", "1938..1939", "--round-limit", "1"];
    let run = play_two_seats(&ToolBench::new(), &limits);
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    for seed in ["1938", "1939"] {
        let is_told = run.diagnostics.lines().any(|line| line.contains(seed));
        assert!(is_told, "{seed}: {}", run.diagnostics);
    }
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
    let result = parse_output::<Vec<PlayResult>>(&run).remove(0);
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
    let record = parse_output::<Vec<PlayResult>>(&run).remove(0).record;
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
    assert_eq!(
        record,
        Ok(parse_output::<Vec<PlayResult>>(&json_run).remove(0).record)
    );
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
    assert_eq!(parse_output::<Vec<PlayResult>>(&run).len(), 1);
    assert_tells(&run.diagnostics, &["red+blue+1938"]);
}

/// A forfeit that a repetition need not show is marked, and the run exits with code 1.
#[cfg(unix)]
#[test]
fn forfeit_that_may_not_recur_is_marked() {
    let bench = ToolBench::new();
    let seat = format!("corpse={}", path_text(&write_dead_seat(&bench.directory)));
    let run = bench.play(&["--seeds", "1938", "--allies", "self", "--axis", &seat]);
    assert_eq!(run.exit_code, Some(1));
    assert_tells(&run.output, &["corpse", "Start", "may not recur"]);
}

/// A forfeit that every repetition shows is told with its code and message, and is not marked.
#[cfg(unix)]
#[test]
fn repeatable_forfeit_is_told_without_the_mark() {
    let bench = ToolBench::new();
    let program = write_stuck_seat(&bench.directory, &job(small_war()));
    let seat = path_text(&program);
    let run = bench.play(&["--seeds", "1939", "--allies", seat, "--axis", "self"]);
    assert_eq!(run.exit_code, Some(1));
    assert_tells(&run.output, &["stuck", "AiError", "STUCK", "out of ideas"]);
    assert!(!run.output.contains("may not recur"), "{}", run.output);
}

/// The time limit of an exchange is the asked one.
#[cfg(unix)]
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
        "5",
        "--allies",
        path_text(&program),
        "--axis",
        "self",
    ]);
    assert_eq!(run.exit_code, Some(1));
    let record = parse_output::<Vec<PlayResult>>(&run).remove(0).record;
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
#[cfg(unix)]
#[test]
fn diagnostics_of_a_seat_carry_its_name() {
    let bench = ToolBench::new();
    let complaints = "echo 'first complaint' >&2\necho 'second complaint' >&2";
    let program = write_forwarding_seat(&bench.directory, "program", complaints);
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
        let (before, _) = line
            .split_once(complaint)
            .expect("the line was found by it");
        assert!(before.contains("grumbler"), "{line}");
    }
}

/// A program without a given name is called after its file, made to fit the pattern of names.
#[cfg(unix)]
#[test]
fn unnamed_program_is_called_after_its_file() {
    let bench = ToolBench::new();
    let cases: [(&str, Option<&str>); 2] =
        [("my-seat.v2", Some("my-seat.v2")), (".odd + seat", None)];
    for (file_name, expected) in cases {
        let program = write_forwarding_seat(&bench.directory, file_name, "");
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
        let name = parse_output::<Vec<PlayResult>>(&run)
            .remove(0)
            .record
            .allies_entry;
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

/// A scenario that is packed as an archive gives the same games as its directory.
#[test]
fn archive_is_played_like_its_directory() {
    let mut bench = ToolBench::new();
    let arguments = ["--seeds", "1938", "--format", "json"];
    let directory_run = play_two_seats(&bench, &arguments);
    let archive = bench.directory.path().join("border_war.openhex");
    scenario_schema::pack_dir_to_openhex(&bench.scenario, &archive)
        .expect("fixture: the pack is packed");
    bench.scenario = archive;
    let archive_run = play_two_seats(&bench, &arguments);
    assert_eq!(
        archive_run.exit_code,
        Some(0),
        "{}",
        archive_run.diagnostics
    );
    assert_eq!(archive_run.output, directory_run.output);
}
