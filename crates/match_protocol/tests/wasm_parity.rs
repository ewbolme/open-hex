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
    CommittedTurnRecord, DEFAULT_REPLAY_CACHE_BYTES, ImportBundleOutcome, MatchSession,
    ProtocolReplayStep, ReplaySession, StaffDispatchRecord,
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

/// Pinned canonical UTF-8 JSON snapshot byte sizes (`turn_seq = 0..=4`) for the `sandbox_bundle()`
/// `match_seed = 603` LRU parity fixture across native and `wasm32-unknown-unknown`.
const EXPECTED_LRU_SNAPSHOT_BYTES: [u64; 5] = [18_433, 18_439, 18_446, 18_458, 18_459];

/// Pinned canonical `WorldStateHash` hex digests (`turn_seq = 0..=4`) for the `sandbox_bundle()`
/// `match_seed = 603` LRU parity fixture across native and `wasm32-unknown-unknown`.
const EXPECTED_LRU_STATE_HASHES: [&str; 5] = [
    "9975386a02407698f7e140613c73e4b3109a599630eed6eef4c559aba5da26df",
    "5d3131fe26d8fa3b140de97425fabae8f3abf247ed2ceeb9be8f9356fcf0c7d7",
    "8038838634e359b4ea7466b2a32e35ca2282220884f6a5060a7ea8e0e8ced90c",
    "b39f0cb0d54485d198b52402e0960852c51ec05d8634bf8f06d89557dec45964",
    "f403d9732479a36319ce607f9bb27c920e88390642a6c879cee06e0d93a39131",
];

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

    let mut expected_previous_chain = compute_expected_genesis_chain_hash(
        scenario.bundle_hash(),
        "wasm-parity-602",
        602,
        sender.initial_state_hash(),
    );
    let mut expected_previous_state = sender.initial_state_hash();

    for (turn_index, (idempotency_key, steps)) in keyed_turns.iter().enumerate() {
        let turn_seq = (turn_index + 1) as u32;
        let campaign_turn = sender.turn();
        let active_side = sender.active_side();
        let active_power = sender.active_power().clone();

        apply_protocol_steps_on_session(&mut sender, steps);
        let (_, bundle) = sender.end_turn(*idempotency_key).expect("sender end_turn");
        let expected_chain = compute_expected_turn_chain_hash(
            expected_previous_chain,
            turn_seq,
            campaign_turn,
            active_side,
            &active_power,
            idempotency_key,
            expected_previous_state,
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
        expected_previous_chain = expected_chain;
        expected_previous_state = sender.state_hash();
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

/// Verifies bit-identical constrained-budget non-evicting endpoint-first seeding, reverse-priority
/// initial recency (`4 > 0 > 2`), and target-only unified LRU eviction parity against pinned
/// native byte sizes and `WorldStateHash` digests on native and `wasm32-unknown-unknown` (`G-1`,
/// `G-6`, `INV-1`, `§4.3.1` #2).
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
    let (mut header_json, mut body_json, full_save) =
        build_synthetic_multi_turn_save(&scenario, "wasm-lru-parity", 603, &turns);

    // Cross-check runtime oracle byte counts and state hashes against pinned native constants.
    let actual_sizes: [u64; 5] = std::array::from_fn(|index| {
        measure_dynamic_state_json_bytes(&body_json["checkpoints"][index]["dynamic_state"])
    });
    let actual_hashes: Vec<&str> = (0..5)
        .map(|index| {
            body_json["checkpoints"][index]["state_hash"]
                .as_str()
                .expect("state_hash")
        })
        .collect();
    assert_eq!(actual_sizes, EXPECTED_LRU_SNAPSHOT_BYTES);
    assert_eq!(actual_hashes.as_slice(), &EXPECTED_LRU_STATE_HASHES);

    let [
        turn0_bytes,
        turn1_bytes,
        turn2_bytes,
        turn3_bytes,
        turn4_bytes,
    ] = EXPECTED_LRU_SNAPSHOT_BYTES;

    // 1. Endpoint-first constrained seeding on 5-checkpoint save [0, 1, 2, 3, 4] with 2-entry cap.
    let two_entry_budget = turn0_bytes + turn4_bytes;
    assert!(two_entry_budget < turn0_bytes + turn1_bytes + turn4_bytes);
    let mut endpoint_replay =
        ReplaySession::from_save_bytes(scenario.clone(), &full_save, two_entry_budget)
            .expect("open 2-entry endpoint replay");
    assert_eq!(endpoint_replay.cache_stats().entries, 2);
    assert_eq!(endpoint_replay.cache_stats().cached_bytes, two_entry_budget);
    endpoint_replay.jump_to_turn(4).expect("4 must hit");
    assert_eq!(
        endpoint_replay.state_hash().to_hex(),
        EXPECTED_LRU_STATE_HASHES[4]
    );
    assert_eq!(endpoint_replay.cache_stats().hits, 1);
    assert_eq!(endpoint_replay.cache_stats().misses, 0);
    endpoint_replay.jump_to_turn(1).expect("1 must miss");
    assert_eq!(
        endpoint_replay.state_hash().to_hex(),
        EXPECTED_LRU_STATE_HASHES[1]
    );
    assert_eq!(endpoint_replay.cache_stats().misses, 1);

    // 2. Reverse-priority initial recency (4 > 0 > 2) on sparse save [0, 2, 4] with exact budget.
    let checkpoint_0 = body_json["checkpoints"][0].clone();
    let checkpoint_2 = body_json["checkpoints"][2].clone();
    let checkpoint_4 = body_json["checkpoints"][4].clone();
    body_json["checkpoints"] = json!([checkpoint_0.clone(), checkpoint_2, checkpoint_4.clone()]);
    header_json["retained_checkpoint_count"] = json!(3);
    let sparse_save = repack_save_container(&mut header_json, &body_json, true);

    let exact_three_budget = (turn0_bytes + turn2_bytes + turn4_bytes)
        .max(turn0_bytes + turn1_bytes + turn4_bytes)
        .max(turn2_bytes + turn3_bytes + turn4_bytes);
    assert!(exact_three_budget < turn0_bytes + turn1_bytes + turn2_bytes + turn4_bytes);
    assert!(exact_three_budget < turn0_bytes + turn2_bytes + turn3_bytes + turn4_bytes);

    let mut recency_probe_a =
        ReplaySession::from_save_bytes(scenario.clone(), &sparse_save, exact_three_budget)
            .expect("open reverse-recency probe A");
    recency_probe_a
        .jump_to_turn(1)
        .expect("jump 0 -> 1 touches 0 and evicts 2");
    assert_eq!(
        recency_probe_a.state_hash().to_hex(),
        EXPECTED_LRU_STATE_HASHES[1]
    );
    assert_eq!(
        recency_probe_a.cache_stats().cached_bytes,
        turn0_bytes + turn1_bytes + turn4_bytes
    );
    recency_probe_a.jump_to_turn(4).expect("4 must hit");
    assert_eq!(recency_probe_a.cache_stats().hits, 1);
    assert_eq!(recency_probe_a.cache_stats().misses, 1);
    recency_probe_a
        .jump_to_turn(2)
        .expect("evicted 2 must miss");
    assert_eq!(recency_probe_a.cache_stats().misses, 2);

    let mut recency_probe_b =
        ReplaySession::from_save_bytes(scenario.clone(), &sparse_save, exact_three_budget)
            .expect("open reverse-recency probe B");
    recency_probe_b
        .jump_to_turn(3)
        .expect("jump 0 -> 3 touches 2 and evicts 0");
    assert_eq!(
        recency_probe_b.state_hash().to_hex(),
        EXPECTED_LRU_STATE_HASHES[3]
    );
    assert_eq!(
        recency_probe_b.cache_stats().cached_bytes,
        turn2_bytes + turn3_bytes + turn4_bytes
    );
    recency_probe_b.jump_to_turn(4).expect("4 must hit");
    assert_eq!(recency_probe_b.cache_stats().hits, 1);
    assert_eq!(recency_probe_b.cache_stats().misses, 1);
    recency_probe_b
        .jump_to_turn(0)
        .expect("evicted 0 must regenerate");
    assert_eq!(
        recency_probe_b.state_hash().to_hex(),
        EXPECTED_LRU_STATE_HASHES[0]
    );
    assert_eq!(recency_probe_b.cache_stats().misses, 2);

    // 3. Target-only admission on [0, 4]: jumping 0 -> 3 caches only 3, leaving 1 a miss.
    body_json["checkpoints"] = json!([checkpoint_0, checkpoint_4]);
    header_json["retained_checkpoint_count"] = json!(2);
    let endpoints_only_save = repack_save_container(&mut header_json, &body_json, true);
    let mut target_only =
        ReplaySession::from_save_bytes(scenario, &endpoints_only_save, DEFAULT_REPLAY_CACHE_BYTES)
            .expect("open target-only replay");
    target_only.jump_to_turn(3).expect("replay 0 -> 3");
    assert_eq!(target_only.cache_stats().entries, 3);
    assert_eq!(
        target_only.cache_stats().cached_bytes,
        turn0_bytes + turn3_bytes + turn4_bytes
    );
    target_only
        .jump_to_turn(1)
        .expect("uncached intermediate 1 must miss");
    assert_eq!(target_only.cache_stats().hits, 0);
    assert_eq!(target_only.cache_stats().misses, 2);
}
