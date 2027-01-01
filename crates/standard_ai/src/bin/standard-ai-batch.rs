//! Command-line tool that plays a batch of AI-versus-AI games on one scenario.

/// Parses the arguments, runs the batch and exits with its code.
#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    use clap::Parser;
    use standard_ai::cli::{BatchArguments, run};

    let arguments = BatchArguments::parse();
    run(&arguments, &mut std::io::stdout(), &mut std::io::stderr()).into()
}

/// Does nothing: the tool is native only.
#[cfg(target_arch = "wasm32")]
fn main() {}
