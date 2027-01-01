//! Writes a scenario as the pack directory that `--scenario` names.

use std::path::PathBuf;

use scenario_schema::{HexOverride, PackFiles, RawEconomySpec, RawMapSpec, ScenarioManifest};
use serde::Serialize;
use sim_core::{HexCoord, ScenarioBundle};

use super::scenario::static_scenario;
use super::scratch::ScratchDirectory;

/// Writes `bundle` below `directory` as the pack `name` and returns the pack's directory.
pub fn write_pack(directory: &ScratchDirectory, name: &str, bundle: &ScenarioBundle) -> PathBuf {
    let write = |file: &str, content: String| directory.write(&format!("{name}/{file}"), &content);
    write("map.json", json(&map_file(bundle)));
    write("weather.json", json(&bundle.weather));
    write("factions.json", json(&bundle.factions));
    write("unit_types.json", json(&bundle.unit_types));
    write("oob.json", json(&bundle.oob));
    write("economy.json", json(&economy_file(bundle)));
    write("tech.json", json(&bundle.tech));
    write("events.json", json(&bundle.events));
    write("roles.json", json(&bundle.roles));
    write("scenario.json", json(&manifest(bundle)));
    let pack = directory.path().join(name);
    let loaded = scenario_schema::load_from_dir(&pack).expect("fixture: the pack is valid");
    assert_eq!(
        static_scenario(loaded.bundle).bundle_hash(),
        static_scenario(bundle.clone()).bundle_hash(),
        "fixture: the pack holds the same scenario"
    );
    pack
}

/// Serializes one file of a pack.
fn json(content: &impl Serialize) -> String {
    serde_json::to_string(content).expect("fixture: serializable")
}

/// Builds the manifest that names the files of [`write_pack`].
fn manifest(bundle: &ScenarioBundle) -> ScenarioManifest {
    ScenarioManifest {
        scenario_id: bundle.meta.scenario_id.clone(),
        display_name: "Border war".to_owned(),
        schema_version: bundle.meta.schema_version.clone(),
        ruleset_version: bundle.meta.ruleset_version.clone(),
        canonical_hash_version: bundle.meta.canonical_hash_version.clone(),
        license: None,
        attribution: None,
        calendar: bundle.meta.calendar,
        files: PackFiles {
            map: "map.json".to_owned(),
            weather: "weather.json".to_owned(),
            factions: "factions.json".to_owned(),
            unit_types: "unit_types.json".to_owned(),
            oob: "oob.json".to_owned(),
            economy: "economy.json".to_owned(),
            tech: "tech.json".to_owned(),
            events: "events.json".to_owned(),
            roles: "roles.json".to_owned(),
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
            civilian_factories: hex.civilian_factories,
            military_factories: hex.military_factories,
            port_level: hex.port_level,
            airfield_level: hex.airfield_level,
            depot_level: hex.depot_level,
            fort_level: hex.fort_level,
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

/// Converts the economy, which has no deposits in the border war, to the form on disk.
fn economy_file(bundle: &ScenarioBundle) -> RawEconomySpec {
    RawEconomySpec {
        initial_stockpiles: bundle.economy.initial_stockpiles.clone(),
        factory_rules: bundle.economy.factory_rules.clone(),
        deposits: Vec::new(),
        convoy_routes: bundle.economy.convoy_routes.clone(),
    }
}
