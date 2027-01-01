//! Native (`x86_64`) and `wasm32-unknown-unknown` cross-architecture determinism and parity suite
//! asserting bit-identical `SaveContainer` round-trip, `PbemTurnBundle` export/import,
//! domain-tagged `SHA-256` `chain_hash`, `WorldStateHash`, and constrained-budget non-evicting
//! endpoint-first / target-only unified LRU eviction parity against pinned native digests (`G-1`,
//! `G-6`, `INV-1`, `§4.3.1` #2).

mod common;

use common::{
    apply_protocol_steps_on_session, build_synthetic_multi_turn_save, compress_raw_deflate_level_6,
    compute_expected_genesis_chain_hash, compute_expected_turn_chain_hash,
    measure_dynamic_state_json_bytes, multi_domain_bundle, multi_domain_three_turns,
    repack_save_container, sandbox_bundle, sha256_digest_hex,
};
use match_protocol::{
    CommittedTurnRecord, ImportBundleOutcome, MatchSession, ProtocolReplayStep, ReplaySession,
    StaffDispatchRecord,
};
use serde::Serialize;
use serde_json::json;
use sim_core::{MemoryEnvelope, StaticScenario, WorldDynamicState, WorldStateHash};

/// Declaration-order mirror of crate-internal `RetainedCheckpoint` for canonical body digest check.
#[derive(Serialize)]
struct OracleRetainedCheckpoint {
    /// Sealed power-turn sequence number.
    turn_seq: u32,
    /// Canonical `WorldStateHash` at `turn_seq`.
    state_hash: WorldStateHash,
    /// Dynamic world snapshot at `turn_seq`.
    dynamic_state: WorldDynamicState,
}

/// Declaration-order mirror of crate-internal `SaveBody` for canonical body digest verification.
#[derive(Serialize)]
struct OracleSaveBody {
    /// Contiguous sealed turn records.
    turn_records: Vec<CommittedTurnRecord>,
    /// Retained boundary checkpoints.
    checkpoints: Vec<OracleRetainedCheckpoint>,
    /// Retained staff dispatches.
    staff_dispatches: Vec<StaffDispatchRecord>,
    /// Retained verified memory envelopes.
    memory_envelopes: Vec<MemoryEnvelope>,
}

/// Pinned cross-architecture SHA-256 hex digest for the 2-round multi-domain `WorldStateHash`
/// (`match_seed = 602`), identical to `turn_engine/tests/wasm_parity.rs`.
const EXPECTED_MULTI_DOMAIN_FINAL_HASH_HEX: &str =
    "5b5a490cd28d2582446c7317fdb38fe39d99c9a56dd2ce8ca01082ad7bef4746";

/// Pinned cross-architecture Turn-0 `WorldStateHash` hex digest for `multi_domain_bundle()`
/// (`match_seed = 602`), verified identically on native and `wasm32-unknown-unknown`.
const EXPECTED_MULTI_DOMAIN_INITIAL_HASH_HEX: &str =
    "51439da600f836691683794104769dbe1d6087baa07c2fb22b83398a0e229933";

/// Pinned cross-architecture Turn-3 `§2.2.4` domain-tagged `chain_hash` hex digest for
/// `match_id = "wasm-parity-602"`, `match_seed = 602`, keys `"turn-1"`, `"turn-2"`, `"turn-3"`.
const EXPECTED_MULTI_DOMAIN_FINAL_CHAIN_HASH_HEX: &str =
    "8ec894acf2198df5df3ce83739a8d0211ecb52bd01811f2f7dc50a0f89bc340c";

/// Pinned cross-architecture `SaveHeader::body_sha256` hex digest for the 3-turn multi-domain
/// save container (`match_id = "wasm-parity-602"`, `match_seed = 602`, declaration-order JSON
/// compressed via raw RFC 1951 DEFLATE at `Compression::new(6)`).
const EXPECTED_MULTI_DOMAIN_BODY_SHA256_HEX: &str =
    "76129ce3ed301c65275c8a91e0ef3227c6cbc4c6d4b562e4be039da150a8c0f9";

/// Verifies bit-identical `SaveContainer` round-trip, `PbemTurnBundle` export/import,
/// domain-tagged `chain_hash`, and `WorldStateHash` against pinned cross-architecture digests on
/// native and `wasm32-unknown-unknown` (`G-1`, `INV-1`, `§4.3.1` #2).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_save_container_pbem_and_hash_chain_match_pinned_native_digests() {
    let scenario = StaticScenario::from_bundle(multi_domain_bundle()).expect("multi-domain");
    let turns = multi_domain_three_turns();
    let keyed_turns: [(&str, Vec<ProtocolReplayStep>); 3] = [
        ("turn-1", turns[0].clone()),
        ("turn-2", turns[1].clone()),
        ("turn-3", turns[2].clone()),
    ];

    // Cross-check the independent TurnEngine reference oracle against pinned native literals.
    let (oracle_header, oracle_body_json, _) =
        build_synthetic_multi_turn_save(&scenario, "wasm-parity-602", 602, &keyed_turns);
    let typed_records: Vec<CommittedTurnRecord> =
        serde_json::from_value(oracle_body_json["turn_records"].clone()).expect("turn_records");
    let typed_checkpoints: Vec<OracleRetainedCheckpoint> = oracle_body_json["checkpoints"]
        .as_array()
        .expect("checkpoints")
        .iter()
        .map(|entry| OracleRetainedCheckpoint {
            turn_seq: entry["turn_seq"].as_u64().expect("turn_seq") as u32,
            state_hash: serde_json::from_value(entry["state_hash"].clone()).expect("state_hash"),
            dynamic_state: serde_json::from_value(entry["dynamic_state"].clone())
                .expect("dynamic_state"),
        })
        .collect();
    let declaration_order_body = OracleSaveBody {
        turn_records: typed_records,
        checkpoints: typed_checkpoints,
        staff_dispatches: Vec::new(),
        memory_envelopes: Vec::new(),
    };
    let declaration_order_body_bytes =
        serde_json::to_vec(&declaration_order_body).expect("canonical declaration-order SaveBody");
    let oracle_body_sha256 =
        sha256_digest_hex(&compress_raw_deflate_level_6(&declaration_order_body_bytes)).to_hex();

    assert_eq!(
        (
            oracle_header["initial_state_hash"]
                .as_str()
                .expect("initial"),
            oracle_header["latest_state_hash"].as_str().expect("latest"),
            oracle_header["latest_chain_hash"].as_str().expect("chain"),
            oracle_body_sha256.as_str(),
        ),
        (
            EXPECTED_MULTI_DOMAIN_INITIAL_HASH_HEX,
            EXPECTED_MULTI_DOMAIN_FINAL_HASH_HEX,
            EXPECTED_MULTI_DOMAIN_FINAL_CHAIN_HASH_HEX,
            EXPECTED_MULTI_DOMAIN_BODY_SHA256_HEX,
        )
    );

    let mut sender =
        MatchSession::new(scenario.clone(), "wasm-parity-602", 602).expect("sender session");
    let mut receiver =
        MatchSession::new(scenario.clone(), "wasm-parity-602", 602).expect("receiver session");

    let mut expected_prev_chain = compute_expected_genesis_chain_hash(
        scenario.bundle_hash(),
        "wasm-parity-602",
        602,
        sender.initial_state_hash(),
    );
    let mut expected_prev_state = sender.initial_state_hash();

    for (turn_index, (idempotency_key, steps)) in keyed_turns.iter().enumerate() {
        let turn_seq = (turn_index + 1) as u32;
        let campaign_turn = sender.turn();
        let active_side = sender.active_side();
        let active_power = sender.active_power().clone();

        apply_protocol_steps_on_session(&mut sender, steps);
        let (_, bundle) = sender.end_turn(*idempotency_key).expect("sender end_turn");
        let expected_chain = compute_expected_turn_chain_hash(
            expected_prev_chain,
            turn_seq,
            campaign_turn,
            active_side,
            &active_power,
            idempotency_key,
            expected_prev_state,
            sender.state_hash(),
            steps,
        );
        assert_eq!(bundle.header.chain_hash, expected_chain);

        let bundle_json = MatchSession::encode_turn_bundle_json(&bundle).expect("encode PBEM");
        assert_eq!(
            receiver
                .import_turn_bundle_json(&bundle_json)
                .expect("import PBEM JSON"),
            ImportBundleOutcome::Applied
        );
        expected_prev_chain = expected_chain;
        expected_prev_state = sender.state_hash();
    }

    assert_eq!(
        sender.initial_state_hash().to_hex(),
        EXPECTED_MULTI_DOMAIN_INITIAL_HASH_HEX
    );
    assert_eq!(
        sender.state_hash().to_hex(),
        EXPECTED_MULTI_DOMAIN_FINAL_HASH_HEX
    );
    assert_eq!(
        sender.latest_chain_hash().to_hex(),
        EXPECTED_MULTI_DOMAIN_FINAL_CHAIN_HASH_HEX
    );
    assert_eq!(receiver.state_hash(), sender.state_hash());
    assert_eq!(receiver.latest_chain_hash(), sender.latest_chain_hash());

    let sender_save = sender.to_save_bytes().expect("sender save");
    let receiver_save = receiver.to_save_bytes().expect("receiver save");
    assert_eq!(sender_save, receiver_save);

    let header = MatchSession::inspect_save_header(&sender_save).expect("inspect save header");
    assert_eq!(
        header.body_sha256.to_hex(),
        EXPECTED_MULTI_DOMAIN_BODY_SHA256_HEX
    );
    let reloaded = MatchSession::from_save_bytes(scenario, &sender_save).expect("reload save");
    assert_eq!(
        reloaded.to_save_bytes().expect("re-encode save"),
        sender_save
    );
}

/// Verifies bit-identical constrained-budget non-evicting endpoint-first seeding and target-only
/// unified LRU eviction parity on native and `wasm32-unknown-unknown` (`G-1`, `G-6`, `INV-1`,
/// `§4.3.1` #2).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_replay_session_constrained_lru_eviction_matches_native_parity() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let turns = [
        ("p1", vec![ProtocolReplayStep::EndTurn {}]),
        ("p2", vec![ProtocolReplayStep::EndTurn {}]),
        ("p3", vec![ProtocolReplayStep::EndTurn {}]),
        ("p4", vec![ProtocolReplayStep::EndTurn {}]),
    ];
    let (mut header_json, mut body_json, _) =
        build_synthetic_multi_turn_save(&scenario, "wasm-lru-parity", 603, &turns);

    // Keep checkpoints [0, 2, 4] and pin exact snapshot JSON byte lengths for cross-target parity.
    let cp0 = body_json["checkpoints"][0].clone();
    let cp2 = body_json["checkpoints"][2].clone();
    let cp4 = body_json["checkpoints"][4].clone();
    let turn0_bytes = measure_dynamic_state_json_bytes(&cp0["dynamic_state"]);
    let turn2_bytes = measure_dynamic_state_json_bytes(&cp2["dynamic_state"]);
    let turn4_bytes = measure_dynamic_state_json_bytes(&cp4["dynamic_state"]);
    let turn3_bytes =
        measure_dynamic_state_json_bytes(&body_json["checkpoints"][3]["dynamic_state"]);
    let expected_turn3_hash = body_json["checkpoints"][3]["state_hash"]
        .as_str()
        .expect("turn 3 hash")
        .to_owned();
    let expected_turn4_hash = cp4["state_hash"].as_str().expect("turn 4 hash").to_owned();

    body_json["checkpoints"] = json!([cp0, cp2, cp4]);
    header_json["retained_checkpoint_count"] = json!(3);
    let save_bytes = repack_save_container(&mut header_json, &body_json, true);

    // Budget admits 0, 4, 2 (exact sum + 64 bytes) -> initial recency 4 > 0 > 2.
    let constrained_budget = turn0_bytes + turn2_bytes + turn4_bytes + 64;
    let mut replay = ReplaySession::from_save_bytes(scenario, &save_bytes, constrained_budget)
        .expect("open constrained replay");

    let initial_stats = replay.cache_stats();
    assert_eq!(initial_stats.entries, 3);
    assert_eq!(
        initial_stats.cached_bytes,
        turn0_bytes + turn2_bytes + turn4_bytes
    );
    assert_eq!(initial_stats.hits, 0);
    assert_eq!(initial_stats.misses, 0);

    // Jump to 3 (miss using 2 -> touches 2 -> evicts 0 -> caches only target 3).
    replay.jump_to_turn(3).expect("jump to 3");
    assert_eq!(replay.state_hash().to_hex(), expected_turn3_hash);
    let after_jump_3 = replay.cache_stats();
    assert_eq!(after_jump_3.entries, 3);
    assert_eq!(
        after_jump_3.cached_bytes,
        turn2_bytes + turn3_bytes + turn4_bytes
    );
    assert_eq!(after_jump_3.hits, 0);
    assert_eq!(after_jump_3.misses, 1);

    // Jump to 4 MUST hit; jump to 0 MUST miss and regenerate Turn 0.
    replay.jump_to_turn(4).expect("jump to 4");
    assert_eq!(replay.state_hash().to_hex(), expected_turn4_hash);
    assert_eq!(replay.cache_stats().hits, 1);
    assert_eq!(replay.cache_stats().misses, 1);

    replay.jump_to_turn(0).expect("jump to 0 regenerates");
    assert_eq!(replay.cache_stats().hits, 1);
    assert_eq!(replay.cache_stats().misses, 2);
}
