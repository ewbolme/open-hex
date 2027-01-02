//! What the arguments of a host program ask for, and the `--abi-version` answer, shared by
//! `open-hex-stdio-host` and the host programs of later cuts.

use std::ffi::OsString;
use std::io::{self, Write};

use crate::PROTOCOL_ABI_VERSION;

/// What the arguments of a host program ask it to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostProgramMode {
    /// Serve requests from standard input.
    ServeRequests,
    /// Print the protocol version and end.
    PrintAbiVersion,
}

/// Reads the arguments after the program's name: none serves requests, and `--abi-version` alone
/// prints the version. Returns `None` for any other arguments, which a program answers with its
/// usage text and exit code 2.
#[must_use]
pub fn host_program_mode(arguments: &[OsString]) -> Option<HostProgramMode> {
    match arguments {
        [] => Some(HostProgramMode::ServeRequests),
        [flag] if flag.to_str() == Some("--abi-version") => Some(HostProgramMode::PrintAbiVersion),
        _ => None,
    }
}

/// Writes [`PROTOCOL_ABI_VERSION`] and a line feed to `writer`, and flushes it.
///
/// # Errors
///
/// Returns the `std::io::Error` of a failed write or flush.
pub fn write_abi_version<W: Write>(mut writer: W) -> io::Result<()> {
    writeln!(writer, "{PROTOCOL_ABI_VERSION}")?;
    writer.flush()
}
