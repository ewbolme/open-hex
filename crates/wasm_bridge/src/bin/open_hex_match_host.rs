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

use tactical_executor::{HostProgramMode, host_program_mode, write_abi_version};
use wasm_bridge::run_match_host;

/// Writes one line to standard error. A standard error that cannot be written is ignored,
/// because the exit code already tells the failure and the program must not panic over it.
fn report(message: &str) {
    let _ = writeln!(io::stderr(), "open-hex-match-host: {message}");
}

/// Runs the program: exit code 0 after `shutdown` or the end of the input, 1 when standard
/// input or output fails, 2 for invalid arguments.
fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let served = match host_program_mode(&arguments) {
        Some(HostProgramMode::PrintAbiVersion) => write_abi_version(io::stdout().lock()),
        Some(HostProgramMode::ServeRequests) => {
            run_match_host(io::stdin().lock(), io::stdout().lock(), io::stderr().lock())
        }
        None => {
            report("invalid arguments; usage: open-hex-match-host [--abi-version]");
            return ExitCode::from(2);
        }
    };
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report(&error.to_string());
            ExitCode::from(1)
        }
    }
}
