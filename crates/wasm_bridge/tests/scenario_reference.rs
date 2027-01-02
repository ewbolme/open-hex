//! The public data of a scenario that a screen needs to explain what it shows (design §2.7.1,
//! `ScenarioReferenceDto`).

#![cfg(not(target_arch = "wasm32"))]

mod common;
/// A pack with every kind of content, from the tests of `scenario_schema`.
#[path = "../../scenario_schema/tests/common/mod.rs"]
mod packs;

use std::collections::BTreeMap;

use common::bridge::answer;
use packs::{Format, PackFixture};
use serde::Serialize;
use serde_json::{Value, json};
use sim_core::ScenarioBundle;
use wasm_bridge::BridgeCore;

/// Loads the pack with every kind of content and returns its bundle and its reference data.
fn bundle_and_reference() -> (ScenarioBundle, Value) {
    let archive = PackFixture::minimal(Format::Json).to_zip_bytes();
    let bundle = scenario_schema::load_from_zip_bytes(&archive)
        .expect("fixture: valid pack")
        .bundle;
    let mut bridge = BridgeCore::new();
    answer(bridge.load_scenario(&archive));
    (bundle, answer(bridge.get_scenario_reference()))
}

/// Turns definitions into reference entries: every field, and the identifier as `identifier_field`.
fn entries_of<Identifier: Serialize, Definition: Serialize>(
    identifier_field: &str,
    definitions: &BTreeMap<Identifier, Definition>,
) -> Vec<Value> {
    definitions
        .iter()
        .map(|(identifier, definition)| {
            let mut entry = json!(definition);
            entry[identifier_field] = json!(identifier);
            entry
        })
        .collect()
}

/// Lists the nations of `bundle`, major powers first, as the reference data shows them. The entry
/// of a major power has no controlling power here, because the design does not say what it holds.
fn nation_entries(bundle: &ScenarioBundle) -> Vec<Value> {
    let factions = &bundle.factions;
    let major_powers = factions.major_powers.iter().map(|(power, definition)| {
        json!({
            "nation": { "kind": "major", "id": power },
            "side_id": definition.side_id,
            "capital_hex": definition.capital_hex,
            "spawnable_midgame": false,
        })
    });
    let minor_nations = factions.minor_nations.iter().map(|(minor, definition)| {
        json!({
            "nation": { "kind": "minor", "id": minor },
            "side_id": definition.side_id,
            "controlling_major_power_id": definition.controlling_major_power,
            "capital_hex": definition.capital_hex,
            "spawnable_midgame": definition.spawnable_midgame,
        })
    });
    major_powers.chain(minor_nations).collect()
}

/// Removes the controlling power from the entry of a major power and keeps it in every other.
fn without_self_control(mut entry: Value) -> Value {
    if entry["nation"]["kind"] == "major" {
        let fields = entry.as_object_mut().expect("an entry is an object");
        fields.remove("controlling_major_power_id");
    }
    entry
}

/// Lists the cities of `bundle`.
fn city_entries(bundle: &ScenarioBundle) -> Vec<Value> {
    let width = u32::from(bundle.map.width);
    let hexes = bundle.map.hex_overrides.iter();
    hexes
        .filter_map(|(hex_id, hex)| {
            let name = hex.city_name.as_ref()?;
            let coord = json!({ "x": hex_id.0 % width, "y": hex_id.0 / width });
            Some(json!({ "hex": coord, "name": name }))
        })
        .collect()
}

/// Lists the sea zones of `bundle`.
fn sea_zone_entries(bundle: &ScenarioBundle) -> Vec<Value> {
    let zones = bundle.map.sea_zones.iter();
    zones
        .map(|(zone_id, zone)| {
            json!({
                "sea_zone_id": zone_id,
                "name": zone.name,
                "adjacent_sea_zone_ids": zone.adjacent_sea_zones,
            })
        })
        .collect()
}

/// Lists the events of `bundle` that ask a power to decide, without their conditions and effects.
fn decision_entries(bundle: &ScenarioBundle) -> Vec<Value> {
    let events = bundle.events.events.iter();
    events
        .filter_map(|(event_id, event)| {
            let decision = event.decision_prompt.as_ref()?;
            let options = decision.options.iter().map(|(option_id, option)| {
                json!({ "decision_option_id": option_id, "label_key": option.label_key })
            });
            Some(json!({
                "event_id": event_id,
                "major_power_id": decision.target_major_power,
                "prompt_key": decision.prompt_key,
                "default_option_id": decision.default_option_id,
                "options": options.collect::<Vec<_>>(),
            }))
        })
        .collect()
}

/// Sorts entries by their text, because the design fixes no order for these lists.
fn in_any_order(entries: &Value) -> Vec<String> {
    let entries = entries.as_array().expect("a list of entries");
    let mut texts: Vec<String> = entries.iter().map(Value::to_string).collect();
    texts.sort();
    texts
}

/// Nations come in identifier order with their values at the start.
#[test]
fn nations_are_listed_in_identifier_order() {
    let (bundle, reference) = bundle_and_reference();
    let listed = reference["nations"].as_array().expect("a list of nations");
    for kind in ["major", "minor"] {
        let of_kind = |entries: &[Value]| -> Vec<Value> {
            let matching = entries
                .iter()
                .filter(|entry| entry["nation"]["kind"] == kind);
            matching.cloned().map(without_self_control).collect()
        };
        assert_eq!(of_kind(listed), of_kind(&nation_entries(&bundle)), "{kind}");
    }
}

/// Every other list holds each entry of the pack with exactly the fields that the design names.
#[test]
fn reference_lists_equal_the_definitions_of_the_pack() {
    let (bundle, reference) = bundle_and_reference();
    let weather_zones = bundle.weather.zones.iter();
    let weather_zones: Vec<Value> = weather_zones
        .map(|(zone_id, zone)| json!({ "weather_zone_id": zone_id, "name": zone.name }))
        .collect();
    let unit_types = &bundle.unit_types;
    let expected_lists = [
        (
            "ground_unit_types",
            entries_of("unit_type_id", &unit_types.ground),
        ),
        (
            "naval_unit_types",
            entries_of("unit_type_id", &unit_types.naval),
        ),
        (
            "air_unit_types",
            entries_of("unit_type_id", &unit_types.air),
        ),
        (
            "tech_tracks",
            entries_of("tech_track_id", &bundle.tech.tracks),
        ),
        ("cities", city_entries(&bundle)),
        ("sea_zones", sea_zone_entries(&bundle)),
        ("weather_zones", weather_zones),
        ("decisions", decision_entries(&bundle)),
    ];
    for (list, expected) in expected_lists {
        assert!(!expected.is_empty(), "fixture: the pack has {list}");
        assert_eq!(
            in_any_order(&reference[list]),
            in_any_order(&json!(expected)),
            "{list}"
        );
    }
}
