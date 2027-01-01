//! The library side of the `regenerate-map` command.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use crate::map_derivation::{MapDerivationError, derive_map_json};
use crate::map_source::{MalformedSource, MapSource, MapSourceText};

/// Why `data/map.json` was not rewritten.
#[derive(Debug, thiserror::Error)]
pub enum RegenerateMapError {
    /// The map source is malformed; the message names the source line.
    #[error(transparent)]
    MalformedSource(#[from] MalformedSource),
    /// The map cannot be derived from the source.
    #[error(transparent)]
    Derivation(#[from] MapDerivationError),
    /// The derived map could not be written.
    #[error(
        "cannot write data/map.json: {0}; check that the pack's data folder exists and is writable"
    )]
    Write(#[from] io::Error),
}

/// Rewrites `data/map.json` below `pack_directory` from `source` and changes no other file.
///
/// # Errors
///
/// Returns [`RegenerateMapError`] when the source is malformed, the derivation fails or the file
/// cannot be written. Every failure leaves the existing file as it was.
pub fn regenerate_map(
    source: &MapSourceText,
    pack_directory: &Path,
) -> Result<(), RegenerateMapError> {
    let map_json = derive_map_json(&MapSource::parse(source)?)?;
    replace_file(&pack_directory.join("data/map.json"), &map_json)?;
    Ok(())
}

/// Replaces a file in one step, so that a failed write cannot leave half of the new content.
fn replace_file(path: &Path, content: &[u8]) -> io::Result<()> {
    let unfinished_path = path.with_extension("json.unfinished");
    let outcome =
        fs::write(&unfinished_path, content).and_then(|()| fs::rename(&unfinished_path, path));
    if outcome.is_err() {
        // The first failure is the one to report, not a leftover that cannot be removed.
        let _ = fs::remove_file(&unfinished_path);
    }
    outcome
}

/// Runs the `regenerate-map` command on `pack_directory` and returns its exit status: `0` on
/// success, or `1` after writing the failure to `messages`.
pub fn run_regenerate_map(
    source: &MapSourceText,
    pack_directory: &Path,
    messages: &mut impl Write,
) -> u8 {
    match regenerate_map(source, pack_directory) {
        Ok(()) => 0,
        Err(failure) => {
            // The exit status still reports the failure when the message cannot be written.
            let _ = writeln!(messages, "{failure}");
            let _ = writeln!(messages, "data/map.json was left as it was.");
            1
        }
    }
}
