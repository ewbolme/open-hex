//! Rewrites `scenarios/europe_atlantic/data/map.json` from the harness's map source.

/// Regenerates the map and exits `0`, or reports the failure and exits `1`.
#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    use europe_atlantic_harness::{MapSourceText, pack_directory, regenerate_map};

    match regenerate_map(&MapSourceText::embedded(), &pack_directory()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("{failure}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Does nothing: the command is native only.
#[cfg(target_arch = "wasm32")]
fn main() {}
