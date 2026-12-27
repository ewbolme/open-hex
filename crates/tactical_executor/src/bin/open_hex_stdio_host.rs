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

//! Thin CLI entry point for the feature-gated `open-hex-stdio-host` JSON-lines engine host
//! (`design.md` §2.3.4 #3).

use std::ffi::OsString;
use std::io::{self, Write};
use std::process::ExitCode;

use tactical_executor::{PROTOCOL_ABI_VERSION, run_stdio_host};

/// Static stderr usage diagnostic emitted when invalid CLI arguments are passed (exit `2`).
const USAGE_ERROR: &str =
    "open-hex-stdio-host: invalid arguments; usage: open-hex-stdio-host [--abi-version]";

/// Static stderr diagnostic emitted when `--abi-version` fails while writing to stdout (exit `1`).
const STDOUT_IO_ERROR: &str = "open-hex-stdio-host: fatal stdio I/O failure while writing stdout";

/// Parsed CLI operating mode for `open-hex-stdio-host`.
enum CliMode {
    /// Run interactive JSON-lines stdio transport loop.
    StdioLoop,
    /// Print `<PROTOCOL_ABI_VERSION>\n` to stdout and exit `0`.
    PrintAbiVersion,
}

/// Parses command-line arguments after `argv[0]` into a [`CliMode`].
fn parse_cli_mode(arguments: &[OsString]) -> Result<CliMode, ()> {
    match arguments {
        [] => Ok(CliMode::StdioLoop),
        [flag] if flag.to_str() == Some("--abi-version") => Ok(CliMode::PrintAbiVersion),
        _ => Err(()),
    }
}

/// Writes `<PROTOCOL_ABI_VERSION>\n` to `writer` and flushes cleanly.
fn write_abi_version<W: Write>(mut writer: W) -> io::Result<()> {
    writeln!(writer, "{PROTOCOL_ABI_VERSION}")?;
    writer.flush()
}

/// Parses CLI arguments and runs either `--abi-version` output or the stdio JSON-lines loop.
fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let mode = match parse_cli_mode(&arguments) {
        Ok(parsed_mode) => parsed_mode,
        Err(()) => {
            eprintln!("{USAGE_ERROR}");
            return ExitCode::from(2);
        }
    };

    match mode {
        CliMode::PrintAbiVersion => {
            let stdout = io::stdout();
            if write_abi_version(stdout.lock()).is_err() {
                eprintln!("{STDOUT_IO_ERROR}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        CliMode::StdioLoop => {
            let stdin = io::stdin();
            let stdout = io::stdout();
            if let Err(error) = run_stdio_host(stdin.lock(), stdout.lock()) {
                eprintln!("open-hex-stdio-host: {error}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
    }
}
