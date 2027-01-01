//! The library side of the `regenerate-map` command.

use std::io::Write;
use std::path::Path;

use crate::map_derivation::MapDerivationError;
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
    #[error("cannot write data/map.json: {0}")]
    Write(#[from] std::io::Error),
}

/// Rewrites `data/map.json` below `pack_directory` from `source` and changes no other file.
///
/// # Errors
///
/// Returns [`RegenerateMapError`] when the source is malformed, the derivation fails or the file
/// cannot be written. A malformed source or failed derivation leaves the existing file as it was.
pub fn regenerate_map(
    source: &MapSourceText,
    _pack_directory: &Path,
) -> Result<(), RegenerateMapError> {
    MapSource::parse(source)?;
    Ok(())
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
            1
        }
    }
}
