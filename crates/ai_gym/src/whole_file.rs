//! Files that are there whole or not at all.

use std::ffi::OsString;
use std::path::Path;
use std::{fs, io, process};

/// Writes `text` to the file at `path` in place of an older one. The older file stays as it is
/// until the new one is complete, also when the process is ended on the way.
///
/// # Errors
///
/// Returns the system's error. The older file is then unchanged.
pub(crate) fn write_whole_file(path: &Path, text: &str) -> io::Result<()> {
    // Another process that writes the same file must not share the unfinished one.
    let mut unfinished_name = path.file_name().map_or_else(OsString::new, OsString::from);
    unfinished_name.push(format!(".{}.unfinished", process::id()));
    let unfinished = path.with_file_name(unfinished_name);
    let written = fs::write(&unfinished, text).and_then(|()| fs::rename(&unfinished, path));
    if written.is_err() {
        // The first error is the one to tell.
        let _ = fs::remove_file(&unfinished);
    }
    written
}
