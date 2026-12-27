#![cfg(target_arch = "wasm32")]

//! `wasm32-unknown-unknown` parity tests verifying exact canonical binary `WorldStateHash` and
//! PRNG oracle parity, checkpoint round-trips, and panic-free `SimError` handling under Node 22
//! LTS (`INV-1`, `INV-6`, `G-1`, `G-5`).

mod common;
#[path = "common/reference.rs"]
mod reference;

use common::{fresh_world_state, hex_id_6x4, slug};
use reference::{
    first_u64_be, reference_ai_rng_bytes, reference_sim_rng_bytes, reference_world_state_hash,
};
use sim_core::{
    AiRngKey, BPS_SCALE, EntityRngKey, MAX_JS_SAFE_INT, MemoryBankKind, MemoryEnvelope, SafeI64,
    SimDomainId, SimErrorCode, SimPhaseId, SimRngKey, TurnAction, WorldDynamicState, WorldState,
};
use wasm_bindgen_test::wasm_bindgen_test;

/// Verifies `WorldState::from_scenario`, mutated `WorldStateHash`, and `WorldDynamicState`
/// checkpoint round-trips match the canonical binary SHA-256 reference oracle on `wasm32` (`INV-1`).
#[wasm_bindgen_test]
fn wasm_world_state_hash_and_checkpoint_match_canonical_binary_oracle() {
    let mut state = fresh_world_state(42);
    assert_eq!(state.compute_hash(), reference_world_state_hash(&state));

    state.advance_action_seq().expect("advance action_seq");
    state
        .apply_transient_reveals(&slug("allies"), &[hex_id_6x4(4, 1)])
        .expect("apply transient reveal");
    let expected_hash = reference_world_state_hash(&state);
    assert_eq!(state.compute_hash(), expected_hash);

    let encoded_checkpoint =
        serde_json::to_string(&state.to_dynamic_state()).expect("serialize checkpoint");
    let decoded_checkpoint =
        WorldDynamicState::from_json_str(&encoded_checkpoint).expect("deserialize checkpoint");
    let restored = WorldState::from_checkpoint(state.static_scenario().clone(), decoded_checkpoint)
        .expect("restore checkpoint on wasm32");
    assert_eq!(restored.compute_hash(), expected_hash);
    restored.verify_cinv6().expect("CINV-6 holds on wasm32");
}

/// Verifies `SimRngKey` and `AiRngKey` match the canonical binary SHA-256 PRNG reference oracles
/// across entity variants and bounded draws on `wasm32` (`INV-1`).
#[wasm_bindgen_test]
fn wasm_stateless_sha256_prng_matches_canonical_binary_oracle() {
    let entity_keys = [
        EntityRngKey::Unit(slug("uk_infantry_1")),
        EntityRngKey::GroundCombat {
            attacker: slug("uk_infantry_1"),
            defender: slug("germany_armor_1"),
        },
        EntityRngKey::AirSector {
            hex: hex_id_6x4(4, 0),
            side: slug("allies"),
        },
        EntityRngKey::Event(slug("event_usa_entry")),
    ];

    for entity_key in entity_keys {
        let sim_key = SimRngKey {
            match_seed: 123_456,
            turn: 1,
            phase_id: SimPhaseId(100),
            domain_id: SimDomainId::Ground,
            entity_key,
            action_seq: 0,
        };
        let expected_sim = reference_sim_rng_bytes(&sim_key, 0);
        assert_eq!(sim_key.draw_bytes(0), expected_sim);
        assert_eq!(sim_key.draw_u64(0), first_u64_be(&expected_sim));
    }

    let ai_key = AiRngKey {
        match_seed: 123_456,
        turn: 1,
        major_power_id: slug("uk"),
        role_id: slug("uk_high_command"),
        ai_step_seq: 0,
    };
    let expected_ai = reference_ai_rng_bytes(&ai_key, 0);
    assert_eq!(ai_key.draw_bytes(0), expected_ai);
    assert_eq!(ai_key.draw_u64(0), first_u64_be(&expected_ai));

    let bps_bound = u64::from(BPS_SCALE);
    let bps_threshold = u64::MAX - (u64::MAX % bps_bound);
    let oracle_bps_draw = |mut draw_at: Box<dyn FnMut(u32) -> u64>| -> (u16, u32) {
        let mut cursor = 0_u32;
        loop {
            let sample = draw_at(cursor);
            cursor = cursor.checked_add(1).expect("oracle cursor advances");
            if sample < bps_threshold {
                return (u16::try_from(sample % bps_bound).expect("fits u16"), cursor);
            }
        }
    };

    let sim_bps_key = SimRngKey {
        match_seed: 123_456,
        turn: 1,
        phase_id: SimPhaseId(100),
        domain_id: SimDomainId::Ground,
        entity_key: EntityRngKey::Unit(slug("uk_infantry_1")),
        action_seq: 0,
    };
    let (expected_sim_bps, expected_sim_cursor) = oracle_bps_draw(Box::new(|index| {
        first_u64_be(&reference_sim_rng_bytes(&sim_bps_key, index))
    }));
    let mut sim_draw_cursor = 0_u32;
    assert_eq!(
        sim_bps_key
            .draw_bps(&mut sim_draw_cursor)
            .expect("wasm sim bps draw succeeds"),
        expected_sim_bps
    );
    assert_eq!(sim_draw_cursor, expected_sim_cursor);

    let (expected_ai_bps, expected_ai_cursor) = oracle_bps_draw(Box::new(|index| {
        first_u64_be(&reference_ai_rng_bytes(&ai_key, index))
    }));
    let mut ai_draw_cursor = 0_u32;
    assert_eq!(
        ai_key
            .draw_bps(&mut ai_draw_cursor)
            .expect("wasm ai bps draw succeeds"),
        expected_ai_bps
    );
    assert_eq!(ai_draw_cursor, expected_ai_cursor);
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
        slug("allies"),
        slug("uk"),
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
