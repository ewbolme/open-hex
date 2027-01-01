//! Binary `OHSV` `SaveContainer` framing, raw RFC 1951 DEFLATE compression/decompression,
//! checkpoint retention (`§2.3`), and shared step/dispatch/scenario helpers (`G-2`, `INV-4`).

use std::collections::BTreeMap;
use std::io::{BufWriter, Read, Write};

use flate2::Compression;
use flate2::bufread::DeflateDecoder;
use flate2::write::DeflateEncoder;
use serde::Serialize;
use sim_core::{
    CANONICAL_HASH_VERSION, DigestHex, MEMORY_SCHEMA_VERSION, MajorPowerId, MemoryBankKind,
    MemoryEnvelope, PlayableSide, RULESET_VERSION, SCHEMA_VERSION, ScenarioBundleHash, SideDef,
    SideId, StaticScenario, WorldStateHash,
};

use crate::error::{MatchProtocolError, MatchProtocolErrorCode};
use crate::hash_chain::sha256_digest;
use crate::scanner::{
    format_match_seed, parse_match_seed, scan_raw_json_keys_fallthrough, validate_idempotency_key,
    validate_match_id,
};
use crate::version_precheck::precheck_save_header_versions;
use crate::wire::{
    CommittedTurnRecord, ProtocolReplayStep, RetainedCheckpoint, SaveHeader, StaffDispatchRecord,
    UnverifiedMemoryEnvelope,
};
use crate::{
    MAX_RETAINED_CHECKPOINTS, MAX_RETAINED_STAFF_DISPATCHES, MAX_SAVE_BODY_UNCOMPRESSED_BYTES,
    MAX_SAVE_HEADER_BYTES, PROTOCOL_VERSION, SAVE_CONTAINER_MAGIC, SAVE_FORMAT_VERSION,
};

/// Minimum `OHSV` frame header size: `magic (4) + format_version (1) + header_len_le (4)`.
const SAVE_FRAME_PREFIX_BYTES: usize = 9;
/// Fixed chunk size used during bounded DEFLATE decompression to avoid doubling allocations.
const DECOMPRESS_CHUNK_BYTES: usize = 65_536;
/// Fixed buffer size wrapping `DeflateEncoder` so tiny `serde_json` writes do not thrash deflate.
const COMPRESS_BUFFER_BYTES: usize = 65_536;

/// Policy controlling whether a turn's final replay step must be `ProtocolReplayStep::EndTurn`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrailingEndTurnPolicy {
    /// Non-terminal turns must end with `ProtocolReplayStep::EndTurn {}`.
    Required,
    /// Sealed terminal turns may either include trailing `EndTurn {}` (end-of-turn victory) or
    /// omit it (mid-turn victory via `seal_terminal_turn`).
    Optional,
}

/// Verified slices returned by `SaveContainer` Step 1 framing inspection.
pub(crate) struct FramedSaveSlices<'bytes> {
    /// Uncompressed UTF-8 JSON `SaveHeader` bytes.
    pub(crate) header_bytes: &'bytes [u8],
    /// Raw RFC 1951 deflate-compressed `SaveBody` bytes.
    pub(crate) compressed_body: &'bytes [u8],
}

/// Inputs required to encode a verified `OHSV` `SaveContainer`.
pub(crate) struct SaveEncodeInput<'a> {
    /// Scenario bundle hash referenced by the header.
    pub(crate) scenario_bundle_hash: ScenarioBundleHash,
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

/// Validates outbound `SaveHeader` and uncompressed `SaveBody` byte lengths against protocol caps.
pub(crate) fn validate_save_frame_sizes(
    header_bytes: usize,
    body_uncompressed_bytes: usize,
) -> Result<(), MatchProtocolError> {
    if header_bytes > MAX_SAVE_HEADER_BYTES {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "encoded save header exceeds 64 KiB",
        ));
    }
    if body_uncompressed_bytes > MAX_SAVE_BODY_UNCOMPRESSED_BYTES {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "uncompressed save body exceeds 256 MiB",
        ));
    }
    Ok(())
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
        .map(|power_definition| power_definition.side_id.clone())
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

/// Verifies `steps` is non-empty and contains zero interior `EndTurn` steps, returning the final
/// step on success.
pub(crate) fn validate_no_interior_end_turns(
    steps: &[ProtocolReplayStep],
) -> Result<&ProtocolReplayStep, MatchProtocolError> {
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
    Ok(last_step)
}

/// Verifies `steps` obeys interior and trailing `EndTurn` rules for `policy`.
pub(crate) fn validate_step_list_structure(
    steps: &[ProtocolReplayStep],
    policy: TrailingEndTurnPolicy,
) -> Result<(), MatchProtocolError> {
    let last_step = validate_no_interior_end_turns(steps)?;
    if policy == TrailingEndTurnPolicy::Required
        && !matches!(last_step, ProtocolReplayStep::EndTurn {})
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidBoundary,
            "non-terminal turn record must end with EndTurn",
        ));
    }
    Ok(())
}

/// Verifies a sealed dispatch's immutable side, turn-owner power, and campaign turn against its
/// owning committed turn record.
pub(crate) fn validate_dispatch_against_record(
    scenario: &StaticScenario,
    dispatch: &StaffDispatchRecord,
    record: &CommittedTurnRecord,
) -> Result<(), MatchProtocolError> {
    let Some(immutable_side_id) = scenario_power_side(scenario, &dispatch.major_power_id) else {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidBoundary,
            "staff dispatch references unknown major power",
        ));
    };
    if dispatch.side_id != immutable_side_id
        || scenario_playable_side(scenario, &dispatch.side_id) != Some(record.active_side)
        || dispatch.major_power_id != record.active_power
        || dispatch.campaign_turn != record.campaign_turn
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidBoundary,
            "staff dispatch attribution disagrees with committed turn record",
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
    let header_length_bytes: [u8; 4] = prefix
        .get(5..9)
        .and_then(|slice| slice.try_into().ok())
        .ok_or_else(|| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidFormat,
                "save container header length field is missing",
            )
        })?;
    let header_length = u32::from_le_bytes(header_length_bytes) as usize;
    if header_length > MAX_SAVE_HEADER_BYTES {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "save container header exceeds 64 KiB",
        ));
    }
    let (Some(header_bytes), Some(compressed_body)) = (
        remainder.get(..header_length),
        remainder.get(header_length..),
    ) else {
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
    let memory_version_valid = if header.memory_envelope_count == 0 {
        header.memory_schema_version.is_none()
    } else {
        header.memory_schema_version.as_deref() == Some(MEMORY_SCHEMA_VERSION)
    };
    if !memory_version_valid {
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
pub(crate) fn inspect_save_header_and_body_slice(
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

/// Borrowed serializer mirror of `SaveBody` preventing full slice clones during save encoding.
#[derive(Serialize)]
struct SaveBodyRef<'a> {
    /// Contiguous 1-based sealed turn records.
    turn_records: &'a [CommittedTurnRecord],
    /// Bounded ascending retained checkpoints.
    checkpoints: &'a [RetainedCheckpoint],
    /// Sliding-window retained staff dispatch records.
    staff_dispatches: &'a [StaffDispatchRecord],
    /// Flat memory envelopes in canonical `(major_power_id, bank_kind)` order.
    memory_envelopes: Vec<UnverifiedMemoryEnvelope>,
}

/// [`Write`] adapter enforcing an exact byte ceiling before forwarding to `inner`.
pub(crate) struct BoundedWriter<W> {
    /// Underlying output sink (or `std::io::sink()` for pre-allocation sizing).
    inner: W,
    /// Total bytes emitted so far.
    bytes_written: usize,
    /// Strict inclusive maximum byte count allowed.
    byte_limit: usize,
    /// Set once writing would exceed `byte_limit`.
    exceeded_limit: bool,
}

impl<W: Write> BoundedWriter<W> {
    /// Wraps `inner` with an inclusive `byte_limit` ceiling.
    pub(crate) const fn new(inner: W, byte_limit: usize) -> Self {
        Self {
            inner,
            bytes_written: 0,
            byte_limit,
            exceeded_limit: false,
        }
    }

    /// Returns `(inner, bytes_written, exceeded_limit)` after streaming completes.
    pub(crate) fn into_parts(self) -> (W, usize, bool) {
        (self.inner, self.bytes_written, self.exceeded_limit)
    }
}

impl<W: Write> Write for BoundedWriter<W> {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        let Some(next_total) = self.bytes_written.checked_add(buffer.len()) else {
            self.exceeded_limit = true;
            return Err(std::io::Error::other("byte limit overflow"));
        };
        if next_total > self.byte_limit {
            self.exceeded_limit = true;
            return Err(std::io::Error::other("byte limit exceeded"));
        }
        let written = self.inner.write(buffer)?;
        self.bytes_written = self.bytes_written.saturating_add(written);
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Serializes `SaveBodyRef` directly through a size-bounded writer into raw RFC 1951 DEFLATE,
/// returning `(plain_length, compressed_bytes)` without buffering uncompressed JSON in RAM.
fn compress_save_body(input: &SaveEncodeInput<'_>) -> Result<(usize, Vec<u8>), MatchProtocolError> {
    let body = SaveBodyRef {
        turn_records: input.turn_records,
        checkpoints: input.checkpoints,
        staff_dispatches: input.staff_dispatches,
        memory_envelopes: input
            .memory_envelopes
            .values()
            .map(UnverifiedMemoryEnvelope::from)
            .collect(),
    };
    let encoder = DeflateEncoder::new(Vec::new(), Compression::new(6));
    let buffered_encoder = BufWriter::with_capacity(COMPRESS_BUFFER_BYTES, encoder);
    let mut bounded_encoder =
        BoundedWriter::new(buffered_encoder, MAX_SAVE_BODY_UNCOMPRESSED_BYTES);
    let serialize_result = serde_json::to_writer(&mut bounded_encoder, &body);
    let (buffered_encoder, plain_length, exceeded_limit) = bounded_encoder.into_parts();
    if exceeded_limit {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "uncompressed save body exceeds 256 MiB",
        ));
    }
    if serialize_result.is_err() {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "failed to serialize SaveBody to canonical JSON",
        ));
    }
    let encoder = buffered_encoder.into_inner().map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::CompressionError,
            "failed to flush buffered raw DEFLATE SaveBody stream",
        )
    })?;
    let compressed_body = encoder.finish().map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::CompressionError,
            "failed to finalize raw DEFLATE SaveBody stream",
        )
    })?;
    Ok((plain_length, compressed_body))
}

/// Builds a checked [`SaveHeader`] matching `input` and `compressed_body`.
fn build_save_header(
    input: &SaveEncodeInput<'_>,
    compressed_body: &[u8],
) -> Result<SaveHeader, MatchProtocolError> {
    let memory_envelope_count = u32::try_from(input.memory_envelopes.len()).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::IntegerOverflow,
            "memory envelope count overflowed u32",
        )
    })?;
    let retained_checkpoint_count = u32::try_from(input.checkpoints.len()).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::IntegerOverflow,
            "retained checkpoint count overflowed u32",
        )
    })?;
    let retained_dispatch_count = u32::try_from(input.staff_dispatches.len()).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::IntegerOverflow,
            "retained dispatch count overflowed u32",
        )
    })?;
    Ok(SaveHeader {
        schema_version: SCHEMA_VERSION.to_owned(),
        protocol_version: PROTOCOL_VERSION.to_owned(),
        ruleset_version: RULESET_VERSION.to_owned(),
        canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
        memory_schema_version: (memory_envelope_count > 0)
            .then(|| MEMORY_SCHEMA_VERSION.to_owned()),
        scenario_bundle_hash: input.scenario_bundle_hash,
        match_id: input.match_id.to_owned(),
        match_seed: format_match_seed(input.match_seed),
        turn_seq: input.turn_seq,
        idempotency_key: (input.turn_seq > 0)
            .then(|| {
                input
                    .turn_records
                    .last()
                    .map(|record| record.idempotency_key.clone())
            })
            .flatten(),
        initial_state_hash: input.initial_state_hash,
        latest_state_hash: input.latest_state_hash,
        latest_chain_hash: input.latest_chain_hash,
        body_sha256: sha256_digest(compressed_body),
        retained_checkpoint_count,
        retained_dispatch_count,
        memory_envelope_count,
        victor: input.victor,
    })
}

/// Frames serialized `header_bytes` and `compressed_body` with the `OHSV` binary prefix.
fn frame_save_container(
    header_bytes: &[u8],
    compressed_body: &[u8],
) -> Result<Vec<u8>, MatchProtocolError> {
    let header_length_bytes = u32::try_from(header_bytes.len())
        .map_err(|_| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::InvalidFormat,
                "encoded save header exceeds u32 frame prefix",
            )
        })?
        .to_le_bytes();
    let total_length = SAVE_FRAME_PREFIX_BYTES
        .saturating_add(header_bytes.len())
        .saturating_add(compressed_body.len());
    let mut framed = Vec::with_capacity(total_length);
    framed.extend_from_slice(&SAVE_CONTAINER_MAGIC);
    framed.push(SAVE_FORMAT_VERSION);
    framed.extend_from_slice(&header_length_bytes);
    framed.extend_from_slice(header_bytes);
    framed.extend_from_slice(compressed_body);
    Ok(framed)
}

/// Encodes verified session state into a framed raw-DEFLATE `OHSV` `SaveContainer`.
pub(crate) fn encode_save_container(
    input: SaveEncodeInput<'_>,
) -> Result<Vec<u8>, MatchProtocolError> {
    let (body_plain_length, compressed_body) = compress_save_body(&input)?;
    let header = build_save_header(&input, &compressed_body)?;
    let header_bytes = serde_json::to_vec(&header).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "failed to serialize SaveHeader to canonical JSON",
        )
    })?;
    validate_save_frame_sizes(header_bytes.len(), body_plain_length)?;
    frame_save_container(&header_bytes, &compressed_body)
}

/// Decompresses `compressed_body` in bounded 64 KiB chunks directly from `&[u8]`, capping `Vec`
/// capacity strictly at `256 MiB` and rejecting trailing compressed bytes.
pub(crate) fn decompress_save_body(compressed_body: &[u8]) -> Result<Vec<u8>, MatchProtocolError> {
    let mut decoder = DeflateDecoder::new(compressed_body);
    let mut plain_bytes = Vec::new();
    let mut chunk = [0u8; DECOMPRESS_CHUNK_BYTES];
    loop {
        let bytes_read = decoder.read(&mut chunk).map_err(|_| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::CompressionError,
                "save body DEFLATE stream failed decompression",
            )
        })?;
        if bytes_read == 0 {
            break;
        }
        let next_length = plain_bytes.len().checked_add(bytes_read).ok_or_else(|| {
            MatchProtocolError::new(
                MatchProtocolErrorCode::CompressionError,
                "save body DEFLATE output exceeds 256 MiB",
            )
        })?;
        if next_length > MAX_SAVE_BODY_UNCOMPRESSED_BYTES {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::CompressionError,
                "save body DEFLATE output exceeds 256 MiB",
            ));
        }
        if next_length > plain_bytes.capacity() {
            let remaining_cap = MAX_SAVE_BODY_UNCOMPRESSED_BYTES.saturating_sub(plain_bytes.len());
            let desired_growth = plain_bytes
                .capacity()
                .max(DECOMPRESS_CHUNK_BYTES)
                .max(bytes_read)
                .min(remaining_cap);
            plain_bytes.reserve_exact(desired_growth);
        }
        let Some(slice) = chunk.get(..bytes_read) else {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::CompressionError,
                "save body DEFLATE chunk read overflowed buffer",
            ));
        };
        plain_bytes.extend_from_slice(slice);
    }
    if decoder.total_in() != compressed_body.len() as u64 {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::CompressionError,
            "save body DEFLATE stream contains trailing bytes",
        ));
    }
    Ok(plain_bytes)
}
