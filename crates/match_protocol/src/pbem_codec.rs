//! Canonical UTF-8 JSON codec and committed-record matching helpers for relay-ready
//! [`PbemTurnBundle`] deltas (`G-3`, `G-4`, `INV-3`, `INV-4`).

use sim_core::{CANONICAL_HASH_VERSION, RULESET_VERSION, SCHEMA_VERSION, ScenarioBundleHash};

use crate::error::{MatchProtocolError, MatchProtocolErrorCode};
use crate::save_codec::BoundedWriter;
use crate::scanner::{scan_raw_json_keys_fallthrough, validate_idempotency_key, validate_match_id};
use crate::version_precheck::precheck_pbem_bundle_versions;
use crate::wire::{CommittedTurnRecord, PbemTurnBundle, PbemTurnBundleHeader};
use crate::{MAX_PBEM_BUNDLE_BYTES, PROTOCOL_VERSION};

/// Builds a [`PbemTurnBundle`] from a sealed [`CommittedTurnRecord`].
pub(crate) fn bundle_from_record(
    match_id: &str,
    scenario_hash: ScenarioBundleHash,
    record: &CommittedTurnRecord,
) -> PbemTurnBundle {
    PbemTurnBundle {
        header: PbemTurnBundleHeader {
            schema_version: SCHEMA_VERSION.to_owned(),
            protocol_version: PROTOCOL_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            scenario_bundle_hash: scenario_hash,
            match_id: match_id.to_owned(),
            turn_seq: record.turn_seq,
            campaign_turn: record.campaign_turn,
            active_side: record.active_side,
            active_power: record.active_power.clone(),
            idempotency_key: record.idempotency_key.clone(),
            prev_state_hash: record.prev_state_hash,
            post_state_hash: record.post_state_hash,
            prev_chain_hash: record.prev_chain_hash,
            chain_hash: record.chain_hash,
        },
        steps: record.steps.clone(),
    }
}

/// Returns `true` iff `bundle` matches a previously committed `record` across every header field
/// and exact replay step sequence.
pub(crate) fn bundle_matches_committed_record(
    match_id: &str,
    scenario_hash: ScenarioBundleHash,
    bundle: &PbemTurnBundle,
    record: &CommittedTurnRecord,
) -> bool {
    let header = &bundle.header;
    header.scenario_bundle_hash == scenario_hash
        && header.match_id == match_id
        && header.turn_seq == record.turn_seq
        && header.campaign_turn == record.campaign_turn
        && header.active_side == record.active_side
        && header.active_power == record.active_power
        && header.idempotency_key == record.idempotency_key
        && header.prev_state_hash == record.prev_state_hash
        && header.post_state_hash == record.post_state_hash
        && header.prev_chain_hash == record.prev_chain_hash
        && header.chain_hash == record.chain_hash
        && bundle.steps == record.steps
}

/// Encodes `bundle` as strict compact canonical UTF-8 JSON bounded by 16 MiB, verifying size
/// through a bounded sink before allocating the output `String`.
pub(crate) fn encode_turn_bundle_json(
    bundle: &PbemTurnBundle,
) -> Result<String, MatchProtocolError> {
    validate_match_id(&bundle.header.match_id)?;
    validate_idempotency_key(&bundle.header.idempotency_key)?;
    let mut size_check = BoundedWriter::new(std::io::sink(), MAX_PBEM_BUNDLE_BYTES);
    let check_result = serde_json::to_writer(&mut size_check, bundle);
    let (_, encoded_length, exceeded_limit) = size_check.into_parts();
    if exceeded_limit {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "encoded PBEM turn bundle exceeds 16 MiB",
        ));
    }
    if check_result.is_err() {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "failed to serialize PbemTurnBundle to canonical JSON",
        ));
    }
    let mut output_bytes = Vec::with_capacity(encoded_length);
    serde_json::to_writer(&mut output_bytes, bundle).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "failed to serialize PbemTurnBundle to canonical JSON",
        )
    })?;
    String::from_utf8(output_bytes).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "serialized PBEM turn bundle was not valid UTF-8",
        )
    })
}

/// Decodes and validates a UTF-8 JSON `PbemTurnBundle` per `design.md` §2.4 Step 2 precedence.
pub(crate) fn decode_turn_bundle_json(
    raw_json: &str,
) -> Result<PbemTurnBundle, MatchProtocolError> {
    if raw_json.len() > MAX_PBEM_BUNDLE_BYTES {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "PBEM turn bundle JSON exceeds 16 MiB",
        ));
    }
    let raw_bytes = raw_json.as_bytes();
    scan_raw_json_keys_fallthrough(raw_bytes)?;
    precheck_pbem_bundle_versions(raw_bytes)?;
    let bundle: PbemTurnBundle = serde_json::from_slice(raw_bytes).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "PBEM turn bundle failed strict UTF-8 JSON deserialization",
        )
    })?;
    validate_match_id(&bundle.header.match_id)?;
    validate_idempotency_key(&bundle.header.idempotency_key)?;
    Ok(bundle)
}
