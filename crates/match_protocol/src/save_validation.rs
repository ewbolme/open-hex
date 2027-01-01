//! Ordered `design.md` §2.4 `SaveContainer` decode and validation pipeline (Steps 5–13)
//! (`G-2`, `G-4`, `INV-1`, `INV-3`..`INV-5`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fog_of_war::SimulationEngine;
use sim_core::{
    DigestHex, MajorPowerId, MemoryBankKind, MemoryEnvelope, PlayableSide, StaticScenario,
    WorldState,
};
use turn_engine::TurnEngine;

use crate::MAX_RETAINED_STAFF_DISPATCHES;
use crate::error::{MatchProtocolError, MatchProtocolErrorCode, map_memory_sim_error};
use crate::hash_chain::{
    TurnChainLinkInput, compute_genesis_chain_hash, compute_turn_chain_hash, sha256_digest,
};
use crate::save_codec::{
    TrailingEndTurnPolicy, decompress_save_body, inspect_save_header_and_body_slice,
    scenario_playable_side, scenario_power_side, validate_dispatch_against_record,
    validate_step_list_structure,
};
use crate::scanner::{
    scan_memory_payload_strict_json, scan_raw_json_keys_fallthrough,
    validate_dispatch_caps_and_scan, validate_idempotency_key,
};
use crate::wire::{
    CommittedTurnRecord, RetainedCheckpoint, SaveBody, SaveHeader, StaffDispatchRecord,
    UnverifiedMemoryEnvelope,
};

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

/// Captured pre-turn metadata for an interior retained checkpoint verified in Step 11.
struct CheckpointTurnMetadata {
    /// 1-based campaign calendar turn at this checkpoint boundary.
    campaign_turn: u32,
    /// Active playable faction side at this checkpoint boundary.
    active_side: PlayableSide,
    /// Active major power at this checkpoint boundary.
    active_power: MajorPowerId,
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
    let checkpoint_endpoints_valid = body
        .checkpoints
        .first()
        .is_some_and(|first| first.turn_seq == 0)
        && body
            .checkpoints
            .last()
            .is_some_and(|last| last.turn_seq == header.turn_seq);
    let latest_checkpoint_hash_valid = body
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
        || !checkpoint_endpoints_valid
        || body.staff_dispatches.len() != header.retained_dispatch_count as usize
        || body.memory_envelopes.len() != header.memory_envelope_count as usize
        || !latest_checkpoint_hash_valid
        || header.latest_chain_hash != expected_latest_chain
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "save header metadata diverges from decoded SaveBody contents",
        ));
    }
    Ok(())
}

/// Validates one retained checkpoint against its expected hash and Turn-Start invariants.
fn validate_single_checkpoint(
    scenario: &Arc<StaticScenario>,
    header: &SaveHeader,
    match_seed: u64,
    turn_records: &[CommittedTurnRecord],
    checkpoint: &RetainedCheckpoint,
    previous_campaign_turn: u32,
    previous_action_seq: u64,
) -> Result<WorldState, MatchProtocolError> {
    let expected_hash = if checkpoint.turn_seq == 0 {
        header.initial_state_hash
    } else {
        turn_records
            .get((checkpoint.turn_seq - 1) as usize)
            .map(|record| record.post_state_hash)
            .ok_or_else(|| {
                MatchProtocolError::new(
                    MatchProtocolErrorCode::InvalidFormat,
                    "retained checkpoint references missing turn record",
                )
            })?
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
    let turn_metadata = world.turn_meta();
    let active_capitulated = world
        .diplomacy_weather()
        .major_powers
        .get(&turn_metadata.active_power)
        .is_some_and(|power| power.capitulated);
    if turn_metadata.combat_support.is_some()
        || (checkpoint.turn_seq < header.turn_seq && turn_metadata.victor.is_some())
        || (turn_metadata.victor.is_none() && active_capitulated)
        || turn_metadata.turn < previous_campaign_turn
        || turn_metadata.action_seq < previous_action_seq
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidBoundary,
            "retained checkpoint violates turn-start, victor, or monotonicity boundary",
        ));
    }
    Ok(world)
}

/// Executes Step 10 Turn-0 genesis anchor and retained checkpoint checks, deferring Step 11's
/// `turn_records` alignment check to `validate_turn_records_step11`.
fn validate_checkpoints_step10(
    scenario: &Arc<StaticScenario>,
    header: &SaveHeader,
    match_seed: u64,
    turn_records: &[CommittedTurnRecord],
    checkpoints: &[RetainedCheckpoint],
) -> Result<(WorldState, BTreeMap<u32, CheckpointTurnMetadata>), MatchProtocolError> {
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

    let mut latest_world: Option<WorldState> = None;
    let mut checkpoint_metadata: BTreeMap<u32, CheckpointTurnMetadata> = BTreeMap::new();
    let mut previous_campaign_turn = 0u32;
    let mut previous_action_seq = 0u64;
    for checkpoint in checkpoints {
        let world = validate_single_checkpoint(
            scenario,
            header,
            match_seed,
            turn_records,
            checkpoint,
            previous_campaign_turn,
            previous_action_seq,
        )?;
        let turn_metadata = world.turn_meta();
        previous_campaign_turn = turn_metadata.turn;
        previous_action_seq = turn_metadata.action_seq;
        if checkpoint.turn_seq == header.turn_seq {
            latest_world = Some(world);
        } else {
            checkpoint_metadata.insert(
                checkpoint.turn_seq,
                CheckpointTurnMetadata {
                    campaign_turn: turn_metadata.turn,
                    active_side: turn_metadata.active_side,
                    active_power: turn_metadata.active_power.clone(),
                },
            );
        }
    }
    let Some(final_world) = latest_world else {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "retained checkpoints did not include latest turn_seq",
        ));
    };
    if final_world.turn_meta().victor != header.victor {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "save header victor disagrees with latest checkpoint world victor",
        ));
    }
    Ok((final_world, checkpoint_metadata))
}

/// Shared context passed into per-record Step 11 validation.
struct TurnRecordValidationContext<'a> {
    /// Bound immutable scenario definition.
    scenario: &'a StaticScenario,
    /// Verified save header.
    header: &'a SaveHeader,
    /// Whether the final checkpoint world has a declared victor.
    is_final_terminal: bool,
    /// Interior checkpoint pre-turn metadata keyed by checkpoint `turn_seq`.
    checkpoint_metadata: &'a BTreeMap<u32, CheckpointTurnMetadata>,
}

/// Validates one committed turn record's sequence, step list, metadata, alignment, and chain link.
fn validate_single_turn_record(
    context: &TurnRecordValidationContext<'_>,
    index: usize,
    record: &CommittedTurnRecord,
    previous_campaign_turn: u32,
    expected_previous_state: sim_core::WorldStateHash,
    expected_previous_chain: DigestHex,
) -> Result<(), MatchProtocolError> {
    let expected_turn_seq = u32::try_from(index.saturating_add(1)).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::IntegerOverflow,
            "turn record index overflowed u32",
        )
    })?;
    if record.turn_seq != expected_turn_seq {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "turn_records must be contiguous 1-based matching header turn_seq",
        ));
    }
    validate_idempotency_key(&record.idempotency_key)?;
    let trailing_policy = if record.turn_seq < context.header.turn_seq || !context.is_final_terminal
    {
        TrailingEndTurnPolicy::Required
    } else {
        TrailingEndTurnPolicy::Optional
    };
    validate_step_list_structure(&record.steps, trailing_policy)?;
    let owner_playable_side = scenario_power_side(context.scenario, &record.active_power)
        .as_ref()
        .and_then(|side_id| scenario_playable_side(context.scenario, side_id));
    if record.campaign_turn < 1
        || record.campaign_turn < previous_campaign_turn
        || owner_playable_side != Some(record.active_side)
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidBoundary,
            "turn record campaign_turn or active_power ownership is invalid",
        ));
    }
    if let Some(aligned) = context.checkpoint_metadata.get(&(record.turn_seq - 1))
        && (record.campaign_turn != aligned.campaign_turn
            || record.active_side != aligned.active_side
            || record.active_power != aligned.active_power)
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidBoundary,
            "checkpoint turn metadata disagrees with following committed turn record",
        ));
    }
    if record.prev_chain_hash != expected_previous_chain {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::HashChainCorrupted,
            "turn record prev_chain_hash does not match preceding chain link",
        ));
    }
    if record.prev_state_hash != expected_previous_state {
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
    Ok(())
}

/// Executes Step 11 structural and cryptographic validation over `turn_records` without `O(T)`
/// `replay_steps` execution.
fn validate_turn_records_step11(
    scenario: &StaticScenario,
    header: &SaveHeader,
    genesis_chain_hash: DigestHex,
    latest_world: &WorldState,
    checkpoint_metadata: &BTreeMap<u32, CheckpointTurnMetadata>,
    turn_records: &[CommittedTurnRecord],
) -> Result<(), MatchProtocolError> {
    let context = TurnRecordValidationContext {
        scenario,
        header,
        is_final_terminal: latest_world.turn_meta().victor.is_some(),
        checkpoint_metadata,
    };
    let mut expected_previous_state = header.initial_state_hash;
    let mut expected_previous_chain = genesis_chain_hash;
    let mut previous_campaign_turn = 0u32;
    let mut seen_idempotency_keys: BTreeSet<&str> = BTreeSet::new();

    for (index, record) in turn_records.iter().enumerate() {
        validate_single_turn_record(
            &context,
            index,
            record,
            previous_campaign_turn,
            expected_previous_state,
            expected_previous_chain,
        )?;
        if !seen_idempotency_keys.insert(record.idempotency_key.as_str()) {
            return Err(MatchProtocolError::new(
                MatchProtocolErrorCode::IdempotencyConflict,
                "save turn_records contains duplicate idempotency_key across turns",
            ));
        }
        previous_campaign_turn = record.campaign_turn;
        expected_previous_state = record.post_state_hash;
        expected_previous_chain = record.chain_hash;
    }
    if expected_previous_state != header.latest_state_hash {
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
            "retained staff dispatches exceed 256 records",
        ));
    }
    let mut previous_sequence: Option<u32> = None;
    for dispatch in dispatches {
        if previous_sequence.is_some_and(|prior| dispatch.sequence <= prior) {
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
        validate_dispatch_against_record(scenario, dispatch, record)?;
        validate_dispatch_caps_and_scan(dispatch)?;
        previous_sequence = Some(dispatch.sequence);
    }
    Ok(())
}

/// Decodes and validates an `OHSV` `SaveContainer` executing `design.md` §2.4 Steps 1–13.
pub(crate) fn decode_save_container(
    scenario: &Arc<StaticScenario>,
    save_bytes: &[u8],
) -> Result<DecodedSaveContainer, MatchProtocolError> {
    let (header, match_seed, compressed_body) = inspect_save_header_and_body_slice(save_bytes)?;
    // Verify compressed payload digest before DEFLATE decompression.
    if sha256_digest(compressed_body) != header.body_sha256 {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::HashChainCorrupted,
            "save container body_sha256 does not match compressed payload",
        ));
    }
    let body_plain_bytes = decompress_save_body(compressed_body)?;
    scan_raw_json_keys_fallthrough(&body_plain_bytes)?;
    let body: SaveBody = serde_json::from_slice(&body_plain_bytes).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "save body failed strict UTF-8 JSON deserialization",
        )
    })?;
    // Release decompressed body buffer immediately after deserialization.
    drop(body_plain_bytes);

    let genesis_chain_hash = compute_genesis_chain_hash(
        header.scenario_bundle_hash,
        &header.match_id,
        &header.match_seed,
        header.initial_state_hash,
    )?;
    validate_header_vs_body(scenario, &header, &body, genesis_chain_hash)?;
    let (latest_world, checkpoint_metadata) = validate_checkpoints_step10(
        scenario,
        &header,
        match_seed,
        &body.turn_records,
        &body.checkpoints,
    )?;
    // Validate structurally and cryptographically without O(T) replay_steps.
    validate_turn_records_step11(
        scenario,
        &header,
        genesis_chain_hash,
        &latest_world,
        &checkpoint_metadata,
        &body.turn_records,
    )?;
    let memory_envelopes = validate_memory_envelopes_step12(&latest_world, body.memory_envelopes)?;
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
