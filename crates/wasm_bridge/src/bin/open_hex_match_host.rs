#![cfg_attr(
    not(test),
    deny(
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

//! Entry point of `open-hex-match-host`, the native program that serves the envelope through the
//! dispatch core (design §2.3.5).

use std::ffi::OsString;
use std::io::{self, Write};
use std::process::ExitCode;

use tactical_executor::PROTOCOL_ABI_VERSION;
use wasm_bridge::run_match_host;

/// What the arguments ask the program to do.
enum ProgramMode {
    /// Serve requests from standard input.
    ServeRequests,
    /// Print the protocol version and end.
    PrintAbiVersion,
}

/// Reads the arguments after the program's name; `None` for arguments the program does not know.
fn program_mode(arguments: &[OsString]) -> Option<ProgramMode> {
    match arguments {
        [] => Some(ProgramMode::ServeRequests),
        [flag] if flag.to_str() == Some("--abi-version") => Some(ProgramMode::PrintAbiVersion),
        _ => None,
    }
}

/// Writes the protocol version and a line feed to `writer`.
fn write_abi_version<W: Write>(mut writer: W) -> io::Result<()> {
    writeln!(writer, "{PROTOCOL_ABI_VERSION}")?;
    writer.flush()
}

/// Runs the program: exit code 0 after `shutdown` or the end of the input, 1 when standard
/// input or output fails, 2 for invalid arguments.
fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let served = match program_mode(&arguments) {
        Some(ProgramMode::PrintAbiVersion) => write_abi_version(io::stdout().lock()),
        Some(ProgramMode::ServeRequests) => {
            run_match_host(io::stdin().lock(), io::stdout().lock(), io::stderr().lock())
        }
        None => {
            eprintln!(
                "open-hex-match-host: invalid arguments; usage: open-hex-match-host [--abi-version]"
            );
            return ExitCode::from(2);
        }
    };
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("open-hex-match-host: {error}");
            ExitCode::from(1)
        }
    }
}
