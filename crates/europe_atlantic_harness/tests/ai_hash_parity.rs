//! The recorded hash of the three-round Standard AI game on native Rust and `wasm32`
//! (`standard_ai` goal G-3, invariant INV-9): both targets load the embedded archive and play the
//! game with the same `run_match`.

use europe_atlantic_harness::recorded::{
    AI_THREE_ROUND_STATE_HASH, PACK_ARCHIVE, RECORDED_MATCH_SEED,
};
use scenario_schema::load_from_zip_bytes;
use sim_core::StaticScenario;
use standard_ai::{MatchJob, MatchOptions, MatchOutcome, run_match};

/// Plays three rounds on the embedded pack and compares the final hash with the recorded one.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn three_rounds_on_the_embedded_pack_give_the_recorded_hash() {
    let bundle = load_from_zip_bytes(PACK_ARCHIVE)
        .expect("fixture: the embedded archive is a valid pack")
        .bundle;
    let job = MatchJob {
        scenario_id: bundle.meta.scenario_id.clone(),
        scenario: StaticScenario::from_bundle(bundle).expect("fixture: the pack is playable"),
        seed: RECORDED_MATCH_SEED,
    };
    let options = MatchOptions {
        round_limit: Some(3),
        ..MatchOptions::default()
    };

    let summary = run_match(&job, &options);

    assert_eq!(summary.outcome, MatchOutcome::RoundLimitReached);
    assert_eq!(
        summary.final_state_hash.as_deref(),
        Some(AI_THREE_ROUND_STATE_HASH)
    );
}
