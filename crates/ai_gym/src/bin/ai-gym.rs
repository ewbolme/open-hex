//! Command-line tool `ai-gym`, which plays, compares and scores versions of the Standard AI.

/// Runs the tool on the arguments of the process.
#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    let arguments = <ai_gym::cli::Arguments as clap::Parser>::parse();
    std::process::ExitCode::from(ai_gym::cli::run(&arguments))
}

/// Does nothing: the tool is native only.
#[cfg(target_arch = "wasm32")]
fn main() {}
