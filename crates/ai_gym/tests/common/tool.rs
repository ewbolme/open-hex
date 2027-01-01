//! Runs of the real `ai-gym` program on a scratch pack.

use std::path::PathBuf;
use std::process::Command;

use sim_core::ScenarioBundle;

use super::pack::write_pack;
use super::scenario::small_war;
use super::scratch::{ScratchDirectory, path_text};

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
        Self::with_scenario(&small_war())
    }

    /// Writes `bundle` as the pack.
    pub fn with_scenario(bundle: &ScenarioBundle) -> Self {
        let directory = ScratchDirectory::new();
        let scenario = write_pack(&directory, "pack", bundle);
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
    run_command(Command::new(env!("CARGO_BIN_EXE_ai-gym")).args(arguments))
}

/// Runs `command` to its end.
pub fn run_command(command: &mut Command) -> ToolRun {
    let output = command.output().expect("fixture: the program starts");
    ToolRun {
        exit_code: output.status.code(),
        output: String::from_utf8(output.stdout).expect("the output is text"),
        diagnostics: String::from_utf8(output.stderr).expect("the diagnostics are text"),
    }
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
