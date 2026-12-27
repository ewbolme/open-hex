#![cfg(target_arch = "wasm32")]

//! `wasm32-unknown-unknown` parity tests verifying deterministic `WorldStateHash` and checkpoint
//! round-trips, stateless SHA-256 PRNG draws, and panic-free `SimError` handling under Node 22 LTS
//! (`INV-1`, `INV-6`, `G-1`, `G-5`).

mod common;

use common::{
    assert_state_hash_stable_and_non_zero, fresh_world_state, hex_id_6x4, major_power_id, role_id,
    side_id, unit_id,
};
use sim_core::{
    AiRngKey, BPS_SCALE, EntityRngKey, MAX_JS_SAFE_INT, MemoryBankKind, MemoryEnvelope, SafeI64,
    SimDomainId, SimErrorCode, SimPhaseId, SimRngKey, TurnAction, WorldDynamicState, WorldState,
};
use wasm_bindgen_test::wasm_bindgen_test;

/// Verifies `WorldState::from_scenario`, `WorldStateHash`, and `WorldDynamicState` checkpoint
/// round-trips execute deterministically on `wasm32` (`INV-1`, `G-1`).
#[wasm_bindgen_test]
fn wasm_world_state_hash_and_checkpoint_round_trip_are_deterministic() {
    let mut state = fresh_world_state(42);
    state.advance_action_seq().expect("advance action_seq");
    state
        .apply_transient_reveals(&side_id("allies"), &[hex_id_6x4(4, 1)])
        .expect("apply transient reveal");
    let expected_hash = assert_state_hash_stable_and_non_zero(&state);

    let encoded_checkpoint =
        serde_json::to_string(&state.to_dynamic_state()).expect("serialize checkpoint");
    let decoded_checkpoint =
        WorldDynamicState::from_json_str(&encoded_checkpoint).expect("deserialize checkpoint");
    let restored = WorldState::from_checkpoint(state.static_scenario().clone(), decoded_checkpoint)
        .expect("restore checkpoint on wasm32");
    assert_eq!(restored.compute_hash(), expected_hash);
    restored.verify_cinv6().expect("CINV-6 holds on wasm32");
}

/// Verifies `SimRngKey` and `AiRngKey` produce deterministic, non-zero, bounded outputs on
/// `wasm32` (`INV-1`, `G-1`).
#[wasm_bindgen_test]
fn wasm_stateless_sha256_prng_streams_are_deterministic() {
    let sim_key = SimRngKey {
        match_seed: 123_456,
        turn: 1,
        phase_id: SimPhaseId(100),
        domain_id: SimDomainId::Ground,
        entity_key: EntityRngKey::Unit(unit_id("uk_inf_1")),
        action_seq: 0,
    };
    let sim_bytes_first = sim_key.draw_bytes(0);
    let sim_bytes_second = sim_key.draw_bytes(0);
    assert_eq!(sim_bytes_first, sim_bytes_second);
    assert_ne!(sim_bytes_first, [0u8; 32]);

    let ai_key = AiRngKey {
        match_seed: 123_456,
        turn: 1,
        major_power_id: major_power_id("uk"),
        role_id: role_id("uk_high_cmd"),
        ai_step_seq: 0,
    };
    assert_ne!(ai_key.draw_bytes(0), sim_bytes_first);

    let mut draw_cursor = 0_u32;
    let bps_draw = ai_key
        .draw_bps(&mut draw_cursor)
        .expect("wasm bps draw succeeds");
    assert!(bps_draw < BPS_SCALE);
    assert!(draw_cursor >= 1);
}

/// Verifies invalid wire JSON, unsafe integers, tampered `MemoryEnvelope`s, and illegal mutators
/// return `SimError` cleanly on `wasm32` without panicking (`INV-3`, `INV-6`, `G-5`).
#[wasm_bindgen_test]
fn wasm_invalid_inputs_fail_closed_without_panicking() {
    assert_eq!(
        SafeI64::new(MAX_JS_SAFE_INT + 1)
            .expect_err("unsafe integer must fail")
            .code,
        SimErrorCode::InvalidSafeInteger
    );
    assert_eq!(
        TurnAction::from_json_str(r#"{"domain":"end_turn"}"#)
            .expect_err("excluded EndTurn must fail")
            .code,
        SimErrorCode::SerializationError
    );

    let mut envelope = MemoryEnvelope::seal(
        side_id("allies"),
        major_power_id("uk"),
        1,
        MemoryBankKind::Intel,
        "wasm payload".to_owned(),
    )
    .expect("seal on wasm32");
    envelope.payload_utf8.push('?');
    let tampered_json = serde_json::to_string(&envelope).expect("serialize tampered");
    assert_eq!(
        MemoryEnvelope::from_verified_json(&tampered_json)
            .expect_err("tampered digest must fail on wasm32")
            .code,
        SimErrorCode::DigestMismatch
    );

    let mut state = fresh_world_state(7);
    let baseline_hash = state.compute_hash();
    assert_eq!(
        state
            .set_hex_fort_level(hex_id_6x4(2, 0), 2)
            .expect_err("sea hex fort mutation must fail")
            .code,
        SimErrorCode::InvalidTerrain
    );
    assert_eq!(state.compute_hash(), baseline_hash);
}
