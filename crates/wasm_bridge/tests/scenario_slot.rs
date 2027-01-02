//! The scenario slot (design §2.2.4, §2.9.1; INV-4, INV-8): what loading an archive answers, what
//! it refuses, what it closes, and the pack's art.

#![cfg(not(target_arch = "wasm32"))]

mod common;
/// Packs with art, from the tests of `scenario_schema`.
#[path = "../../scenario_schema/tests/common/mod.rs"]
mod packs;

use common::bridge::{
    BOTH_SIDES, answer, archive_of, bridge_with_match, bridge_with_scenario, failure, failure_code,
    match_status, send_accepted, state_hash,
};
use common::catalog::INFANTRY;
use common::orders::winning_answer;
use common::protocol_fixtures::mid_turn_victory_bundle;
use common::scenario::small_war;
use packs::{Format, PackFixture};
use serde_json::{Value, json};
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

/// A unit that costs more than JavaScript can count exactly makes the pack unusable here, though
/// the loader accepts it; the largest exact number is still accepted.
#[test]
fn figure_outside_the_safe_range_of_javascript_is_refused() {
    let mut bundle = small_war();
    let mut load_with_cost = |cost| {
        let infantry = bundle.unit_types.ground.get_mut(INFANTRY);
        infantry.expect("fixture: infantry").ic_cost = cost;
        BridgeCore::new().load_scenario(&archive_of(&bundle))
    };
    answer(load_with_cost(MAX_SAFE_INTEGER));
    let error = failure(load_with_cost(MAX_SAFE_INTEGER + 1));
    assert_eq!(error["code"], "SCENARIO_LOAD_FAILED");
    assert_eq!(error["scenario_error"], Value::Null);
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
    let mut bridge = bridge_with_match(&small_war(), BOTH_SIDES);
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
