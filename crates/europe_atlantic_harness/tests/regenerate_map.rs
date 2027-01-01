//! The library side of `regenerate-map`, with its exit status and message, run on a
//! scratch directory (design §2.4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::fs;
use std::path::PathBuf;

use common::scratch_directory::ScratchDirectory;
use common::small_source::{parsed, small_source_text};
use europe_atlantic_harness::{
    MapDerivationError, MapSourceText, RegenerateMapError, derive_map_json, regenerate_map,
    run_regenerate_map,
};

/// Text of a map file that no longer matches its source.
const OUTDATED_MAP: &str = "outdated";

/// Creates a pack directory with an outdated map and one hand-written file.
fn outdated_pack(label: &str) -> (ScratchDirectory, PathBuf) {
    let pack = ScratchDirectory::new(label);
    let map_path = pack.path().join("data/map.json");
    fs::create_dir_all(pack.path().join("data")).expect("create the data directory");
    fs::write(&map_path, OUTDATED_MAP).expect("write the outdated map");
    fs::write(pack.path().join("data/weather.toml"), "# by hand\n").expect("write the weather");
    (pack, map_path)
}

/// Returns the small source with a rail line that runs into the sea.
fn underivable_source() -> MapSourceText {
    let mut source = small_source_text();
    source.lines = "rail | bay_line | - | - | London ; 2,3\n".to_owned();
    source
}

/// Returns the small source with an unknown character in the third row of its terrain.
fn malformed_source() -> MapSourceText {
    let mut source = small_source_text();
    source.terrain = source.terrain.replace('^', "?");
    source
}

/// Asserts that the failure is the waypoint on the sea and not a malformed source.
fn assert_derivation_fails(outcome: Result<(), RegenerateMapError>) {
    assert!(
        matches!(
            outcome,
            Err(RegenerateMapError::Derivation(
                MapDerivationError::WaypointOnSea { .. }
            ))
        ),
        "{outcome:?}"
    );
}

/// Checks that the map file is replaced by the derived map.
#[test]
fn regenerate_map_writes_the_derived_map() {
    let (pack, map_path) = outdated_pack("writes");
    let source = small_source_text();
    regenerate_map(&source, pack.path()).expect("the small source is sound");
    let derived = derive_map_json(&parsed(&source)).expect("the small map can be derived");
    assert_eq!(fs::read(map_path).expect("read the new map"), derived);
}

/// Checks that the command leaves the rest of the pack alone.
#[test]
fn regenerate_map_changes_no_other_file() {
    let (pack, _) = outdated_pack("no_other_file");
    regenerate_map(&small_source_text(), pack.path()).expect("the small source is sound");
    let mut names: Vec<_> = fs::read_dir(pack.path().join("data"))
        .expect("list the data directory")
        .map(|entry| entry.expect("read a directory entry").file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["map.json", "weather.toml"]);
    let weather = fs::read_to_string(pack.path().join("data/weather.toml"));
    assert_eq!(weather.expect("read the weather"), "# by hand\n");
}

/// Checks the command's exit status on success.
#[test]
fn run_regenerate_map_returns_0_when_the_map_is_written() {
    let (pack, _) = outdated_pack("status_0");
    let exit_status = run_regenerate_map(&small_source_text(), pack.path(), &mut Vec::new());
    assert_eq!(exit_status, 0);
}

/// Checks the command's exit status on failure, and that its message names the table and line.
#[test]
fn run_regenerate_map_returns_1_and_names_the_line_of_a_malformed_source() {
    let (pack, _) = outdated_pack("status_1");
    let mut messages = Vec::new();
    let exit_status = run_regenerate_map(&malformed_source(), pack.path(), &mut messages);
    let messages = String::from_utf8(messages).expect("the message is text");
    assert_eq!(exit_status, 1);
    assert!(messages.contains("terrain, line 3"), "{messages}");
}

/// Checks that the old map survives a malformed source.
#[test]
fn regenerate_map_keeps_the_old_map_when_the_source_is_malformed() {
    let (pack, map_path) = outdated_pack("malformed");
    let outcome = regenerate_map(&malformed_source(), pack.path());
    assert!(
        matches!(&outcome, Err(RegenerateMapError::MalformedSource(fault)) if fault.line == 3),
        "{outcome:?}"
    );
    let map = fs::read_to_string(map_path).expect("read the old map");
    assert_eq!(map, OUTDATED_MAP);
}

/// Checks that a failed derivation is reported as such.
#[test]
fn regenerate_map_reports_a_failed_derivation() {
    let (pack, _) = outdated_pack("underivable");
    assert_derivation_fails(regenerate_map(&underivable_source(), pack.path()));
}

/// Checks that the old map survives a source that cannot be derived.
#[test]
fn regenerate_map_keeps_the_old_map_when_the_derivation_fails() {
    let (pack, map_path) = outdated_pack("keeps_old");
    assert_derivation_fails(regenerate_map(&underivable_source(), pack.path()));
    let map = fs::read_to_string(map_path).expect("read the old map");
    assert_eq!(map, OUTDATED_MAP);
}

/// Checks the exit status and the message when the map cannot be written.
#[test]
fn run_regenerate_map_returns_1_with_a_message_when_the_data_folder_is_missing() {
    let pack = ScratchDirectory::new("no_data_folder");
    let mut messages = Vec::new();
    let exit_status = run_regenerate_map(&small_source_text(), pack.path(), &mut messages);
    assert_eq!(exit_status, 1);
    assert!(!messages.is_empty(), "the failure is explained");
}

/// Checks that a map that cannot be written leaves no unfinished file.
#[test]
fn run_regenerate_map_leaves_no_file_behind_when_the_data_folder_is_missing() {
    let pack = ScratchDirectory::new("nothing_left");
    run_regenerate_map(&small_source_text(), pack.path(), &mut Vec::new());
    let mut entries = fs::read_dir(pack.path()).expect("list the pack directory");
    assert!(entries.next().is_none(), "the pack directory stays empty");
}
