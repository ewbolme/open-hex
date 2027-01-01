//! Runs of the real `ai-gym` program on a scratch pack.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use ai_gym::{GameOutcome, ProcessSeat};
use serde::de::DeserializeOwned;

use super::git::forget_repository;
use super::pack::write_pack;
use super::scenario::small_war;
use super::scratch::{ScratchDirectory, path_text};

/// The program of this build.
pub const PROGRAM: &str = env!("CARGO_BIN_EXE_ai-gym");

/// What one run of the tool gave.
pub struct ToolRun {
    /// Exit code.
    pub exit_code: Option<i32>,
    /// Everything on standard output.
    pub output: String,
    /// Everything on standard error.
    pub diagnostics: String,
}

/// Directory with a pack, in which the tool is run without a repository around it.
pub struct ToolBench {
    /// Holds everything the tool reads and writes.
    pub directory: ScratchDirectory,
    /// The pack.
    pub scenario: PathBuf,
}

impl ToolBench {
    /// Writes the small war as the pack.
    pub fn new() -> Self {
        let directory = ScratchDirectory::new();
        let scenario = write_pack(&directory, "pack", &small_war());
        Self {
            directory,
            scenario,
        }
    }

    /// Runs `ai-gym play` with further `arguments`.
    pub fn play(&self, arguments: &[&str]) -> ToolRun {
        self.run_games("play", arguments)
    }

    /// Runs `ai-gym tournament` with further `arguments`.
    pub fn tournament(&self, arguments: &[&str]) -> ToolRun {
        self.run_games("tournament", arguments)
    }

    /// Runs a command that plays games. The scratch directory stands for the repository, which
    /// therefore has no commit, unless `arguments` name another one.
    fn run_games(&self, command: &str, arguments: &[&str]) -> ToolRun {
        let directory = path_text(self.directory.path());
        let work_dir = self.directory.path().join("work");
        let mut line = vec![command, "--scenario", path_text(&self.scenario)];
        line.extend(["--work-dir", path_text(&work_dir)]);
        if !arguments.contains(&"--repository") {
            line.extend(["--repository", directory]);
        }
        line.extend(arguments);
        run_tool(&line)
    }

    /// Runs `ai-gym score` with further `arguments`.
    pub fn score(&self, arguments: &[&str]) -> ToolRun {
        let mut line = vec!["score", "--scenario", path_text(&self.scenario)];
        line.extend(arguments);
        run_tool(&line)
    }
}

/// Runs the tool with the command line `arguments`.
pub fn run_tool(arguments: &[&str]) -> ToolRun {
    run_command(Command::new(PROGRAM).args(arguments))
}

/// Runs `command` to its end. It finds a repository only by directory.
pub fn run_command(command: &mut Command) -> ToolRun {
    let output = forget_repository(command)
        .output()
        .expect("fixture: the program starts");
    ToolRun {
        exit_code: output.status.code(),
        output: String::from_utf8(output.stdout).expect("the output is text"),
        diagnostics: String::from_utf8(output.stderr).expect("the diagnostics are text"),
    }
}

/// Reads the printed value of a run with `--format json`.
pub fn parse_output<Printed: DeserializeOwned>(run: &ToolRun) -> Printed {
    serde_json::from_str(&run.output).expect("the output is the JSON form of the result")
}

/// Starts a process seat of this build on the pack at `scenario`.
pub fn spawn_build_seat(entry_name: &str, scenario: &Path, seed: u64) -> ProcessSeat {
    ProcessSeat::spawn(
        entry_name,
        Path::new(PROGRAM),
        None,
        scenario,
        seed,
        Duration::from_secs(60),
    )
    .expect("the seat starts")
}

/// Asserts that `run` was refused for its arguments or files: exit code 2, a message, no result.
pub fn assert_refused(run: &ToolRun, case: &str) {
    assert_eq!(run.exit_code, Some(2), "{case}: {}", run.diagnostics);
    assert!(!run.diagnostics.trim().is_empty(), "{case}: no message");
    assert!(run.output.is_empty(), "{case}: {}", run.output);
}

/// Asserts that `text` holds every one of `tokens`.
pub fn assert_tells(text: &str, tokens: &[&str]) {
    for token in tokens {
        assert!(text.contains(token), "`{token}` is missing in:\n{text}");
    }
}

/// Asserts that one of `lines` holds every one of `words`, which stand between other characters
/// than letters and digits. A word that is listed twice has to be there twice, such as the name of
/// an entry that plays itself.
pub fn assert_line_with_words(lines: &[&str], words: &[String]) {
    let holds_all_words = |line: &&str| {
        let found: Vec<_> = line
            .split(|character: char| !character.is_alphanumeric())
            .collect();
        words.iter().all(|word| {
            let asked_times = words.iter().filter(|other| *other == word).count();
            found.iter().filter(|other| *other == word).count() >= asked_times
        })
    };
    assert!(
        lines.iter().any(holds_all_words),
        "no line with {words:?} in:\n{}",
        lines.join("\n")
    );
}

/// Lists what the line of a game must tell: the seats of the Allies and the Axis, the seed, a
/// victory with its side, the last round and the totals that the game has.
pub fn words_about_game(
    seats: [&str; 2],
    seed: u64,
    outcome: &GameOutcome,
    final_round: u32,
    totals: [Option<i64>; 2],
) -> Vec<String> {
    let mut words = seats.map(str::to_owned).to_vec();
    words.extend([seed.to_string(), final_round.to_string()]);
    words.extend(totals.iter().flatten().map(i64::to_string));
    if let GameOutcome::Victory { side } = outcome {
        words.extend([format!("{side:?}"), "win".to_owned()]);
    }
    words
}
