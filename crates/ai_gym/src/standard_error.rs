//! Lines for the person who watches a run, on standard error.

use std::io::{self, Write};

/// Writes one line to standard error.
///
/// A closed standard error must not stop a run, so a failure to write is ignored. The line is
/// written in one piece, because several threads report at once.
pub(crate) fn report(line: &str) {
    let _ = io::stderr().write_all(format!("{line}\n").as_bytes());
}
