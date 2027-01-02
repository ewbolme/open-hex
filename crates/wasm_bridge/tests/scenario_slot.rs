//! The scenario slot (design §2.2.4, §2.9.1; INV-4, INV-8): what loading an archive answers, what
//! it refuses, what it closes, and the pack's art.

#![cfg(not(target_arch = "wasm32"))]

mod common;
/// Packs with art, from the tests of `scenario_schema`.
#[path = "../../scenario_schema/tests/common/mod.rs"]
mod packs;

use std::collections::BTreeMap;

use common::bridge::{
    BOTH_SIDES, answer, archive_of, bridge_with_match, bridge_with_scenario, failure, failure_code,
    match_status, send_accepted, state_hash,
};
use common::catalog::{DESTROYER, FIGHTER, INFANTRY};
use common::orders::winning_answer;
use common::protocol_fixtures::mid_turn_victory_bundle;
use common::scenario::{materials, slug, small_war};
use common::sessions::small_war_match;
use packs::{Format, PackFixture};
use scenario_schema::load_from_zip_bytes;
use serde_json::{Value, json};
use sim_core::{ScenarioBundle, StaticScenario, UnitTypeId};
use wasm_bridge::BridgeCore;

/// Largest whole number that JavaScript holds exactly.
const MAX_SAFE_INTEGER: i64 = (1 << 53) - 1;

/// Creates a bridge with the archive of `pack` loaded.
fn bridge_with_pack(pack: &PackFixture) -> BridgeCore {
    let mut bridge = BridgeCore::new();
    answer(bridge.load_scenario(&pack.to_zip_bytes()));
    bridge
}

/// Loading answers with everything a setup screen shows.
#[test]
fn loading_a_pack_answers_with_its_summary() {
    let bundle = small_war();
    let archive = archive_of(&bundle);
    let bundle_hash = scenario_schema::load_from_zip_bytes(&archive)
        .expect("fixture: valid pack")
        .bundle_hash;
    let summary = answer(BridgeCore::new().load_scenario(&archive));
    let power = |power: &str, side: &str| json!({ "major_power_id": power, "side_id": side, "initial_belligerent": true });
    assert_eq!(
        summary,
        json!({
            "scenario_id": bundle.meta.scenario_id,
            "display_name": "Tactical Executor Sandbox",
            "bundle_hash": bundle_hash,
            "schema_version": bundle.meta.schema_version,
            "ruleset_version": bundle.meta.ruleset_version,
            "license": "MIT",
            "attribution": "Open Hex Cut 5 Tests",
            "map_width": 16,
            "map_height": 5,
            "calendar": {
                "start_year": 1940, "start_month": 4, "start_day": 1,
                "days_per_round": 7, "max_rounds": 4,
            },
            "sides": [
                { "side_id": "allies", "playable_side": "allies" },
                { "side_id": "axis", "playable_side": "axis" },
            ],
            "major_powers": [power("germany", "axis"), power("uk", "allies")],
            "has_assets": false,
            "warnings": [],
        })
    );
}

/// The summary can be read again later and is the one that loading answered with.
#[test]
fn summary_of_a_loaded_scenario_equals_the_answer_of_loading() {
    let mut bridge = BridgeCore::new();
    let summary = answer(bridge.load_scenario(&archive_of(&small_war())));
    assert_eq!(answer(bridge.get_scenario_summary()), summary);
}

/// A side that nobody can play is listed without a playable side.
#[test]
fn neutral_side_has_no_playable_side_in_the_summary() {
    let mut bridge = bridge_with_pack(&PackFixture::minimal(Format::Json));
    let summary = answer(bridge.get_scenario_summary());
    let sides = summary["sides"].as_array().expect("a list of sides");
    let neutral_sides = sides.iter().filter(|side| side["playable_side"].is_null());
    assert!(neutral_sides.count() > 0, "{summary}");
}

/// A sprite for a unit type that the pack does not define is reported as a warning.
#[test]
fn unknown_sprite_key_is_a_warning_of_the_summary() {
    let mut pack = PackFixture::minimal(Format::Json).with_valid_assets();
    let manifest = pack.assets.as_mut().expect("fixture: a pack with art");
    let sprite = manifest.unit_overrides["infantry_div"].clone();
    manifest.unit_overrides.clear();
    manifest
        .unit_overrides
        .insert("no_such_unit".to_owned(), sprite);
    let mut bridge = bridge_with_pack(&pack);
    let summary = answer(bridge.get_scenario_summary());
    assert_eq!(
        summary["warnings"],
        json!([{ "kind": "unknown_sprite_key", "section": "unit_overrides", "index": 0 }])
    );
}

/// A damaged archive is refused with the code and the place that `scenario_schema` gives.
#[test]
fn damaged_pack_file_is_refused_with_the_error_of_the_loader() {
    let mut pack = PackFixture::minimal(Format::Json);
    let weather_file = "data/weather.json";
    pack.raw_overrides
        .insert(weather_file.to_owned(), b"{ not json".to_vec());
    let archive = pack.to_zip_bytes();
    let loader_error =
        scenario_schema::load_from_zip_bytes(&archive).expect_err("fixture: damaged");
    let error = failure(BridgeCore::new().load_scenario(&archive));
    assert_eq!(error["code"], "SCENARIO_LOAD_FAILED");
    assert_eq!(
        error["scenario_error"],
        json!({
            "code": loader_error.code,
            "file": loader_error.file,
            "line": loader_error.line,
            "column": loader_error.column,
            "field_path": loader_error.field_path,
        })
    );
}

/// Puts a number into one figure of the small war that the scenario reference hands out.
type SetFigure = fn(&mut ScenarioBundle, i64);

/// One figure of every kind and of every unit domain that the scenario reference hands out, each of
/// which the loader accepts at any size.
const REFERENCE_FIGURES: [(&str, SetFigure); 7] = [
    ("ic_cost of a ground unit", |bundle, number| {
        unit_type(&mut bundle.unit_types.ground, INFANTRY).ic_cost = number;
    }),
    ("ic_cost of a ship", |bundle, number| {
        unit_type(&mut bundle.unit_types.naval, DESTROYER).ic_cost = number;
    }),
    ("ic_cost of a wing", |bundle, number| {
        unit_type(&mut bundle.unit_types.air, FIGHTER).ic_cost = number;
    }),
    ("manpower_cost of a ship", |bundle, number| {
        unit_type(&mut bundle.unit_types.naval, DESTROYER).manpower_cost = number;
    }),
    ("material_costs of a wing", |bundle, number| {
        unit_type(&mut bundle.unit_types.air, FIGHTER).material_costs =
            materials(&[("coal", number)]);
    }),
    ("refit_material_costs of a ground unit", |bundle, number| {
        unit_type(&mut bundle.unit_types.ground, INFANTRY).refit_material_costs =
            materials(&[("coal", number)]);
    }),
    ("tier_costs_ic of a tech track", |bundle, number| {
        let track = bundle.tech.tracks.get_mut("engines");
        track.expect("fixture: the track exists").tier_costs_ic[0] = number;
    }),
];

/// Returns the definition of the unit type `name`.
fn unit_type<'a, Definition>(
    definitions: &'a mut BTreeMap<UnitTypeId, Definition>,
    name: &str,
) -> &'a mut Definition {
    definitions.get_mut(name).expect("fixture: the type exists")
}

/// A figure that JavaScript cannot count exactly makes the pack unusable here, though the loader
/// accepts it; the largest exact number is still accepted.
#[test]
fn figure_outside_the_safe_range_of_javascript_is_refused() {
    for (figure, set_figure) in REFERENCE_FIGURES {
        let archive_with = |number| {
            let mut bundle = small_war();
            set_figure(&mut bundle, number);
            archive_of(&bundle)
        };
        answer(BridgeCore::new().load_scenario(&archive_with(MAX_SAFE_INTEGER)));
        let unsafe_archive = archive_with(MAX_SAFE_INTEGER + 1);
        assert!(load_from_zip_bytes(&unsafe_archive).is_ok(), "{figure}");
        let error = failure(BridgeCore::new().load_scenario(&unsafe_archive));
        assert_eq!(error["code"], "SCENARIO_LOAD_FAILED", "{figure}");
        assert_eq!(error["scenario_error"], Value::Null, "{figure}");
    }
}

/// A scenario that is loaded successfully empties the match slot and the replay slot.
#[test]
fn loading_a_scenario_closes_the_match_and_the_replay() {
    let bundle = mid_turn_victory_bundle();
    let mut bridge = bridge_with_match(&bundle, BOTH_SIDES);
    send_accepted(&mut bridge, &winning_answer());
    answer(bridge.open_replay_from_match());
    answer(bridge.load_scenario(&archive_of(&small_war())));
    assert_eq!(failure_code(bridge.get_match_status()), "MATCH_NOT_OPEN");
    assert_eq!(failure_code(bridge.get_replay_status()), "REPLAY_NOT_OPEN");
}

/// An archive that is refused leaves the loaded scenario and the live match as they were.
#[test]
fn refused_archive_keeps_the_scenario_and_the_match() {
    let mut bridge = small_war_match();
    let before = (
        answer(bridge.get_scenario_summary()),
        match_status(&mut bridge),
        state_hash(&mut bridge),
    );
    assert_eq!(
        failure_code(bridge.load_scenario(b"no archive")),
        "SCENARIO_LOAD_FAILED"
    );
    let after = (
        answer(bridge.get_scenario_summary()),
        match_status(&mut bridge),
        state_hash(&mut bridge),
    );
    assert_eq!(after, before);
}

/// Packs the small war with a unit whose number leaves none for a later unit: the loader accepts the
/// archive and the scenario builder refuses it.
fn archive_that_only_the_builder_refuses() -> Vec<u8> {
    let mut bundle = small_war();
    let ground_units = &mut bundle.oob.ground_units;
    let placement = ground_units.remove("uk_north_1");
    ground_units.insert(
        slug("dyn_u_18446744073709551615"),
        placement.expect("fixture: the unit exists"),
    );
    let archive = archive_of(&bundle);
    let loaded = load_from_zip_bytes(&archive).expect("fixture: the loader accepts the pack");
    assert!(StaticScenario::from_bundle(loaded.bundle).is_err());
    archive
}

/// A pack that only the scenario builder refuses fails to load, without an error of the loader.
#[test]
fn pack_that_the_builder_refuses_is_refused_without_a_loader_error() {
    let archive = archive_that_only_the_builder_refuses();
    let error = failure(small_war_match().load_scenario(&archive));
    assert_eq!(error["code"], "SCENARIO_LOAD_FAILED");
    assert_eq!(error["scenario_error"], Value::Null);
}

/// A pack that only the scenario builder refuses leaves the loaded scenario and the live match.
#[test]
fn pack_that_the_builder_refuses_keeps_the_scenario_and_the_match() {
    let archive = archive_that_only_the_builder_refuses();
    let mut bridge = small_war_match();
    let summary = answer(bridge.get_scenario_summary());
    let status = match_status(&mut bridge);
    let _ = failure(bridge.load_scenario(&archive));
    assert_eq!(answer(bridge.get_scenario_summary()), summary);
    assert_eq!(match_status(&mut bridge), status);
}

/// The manifest of a pack with art is handed over as the pack defines it.
#[test]
fn asset_manifest_of_a_pack_with_art_is_returned() {
    let pack = PackFixture::minimal(Format::Json).with_valid_assets();
    let mut bridge = bridge_with_pack(&pack);
    assert_eq!(answer(bridge.get_asset_manifest()), json!(pack.assets));
    assert_eq!(answer(bridge.get_scenario_summary())["has_assets"], true);
}

/// A pack without art has no manifest, which is not an error.
#[test]
fn asset_manifest_of_a_pack_without_art_is_null() {
    let mut bridge = bridge_with_scenario(&small_war());
    assert_eq!(answer(bridge.get_asset_manifest()), Value::Null);
}

/// An image leaves the bridge byte for byte as it was in the pack (INV-4).
#[test]
fn asset_png_equals_the_file_of_the_pack() {
    let pack = PackFixture::minimal(Format::Json).with_valid_assets();
    let mut bridge = bridge_with_pack(&pack);
    let png = bridge.get_asset_png("main").expect("the atlas exists");
    assert_eq!(png, pack.png_files["assets/main.png"]);
}

/// An atlas that the manifest does not name is refused, in a pack with art and in one without.
#[test]
fn unknown_atlas_is_refused() {
    let with_art = PackFixture::minimal(Format::Json).with_valid_assets();
    for mut bridge in [
        bridge_with_pack(&with_art),
        bridge_with_scenario(&small_war()),
    ] {
        assert_eq!(
            failure_code(bridge.get_asset_png("no_such_atlas")),
            "ASSET_NOT_FOUND"
        );
    }
}
