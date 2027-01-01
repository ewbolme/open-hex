//! `ai-gym tournament`: output forms and exit codes (design §2.2.5).

#![cfg(all(unix, not(target_arch = "wasm32")))]

mod common;

use ai_gym::TournamentTable;
use common::milestones::BORDER_MILESTONES;
use common::scenario::{SCENARIO_ID, small_war, static_scenario};
use common::scratch::path_text;
use common::scratch_repository::{RULES_SOURCE, ScratchRepository, rules_source};
use common::seat_programs::{write_dead_seat, write_idle_seat};
use common::tool::{ToolBench, ToolRun, assert_tells, parse_output};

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

/// With a milestone file the self-play tells every milestone and each failed check.
#[test]
fn self_play_tells_milestones_and_failed_checks() {
    let bench = ToolBench::new();
    let milestones = bench.directory.write("milestones.toml", BORDER_MILESTONES);
    let idler = format!("idler={}", path_text(&write_idle_seat(&bench.directory)));
    for format in ["text", "markdown"] {
        let run = bench.tournament(&[
            "--entry",
            &idler,
            "--seeds",
            "1938",
            "--format",
            format,
            "--milestones",
            path_text(&milestones),
        ]);
        assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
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

/// Runs a tournament in the output form `format` with an entry whose revision does not resolve.
fn run_with_unknown_revision(format: &str) -> ToolRun {
    let repository = ScratchRepository::new();
    let run = ToolBench::new().tournament(&[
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
    let table: TournamentTable = parse_output(&run_with_unknown_revision("json"));
    assert_eq!(table.games.len(), 1);
    assert_eq!(table.excluded.len(), 1);
    assert!(
        table.excluded[0].entry.contains("no-such-branch"),
        "{:?}",
        table.excluded
    );
}

/// Text and Markdown tell an entry that was left out with the reason.
#[test]
fn excluded_entry_is_told_with_its_reason() {
    let table: TournamentTable = parse_output(&run_with_unknown_revision("json"));
    let excluded = &table.excluded[0];
    for format in ["text", "markdown"] {
        let run = run_with_unknown_revision(format);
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
