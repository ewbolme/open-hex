//! Rewrites `scenarios/europe_atlantic/data/map.json` from the harness's map source.

/// Runs the command on the released pack and exits with its status.
#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    use europe_atlantic_harness::{MapSourceText, pack_directory, run_regenerate_map};

    let source = MapSourceText::embedded();
    run_regenerate_map(&source, &pack_directory(), &mut std::io::stderr()).into()
}

/// Does nothing: the command is native only.
#[cfg(target_arch = "wasm32")]
fn main() {}
