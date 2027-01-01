//! Builds of `ai-gym build` that share a work directory take turns (design §2.6; G-7).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::thread;

use common::scratch::{ScratchDirectory, path_text};
use common::scratch_repository::ScratchRepository;
use common::tool::run_tool;

/// Of two builds that start together both succeed, and the one that finds the lock taken says once
/// that it is waiting.
#[test]
fn build_that_finds_the_lock_taken_says_that_it_is_waiting() {
    let (repository, work_dir) = (ScratchRepository::new(), ScratchDirectory::new());
    let arguments = [
        "build",
        "--rev",
        "main",
        "--repository",
        path_text(repository.path()),
        "--work-dir",
        path_text(work_dir.path()),
    ];
    let runs = thread::scope(|scope| {
        [(); 2]
            .map(|()| scope.spawn(|| run_tool(&arguments)))
            .map(|build| build.join().expect("the build does not panic"))
    });
    for run in &runs {
        assert_eq!(run.exit_code, Some(0), "{}", run.diagnostics);
    }
    let diagnostics = runs.map(|run| run.diagnostics).concat();
    let waiting_lines = diagnostics.lines().filter(|line| line.contains("waiting"));
    assert_eq!(waiting_lines.count(), 1, "{diagnostics}");
}
