//! `ai-gym tournament`: output forms and exit codes (design §2.2.5).

#![cfg(all(unix, not(target_arch = "wasm32")))]

mod common;

use ai_gym::{GameLine, TournamentTable};
use common::milestones::BORDER_MILESTONES;
use common::scenario::{SCENARIO_ID, small_war, static_scenario};
use common::scratch::path_text;
use common::scratch_repository::{RULES_SOURCE, ScratchRepository, rules_source};
use common::seat_programs::{write_dead_seat, write_idle_seat, write_idle_seat_that_quits_as_axis};
use common::tool::{
    GameWords, ToolBench, ToolRun, assert_line_of_game, assert_line_with_words, assert_tells,
    assert_tells_idle_powers, lines_with_words, parse_output, words_about_game,
};

/// Two seats of this build and a seed.
const TWO_ENTRIES: [&str; 6] = [
    "--entry",
    "red=self",
    "--entry",
    "blue=self",
    "--seeds",
    "1938",
];

/// The JSON output is the table of the library, whatever the number of workers.
#[test]
fn json_output_is_the_table() {
    let bench = ToolBench::new();
    let with_workers = |workers| {
        bench.tournament(
            &[
                &TWO_ENTRIES[..],
                &["--format", "json", "--workers", workers],
            ]
            .concat(),
        )
    };
    let run = with_workers("1");
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    let table: TournamentTable = parse_output(&run);
    assert_eq!(table.scenario_id, SCENARIO_ID);
    assert_eq!(table.seeds, [1938]);
    assert_eq!(table.games.len(), 4);
    assert_eq!(table.entries[0].source, "self");
    assert_eq!(table.entries[0].ai_version, Some(standard_ai::AI_VERSION));
    assert_eq!(run.output, with_workers("3").output);
}

/// A candidate limits the games to its own.
#[test]
fn candidate_limits_the_games() {
    let run = ToolBench::new().tournament(
        &[
            &TWO_ENTRIES[..],
            &["--candidate", "blue", "--format", "json"],
        ]
        .concat(),
    );
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    assert_eq!(parse_output::<TournamentTable>(&run).games.len(), 3);
}

/// Text and Markdown start with the header of the run and tell of the missing commit, the seeds
/// won and the checks that did not run.
#[test]
fn text_and_markdown_tell_the_header_and_the_pairing() {
    let bundle_hash = static_scenario(small_war()).bundle_hash().to_hex();
    let bench = ToolBench::new();
    for format in ["text", "markdown"] {
        let run = bench.tournament(&[&TWO_ENTRIES[..], &["--format", format]].concat());
        assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
        let header: String = run.output.lines().take(3).collect();
        assert_tells(&header, &[SCENARIO_ID]);
        assert_tells(
            &run.output,
            &[
                &bundle_hash[..6],
                "unknown",
                "1938",
                "red",
                "blue",
                "seeds won",
                "no thresholds given: checks not run",
            ],
        );
        let is_table = run.output.lines().any(|line| line.starts_with('|'));
        assert_eq!(is_table, format == "markdown", "{format}");
    }
}

/// Text and Markdown tell each entry on a line of its own with its name, its source, its AI version
/// and that its commit is not known.
#[test]
fn text_and_markdown_tell_each_entry_in_the_header() {
    let bench = ToolBench::new();
    let ai_version = standard_ai::AI_VERSION.to_string();
    for format in ["text", "markdown"] {
        let run = bench.tournament(&[&TWO_ENTRIES[..], &["--format", format]].concat());
        let lines: Vec<_> = run.output.lines().collect();
        for name in ["red", "blue"] {
            let words = [name, "self", &ai_version, "unknown"].map(str::to_owned);
            assert_line_with_words(&lines, &words);
        }
    }
}

/// Plays one seed between an idle entry and one that quits as the Axis, in the output form
/// `format`. The second entry wins the only complete game of the pairing by two points.
fn run_with_an_incomplete_game(bench: &ToolBench, format: &str) -> ToolRun {
    let idle_seat = write_idle_seat(&bench.directory);
    let quitting_seat = write_idle_seat_that_quits_as_axis(&bench.directory, &[1938]);
    let idler = format!("idler={}", path_text(&idle_seat));
    let quitter = format!("quitter={}", path_text(&quitting_seat));
    let run = bench.tournament(&[
        "--entry", &idler, "--entry", &quitter, "--seeds", "1938", "--format", format,
    ]);
    assert_eq!(run.exit_code, Some(1), "{}", run.diagnostics);
    run
}

/// Text and Markdown tell the margin of a pairing with its sign and the seeds that each entry won,
/// the first entry first.
#[test]
fn text_and_markdown_tell_the_figures_of_a_pairing() {
    let bench = ToolBench::new();
    for format in ["text", "markdown"] {
        let run = run_with_an_incomplete_game(&bench, format);
        let is_part_of_a_figure =
            |character: char| character.is_alphanumeric() || ['-', '–'].contains(&character);
        let figures: Vec<_> = run
            .output
            .split(|character: char| !is_part_of_a_figure(character))
            .collect();
        for (figure, spellings) in [
            ("pairing margin", &["-2"][..]),
            ("seeds won", &["0–1", "0-1"]),
        ] {
            let is_told = spellings.iter().any(|value| figures.contains(value));
            assert!(is_told, "{format}, {figure}:\n{}", run.output);
        }
    }
}

/// Text and Markdown name the incomplete game of a pairing by its seats and seed. Three other lines
/// hold them too: those of the two games between the entries and that of the forfeit.
#[test]
fn text_and_markdown_name_the_incomplete_game_of_a_pairing() {
    let bench = ToolBench::new();
    let game_words = ["idler", "quitter", "1938"].map(str::to_owned);
    for format in ["text", "markdown"] {
        let run = run_with_an_incomplete_game(&bench, format);
        let lines: Vec<_> = run.output.lines().collect();
        let naming_lines = lines_with_words(&lines, &game_words);
        assert!(naming_lines.len() > 3, "{format}:\n{}", run.output);
    }
}

/// Lists what the line of `game` in a tournament must tell.
fn words_about_line(game: &GameLine) -> GameWords {
    words_about_game(
        [&game.allies, &game.axis],
        game.seed,
        &game.outcome,
        game.final_round,
        [
            game.allies_final_victory_points,
            game.axis_final_victory_points,
        ],
    )
}

/// Text and Markdown tell each game of a tournament on a line of its own with its values.
#[test]
fn text_and_markdown_tell_each_game_with_its_values() {
    let bench = ToolBench::new();
    let table: TournamentTable = parse_output(&run_with_an_incomplete_game(&bench, "json"));
    assert_eq!(table.games.len(), 4);
    for format in ["text", "markdown"] {
        let run = run_with_an_incomplete_game(&bench, format);
        let lines: Vec<_> = run.output.lines().collect();
        for game in &table.games {
            assert_line_of_game(&lines, &words_about_line(game));
        }
    }
}

/// Plays two seeds of an idle entry against itself with [`BORDER_MILESTONES`] in the output form
/// `format`.
fn run_idle_self_play(bench: &ToolBench, format: &str) -> ToolRun {
    let milestones = bench.directory.write("milestones.toml", BORDER_MILESTONES);
    let idler = format!("idler={}", path_text(&write_idle_seat(&bench.directory)));
    let run = bench.tournament(&[
        "--entry",
        &idler,
        "--seeds",
        "1938..1939",
        "--format",
        format,
        "--milestones",
        path_text(&milestones),
    ]);
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    run
}

/// With a milestone file the self-play tells every milestone and each failed check.
#[test]
fn self_play_tells_milestones_and_failed_checks() {
    let bench = ToolBench::new();
    for format in ["text", "markdown"] {
        let run = run_idle_self_play(&bench, format);
        assert_tells(
            &run.output,
            &[
                "B-1",
                "The Allies hold London after the first round",
                "B-2",
                "Germany capitulates at once",
                "rear_idle_units",
                "33",
            ],
        );
        assert!(!run.output.contains("checks not run"), "{}", run.output);
    }
}

/// The self-play tells in how many games each milestone was met, how many checks applied, passed
/// and did not apply, and the power, value and limit of each failed check.
#[test]
fn self_play_tells_its_figures() {
    let bench = ToolBench::new();
    for format in ["text", "markdown"] {
        let run = run_idle_self_play(&bench, format);
        let lines: Vec<_> = run.output.lines().collect();
        for figures in [["B", "1", "2"], ["B", "2", "0"], ["8", "4", "20"]] {
            assert_line_with_words(&lines, &figures.map(str::to_owned));
        }
        assert_tells_idle_powers(&lines);
    }
}

/// The self-play names its incomplete game by the seed. The seed 1938, on which the entry quits,
/// then stands in two lines more than the finished seed: that of the forfeit and that of the
/// self-play.
#[test]
fn self_play_names_its_incomplete_game() {
    let bench = ToolBench::new();
    let quitting_seat = write_idle_seat_that_quits_as_axis(&bench.directory, &[1938]);
    let quitter = format!("quitter={}", path_text(&quitting_seat));
    for format in ["text", "markdown"] {
        let run = bench.tournament(&[
            "--entry",
            &quitter,
            "--seeds",
            "1938..1939",
            "--format",
            format,
        ]);
        assert_eq!(run.exit_code, Some(1), "{}", run.diagnostics);
        let lines: Vec<_> = run.output.lines().collect();
        let [quit, finished] =
            ["1938", "1939"].map(|seed| lines_with_words(&lines, &[seed.to_owned()]).len());
        assert!(quit >= finished + 2, "{format}:\n{}", run.output);
    }
}

/// A forfeited game gives exit code 1 and is told with side, entry and fault.
#[test]
fn forfeit_gives_exit_code_one() {
    let bench = ToolBench::new();
    let corpse = format!("corpse={}", path_text(&write_dead_seat(&bench.directory)));
    let run_as = |format| {
        bench.tournament(&[
            "--entry", "self", "--entry", &corpse, "--seeds", "1938", "--format", format,
        ])
    };
    for format in ["text", "markdown"] {
        let run = run_as(format);
        assert_eq!(run.exit_code, Some(1), "{format}");
        assert_tells(&run.output, &["corpse", "Start", "may not recur"]);
    }
    let json_run = run_as("json");
    assert_eq!(json_run.exit_code, Some(1));
    assert!(!parse_output::<TournamentTable>(&json_run).pairings[0].valid);
}

/// Text and Markdown say of an invalid pairing that its margin proves nothing, and do not say so
/// of a valid one.
#[test]
fn invalid_margin_is_told_to_prove_nothing() {
    let bench = ToolBench::new();
    let corpse = format!("corpse={}", path_text(&write_dead_seat(&bench.directory)));
    for (second_entry, is_invalid) in [(corpse.as_str(), true), ("blue=self", false)] {
        for format in ["text", "markdown"] {
            let run = bench.tournament(&[
                "--entry",
                "red=self",
                "--entry",
                second_entry,
                "--seeds",
                "1938",
                "--format",
                format,
            ]);
            let warns = run.output.contains("proves nothing");
            assert_eq!(warns, is_invalid, "{format}:\n{}", run.output);
        }
    }
}

/// A record that could not be written gives exit code 1 and is told in both forms.
#[test]
fn unwritten_record_is_told() {
    let bench = ToolBench::new();
    bench
        .directory
        .write("records/red+blue+1938.json/occupied", "");
    let record_dir = bench.directory.path().join("records");
    for format in ["text", "markdown"] {
        let flags = ["--record-dir", path_text(&record_dir), "--format", format];
        let run = bench.tournament(&[&TWO_ENTRIES[..], &flags].concat());
        assert_eq!(run.exit_code, Some(1), "{format}");
        assert_tells(&run.output, &["red+blue+1938"]);
    }
}

/// Runs a tournament in the output form `format` with an entry whose revision does not resolve in
/// `repository`.
fn run_with_unknown_revision(
    bench: &ToolBench,
    repository: &ScratchRepository,
    format: &str,
) -> ToolRun {
    let run = bench.tournament(&[
        "--entry",
        "self",
        "--entry",
        "rev:no-such-branch",
        "--seeds",
        "1938",
        "--format",
        format,
        "--repository",
        path_text(repository.path()),
    ]);
    assert_eq!(run.exit_code, Some(1), "{}", run.diagnostics);
    run
}

/// An entry that was left out gives exit code 1, although every game was played. It is named as it
/// was written when its revision does not resolve.
#[test]
fn excluded_entry_gives_exit_code_one() {
    let (bench, repository) = (ToolBench::new(), ScratchRepository::new());
    let run = run_with_unknown_revision(&bench, &repository, "json");
    let table: TournamentTable = parse_output(&run);
    assert_eq!(table.games.len(), 1);
    assert_eq!(table.excluded.len(), 1);
    assert!(
        table.excluded[0].entry.contains("no-such-branch"),
        "{:?}",
        table.excluded
    );
}

/// Text and Markdown tell an entry that was left out with the reason. All runs use one repository,
/// since the reason may name its path.
#[test]
fn excluded_entry_is_told_with_its_reason() {
    let (bench, repository) = (ToolBench::new(), ScratchRepository::new());
    let json_run = run_with_unknown_revision(&bench, &repository, "json");
    let table: TournamentTable = parse_output(&json_run);
    let excluded = &table.excluded[0];
    for format in ["text", "markdown"] {
        let run = run_with_unknown_revision(&bench, &repository, format);
        assert_tells(&run.output, &[&excluded.entry, &excluded.reason]);
    }
}

/// A revision without a given name is called after its commit.
#[test]
fn unnamed_revision_is_called_after_its_commit() {
    let repository = ScratchRepository::new();
    let commit = repository.head_commit();
    let run = ToolBench::new().tournament(&[
        "--entry",
        "rev:main",
        "--seeds",
        "1938",
        "--format",
        "json",
        "--repository",
        path_text(repository.path()),
    ]);
    let table: TournamentTable = parse_output(&run);
    assert_eq!(table.entries[0].name, format!("rev-{}", &commit[..12]));
    assert_eq!(table.entries[0].source, "rev:main");
}

/// The output says when the run's own tree is not what its baseline commit describes.
#[test]
fn uncommitted_changes_are_told_beside_the_baseline() {
    let repository = ScratchRepository::new();
    let commit = repository.head_commit();
    repository.write(RULES_SOURCE, &rules_source(2));
    let run = ToolBench::new().tournament(
        &[
            &TWO_ENTRIES[..],
            &["--repository", path_text(repository.path())],
        ]
        .concat(),
    );
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    assert_tells(
        &run.output,
        &[&commit[..12], "baseline has uncommitted changes"],
    );
}
