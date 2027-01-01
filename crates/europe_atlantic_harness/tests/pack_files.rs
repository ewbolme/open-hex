//! The pack as files and as a manifest: its file list, its declarative nature, the absence of
//! floating-point numbers, and the manifest values (goal G-2, invariants INV-1 and INV-2, design
//! §2.2).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::released_pack;
use europe_atlantic_harness::pack_directory;
use scenario_schema::CalendarSpec;

/// Every file of the pack, in the order of `LoadedPack::files`.
const PACK_FILES: [&str; 12] = [
    "LICENSE",
    "README.md",
    "data/economy.toml",
    "data/events.toml",
    "data/factions.toml",
    "data/map.json",
    "data/oob.toml",
    "data/roles.toml",
    "data/tech.toml",
    "data/unit_types.toml",
    "data/weather.toml",
    "scenario.toml",
];

/// Reads a text file of the released pack.
fn read_pack_file(path: &str) -> String {
    fs::read_to_string(pack_directory().join(path))
        .unwrap_or_else(|read_error| panic!("{path} is readable: {read_error}"))
}

/// Lists every entry below a directory, directories included.
fn entries_below(directory: &Path) -> Vec<PathBuf> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(directory).expect("the pack directory is readable") {
        let path = entry.expect("read a directory entry").path();
        // A linked directory must be reported as a link, not entered.
        if path.is_dir() && !path.is_symlink() {
            entries.extend(entries_below(&path));
        }
        entries.push(path);
    }
    entries
}

/// Tells whether a TOML document holds a floating-point number anywhere.
fn toml_holds_float(value: &toml::Value) -> bool {
    match value {
        toml::Value::Float(_) => true,
        toml::Value::Array(elements) => elements.iter().any(toml_holds_float),
        toml::Value::Table(fields) => fields.values().any(toml_holds_float),
        _ => false,
    }
}

/// Tells whether a JSON document holds a floating-point number anywhere.
fn json_holds_float(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Number(number) => number.is_f64(),
        serde_json::Value::Array(elements) => elements.iter().any(json_holds_float),
        serde_json::Value::Object(fields) => fields.values().any(json_holds_float),
        _ => false,
    }
}

/// Lists the path of every file of the released pack relative to its root, sorted.
fn files_on_disk() -> Vec<String> {
    let root = pack_directory();
    let mut files: Vec<String> = entries_below(&root)
        .iter()
        .filter(|path| !path.is_dir())
        .map(|path| {
            path.strip_prefix(&root)
                .expect("the entry is below the root")
        })
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .collect();
    files.sort();
    files
}

/// INV-1: checks that the pack holds the two root documents and the declarative files, no more.
#[test]
fn pack_holds_exactly_the_files_of_the_design() {
    assert_eq!(files_on_disk(), PACK_FILES);
}

/// Checks that the harness's file list is the list of files on disk.
#[test]
fn harness_lists_the_files_on_disk() {
    assert_eq!(released_pack().files, files_on_disk());
}

/// INV-1: checks that no entry of the pack is a symbolic link.
#[test]
fn pack_holds_no_link() {
    for path in entries_below(&pack_directory()) {
        assert!(!path.is_symlink(), "{} is a link", path.display());
    }
}

/// INV-1: checks that no file of the pack is marked as executable.
#[cfg(unix)]
#[test]
fn pack_holds_no_executable_file() {
    use std::os::unix::fs::PermissionsExt;

    for path in entries_below(&pack_directory()) {
        let metadata = fs::metadata(&path).expect("the entry has metadata");
        let is_executable = metadata.is_file() && metadata.permissions().mode() & 0o111 != 0;
        assert!(!is_executable, "{} is executable", path.display());
    }
}

/// INV-1: checks that the harness sees the content that `scenario_schema` loads.
#[test]
fn harness_loads_the_bundle_of_scenario_schema() {
    let scenario = scenario_schema::load_from_dir(&pack_directory()).expect("the pack is valid");
    assert_eq!(released_pack().bundle, scenario.bundle);
}

/// INV-2: checks every number of every structured file.
#[test]
fn pack_holds_no_floating_point_number() {
    for path in PACK_FILES {
        let text = read_pack_file(path);
        let holds_float = if path.ends_with(".toml") {
            toml_holds_float(&toml::from_str(&text).expect("the file is TOML"))
        } else if path.ends_with(".json") {
            json_holds_float(&serde_json::from_str(&text).expect("the file is JSON"))
        } else {
            false
        };
        assert!(!holds_float, "{path}");
    }
}

/// Checks that the manifest identifies the scenario as the design does.
#[test]
fn manifest_names_the_scenario() {
    let pack = released_pack();
    assert_eq!(pack.bundle.meta.scenario_id, "europe_atlantic");
    assert_eq!(pack.metadata.display_name, "Europe and the Atlantic, 1939");
}

/// Checks the three versions that the manifest declares.
#[test]
fn manifest_declares_version_1_0_of_each_format() {
    let meta = released_pack().bundle.meta;
    assert_eq!(
        [
            meta.schema_version,
            meta.ruleset_version,
            meta.canonical_hash_version
        ],
        ["1.0"; 3]
    );
}

/// Checks that the attribution calls the pack original work made for Open-Hex.
#[test]
fn manifest_attribution_states_original_work() {
    let attribution = released_pack().metadata.attribution.unwrap_or_default();
    let words = attribution.to_lowercase().replace('-', " ");
    for statement in ["original", "open hex"] {
        assert!(words.contains(statement), "{statement}: {attribution}");
    }
}

/// G-2: checks the calendar.
#[test]
fn calendar_runs_150_rounds_of_14_days_from_september_1939() {
    let expected_calendar = CalendarSpec {
        start_year: 1939,
        start_month: 9,
        start_day: 1,
        days_per_round: 14,
        max_rounds: 150,
    };
    assert_eq!(released_pack().bundle.meta.calendar, expected_calendar);
}
