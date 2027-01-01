//! Command-line tool `ai-gym`, which plays, compares and scores versions of the Standard AI.

/// Reports that the tool is not built yet, with an exit code that no command uses.
#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    eprintln!("ai-gym is not implemented yet");
    std::process::ExitCode::from(70)
}

/// Does nothing: the tool is native only.
#[cfg(target_arch = "wasm32")]
fn main() {}
