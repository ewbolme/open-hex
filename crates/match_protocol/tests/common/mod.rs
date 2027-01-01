//! Shared target-agnostic (`native` and `wasm32`) test utilities split into focused single-job
//! submodules (`scenario`, `save_codec`, `records`, and `synthetic`) for `match_protocol` tests.

#![allow(dead_code, unused_imports)]

mod records;
mod save_codec;
mod scenario;
mod synthetic;

pub use records::{
    make_dispatch, make_memory_envelope, make_provenance, make_raw_memory_envelope_json,
};
pub use save_codec::{
    UnpackedSaveContainer, compress_raw_deflate_level_6, compute_expected_genesis_chain_hash,
    compute_expected_turn_chain_hash, measure_dynamic_state_json_bytes, pack_raw_save_frame,
    recompute_save_chain_hashes, recompute_save_chain_hashes_from, repack_save_container,
    repack_sparse_checkpoints_save, retain_checkpoints, sha256_digest_hex, unpack_save_container,
};
pub use scenario::{
    allies_side, alternate_sandbox_bundle, axis_side, major_nation, mid_turn_victory_action,
    mid_turn_victory_bundle, multi_domain_bundle, multi_domain_three_turns, safe_i64,
    sandbox_bundle, sandbox_viewport, slug, tiny_two_power_bundle, turn_zero_victory_bundle,
};
pub use synthetic::{
    apply_protocol_steps_on_session, build_genuinely_poisoned_session,
    build_synthetic_multi_turn_save, build_synthetic_turn_one_bundle,
    build_synthetic_turn_zero_save,
};
