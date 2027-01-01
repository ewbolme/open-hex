//! Build script: packs `scenarios/europe_atlantic` into one `.openhex` archive in Cargo's output
//! directory, so that `recorded::PACK_ARCHIVE` always holds the pack as it is on disk.

use std::env;
use std::path::{Path, PathBuf};

/// Packs the released pack and tells Cargo to run again when the pack changes.
///
/// A pack that `scenario_schema` refuses stops the build with its diagnostics, because every
/// check of the harness needs a loadable pack.
fn main() {
    let manifest_directory = PathBuf::from(required_variable("CARGO_MANIFEST_DIR"));
    let pack_directory = manifest_directory.join("../../scenarios/europe_atlantic");
    let archive_path = Path::new(&required_variable("OUT_DIR")).join("europe_atlantic.openhex");
    println!("cargo:rerun-if-changed={}", pack_directory.display());
    if let Err(error) = scenario_schema::pack_dir_to_openhex(&pack_directory, &archive_path) {
        panic!(
            "cannot pack {}: {error}; run the open-hex-scenario validate command on it",
            pack_directory.display()
        );
    }
}

/// Reads an environment variable that Cargo always sets for a build script.
fn required_variable(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("Cargo did not set {name}"))
}
