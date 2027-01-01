//! Runs of the command-line tool on a pack that is written to Cargo's directory for test files.

use std::fs;
use std::path::{Path, PathBuf};

use clap::Parser;
use scenario_schema::{HexOverride, PackFiles, RawEconomySpec, RawMapSpec, ScenarioManifest};
use serde::Serialize;
use sim_core::{HexCoord, ScenarioBundle};
use standard_ai::cli::{BatchArguments, run};

/// What one run of the tool gave.
pub struct ToolRun {
    /// Exit code.
    pub exit_code: u8,
    /// Everything on standard output.
    pub output: String,
    /// Everything on standard error.
    pub diagnostics: String,
}

/// Parses the command line for the scenario at `scenario` with the further `arguments`.
pub fn parse_arguments(scenario: &Path, arguments: &[&str]) -> BatchArguments {
    let scenario = scenario.to_str().expect("fixture: a readable path");
    let command_line = ["standard-ai-batch", "--scenario", scenario];
    BatchArguments::try_parse_from(command_line.iter().chain(arguments))
        .expect("fixture: the command line has the right form")
}

/// Runs the tool on the scenario at `scenario` with the further command-line `arguments`.
pub fn run_tool(scenario: &Path, arguments: &[&str]) -> ToolRun {
    let parsed = parse_arguments(scenario, arguments);
    let (mut output, mut diagnostics) = (Vec::new(), Vec::new());
    let exit_code = run(&parsed, &mut output, &mut diagnostics);
    ToolRun {
        exit_code,
        output: String::from_utf8(output).expect("the output is text"),
        diagnostics: String::from_utf8(diagnostics).expect("the diagnostics are text"),
    }
}

/// Writes `bundle` as a pack directory and returns its path. `label` names the directory and must
/// be unique among all tests. What an earlier test run left there is removed first.
pub fn write_pack(label: &str, bundle: &ScenarioBundle) -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(label);
    if directory.exists() {
        fs::remove_dir_all(&directory).expect("fixture: the old pack can be removed");
    }
    fs::create_dir_all(directory.join("data")).expect("fixture: the pack directory");
    let write = |name: &str, content: Vec<u8>| {
        fs::write(directory.join(name), content).expect("fixture: a pack file");
    };
    write("scenario.json", json(&manifest(bundle)));
    write("data/map.json", json(&map_file(bundle)));
    write("data/weather.json", json(&bundle.weather));
    write("data/factions.json", json(&bundle.factions));
    write("data/unit_types.json", json(&bundle.unit_types));
    write("data/oob.json", json(&bundle.oob));
    write("data/economy.json", json(&economy_file(bundle)));
    write("data/tech.json", json(&bundle.tech));
    write("data/events.json", json(&bundle.events));
    write("data/roles.json", json(&bundle.roles));
    scenario_schema::load_from_dir(&directory).expect("fixture: the written pack is valid");
    directory
}

/// Serializes one file of a pack.
fn json(content: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(content).expect("fixture: serializable")
}

/// Builds the manifest that names the files of [`write_pack`].
fn manifest(bundle: &ScenarioBundle) -> ScenarioManifest {
    let data_file = |name: &str| format!("data/{name}.json");
    ScenarioManifest {
        scenario_id: bundle.meta.scenario_id.clone(),
        display_name: "Small war".to_owned(),
        schema_version: bundle.meta.schema_version.clone(),
        ruleset_version: bundle.meta.ruleset_version.clone(),
        canonical_hash_version: bundle.meta.canonical_hash_version.clone(),
        license: None,
        attribution: None,
        calendar: bundle.meta.calendar,
        files: PackFiles {
            map: data_file("map"),
            weather: data_file("weather"),
            factions: data_file("factions"),
            unit_types: data_file("unit_types"),
            oob: data_file("oob"),
            economy: data_file("economy"),
            tech: data_file("tech"),
            events: data_file("events"),
            roles: data_file("roles"),
            assets: None,
        },
    }
}

/// Converts the map to the form that packs have on disk.
fn map_file(bundle: &ScenarioBundle) -> RawMapSpec {
    let map = &bundle.map;
    let width = u32::from(map.width);
    let coordinate = |index: u32| u16::try_from(index).expect("fixture: a small map");
    let hex_overrides = map
        .hex_overrides
        .iter()
        .map(|(hex_id, hex)| HexOverride {
            coord: HexCoord::new(coordinate(hex_id.0 % width), coordinate(hex_id.0 / width)),
            terrain: hex.terrain,
            weather_zone_id: hex.weather_zone_id.clone(),
            sea_zone_id: hex.sea_zone_id.clone(),
            initial_owner: hex.initial_owner.clone(),
            city_name: hex.city_name.clone(),
            victory_points: hex.victory_points,
            port_level: hex.port_level,
            airfield_level: hex.airfield_level,
            depot_level: hex.depot_level,
            fort_level: hex.fort_level,
            civilian_factories: hex.civilian_factories,
            military_factories: hex.military_factories,
            rail: hex.rail,
            road: hex.road,
            river_edges: hex.river_edges.clone(),
            strait_edges: hex.strait_edges.clone(),
        })
        .collect();
    RawMapSpec {
        width: map.width,
        height: map.height,
        default_terrain: map.default_terrain,
        default_weather_zone: map.default_weather_zone.clone(),
        default_sea_zone_id: map.default_sea_zone_id.clone(),
        sea_zones: map.sea_zones.clone(),
        hex_overrides,
    }
}

/// Converts the economy to the form that packs have on disk. It writes no deposits, so it refuses a
/// scenario that has some.
fn economy_file(bundle: &ScenarioBundle) -> RawEconomySpec {
    assert!(
        bundle.economy.deposit_hexes.is_empty(),
        "fixture: a pack is written without deposits"
    );
    RawEconomySpec {
        initial_stockpiles: bundle.economy.initial_stockpiles.clone(),
        factory_rules: bundle.economy.factory_rules.clone(),
        deposits: Vec::new(),
        convoy_routes: bundle.economy.convoy_routes.clone(),
    }
}
