//! `ai-gym build`: the printed program, the directories it uses and its exit codes (design
//! §2.2.5, §2.6; G-7).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::path::Path;
use std::process::Command;

use common::scratch::{ScratchDirectory, path_text};
use common::scratch_repository::{AI_MANIFEST, RULES_SOURCE, ScratchRepository};
use common::scratch_repository::{library_manifest, rules_source};
use common::tool::{PROGRAM, ToolRun, assert_tells, run_command, run_tool};

/// Builds `revision` of `repository` under `work_dir`.
fn build(repository: &ScratchRepository, work_dir: &ScratchDirectory, revision: &str) -> ToolRun {
    run_tool(&[
        "build",
        "--rev",
        revision,
        "--repository",
        path_text(repository.path()),
        "--work-dir",
        path_text(work_dir.path()),
    ])
}

/// Asserts that `run` printed the absolute path of a program below `directory` and nothing else.
///
/// Git names a repository by its canonical path, which a directory for temporary files need not
/// have, so the canonical forms are compared.
fn assert_built_below(run: &ToolRun, directory: &Path) {
    assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    let program = Path::new(run.output.trim_end());
    assert!(program.is_file(), "{}", run.output);
    assert!(program.is_absolute(), "{}", run.output);
    let canonical = |path: &Path| path.canonicalize().expect("the path exists");
    assert!(
        canonical(program).starts_with(canonical(directory)),
        "{}",
        run.output
    );
}

/// The path of the built seat is printed, also when the seat is reused.
#[test]
fn path_of_the_seat_is_printed() {
    let (repository, work_dir) = (ScratchRepository::new(), ScratchDirectory::new());
    let first = build(&repository, &work_dir, "main");
    assert_built_below(&first, work_dir.path());
    let second = build(&repository, &work_dir, "main");
    assert_eq!(second.exit_code, Some(0), "{}", second.diagnostics);
    assert_eq!(second.output, first.output);
}

/// The repository is the one around the current directory, and seats are built below its `target`.
#[test]
fn repository_and_work_directory_have_defaults() {
    let repository = ScratchRepository::new();
    let run = run_command(
        Command::new(PROGRAM)
            .current_dir(repository.path().join("crates/rules"))
            .args(["build", "--rev", "main"]),
    );
    assert_built_below(&run, &repository.path().join("target/ai-gym"));
}

/// A target directory in the environment is not used.
#[test]
fn target_directory_of_the_environment_is_not_used() {
    let (repository, work_dir) = (ScratchRepository::new(), ScratchDirectory::new());
    let other_target = repository.path().join("target/other");
    let run = run_command(
        Command::new(PROGRAM)
            .env("CARGO_TARGET_DIR", &other_target)
            .args(["build", "--rev", "main"])
            .args(["--repository", path_text(repository.path())])
            .args(["--work-dir", path_text(work_dir.path())]),
    );
    assert_built_below(&run, work_dir.path());
    assert!(!other_target.exists());
}

/// A seat that cannot be built gives exit code 1 and prints no path.
#[test]
fn seat_that_cannot_be_built_gives_exit_code_one() {
    let (repository, work_dir) = (ScratchRepository::new(), ScratchDirectory::new());
    let unknown = build(&repository, &work_dir, "no-such-branch");
    assert_eq!(unknown.exit_code, Some(1));
    assert!(unknown.output.is_empty());
    assert_tells(&unknown.diagnostics, &["no-such-branch"]);
    repository.write(RULES_SOURCE, &rules_source(2));
    let unclean = build(&repository, &work_dir, "main");
    assert_eq!(unclean.exit_code, Some(1));
    assert!(unclean.output.is_empty());
}

/// Files that are not part of the seat are told as a warning on standard error.
#[test]
fn files_that_are_not_applied_are_told() {
    let (repository, work_dir) = (ScratchRepository::new(), ScratchDirectory::new());
    let manifest = library_manifest("standard_ai");
    let changed = format!("{manifest}description = \"Changed\"\n");
    repository.write(AI_MANIFEST, &changed);
    repository.commit("a new manifest");
    let run = build(&repository, &work_dir, "HEAD~1");
    assert_built_below(&run, work_dir.path());
    assert_tells(&run.diagnostics, &["Cargo.toml"]);
}

/// A directory for intermediate output that the environment names is not used: there the builds of
/// different baselines would share compiled crates.
#[test]
fn build_directory_of_the_environment_is_not_used() {
    let (repository, work_dir) = (ScratchRepository::new(), ScratchDirectory::new());
    let other_build_dir = repository.path().join("target/other");
    let run = run_command(
        Command::new(PROGRAM)
            .env("CARGO_BUILD_BUILD_DIR", &other_build_dir)
            .args(["build", "--rev", "main"])
            .args(["--repository", path_text(repository.path())])
            .args(["--work-dir", path_text(work_dir.path())]),
    );
    assert_built_below(&run, work_dir.path());
    assert!(!other_build_dir.exists());
}
