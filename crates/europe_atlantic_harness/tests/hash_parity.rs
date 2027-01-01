//! The recorded hashes of the pack on native Rust and `wasm32` (goal G-7): the embedded archive
//! gives the recorded bundle hash and the recorded hash of the initial world on both targets.

use europe_atlantic_harness::recorded::{
    PACK_ARCHIVE, RECORDED_BUNDLE_HASH, RECORDED_INITIAL_WORLD_HASH, RECORDED_MATCH_SEED,
};
use scenario_schema::{LoadedScenario, load_from_zip_bytes};
use sim_core::WorldState;

/// Loads the archive that the harness embeds.
fn embedded_scenario() -> LoadedScenario {
    load_from_zip_bytes(PACK_ARCHIVE).expect("the embedded archive is a valid pack")
}

/// Checks the bundle hash of the embedded archive.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn bundle_hash_equals_the_recorded_value() {
    assert_eq!(
        embedded_scenario().bundle_hash.to_hex(),
        RECORDED_BUNDLE_HASH
    );
}

/// Checks the hash of the world that `sim_core` builds from the embedded archive.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn initial_world_hash_equals_the_recorded_value() {
    let world = WorldState::from_scenario(embedded_scenario().bundle, RECORDED_MATCH_SEED)
        .expect("sim_core builds the initial world");
    assert_eq!(world.compute_hash().to_hex(), RECORDED_INITIAL_WORLD_HASH);
}

/// Checks that the embedded archive is not older than the pack on disk.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn embedded_archive_holds_the_pack_on_disk() {
    let pack_directory = europe_atlantic_harness::pack_directory();
    let on_disk = scenario_schema::load_from_dir(&pack_directory).expect("the pack is valid");
    let embedded = embedded_scenario();
    assert_eq!(embedded.bundle_hash, on_disk.bundle_hash);
    assert_eq!(embedded.metadata, on_disk.metadata);
}
