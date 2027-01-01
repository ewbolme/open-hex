//! Build script: packs `scenarios/europe_atlantic` into one `.openhex` archive in Cargo's output
//! directory, so that `recorded::PACK_ARCHIVE` always holds the pack as it is on disk.
//!
//! A pack that does not validate gives an empty archive and a warning instead of a failed build.
//! The `regenerate-map` command belongs to this package, and it must still build when the map file
//! that it repairs is the fault.

use std::path::{Path, PathBuf};
use std::{env, fs};

/// Packs the released pack and tells Cargo to run again when the pack changes.
///
/// When `scenario_schema` refuses the pack, the script prints the diagnostic as warnings and writes
/// an empty archive, with which the hash tests fail.
fn main() {
    let manifest_directory = PathBuf::from(required_variable("CARGO_MANIFEST_DIR"));
    let pack_directory = manifest_directory.join("../../scenarios/europe_atlantic");
    let archive_path = Path::new(&required_variable("OUT_DIR")).join("europe_atlantic.openhex");
    println!("cargo:rerun-if-changed={}", pack_directory.display());
    if let Err(error) = scenario_schema::pack_dir_to_openhex(&pack_directory, &archive_path) {
        warn_about_refused_pack(&pack_directory, &error.to_string());
        write_empty_archive(&archive_path);
    }
}

/// Prints why the pack was refused and what to run; Cargo shows only lines with its prefix.
fn warn_about_refused_pack(pack_directory: &Path, diagnostic: &str) {
    println!(
        "cargo:warning=cannot pack {}; the embedded archive is empty and the hash tests will fail",
        pack_directory.display()
    );
    for line in diagnostic.lines() {
        println!("cargo:warning={line}");
    }
    println!(
        "cargo:warning=if data/map.json is at fault, run the regenerate-map command; otherwise run \
         the open-hex-scenario validate command and correct the file it names"
    );
}

/// Writes an archive without content, which also replaces the archive of an earlier build.
fn write_empty_archive(archive_path: &Path) {
    if let Err(error) = fs::write(archive_path, []) {
        panic!("cannot write {}: {error}", archive_path.display());
    }
}

/// Reads an environment variable that Cargo always sets for a build script.
fn required_variable(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("Cargo did not set {name}"))
}
