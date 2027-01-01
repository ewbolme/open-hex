//! Binary `OHSV` save-container framing, raw RFC 1951 DEFLATE compression, independent `§2.2.4`
//! binary `SHA-256` hash-chain oracles, and JSON save-body hash-chain recomputation helpers.

use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use match_protocol::{ProtocolReplayStep, SAVE_CONTAINER_MAGIC, SAVE_FORMAT_VERSION};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sim_core::{
    DigestHex, MajorPowerId, PlayableSide, ScenarioBundleHash, WorldDynamicState, WorldStateHash,
};

use super::scenario::slug;

/// Unpacked components of an `OHSV` save container frame for white-box inspection and assertions.
#[derive(Debug, Clone)]
pub struct UnpackedSaveContainer {
    /// Parsed `SaveBody` JSON object.
    pub body_json: Value,
    /// Exact uncompressed UTF-8 JSON header bytes from the frame.
    pub raw_header_bytes: Vec<u8>,
    /// Exact decompressed UTF-8 JSON body bytes from the frame.
    pub raw_body_plain_bytes: Vec<u8>,
    /// Exact compressed `SaveBody` bytes from the frame.
    pub compressed_body: Vec<u8>,
}

/// Formats `match_seed` into the pinned 16-character lowercase hexadecimal wire representation.
pub fn format_match_seed_hex(match_seed: u64) -> String {
    format!("{match_seed:016x}")
}

/// Computes the raw SHA-256 [`DigestHex`] over `bytes`.
pub fn sha256_digest_hex(bytes: &[u8]) -> DigestHex {
    let raw_digest: [u8; 32] = Sha256::digest(bytes).into();
    DigestHex(raw_digest)
}

/// Measures the exact canonical UTF-8 JSON byte length of a typed `sim_core::WorldDynamicState`.
pub fn measure_dynamic_state_json_bytes(dynamic_json: &Value) -> u64 {
    let typed_state: WorldDynamicState =
        serde_json::from_value(dynamic_json.clone()).expect("decode WorldDynamicState");
    serde_json::to_vec(&typed_state)
        .expect("encode canonical WorldDynamicState")
        .len() as u64
}

/// Compresses `plain_bytes` with raw RFC 1951 DEFLATE at fixed `Compression::new(6)`.
pub fn compress_raw_deflate_level_6(plain_bytes: &[u8]) -> Vec<u8> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(6));
    encoder
        .write_all(plain_bytes)
        .expect("raw deflate write must succeed");
    encoder.finish().expect("raw deflate finish must succeed")
}

/// Computes the independent `design.md` §2.2.4 genesis (`turn_seq == 0`) domain-tagged `chain_hash`.
pub fn compute_expected_genesis_chain_hash(
    scenario_bundle_hash: ScenarioBundleHash,
    match_id: &str,
    match_seed: u64,
    initial_state_hash: WorldStateHash,
) -> DigestHex {
    let seed_hex = format_match_seed_hex(match_seed);
    let mut hasher = Sha256::new();
    hasher.update(b"open-hex:match-protocol:chain:v1");
    hasher.update([0x00_u8]);
    hasher.update(scenario_bundle_hash.0);
    hasher.update((match_id.len() as u32).to_be_bytes());
    hasher.update(match_id.as_bytes());
    hasher.update((seed_hex.len() as u32).to_be_bytes());
    hasher.update(seed_hex.as_bytes());
    hasher.update(initial_state_hash.0);
    let digest: [u8; 32] = hasher.finalize().into();
    DigestHex(digest)
}

/// Computes the independent `design.md` §2.2.4 per-turn (`turn_seq >= 1`) domain-tagged `chain_hash`.
#[allow(clippy::too_many_arguments)]
pub fn compute_expected_turn_chain_hash(
    previous_chain_hash: DigestHex,
    turn_seq: u32,
    campaign_turn: u32,
    active_side: PlayableSide,
    active_power: &MajorPowerId,
    idempotency_key: &str,
    previous_state_hash: WorldStateHash,
    post_state_hash: WorldStateHash,
    steps: &[ProtocolReplayStep],
) -> DigestHex {
    let active_side_text = match active_side {
        PlayableSide::Allies => "allies",
        PlayableSide::Axis => "axis",
    };
    let steps_json = serde_json::to_vec(steps).expect("canonical steps JSON must encode");
    let mut hasher = Sha256::new();
    hasher.update(b"open-hex:match-protocol:chain:v1");
    hasher.update([0x01_u8]);
    hasher.update(previous_chain_hash.0);
    hasher.update(turn_seq.to_be_bytes());
    hasher.update(campaign_turn.to_be_bytes());
    hasher.update((active_side_text.len() as u32).to_be_bytes());
    hasher.update(active_side_text.as_bytes());
    hasher.update((active_power.as_str().len() as u32).to_be_bytes());
    hasher.update(active_power.as_str().as_bytes());
    hasher.update((idempotency_key.len() as u32).to_be_bytes());
    hasher.update(idempotency_key.as_bytes());
    hasher.update(previous_state_hash.0);
    hasher.update(post_state_hash.0);
    hasher.update((steps_json.len() as u32).to_be_bytes());
    hasher.update(&steps_json);
    let digest: [u8; 32] = hasher.finalize().into();
    DigestHex(digest)
}

/// Packs raw binary `OHSV` frame bytes from arbitrary magic, version, header bytes, and body bytes.
pub fn pack_raw_save_frame(
    magic: [u8; 4],
    format_version: u8,
    header_bytes: &[u8],
    body_bytes: &[u8],
) -> Vec<u8> {
    let mut framed_bytes = Vec::with_capacity(9 + header_bytes.len() + body_bytes.len());
    framed_bytes.extend_from_slice(&magic);
    framed_bytes.push(format_version);
    framed_bytes.extend_from_slice(&(header_bytes.len() as u32).to_le_bytes());
    framed_bytes.extend_from_slice(header_bytes);
    framed_bytes.extend_from_slice(body_bytes);
    framed_bytes
}

/// Unpacks a valid `OHSV` save container into parsed body JSON and exact raw frame slices.
pub fn unpack_save_container(save_bytes: &[u8]) -> UnpackedSaveContainer {
    assert!(save_bytes.len() >= 9, "save container shorter than header");
    assert_eq!(&save_bytes[0..4], &SAVE_CONTAINER_MAGIC);
    assert_eq!(save_bytes[4], SAVE_FORMAT_VERSION);
    let header_len =
        u32::from_le_bytes([save_bytes[5], save_bytes[6], save_bytes[7], save_bytes[8]]) as usize;
    let raw_header_bytes = save_bytes[9..(9 + header_len)].to_vec();
    let compressed_body = save_bytes[(9 + header_len)..].to_vec();
    let mut body_plain_bytes = Vec::new();
    DeflateDecoder::new(compressed_body.as_slice())
        .read_to_end(&mut body_plain_bytes)
        .expect("DEFLATE body must decode");
    let body_json: Value = serde_json::from_slice(&body_plain_bytes).expect("body JSON must parse");
    UnpackedSaveContainer {
        body_json,
        raw_header_bytes,
        raw_body_plain_bytes: body_plain_bytes,
        compressed_body,
    }
}

/// Repacks `header_json` and `body_json` into an `OHSV` frame, optionally refreshing `body_sha256`.
pub fn repack_save_container(
    header_json: &mut Value,
    body_json: &Value,
    refresh_body_sha256: bool,
) -> Vec<u8> {
    let body_plain_bytes = serde_json::to_vec(body_json).expect("serialize body JSON");
    let compressed_body = compress_raw_deflate_level_6(&body_plain_bytes);
    if refresh_body_sha256 {
        header_json["body_sha256"] = Value::String(sha256_digest_hex(&compressed_body).to_hex());
    }
    let header_bytes = serde_json::to_vec(header_json).expect("serialize header JSON");
    pack_raw_save_frame(
        SAVE_CONTAINER_MAGIC,
        SAVE_FORMAT_VERSION,
        &header_bytes,
        &compressed_body,
    )
}

/// Filters `body_json["checkpoints"]` in place to the checkpoint indexes in `kept_turns` and
/// updates `header_json["retained_checkpoint_count"]`.
pub fn retain_checkpoints(header_json: &mut Value, body_json: &mut Value, kept_turns: &[usize]) {
    let kept_checkpoints: Vec<Value> = kept_turns
        .iter()
        .map(|&turn_index| body_json["checkpoints"][turn_index].clone())
        .collect();
    body_json["checkpoints"] = Value::Array(kept_checkpoints);
    header_json["retained_checkpoint_count"] = json!(kept_turns.len());
}

/// Repacks `base_header` and `base_body` retaining only the checkpoint indexes in `kept_turns`.
pub fn repack_sparse_checkpoints_save(
    base_header: &Value,
    base_body: &Value,
    kept_turns: &[usize],
) -> Vec<u8> {
    let mut header_json = base_header.clone();
    let mut body_json = base_body.clone();
    retain_checkpoints(&mut header_json, &mut body_json, kept_turns);
    repack_save_container(&mut header_json, &body_json, true)
}

/// Recomputes `turn_records[start_index..].{prev_chain_hash,chain_hash}` and
/// `header.latest_chain_hash` in place starting from `turn_records[start_index].prev_chain_hash`.
pub fn recompute_save_chain_hashes_from(
    header_json: &mut Value,
    body_json: &mut Value,
    start_index: usize,
) {
    let turn_records = body_json["turn_records"]
        .as_array_mut()
        .expect("turn_records array");
    if start_index >= turn_records.len() {
        return;
    }

    let mut previous_chain_hash = DigestHex::from_hex(
        turn_records[start_index]["prev_chain_hash"]
            .as_str()
            .expect("starting prev_chain_hash"),
    )
    .expect("valid starting chain hash hex");

    for record in turn_records[start_index..].iter_mut() {
        record["prev_chain_hash"] = json!(previous_chain_hash);
        let turn_seq = record["turn_seq"].as_u64().expect("turn_seq") as u32;
        let campaign_turn = record["campaign_turn"].as_u64().expect("campaign_turn") as u32;
        let active_side: PlayableSide =
            serde_json::from_value(record["active_side"].clone()).expect("active_side");
        let active_power: MajorPowerId =
            slug(record["active_power"].as_str().expect("active_power"));
        let idempotency_key = record["idempotency_key"]
            .as_str()
            .expect("idempotency_key")
            .to_owned();
        let previous_state_hash =
            WorldStateHash::from_hex(record["prev_state_hash"].as_str().expect("prev_state_hash"))
                .expect("valid prev_state_hash hex");
        let post_state_hash =
            WorldStateHash::from_hex(record["post_state_hash"].as_str().expect("post_state_hash"))
                .expect("valid post_state_hash hex");
        let steps: Vec<ProtocolReplayStep> =
            serde_json::from_value(record["steps"].clone()).expect("steps");
        let next_chain_hash = compute_expected_turn_chain_hash(
            previous_chain_hash,
            turn_seq,
            campaign_turn,
            active_side,
            &active_power,
            &idempotency_key,
            previous_state_hash,
            post_state_hash,
            &steps,
        );
        record["chain_hash"] = json!(next_chain_hash);
        previous_chain_hash = next_chain_hash;
    }

    header_json["latest_chain_hash"] = json!(previous_chain_hash);
}

/// Recomputes every `turn_records[i].{prev_chain_hash,chain_hash}` and `header.latest_chain_hash`
/// in place so tampered JSON fixtures remain cryptographically linked across turns.
pub fn recompute_save_chain_hashes(header_json: &mut Value, body_json: &mut Value) {
    recompute_save_chain_hashes_from(header_json, body_json, 0);
}
