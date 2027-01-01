//! Binary `OHSV` `SaveContainer` framing, raw RFC 1951 DEFLATE codec (`Compression::new(6)`),
//! `§2.4` ordered validation pipeline (Steps 1–13), `PbemTurnBundle` canonical JSON codec, and
//! closed-form `§2.3` checkpoint pruning (`G-2`, `G-3`, `G-4`, `INV-1`, `INV-3`..`INV-5`).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::sync::Arc;

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use fog_of_war::SimulationEngine;
use sim_core::{
    CANONICAL_HASH_VERSION, DigestHex, MEMORY_SCHEMA_VERSION, MajorPowerId, MemoryBankKind,
    MemoryEnvelope, PlayableSide, RULESET_VERSION, SCHEMA_VERSION, SideDef, SideId, StaticScenario,
    WorldState, WorldStateHash,
};
use turn_engine::TurnEngine;

use crate::error::{
    MatchProtocolError, MatchProtocolErrorCode, map_memory_sim_error, validate_save_frame_sizes,
};
use crate::hash_chain::{
    TurnChainLinkInput, compute_genesis_chain_hash, compute_turn_chain_hash, sha256_digest,
};
use crate::scanner::{
    format_match_seed, parse_match_seed, precheck_pbem_bundle_versions,
    precheck_save_header_versions, scan_memory_payload_strict_json, scan_raw_json_keys_fallthrough,
    validate_dispatch_caps_and_scan, validate_idempotency_key, validate_match_id,
};
use crate::wire::{
    CommittedTurnRecord, PbemTurnBundle, ProtocolReplayStep, RetainedCheckpoint, SaveBody,
    SaveHeader, StaffDispatchRecord, UnverifiedMemoryEnvelope,
};
use crate::{
    MAX_PBEM_BUNDLE_BYTES, MAX_RETAINED_CHECKPOINTS, MAX_RETAINED_STAFF_DISPATCHES,
    MAX_SAVE_BODY_UNCOMPRESSED_BYTES, MAX_SAVE_HEADER_BYTES, PROTOCOL_VERSION,
    SAVE_CONTAINER_MAGIC, SAVE_FORMAT_VERSION,
};

/// Minimum `OHSV` frame header size: `magic (4) + format_version (1) + header_len_le (4)`.
const SAVE_FRAME_PREFIX_BYTES: usize = 9;

/// Verified components returned after executing `SaveContainer` validation Steps 1–13.
pub(crate) struct DecodedSaveContainer {
    /// Verified uncompressed `SaveHeader`.
    pub(crate) header: SaveHeader,
    /// Parsed canonical `u64` match PRNG seed.
    pub(crate) match_seed: u64,
    /// Latest verified checkpoint world state at `header.turn_seq`.
    pub(crate) latest_world: WorldState,
    /// Validated contiguous sealed turn records (`1..=header.turn_seq`).
    pub(crate) turn_records: Vec<CommittedTurnRecord>,
    /// Validated ascending retained checkpoints (`1..=16`).
    pub(crate) checkpoints: Vec<RetainedCheckpoint>,
    /// Validated sliding-window staff dispatches (`<= 256`).
    pub(crate) staff_dispatches: Vec<StaffDispatchRecord>,
    /// Validated memory envelopes keyed canonically by `(major_power_id, bank_kind)`.
    pub(crate) memory_envelopes: BTreeMap<(MajorPowerId, MemoryBankKind), MemoryEnvelope>,
}

/// Verified slices returned by `SaveContainer` Step 1 framing inspection.
struct FramedSaveSlices<'bytes> {
    /// Uncompressed UTF-8 JSON `SaveHeader` bytes.
    header_bytes: &'bytes [u8],
    /// Raw RFC 1951 deflate-compressed `SaveBody` bytes.
    compressed_body: &'bytes [u8],
}

/// Inputs required to encode a verified `OHSV` `SaveContainer`.
pub(crate) struct SaveEncodeInput<'a> {
    /// Scenario bundle hash referenced by the header.
    pub(crate) scenario_bundle_hash: sim_core::ScenarioBundleHash,
    /// Validated match identifier.
    pub(crate) match_id: &'a str,
    /// Canonical `u64` match PRNG seed.
    pub(crate) match_seed: u64,
    /// Count of sealed power turns.
    pub(crate) turn_seq: u32,
    /// Turn-0 post-init `WorldStateHash`.
    pub(crate) initial_state_hash: WorldStateHash,
    /// `WorldStateHash` at `turn_seq`.
    pub(crate) latest_state_hash: WorldStateHash,
    /// Latest hash-chain link at `turn_seq`.
    pub(crate) latest_chain_hash: DigestHex,
    /// Permanent campaign victor at `turn_seq`, if any.
    pub(crate) victor: Option<PlayableSide>,
    /// Committed sealed turn history.
    pub(crate) turn_records: &'a [CommittedTurnRecord],
    /// Bounded ascending checkpoints.
    pub(crate) checkpoints: &'a [RetainedCheckpoint],
    /// Sliding-window staff dispatches.
    pub(crate) staff_dispatches: &'a [StaffDispatchRecord],
    /// Verified memory envelopes in canonical `BTreeMap` order.
    pub(crate) memory_envelopes: &'a BTreeMap<(MajorPowerId, MemoryBankKind), MemoryEnvelope>,
}

/// Applies the closed-form `§2.3` retention rule keeping `0`, latest, and at most 16 checkpoints.
pub(crate) fn prune_checkpoints(checkpoints: &mut Vec<RetainedCheckpoint>) {
    while checkpoints.len() > MAX_RETAINED_CHECKPOINTS {
        let last_index = checkpoints.len() - 1;
        let mut best_index = 1usize;
        let mut best_gap = u32::MAX;
        let mut best_turn = u32::MAX;
        for index in 1..last_index {
            let (Some(previous), Some(current), Some(next)) = (
                checkpoints.get(index - 1),
                checkpoints.get(index),
                checkpoints.get(index + 1),
            ) else {
                return;
            };
            let gap = next.turn_seq.saturating_sub(previous.turn_seq);
            if gap < best_gap || (gap == best_gap && current.turn_seq < best_turn) {
                best_gap = gap;
                best_turn = current.turn_seq;
                best_index = index;
            }
        }
        checkpoints.remove(best_index);
    }
}

/// Resolves the immutable [`SideId`] for `major_power_id` in `scenario`.
pub(crate) fn scenario_power_side(
    scenario: &StaticScenario,
    major_power_id: &MajorPowerId,
) -> Option<SideId> {
    scenario
        .major_power_defs()
        .get(major_power_id)
        .map(|power_def| power_def.side_id.clone())
}

/// Resolves the [`PlayableSide`] enum corresponding to `side_id` in `scenario`.
pub(crate) fn scenario_playable_side(
    scenario: &StaticScenario,
    side_id: &SideId,
) -> Option<PlayableSide> {
    match scenario.sides().get(side_id)? {
        SideDef::Playable { side } => Some(*side),
        SideDef::Neutral => None,
    }
}

/// Verifies `steps` is non-empty, has zero interior `EndTurn` steps, and obeys trailing `EndTurn`.
pub(crate) fn validate_step_list_structure(
    steps: &[ProtocolReplayStep],
    require_trailing_end_turn: bool,
) -> Result<(), MatchProtocolError> {
    let Some((last_step, leading_steps)) = steps.split_last() else {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidBoundary,
            "turn step list must not be empty",
        ));
    };
    if leading_steps
        .iter()
        .any(|step| matches!(step, ProtocolReplayStep::EndTurn {}))
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidBoundary,
            "turn step list must not contain interior EndTurn steps",
        ));
    }
    let has_trailing_end_turn = matches!(last_step, ProtocolReplayStep::EndTurn {});
    if require_trailing_end_turn && !has_trailing_end_turn {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidBoundary,
            "non-terminal turn record must end with EndTurn",
        ));
    }
    if !require_trailing_end_turn && has_trailing_end_turn {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidBoundary,
            "sealed terminal turn record must omit trailing EndTurn",
        ));
    }
    Ok(())
}

/// Executes `SaveContainer` Step 1 binary framing checks.
fn parse_save_frame(save_bytes: &[u8]) -> Result<FramedSaveSlices<'_>, MatchProtocolError> {
    let (Some(prefix), Some(remainder)) = (
        save_bytes.get(..SAVE_FRAME_PREFIX_BYTES),
        save_bytes.get(SAVE_FRAME_PREFIX_BYTES..),
    ) else {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "save container is shorter than minimum 9-byte OHSV prefix",
        ));
    };
    if prefix.get(..4) != Some(SAVE_CONTAINER_MAGIC.as_slice())
        || prefix.get(4).copied() != Some(SAVE_FORMAT_VERSION)
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "save container magic or format version byte is invalid",
        ));
    }
    let (Some(&b0), Some(&b1), Some(&b2), Some(&b3)) =
        (prefix.get(5), prefix.get(6), prefix.get(7), prefix.get(8))
    else {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "save container header length field is missing",
        ));
    };
    let header_len = u32::from_le_bytes([b0, b1, b2, b3]) as usize;
    if header_len > MAX_SAVE_HEADER_BYTES {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "save container header exceeds MAX_SAVE_HEADER_BYTES",
        ));
    }
    let (Some(header_bytes), Some(compressed_body)) =
        (remainder.get(..header_len), remainder.get(header_len..))
    else {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "save container header slice extends past frame boundary",
        ));
    };
    Ok(FramedSaveSlices {
        header_bytes,
        compressed_body,
    })
}

/// Validates exact v1 header version fields, identifier grammars, `CINV-3`, and `O(1)` count rules.
fn validate_header_self_consistency(header: &SaveHeader) -> Result<u64, MatchProtocolError> {
    if header.schema_version != SCHEMA_VERSION
        || header.protocol_version != PROTOCOL_VERSION
        || header.ruleset_version != RULESET_VERSION
        || header.canonical_hash_version != CANONICAL_HASH_VERSION
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::IncompatibleVersion,
            "save header versions do not match supported v1 constants",
        ));
    }
    let memory_version_ok = if header.memory_envelope_count == 0 {
        header.memory_schema_version.is_none()
    } else {
        header.memory_schema_version.as_deref() == Some(MEMORY_SCHEMA_VERSION)
    };
    if !memory_version_ok {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "save header memory_schema_version does not match memory_envelope_count",
        ));
    }
    validate_match_id(&header.match_id)?;
    let match_seed = parse_match_seed(&header.match_seed)?;
    validate_header_turn_invariants(header)?;
    Ok(match_seed)
}

/// Validates Turn-0 and Turn>=1 `SaveHeader` count, hash, and `idempotency_key` invariants.
fn validate_header_turn_invariants(header: &SaveHeader) -> Result<(), MatchProtocolError> {
    if header.turn_seq == 0 {
        if header.idempotency_key.is_some()
            || header.latest_state_hash != header.initial_state_hash
            || header.retained_checkpoint_count != 1
            || header.retained_dispatch_count != 0
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidFormat,
                "turn-0 save header violates self-consistency invariants",
            ));
        }
        return Ok(());
    }
    let Some(idempotency_key) = header.idempotency_key.as_deref() else {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "non-zero save header must carry idempotency_key",
        ));
    };
    validate_idempotency_key(idempotency_key)?;
    let max_possible_checkpoints = u64::from(header.turn_seq).saturating_add(1);
    if header.retained_checkpoint_count < 2
        || header.retained_checkpoint_count as usize > MAX_RETAINED_CHECKPOINTS
        || u64::from(header.retained_checkpoint_count) > max_possible_checkpoints
        || header.retained_dispatch_count as usize > MAX_RETAINED_STAFF_DISPATCHES
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "save header retained checkpoint or dispatch count is out of bounds",
        ));
    }
    Ok(())
}

/// Executes `SaveContainer` Steps 1–4 returning `(SaveHeader, match_seed, compressed_body)`.
fn inspect_save_header_and_body_slice(
    save_bytes: &[u8],
) -> Result<(SaveHeader, u64, &[u8]), MatchProtocolError> {
    let frame = parse_save_frame(save_bytes)?;
    scan_raw_json_keys_fallthrough(frame.header_bytes)?;
    precheck_save_header_versions(frame.header_bytes)?;
    let header: SaveHeader = serde_json::from_slice(frame.header_bytes).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "save header failed strict UTF-8 JSON deserialization",
        )
    })?;
    let match_seed = validate_header_self_consistency(&header)?;
    Ok((header, match_seed, frame.compressed_body))
}

/// Inspects and validates the uncompressed [`SaveHeader`] of `save_bytes` in `O(1)`.
pub(crate) fn inspect_save_header(save_bytes: &[u8]) -> Result<SaveHeader, MatchProtocolError> {
    let (header, _, _) = inspect_save_header_and_body_slice(save_bytes)?;
    Ok(header)
}

/// Encodes verified session state into a framed raw-DEFLATE `OHSV` `SaveContainer`.
pub(crate) fn encode_save_container(
    input: SaveEncodeInput<'_>,
) -> Result<Vec<u8>, MatchProtocolError> {
    let body = SaveBody {
        turn_records: input.turn_records.to_vec(),
        checkpoints: input.checkpoints.to_vec(),
        staff_dispatches: input.staff_dispatches.to_vec(),
        memory_envelopes: input
            .memory_envelopes
            .values()
            .map(UnverifiedMemoryEnvelope::from)
            .collect(),
    };
    let body_plain_bytes = serde_json::to_vec(&body).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "failed to serialize SaveBody to canonical JSON",
        )
    })?;
    validate_save_frame_sizes(0, body_plain_bytes.len())?;
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(6));
    if encoder.write_all(&body_plain_bytes).is_err() {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::CompressionError,
            "failed to deflate-compress SaveBody",
        ));
    }
    let compressed_body = encoder.finish().map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::CompressionError,
            "failed to finalize raw DEFLATE SaveBody stream",
        )
    })?;
    let memory_envelope_count = u32::try_from(body.memory_envelopes.len()).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::IntegerOverflow,
            "memory envelope count overflowed u32",
        )
    })?;
    let retained_checkpoint_count = u32::try_from(body.checkpoints.len()).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::IntegerOverflow,
            "retained checkpoint count overflowed u32",
        )
    })?;
    let retained_dispatch_count = u32::try_from(body.staff_dispatches.len()).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::IntegerOverflow,
            "retained dispatch count overflowed u32",
        )
    })?;
    let header = SaveHeader {
        schema_version: SCHEMA_VERSION.to_owned(),
        protocol_version: PROTOCOL_VERSION.to_owned(),
        ruleset_version: RULESET_VERSION.to_owned(),
        canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
        memory_schema_version: if memory_envelope_count == 0 {
            None
        } else {
            Some(MEMORY_SCHEMA_VERSION.to_owned())
        },
        scenario_bundle_hash: input.scenario_bundle_hash,
        match_id: input.match_id.to_owned(),
        match_seed: format_match_seed(input.match_seed),
        turn_seq: input.turn_seq,
        idempotency_key: if input.turn_seq == 0 {
            None
        } else {
            input
                .turn_records
                .last()
                .map(|record| record.idempotency_key.clone())
        },
        initial_state_hash: input.initial_state_hash,
        latest_state_hash: input.latest_state_hash,
        latest_chain_hash: input.latest_chain_hash,
        body_sha256: sha256_digest(&compressed_body),
        retained_checkpoint_count,
        retained_dispatch_count,
        memory_envelope_count,
        victor: input.victor,
    };
    let header_bytes = serde_json::to_vec(&header).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "failed to serialize SaveHeader to canonical JSON",
        )
    })?;
    validate_save_frame_sizes(header_bytes.len(), body_plain_bytes.len())?;
    let header_len_le = u32::try_from(header_bytes.len())
        .map_err(|_| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidFormat,
                "encoded save header exceeds u32 frame prefix",
            )
        })?
        .to_le_bytes();
    let total_len = SAVE_FRAME_PREFIX_BYTES
        .saturating_add(header_bytes.len())
        .saturating_add(compressed_body.len());
    let mut framed = Vec::with_capacity(total_len);
    framed.extend_from_slice(&SAVE_CONTAINER_MAGIC);
    framed.push(SAVE_FORMAT_VERSION);
    framed.extend_from_slice(&header_len_le);
    framed.extend_from_slice(&header_bytes);
    framed.extend_from_slice(&compressed_body);
    Ok(framed)
}

/// Decompresses `compressed_body` with raw RFC 1951 DEFLATE enforcing the `256 MiB + 1` cap and
/// zero trailing compressed bytes (`§2.4` Step 6).
fn decompress_save_body(compressed_body: &[u8]) -> Result<Vec<u8>, MatchProtocolError> {
    let mut decoder = DeflateDecoder::new(compressed_body);
    let read_limit = (MAX_SAVE_BODY_UNCOMPRESSED_BYTES as u64).saturating_add(1);
    let mut plain_bytes = Vec::new();
    let read_result = (&mut decoder)
        .take(read_limit)
        .read_to_end(&mut plain_bytes);
    if read_result.is_err()
        || plain_bytes.len() > MAX_SAVE_BODY_UNCOMPRESSED_BYTES
        || decoder.total_in() != compressed_body.len() as u64
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::CompressionError,
            "save body DEFLATE stream is corrupt, exceeds 256 MiB, or has trailing bytes",
        ));
    }
    Ok(plain_bytes)
}

/// Executes Step 9 scenario hash and `SaveHeader`-vs-`SaveBody` structural cross-checks.
fn validate_header_vs_body(
    scenario: &StaticScenario,
    header: &SaveHeader,
    body: &SaveBody,
    genesis_chain_hash: DigestHex,
) -> Result<(), MatchProtocolError> {
    if header.scenario_bundle_hash != scenario.bundle_hash() {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::ScenarioMismatch,
            "save header scenario_bundle_hash does not match scenario",
        ));
    }
    let last_record_key = body
        .turn_records
        .last()
        .map(|record| record.idempotency_key.as_str());
    let checkpoints_ascending =
        body.checkpoints
            .windows(2)
            .all(|pair| match (pair.first(), pair.get(1)) {
                (Some(left), Some(right)) => left.turn_seq < right.turn_seq,
                _ => false,
            });
    let checkpoint_endpoints_ok = body
        .checkpoints
        .first()
        .is_some_and(|first| first.turn_seq == 0)
        && body
            .checkpoints
            .last()
            .is_some_and(|last| last.turn_seq == header.turn_seq);
    let latest_checkpoint_hash_ok = body
        .checkpoints
        .last()
        .is_some_and(|last| last.state_hash == header.latest_state_hash);
    let expected_latest_chain = body
        .turn_records
        .last()
        .map_or(genesis_chain_hash, |record| record.chain_hash);
    if body.turn_records.len() != header.turn_seq as usize
        || last_record_key != header.idempotency_key.as_deref()
        || body.checkpoints.len() != header.retained_checkpoint_count as usize
        || !checkpoints_ascending
        || !checkpoint_endpoints_ok
        || body.staff_dispatches.len() != header.retained_dispatch_count as usize
        || body.memory_envelopes.len() != header.memory_envelope_count as usize
        || !latest_checkpoint_hash_ok
        || header.latest_chain_hash != expected_latest_chain
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "save header metadata diverges from decoded SaveBody contents",
        ));
    }
    Ok(())
}

/// Executes Step 10 Turn-0 genesis anchor, checkpoint restoration, and boundary invariants.
fn validate_checkpoints_step10(
    scenario: &Arc<StaticScenario>,
    header: &SaveHeader,
    match_seed: u64,
    turn_records: &[CommittedTurnRecord],
    checkpoints: &[RetainedCheckpoint],
) -> Result<WorldState, MatchProtocolError> {
    let genesis_engine =
        TurnEngine::from_static_scenario(scenario.clone(), match_seed).map_err(|_| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::EngineError,
                "failed to initialize Turn-0 genesis anchor from scenario",
            )
        })?;
    if genesis_engine.state_hash() != header.initial_state_hash {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::StateHashMismatch,
            "save header initial_state_hash does not match Turn-0 genesis hash",
        ));
    }

    let mut latest_world_opt: Option<WorldState> = None;
    let mut prev_campaign_turn = 0u32;
    let mut prev_action_seq = 0u64;
    for checkpoint in checkpoints {
        let expected_hash = if checkpoint.turn_seq == 0 {
            header.initial_state_hash
        } else {
            let record_index = (checkpoint.turn_seq - 1) as usize;
            let Some(record) = turn_records.get(record_index) else {
                return Err(MatchProtocolError::new(
                    MatchProtocolErrorCode::InvalidFormat,
                    "retained checkpoint references missing turn record",
                ));
            };
            record.post_state_hash
        };
        let world = WorldState::from_checkpoint(scenario.clone(), checkpoint.dynamic_state.clone())
            .map_err(|_| {
                MatchProtocolError::new(
                    MatchProtocolErrorCode::InvalidFormat,
                    "retained checkpoint failed WorldState validation",
                )
            })?;
        if world.turn_meta().match_seed != match_seed {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidFormat,
                "retained checkpoint match_seed diverges from save header",
            ));
        }
        let computed_hash = world.compute_hash();
        if computed_hash != checkpoint.state_hash || computed_hash != expected_hash {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::StateHashMismatch,
                "retained checkpoint state_hash does not match computed hash",
            ));
        }
        let meta = world.turn_meta();
        let active_capitulated = world
            .diplomacy_weather()
            .major_powers
            .get(&meta.active_power)
            .is_some_and(|power| power.capitulated);
        if meta.combat_support.is_some()
            || (checkpoint.turn_seq < header.turn_seq && meta.victor.is_some())
            || (meta.victor.is_none() && active_capitulated)
            || meta.turn < prev_campaign_turn
            || meta.action_seq < prev_action_seq
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "retained checkpoint violates turn-start, victor, or monotonicity boundary",
            ));
        }
        prev_campaign_turn = meta.turn;
        prev_action_seq = meta.action_seq;
        if checkpoint.turn_seq == header.turn_seq {
            latest_world_opt = Some(world);
        } else {
            let next_record_index = checkpoint.turn_seq as usize;
            if let Some(next_record) = turn_records.get(next_record_index)
                && (next_record.campaign_turn != meta.turn
                    || next_record.active_side != meta.active_side
                    || next_record.active_power != meta.active_power)
            {
                return Err(MatchProtocolError::new(
                    MatchProtocolErrorCode::InvalidBoundary,
                    "checkpoint turn metadata disagrees with following committed turn record",
                ));
            }
        }
    }
    let Some(latest_world) = latest_world_opt else {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "retained checkpoints did not include latest turn_seq",
        ));
    };
    if latest_world.turn_meta().victor != header.victor {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "save header victor disagrees with latest checkpoint world victor",
        ));
    }
    Ok(latest_world)
}

/// Executes Step 11 structural and cryptographic validation over `turn_records` without `O(T)`
/// `replay_steps` execution.
fn validate_turn_records_step11(
    scenario: &StaticScenario,
    header: &SaveHeader,
    genesis_chain_hash: DigestHex,
    latest_world: &WorldState,
    turn_records: &[CommittedTurnRecord],
) -> Result<(), MatchProtocolError> {
    let mut expected_prev_state = header.initial_state_hash;
    let mut expected_prev_chain = genesis_chain_hash;
    let mut prev_campaign_turn = 0u32;
    let is_final_terminal = latest_world.turn_meta().victor.is_some();

    for (index, record) in turn_records.iter().enumerate() {
        let expected_turn_seq = u32::try_from(index.saturating_add(1)).map_err(|_| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::IntegerOverflow,
                "turn record index overflowed u32",
            )
        })?;
        if record.turn_seq != expected_turn_seq {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidFormat,
                "turn_records must be contiguous 1-based matching 1..=header.turn_seq",
            ));
        }
        validate_idempotency_key(&record.idempotency_key)?;
        let require_trailing_end_turn = record.turn_seq < header.turn_seq || !is_final_terminal;
        validate_step_list_structure(&record.steps, require_trailing_end_turn)?;
        let owner_side_id = scenario_power_side(scenario, &record.active_power);
        let owner_playable_side = owner_side_id
            .as_ref()
            .and_then(|side_id| scenario_playable_side(scenario, side_id));
        if record.campaign_turn < 1
            || record.campaign_turn < prev_campaign_turn
            || owner_playable_side != Some(record.active_side)
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "turn record campaign_turn or active_power ownership is invalid",
            ));
        }
        if record.prev_chain_hash != expected_prev_chain {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::HashChainCorrupted,
                "turn record prev_chain_hash does not match preceding chain link",
            ));
        }
        if record.prev_state_hash != expected_prev_state {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::StateHashMismatch,
                "turn record prev_state_hash does not match preceding post_state_hash",
            ));
        }
        let recomputed_chain = compute_turn_chain_hash(TurnChainLinkInput {
            prev_chain_hash: record.prev_chain_hash,
            turn_seq: record.turn_seq,
            campaign_turn: record.campaign_turn,
            active_side: record.active_side,
            active_power: &record.active_power,
            idempotency_key: &record.idempotency_key,
            prev_state_hash: record.prev_state_hash,
            post_state_hash: record.post_state_hash,
            steps: &record.steps,
        })?;
        if record.chain_hash != recomputed_chain {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::HashChainCorrupted,
                "turn record chain_hash failed cryptographic recomputation",
            ));
        }
        prev_campaign_turn = record.campaign_turn;
        expected_prev_state = record.post_state_hash;
        expected_prev_chain = record.chain_hash;
    }
    if expected_prev_state != header.latest_state_hash {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::StateHashMismatch,
            "final turn record post_state_hash disagrees with header latest_state_hash",
        ));
    }
    Ok(())
}

/// Executes Step 12 canonical ordering, single-pass `verify_for_world`, and strict JSON `CINV-3`
/// payload verification for `memory_envelopes`.
fn validate_memory_envelopes_step12(
    latest_world: &WorldState,
    raw_envelopes: Vec<UnverifiedMemoryEnvelope>,
) -> Result<BTreeMap<(MajorPowerId, MemoryBankKind), MemoryEnvelope>, MatchProtocolError> {
    let mut verified_map: BTreeMap<(MajorPowerId, MemoryBankKind), MemoryEnvelope> =
        BTreeMap::new();
    let mut previous_key: Option<(MajorPowerId, MemoryBankKind)> = None;
    for raw_envelope in raw_envelopes {
        let envelope = raw_envelope.into_memory_envelope();
        let slot_key = (envelope.major_power_id.clone(), envelope.bank_kind);
        if previous_key
            .as_ref()
            .is_some_and(|prior| *prior >= slot_key)
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidFormat,
                "memory_envelopes must be strictly sorted and unique by (major_power_id, bank_kind)",
            ));
        }
        envelope
            .verify_for_world(latest_world, &envelope.major_power_id, envelope.bank_kind)
            .map_err(map_memory_sim_error)?;
        scan_memory_payload_strict_json(&envelope.payload_utf8)?;
        previous_key = Some(slot_key.clone());
        verified_map.insert(slot_key, envelope);
    }
    Ok(verified_map)
}

/// Executes Step 13 bounds, sequence monotonicity, attribution, and `CINV-3` validation over
/// `staff_dispatches`.
fn validate_dispatches_step13(
    scenario: &StaticScenario,
    header: &SaveHeader,
    turn_records: &[CommittedTurnRecord],
    dispatches: &[StaffDispatchRecord],
) -> Result<(), MatchProtocolError> {
    if dispatches.len() > MAX_RETAINED_STAFF_DISPATCHES {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "retained staff dispatches exceed MAX_RETAINED_STAFF_DISPATCHES",
        ));
    }
    let mut prev_sequence: Option<u32> = None;
    for dispatch in dispatches {
        if prev_sequence.is_some_and(|prior| dispatch.sequence <= prior) {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "staff dispatch sequence must be strictly ascending",
            ));
        }
        if dispatch.turn_seq < 1 || dispatch.turn_seq > header.turn_seq {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "staff dispatch turn_seq falls outside sealed turn range",
            ));
        }
        let Some(record) = turn_records.get((dispatch.turn_seq - 1) as usize) else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "staff dispatch references missing committed turn record",
            ));
        };
        let Some(immutable_side_id) = scenario_power_side(scenario, &dispatch.major_power_id)
        else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "staff dispatch references unknown major power",
            ));
        };
        let owner_playable_side = scenario_playable_side(scenario, &dispatch.side_id);
        if dispatch.side_id != immutable_side_id
            || owner_playable_side != Some(record.active_side)
            || dispatch.major_power_id != record.active_power
            || dispatch.campaign_turn != record.campaign_turn
        {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidBoundary,
                "staff dispatch attribution disagrees with committed turn record",
            ));
        }
        validate_dispatch_caps_and_scan(dispatch)?;
        prev_sequence = Some(dispatch.sequence);
    }
    Ok(())
}

/// Decodes and validates an `OHSV` `SaveContainer` executing `design.md` §2.4 Steps 1–13.
pub(crate) fn decode_save_container(
    scenario: &Arc<StaticScenario>,
    save_bytes: &[u8],
) -> Result<DecodedSaveContainer, MatchProtocolError> {
    let (header, match_seed, compressed_body) = inspect_save_header_and_body_slice(save_bytes)?;
    // Step 5: verify body_sha256 before DEFLATE decompression.
    if sha256_digest(compressed_body) != header.body_sha256 {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::HashChainCorrupted,
            "save container body_sha256 does not match compressed payload",
        ));
    }
    // Step 6: raw DEFLATE decompression with 256 MiB + 1 cap and trailing-byte check.
    let body_plain_bytes = decompress_save_body(compressed_body)?;
    // Step 7: streaming recursive raw-JSON key scan.
    scan_raw_json_keys_fallthrough(&body_plain_bytes)?;
    // Step 8: strict SaveBody parse into unverified memory mirror, then drop plain JSON buffer.
    let body: SaveBody = serde_json::from_slice(&body_plain_bytes).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "save body failed strict UTF-8 JSON deserialization",
        )
    })?;
    drop(body_plain_bytes);

    let genesis_chain_hash = compute_genesis_chain_hash(
        header.scenario_bundle_hash,
        &header.match_id,
        &header.match_seed,
        header.initial_state_hash,
    )?;
    // Step 9: scenario hash and header-vs-body cross-checks.
    validate_header_vs_body(scenario, &header, &body, genesis_chain_hash)?;
    // Step 10: Turn-0 anchor, checkpoint restoration, and boundary invariants.
    let latest_world = validate_checkpoints_step10(
        scenario,
        &header,
        match_seed,
        &body.turn_records,
        &body.checkpoints,
    )?;
    // Step 11: structural and cryptographic turn_records validation (no O(T) replay).
    validate_turn_records_step11(
        scenario,
        &header,
        genesis_chain_hash,
        &latest_world,
        &body.turn_records,
    )?;
    // Step 12: memory envelopes ordering, single-pass verify_for_world, strict JSON CINV-3 scan.
    let memory_envelopes = validate_memory_envelopes_step12(&latest_world, body.memory_envelopes)?;
    // Step 13: staff dispatches bounds, monotonic sequence, attribution, and CINV-3 scan.
    validate_dispatches_step13(
        scenario,
        &header,
        &body.turn_records,
        &body.staff_dispatches,
    )?;

    Ok(DecodedSaveContainer {
        header,
        match_seed,
        latest_world,
        turn_records: body.turn_records,
        checkpoints: body.checkpoints,
        staff_dispatches: body.staff_dispatches,
        memory_envelopes,
    })
}

/// Encodes `bundle` as strict compact canonical UTF-8 JSON bounded by `MAX_PBEM_BUNDLE_BYTES`.
pub(crate) fn encode_turn_bundle_json(
    bundle: &PbemTurnBundle,
) -> Result<String, MatchProtocolError> {
    validate_match_id(&bundle.header.match_id)?;
    validate_idempotency_key(&bundle.header.idempotency_key)?;
    let encoded_json = serde_json::to_string(bundle).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "failed to serialize PbemTurnBundle to canonical JSON",
        )
    })?;
    if encoded_json.len() > MAX_PBEM_BUNDLE_BYTES {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "encoded PbemTurnBundle exceeds MAX_PBEM_BUNDLE_BYTES",
        ));
    }
    Ok(encoded_json)
}

/// Decodes and validates a UTF-8 JSON `PbemTurnBundle` per `design.md` §2.4 Step 2 precedence.
pub(crate) fn decode_turn_bundle_json(
    raw_json: &str,
) -> Result<PbemTurnBundle, MatchProtocolError> {
    if raw_json.len() > MAX_PBEM_BUNDLE_BYTES {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "PbemTurnBundle JSON exceeds MAX_PBEM_BUNDLE_BYTES",
        ));
    }
    let raw_bytes = raw_json.as_bytes();
    scan_raw_json_keys_fallthrough(raw_bytes)?;
    precheck_pbem_bundle_versions(raw_bytes)?;
    let bundle: PbemTurnBundle = serde_json::from_slice(raw_bytes).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "PbemTurnBundle failed strict UTF-8 JSON deserialization",
        )
    })?;
    validate_match_id(&bundle.header.match_id)?;
    validate_idempotency_key(&bundle.header.idempotency_key)?;
    Ok(bundle)
}
