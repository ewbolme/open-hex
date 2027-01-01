//! Git commands that can act only on the scratch repository they are given.

use std::path::Path;
use std::process::{Command, Output};

use super::scratch::path_text;

/// Variables that tell git where a repository, its files and its settings are. Git sets some of
/// them for its hooks, and they count before the current directory.
const LOCATION_VARIABLES: [&str; 14] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
    "GIT_CEILING_DIRECTORIES",
    "GIT_DISCOVERY_ACROSS_FILESYSTEM",
    "GIT_SHALLOW_FILE",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
];

/// The null device of the system, which git reads as a file without settings.
const NULL_DEVICE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

/// Lets `command`, and every git that it starts, find a repository only by directory.
pub fn forget_repository(command: &mut Command) -> &mut Command {
    for variable in LOCATION_VARIABLES {
        command.env_remove(variable);
    }
    command
}

/// Makes an empty repository with the branch `main` in `directory`.
pub fn init_repository(directory: &Path) {
    let arguments = ["init", "--quiet", "--initial-branch", "main"];
    run(git().args(arguments).arg(directory));
}

/// Runs git with `arguments` on the repository in `directory` and returns its output.
///
/// The repository is named outright, so that git never looks for another one.
pub fn run_git(directory: &Path, arguments: &[&str]) -> String {
    let repository = directory.join(".git");
    assert!(repository.is_dir(), "fixture: a scratch repository");
    let output = run(git()
        .current_dir(directory)
        .args(["--git-dir", path_text(&repository)])
        .args(["--work-tree", path_text(directory)])
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.org"])
        .args(arguments));
    String::from_utf8(output.stdout).expect("fixture: git prints text")
}

/// Prepares git without the user's own settings and without a repository of its surroundings.
fn git() -> Command {
    let mut command = Command::new("git");
    forget_repository(&mut command)
        .env("GIT_CONFIG_GLOBAL", NULL_DEVICE)
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
}

/// Runs `command`, which must succeed.
fn run(command: &mut Command) -> Output {
    let output = command.output().expect("fixture: the git program");
    assert!(output.status.success(), "fixture: {command:?} {output:?}");
    output
}
