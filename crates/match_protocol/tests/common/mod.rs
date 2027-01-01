//! Shared target-agnostic (`native` and `wasm32`) scenario builders, hash-chain reference
//! oracles, `SaveContainer` frame helpers, and record factories reused across `match_protocol`
//! integration tests.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::io::{Read, Write};
use std::str::FromStr;
use std::sync::Arc;

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use fog_of_war::SimulationEngine;
use match_protocol::{
    CommittedTurnRecord, DispatchProvenance, MatchSession, PROTOCOL_VERSION, PbemTurnBundle,
    PbemTurnBundleHeader, ProtocolReplayStep, SAVE_CONTAINER_MAGIC, SAVE_FORMAT_VERSION,
    StaffDispatchRecord,
};
use scenario_schema::{
    AirWingPlacement, CanonicalHexOverride, CommandNodeDef, DecisionOptionDef, DecisionSpec,
    DeclarativeEventDef, EconomySpec, EventEffect, FactionsSpec, GroundUnitPlacement, MapBundle,
    NationEconomyInit, OobSpec, PortShipPlacement, RolesSpec,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sim_core::{
    AirWingTypeDef, BPS_SCALE, CANONICAL_HASH_VERSION, CalendarSpec, CampaignAction, CommandNodeId,
    CommandNodeKind, CommandableEntityRef, ConditionExpr, ConvoyRouteDef, DigestHex, EconomyAction,
    EventsSpec, FactoryRules, GroundAction, GroundUnitTypeDef, HexCoord, HexId, HexRect,
    InitialAlignment, MEMORY_SCHEMA_VERSION, MajorPowerDef, MajorPowerId, MaterialMap,
    MemoryBankKind, MemoryEnvelope, MinorNationDef, NationId, NavalAirAction, NavalShipClass,
    NavalShipTypeDef, PlayableSide, RULESET_VERSION, RoleArchetype, RoleBindingDef, RoleId,
    SCHEMA_VERSION, SafeI64, ScenarioBundle, ScenarioBundleHash, ScenarioMeta, SeaZoneDef, Season,
    SideDef, SideId, StaffStageDef, StaffStagePhase, StaticScenario, TechSpec, TechTierModifiers,
    TechTrackDef, TerrainType, TurnAction, UnitTypesSpec, WeatherSpec, WeatherState,
    WeatherZoneDef, WorldState, WorldStateHash,
};
use turn_engine::TurnEngine;

/// Width of the canonical `12x6` multi-domain integration sandbox map.
pub const SANDBOX_WIDTH: u16 = 12;
/// Height of the canonical `12x6` multi-domain integration sandbox map.
pub const SANDBOX_HEIGHT: u16 = 6;

/// Unpacked components of an `OHSV` save container frame for white-box corruption and assertions.
#[derive(Debug, Clone)]
pub struct UnpackedSaveContainer {
    /// Parsed `SaveHeader` JSON object.
    pub header_json: Value,
    /// Parsed `SaveBody` JSON object.
    pub body_json: Value,
    /// Exact uncompressed UTF-8 JSON header bytes from the frame.
    pub raw_header_bytes: Vec<u8>,
    /// Exact decompressed UTF-8 JSON body bytes from the frame.
    pub raw_body_plain_bytes: Vec<u8>,
    /// Exact compressed `SaveBody` bytes from the frame.
    pub compressed_body: Vec<u8>,
}

/// Measures the exact canonical UTF-8 JSON byte length of a typed `sim_core::WorldDynamicState`.
pub fn measure_dynamic_state_json_bytes(dynamic_json: &Value) -> u64 {
    let typed_state: sim_core::WorldDynamicState =
        serde_json::from_value(dynamic_json.clone()).expect("decode WorldDynamicState");
    serde_json::to_vec(&typed_state)
        .expect("encode canonical WorldDynamicState")
        .len() as u64
}

/// Parses a validated identifier newtype from a static test slug.
pub fn slug<Identifier>(raw_slug: &str) -> Identifier
where
    Identifier: FromStr,
    Identifier::Err: Debug,
{
    raw_slug.parse().expect("valid test identifier slug")
}

/// Constructs a `NationId::Major` reference from a major power slug.
pub fn major_nation(power_slug: &str) -> NationId {
    NationId::Major {
        id: slug(power_slug),
    }
}

/// Constructs a `NationId::Minor` reference from a minor nation slug.
pub fn minor_nation(minor_slug: &str) -> NationId {
    NationId::Minor {
        id: slug(minor_slug),
    }
}

/// Constructs a canonical `MaterialMap` from `(material_slug, quantity)` pairs.
pub fn material_map(entries: &[(&str, i64)]) -> MaterialMap {
    entries
        .iter()
        .map(|&(material_slug, quantity)| (slug(material_slug), quantity))
        .collect()
}

/// Constructs a validated wire [`SafeI64`] for action payloads in tests.
pub fn safe_i64(amount: i64) -> SafeI64 {
    SafeI64::new(amount).expect("valid safe JavaScript integer")
}

/// Computes row-major [`HexId`] on the `12x6` sandbox map.
pub const fn sandbox_hex_id(column: u16, row: u16) -> HexId {
    HexId((row as u32) * (SANDBOX_WIDTH as u32) + (column as u32))
}

/// Returns the full-map viewport covering the `12x6` sandbox.
pub const fn sandbox_viewport() -> HexRect {
    HexRect {
        min_x: 0,
        min_y: 0,
        max_x: SANDBOX_WIDTH - 1,
        max_y: SANDBOX_HEIGHT - 1,
    }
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
    prev_chain_hash: DigestHex,
    turn_seq: u32,
    campaign_turn: u32,
    active_side: PlayableSide,
    active_power: &MajorPowerId,
    idempotency_key: &str,
    prev_state_hash: WorldStateHash,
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
    hasher.update(prev_chain_hash.0);
    hasher.update(turn_seq.to_be_bytes());
    hasher.update(campaign_turn.to_be_bytes());
    hasher.update((active_side_text.len() as u32).to_be_bytes());
    hasher.update(active_side_text.as_bytes());
    hasher.update((active_power.as_str().len() as u32).to_be_bytes());
    hasher.update(active_power.as_str().as_bytes());
    hasher.update((idempotency_key.len() as u32).to_be_bytes());
    hasher.update(idempotency_key.as_bytes());
    hasher.update(prev_state_hash.0);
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

/// Unpacks a valid `OHSV` save container into parsed header/body JSON values and raw frame slices.
pub fn unpack_save_container(save_bytes: &[u8]) -> UnpackedSaveContainer {
    assert!(save_bytes.len() >= 9, "save container shorter than header");
    assert_eq!(&save_bytes[0..4], &SAVE_CONTAINER_MAGIC);
    assert_eq!(save_bytes[4], SAVE_FORMAT_VERSION);
    let header_len =
        u32::from_le_bytes([save_bytes[5], save_bytes[6], save_bytes[7], save_bytes[8]]) as usize;
    let raw_header_bytes = save_bytes[9..(9 + header_len)].to_vec();
    let compressed_body = save_bytes[(9 + header_len)..].to_vec();
    let header_json: Value =
        serde_json::from_slice(&raw_header_bytes).expect("header JSON must parse");
    let mut body_plain_bytes = Vec::new();
    DeflateDecoder::new(compressed_body.as_slice())
        .read_to_end(&mut body_plain_bytes)
        .expect("DEFLATE body must decode");
    let body_json: Value = serde_json::from_slice(&body_plain_bytes).expect("body JSON must parse");
    UnpackedSaveContainer {
        header_json,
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

/// Builds a spec-compliant Turn-0 `SaveContainer` directly from frozen `TurnEngine` so decode
/// error-precedence tests exercise `inspect_save_header` and `from_save_bytes` directly.
pub fn build_synthetic_turn_zero_save(
    scenario: &Arc<StaticScenario>,
    match_id: &str,
    match_seed: u64,
) -> (Value, Value, Vec<u8>) {
    let engine = TurnEngine::from_static_scenario(scenario.clone(), match_seed)
        .expect("fresh TurnEngine must initialize");
    let initial_hash = engine.state_hash();
    let genesis_chain = compute_expected_genesis_chain_hash(
        scenario.bundle_hash(),
        match_id,
        match_seed,
        initial_hash,
    );
    let checkpoint_dynamic = engine.world().expect("world").to_dynamic_state();
    let body_json = json!({
        "turn_records": [],
        "checkpoints": [{
            "turn_seq": 0_u32,
            "state_hash": initial_hash,
            "dynamic_state": checkpoint_dynamic,
        }],
        "staff_dispatches": [],
        "memory_envelopes": [],
    });
    let mut header_json = json!({
        "schema_version": SCHEMA_VERSION,
        "protocol_version": PROTOCOL_VERSION,
        "ruleset_version": RULESET_VERSION,
        "canonical_hash_version": CANONICAL_HASH_VERSION,
        "memory_schema_version": Value::Null,
        "scenario_bundle_hash": scenario.bundle_hash(),
        "match_id": match_id,
        "match_seed": format_match_seed_hex(match_seed),
        "turn_seq": 0_u32,
        "idempotency_key": Value::Null,
        "initial_state_hash": initial_hash,
        "latest_state_hash": initial_hash,
        "latest_chain_hash": genesis_chain,
        "body_sha256": DigestHex([0; 32]),
        "retained_checkpoint_count": 1_u32,
        "retained_dispatch_count": 0_u32,
        "memory_envelope_count": 0_u32,
        "victor": engine.victor(),
    });
    let framed_bytes = repack_save_container(&mut header_json, &body_json, true);
    (header_json, body_json, framed_bytes)
}

/// Builds a spec-compliant multi-turn `SaveContainer` directly from frozen `TurnEngine` by
/// executing `turns` (each `(idempotency_key, steps_including_end_turn)`).
pub fn build_synthetic_multi_turn_save(
    scenario: &Arc<StaticScenario>,
    match_id: &str,
    match_seed: u64,
    turns: &[(&str, Vec<ProtocolReplayStep>)],
) -> (Value, Value, Vec<u8>) {
    let mut engine = TurnEngine::from_static_scenario(scenario.clone(), match_seed)
        .expect("fresh TurnEngine must initialize");
    let initial_hash = engine.state_hash();
    let mut prev_state_hash = initial_hash;
    let mut prev_chain_hash = compute_expected_genesis_chain_hash(
        scenario.bundle_hash(),
        match_id,
        match_seed,
        initial_hash,
    );

    let mut checkpoints = vec![json!({
        "turn_seq": 0_u32,
        "state_hash": initial_hash,
        "dynamic_state": engine.world().expect("world").to_dynamic_state(),
    })];
    let mut turn_records: Vec<CommittedTurnRecord> = Vec::with_capacity(turns.len());

    for (turn_index, (idempotency_key, steps)) in turns.iter().enumerate() {
        let turn_seq = (turn_index + 1) as u32;
        let campaign_turn = engine.turn();
        let active_side = engine.active_side();
        let active_power = engine.active_power().clone();

        for step in steps {
            match step {
                ProtocolReplayStep::BeginStage2 {} => engine.begin_stage2().expect("begin stage2"),
                ProtocolReplayStep::FinishStage2 {} => {
                    let _ = engine.finish_stage2().expect("finish stage2");
                }
                ProtocolReplayStep::ApplyAction { action } => {
                    let _ = engine.apply_action(action).expect("apply action");
                }
                ProtocolReplayStep::EndTurn {} => {
                    let _ = engine.end_turn().expect("end turn");
                }
            }
        }

        let post_state_hash = engine.state_hash();
        let chain_hash = compute_expected_turn_chain_hash(
            prev_chain_hash,
            turn_seq,
            campaign_turn,
            active_side,
            &active_power,
            idempotency_key,
            prev_state_hash,
            post_state_hash,
            steps,
        );
        turn_records.push(CommittedTurnRecord {
            turn_seq,
            campaign_turn,
            active_side,
            active_power,
            idempotency_key: (*idempotency_key).to_owned(),
            prev_state_hash,
            post_state_hash,
            prev_chain_hash,
            chain_hash,
            steps: steps.clone(),
        });
        checkpoints.push(json!({
            "turn_seq": turn_seq,
            "state_hash": post_state_hash,
            "dynamic_state": engine.world().expect("world").to_dynamic_state(),
        }));
        prev_state_hash = post_state_hash;
        prev_chain_hash = chain_hash;
    }

    let latest_turn_seq = turns.len() as u32;
    let latest_key = turn_records
        .last()
        .map(|record| Value::String(record.idempotency_key.clone()))
        .unwrap_or(Value::Null);
    let body_json = json!({
        "turn_records": turn_records,
        "checkpoints": checkpoints,
        "staff_dispatches": [],
        "memory_envelopes": [],
    });
    let mut header_json = json!({
        "schema_version": SCHEMA_VERSION,
        "protocol_version": PROTOCOL_VERSION,
        "ruleset_version": RULESET_VERSION,
        "canonical_hash_version": CANONICAL_HASH_VERSION,
        "memory_schema_version": Value::Null,
        "scenario_bundle_hash": scenario.bundle_hash(),
        "match_id": match_id,
        "match_seed": format_match_seed_hex(match_seed),
        "turn_seq": latest_turn_seq,
        "idempotency_key": latest_key,
        "initial_state_hash": initial_hash,
        "latest_state_hash": prev_state_hash,
        "latest_chain_hash": prev_chain_hash,
        "body_sha256": DigestHex([0; 32]),
        "retained_checkpoint_count": checkpoints.len() as u32,
        "retained_dispatch_count": 0_u32,
        "memory_envelope_count": 0_u32,
        "victor": engine.victor(),
    });
    let framed_bytes = repack_save_container(&mut header_json, &body_json, true);
    (header_json, body_json, framed_bytes)
}

/// Builds a spec-compliant Turn-1 [`PbemTurnBundle`] directly from frozen `TurnEngine` so
/// standalone codec tests run independently of `MatchSession::end_turn`.
pub fn build_synthetic_turn_one_bundle(
    scenario: &Arc<StaticScenario>,
    match_id: &str,
    match_seed: u64,
    idempotency_key: &str,
    steps: Vec<ProtocolReplayStep>,
) -> PbemTurnBundle {
    let mut engine = TurnEngine::from_static_scenario(scenario.clone(), match_seed)
        .expect("fresh TurnEngine must initialize");
    let prev_state_hash = engine.state_hash();
    let prev_chain_hash = compute_expected_genesis_chain_hash(
        scenario.bundle_hash(),
        match_id,
        match_seed,
        prev_state_hash,
    );
    let campaign_turn = engine.turn();
    let active_side = engine.active_side();
    let active_power = engine.active_power().clone();

    for step in &steps {
        match step {
            ProtocolReplayStep::BeginStage2 {} => engine.begin_stage2().expect("begin stage2"),
            ProtocolReplayStep::FinishStage2 {} => {
                let _ = engine.finish_stage2().expect("finish stage2");
            }
            ProtocolReplayStep::ApplyAction { action } => {
                let _ = engine.apply_action(action).expect("apply action");
            }
            ProtocolReplayStep::EndTurn {} => {
                let _ = engine.end_turn().expect("end turn");
            }
        }
    }

    let post_state_hash = engine.state_hash();
    let chain_hash = compute_expected_turn_chain_hash(
        prev_chain_hash,
        1,
        campaign_turn,
        active_side,
        &active_power,
        idempotency_key,
        prev_state_hash,
        post_state_hash,
        &steps,
    );

    PbemTurnBundle {
        header: PbemTurnBundleHeader {
            schema_version: SCHEMA_VERSION.to_owned(),
            protocol_version: PROTOCOL_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            scenario_bundle_hash: scenario.bundle_hash(),
            match_id: match_id.to_owned(),
            turn_seq: 1,
            campaign_turn,
            active_side,
            active_power,
            idempotency_key: idempotency_key.to_owned(),
            prev_state_hash,
            post_state_hash,
            prev_chain_hash,
            chain_hash,
        },
        steps,
    }
}

/// Builds a genuinely poisoned `MatchSession` black-box by loading a valid Turn-3 save where
/// Round-2 UK's checkpoint has `next_entity_seq == u64::MAX`, optionally recording a sealed
/// dispatch, memory envelope, pending step, and unsealed dispatch, then triggering an
/// `AssembleTaskForce` entity-sequence overflow that latches `TurnEngine::poisoned = true`.
pub fn build_genuinely_poisoned_session(
    match_id: &str,
    match_seed: u64,
    add_pending_step: bool,
    add_unsealed_dispatch: bool,
) -> (Arc<StaticScenario>, MatchSession, WorldStateHash) {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let turns = [
        ("seed-turn-1", vec![ProtocolReplayStep::EndTurn {}]),
        ("seed-turn-2", vec![ProtocolReplayStep::EndTurn {}]),
        ("seed-turn-3", vec![ProtocolReplayStep::EndTurn {}]),
    ];
    let (mut header_json, mut body_json, _) =
        build_synthetic_multi_turn_save(&scenario, match_id, match_seed, &turns);

    // Mutate Turn-3 checkpoint (Round 2 UK) to have `next_entity_seq = u64::MAX`, recompute its
    // canonical `WorldStateHash` and Turn-3 `chain_hash`, and keep Steps 1-13 100% valid.
    let mut dynamic_state: sim_core::WorldDynamicState =
        serde_json::from_value(body_json["checkpoints"][3]["dynamic_state"].clone())
            .expect("decode turn 3 dynamic state");
    dynamic_state.turn_meta.next_entity_seq = u64::MAX;
    let restored_world = WorldState::from_checkpoint(scenario.clone(), dynamic_state.clone())
        .expect("checkpoint with u64::MAX next_entity_seq must validate");
    let clean_checkpoint_hash = restored_world.compute_hash();

    let prev_chain = DigestHex::from_hex(
        body_json["turn_records"][2]["prev_chain_hash"]
            .as_str()
            .expect("prev_chain_hash"),
    )
    .expect("valid hex");
    let prev_state = WorldStateHash::from_hex(
        body_json["turn_records"][2]["prev_state_hash"]
            .as_str()
            .expect("prev_state_hash"),
    )
    .expect("valid hex");
    let new_chain_hash = compute_expected_turn_chain_hash(
        prev_chain,
        3,
        1,
        PlayableSide::Axis,
        &slug("germany"),
        "seed-turn-3",
        prev_state,
        clean_checkpoint_hash,
        &[ProtocolReplayStep::EndTurn {}],
    );

    body_json["checkpoints"][3]["state_hash"] = Value::String(clean_checkpoint_hash.to_hex());
    body_json["checkpoints"][3]["dynamic_state"] =
        serde_json::to_value(&dynamic_state).expect("encode dynamic state");
    body_json["turn_records"][2]["post_state_hash"] = Value::String(clean_checkpoint_hash.to_hex());
    body_json["turn_records"][2]["chain_hash"] = Value::String(new_chain_hash.to_hex());
    header_json["latest_state_hash"] = Value::String(clean_checkpoint_hash.to_hex());
    header_json["latest_chain_hash"] = Value::String(new_chain_hash.to_hex());
    let save_bytes = repack_save_container(&mut header_json, &body_json, true);

    let mut session = MatchSession::from_save_bytes(scenario.clone(), &save_bytes)
        .expect("valid Turn-3 save with next_entity_seq=u64::MAX must load");
    // Record a sealed dispatch for Turn 1 UK and a memory envelope before poisoning.
    session
        .record_staff_dispatch(make_dispatch(
            1,
            1,
            1,
            "allies",
            "uk",
            "uk_high_command",
            "stage_strategic",
            "Sealed Turn 1 summary",
        ))
        .expect("sealed dispatch before poison");
    session
        .set_memory_envelope(
            &slug("allies"),
            make_memory_envelope(
                "allies",
                "uk",
                1,
                MemoryBankKind::Intel,
                r#"{"contact":"channel"}"#,
            ),
        )
        .expect("memory envelope before poison");

    if add_pending_step {
        let _ = session
            .apply_action(&TurnAction::Ground {
                action: GroundAction::EntrenchUnit {
                    unit_id: slug("uk_infantry_1"),
                },
            })
            .expect("pending entrench action before poison");
    }
    if add_unsealed_dispatch {
        session
            .record_staff_dispatch(make_dispatch(
                2,
                4,
                2,
                "allies",
                "uk",
                "uk_high_command",
                "stage_operational",
                "Unsealed Turn 4 summary",
            ))
            .expect("unsealed open-turn dispatch before poison");
    }

    // Trigger genuine post-write integer overflow inside TurnEngine::apply_action.
    let overflow_action = TurnAction::NavalAir {
        action: NavalAirAction::AssembleTaskForce {
            port_hex: HexCoord::new(5, 5),
            ship_ids: vec![slug("uk_destroyer_1")],
            sea_hex: HexCoord::new(6, 5),
            command_node_id: slug("uk_theater_west"),
            owner_nation: major_nation("uk"),
        },
    };
    let poison_error = session
        .apply_action(&overflow_action)
        .expect_err("AssembleTaskForce at next_entity_seq=u64::MAX must poison TurnEngine");
    assert!(matches!(
        poison_error,
        fog_of_war::ApplyActionError::Engine(ref fow_error)
            if fow_error.code == fog_of_war::FowErrorCode::IntegerOverflow
    ));
    assert!(
        session.is_poisoned(),
        "session must now be genuinely poisoned"
    );

    (scenario, session, clean_checkpoint_hash)
}

/// Builds a valid benign [`DispatchProvenance`] with customizable provider, model, and fallback.
pub fn make_provenance(
    provider_id: &str,
    model_id: &str,
    fallback_cause: Option<&str>,
) -> DispatchProvenance {
    DispatchProvenance {
        provider_id: provider_id.to_owned(),
        model_id: model_id.to_owned(),
        prompt_static_hash: DigestHex([0x33; 32]),
        schema_hash: DigestHex([0x44; 32]),
        input_tokens: 512,
        output_tokens: 128,
        cached_input_tokens: 256,
        attempts: 1,
        fallback_used: fallback_cause.is_some(),
        fallback_cause: fallback_cause.map(str::to_owned),
    }
}

/// Builds a [`StaffDispatchRecord`] with standard non-secret provenance.
#[allow(clippy::too_many_arguments)]
pub fn make_dispatch(
    sequence: u32,
    turn_seq: u32,
    campaign_turn: u32,
    side_slug: &str,
    power_slug: &str,
    role_slug: &str,
    stage_slug: &str,
    summary_text: &str,
) -> StaffDispatchRecord {
    StaffDispatchRecord {
        sequence,
        turn_seq,
        campaign_turn,
        side_id: slug(side_slug),
        major_power_id: slug(power_slug),
        role_id: slug(role_slug),
        stage_id: slug(stage_slug),
        summary_text: summary_text.to_owned(),
        provenance: make_provenance("anthropic-local", "claude-staff-v1", None),
    }
}

/// Seals a valid v1 [`MemoryEnvelope`] for `(side_slug, power_slug, bank_kind)`.
pub fn make_memory_envelope(
    side_slug: &str,
    power_slug: &str,
    turn_updated: u32,
    bank_kind: MemoryBankKind,
    payload_utf8: &str,
) -> MemoryEnvelope {
    MemoryEnvelope::seal(
        slug(side_slug),
        slug(power_slug),
        turn_updated,
        bank_kind,
        payload_utf8.to_owned(),
    )
    .expect("valid memory envelope payload")
}

/// Builds a raw 7-field JSON object representing a `MemoryEnvelope` with explicit overrides.
pub fn make_raw_memory_envelope_json(
    memory_schema_version: &str,
    side_slug: &str,
    power_slug: &str,
    turn_updated: u32,
    bank_kind: MemoryBankKind,
    payload_utf8: &str,
    payload_digest: DigestHex,
) -> Value {
    json!({
        "memory_schema_version": memory_schema_version,
        "side_id": side_slug,
        "major_power_id": power_slug,
        "turn_updated": turn_updated,
        "bank_kind": bank_kind,
        "payload_utf8": payload_utf8,
        "payload_digest": payload_digest,
    })
}

/// Returns the valid `MEMORY_SCHEMA_VERSION` string constant for test readability.
pub fn memory_schema_version_v1() -> &'static str {
    MEMORY_SCHEMA_VERSION
}

/// Builds canonical national and theater role bindings for one major power.
fn build_power_roles(
    prefix: &str,
    high_command_node: &str,
    theater_nodes: &[(&str, &str)],
) -> BTreeMap<RoleId, RoleBindingDef> {
    let high_command_id: CommandNodeId = slug(high_command_node);
    let mut roles = BTreeMap::from([
        (
            slug(&format!("{prefix}_civilian")),
            RoleBindingDef {
                archetype: RoleArchetype::CivilianLeadership,
                command_node_id: high_command_id.clone(),
            },
        ),
        (
            slug(&format!("{prefix}_intel")),
            RoleBindingDef {
                archetype: RoleArchetype::IntelligenceOffice,
                command_node_id: high_command_id.clone(),
            },
        ),
        (
            slug(&format!("{prefix}_high_command")),
            RoleBindingDef {
                archetype: RoleArchetype::HighCommand,
                command_node_id: high_command_id,
            },
        ),
    ]);
    for &(role_slug, theater_slug) in theater_nodes {
        roles.insert(
            slug(role_slug),
            RoleBindingDef {
                archetype: RoleArchetype::TheaterBranchCommander,
                command_node_id: slug(theater_slug),
            },
        );
    }
    roles
}

/// Builds the 3-stage `Report -> Strategic -> Operational` staff cycle.
fn sandbox_staff_cycle() -> Vec<StaffStageDef> {
    vec![
        StaffStageDef {
            stage_id: slug("stage_report"),
            phase: StaffStagePhase::Report,
            roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
        },
        StaffStageDef {
            stage_id: slug("stage_strategic"),
            phase: StaffStagePhase::Strategic,
            roles: BTreeSet::from([
                RoleArchetype::CivilianLeadership,
                RoleArchetype::IntelligenceOffice,
                RoleArchetype::HighCommand,
            ]),
        },
        StaffStageDef {
            stage_id: slug("stage_operational"),
            phase: StaffStagePhase::Operational,
            roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
        },
    ]
}

/// Builds three weather zones (`temperate`, `atlantic`, `continental`) matching `turn_engine`.
fn sandbox_weather() -> WeatherSpec {
    let transitions = BTreeMap::from([
        (Season::Spring, [5_000, 3_000, 1_000, 1_000]),
        (Season::Summer, [7_000, 2_000, 0, 1_000]),
        (Season::Autumn, [4_000, 4_000, 1_000, 1_000]),
        (Season::Winter, [2_000, 2_000, 4_000, 2_000]),
    ]);
    let zones = [
        ("temperate", "Temperate West"),
        ("atlantic", "North Atlantic"),
        ("continental", "Continental East"),
    ]
    .into_iter()
    .map(|(zone_slug, display_name)| {
        (
            slug(zone_slug),
            WeatherZoneDef {
                name: display_name.to_owned(),
                initial_weather: WeatherState::Clear,
                transitions: transitions.clone(),
            },
        )
    })
    .collect();
    WeatherSpec { zones }
}

/// Builds the three contiguous sandbox sea zones (`sz_west`, `sz_mid`, `sz_east`).
fn sandbox_sea_zones() -> BTreeMap<sim_core::SeaZoneId, SeaZoneDef> {
    [
        ("sz_west", "West Approaches", &["sz_mid"][..]),
        ("sz_mid", "Mid Atlantic", &["sz_west", "sz_east"][..]),
        ("sz_east", "East Channel", &["sz_mid"][..]),
    ]
    .into_iter()
    .map(|(zone_slug, display_name, neighbors)| {
        (
            slug(zone_slug),
            SeaZoneDef {
                name: display_name.to_owned(),
                adjacent_sea_zones: neighbors.iter().map(|neighbor| slug(neighbor)).collect(),
            },
        )
    })
    .collect()
}

/// Constructs an urban capital hex override with factories, victory points, and an airfield.
fn urban_capital_override(
    owner: NationId,
    city_name: &str,
    victory_points: u16,
    civilian_factories: u16,
    military_factories: u16,
    weather_zone_slug: Option<&str>,
) -> CanonicalHexOverride {
    CanonicalHexOverride {
        terrain: Some(TerrainType::Urban),
        weather_zone_id: weather_zone_slug.map(slug),
        initial_owner: Some(owner),
        city_name: Some(city_name.to_owned()),
        victory_points,
        airfield_level: 2,
        civilian_factories,
        military_factories,
        ..CanonicalHexOverride::default()
    }
}

/// Builds the `12x6` sandbox [`MapBundle`] identical to `turn_engine`'s canonical parity map.
fn sandbox_map() -> MapBundle {
    let mut hex_overrides = BTreeMap::new();
    for row in 0..SANDBOX_HEIGHT {
        for column in 0..SANDBOX_WIDTH {
            let weather_zone_id = (column >= 7).then(|| slug("continental"));
            let initial_owner = if row < 5 && column <= 3 {
                Some(major_nation("uk"))
            } else if row < 5 && column >= 8 {
                Some(major_nation("germany"))
            } else {
                None
            };
            if weather_zone_id.is_some() || initial_owner.is_some() {
                hex_overrides.insert(
                    sandbox_hex_id(column, row),
                    CanonicalHexOverride {
                        weather_zone_id,
                        initial_owner,
                        ..CanonicalHexOverride::default()
                    },
                );
            }
        }
    }

    hex_overrides.insert(
        sandbox_hex_id(0, 0),
        urban_capital_override(major_nation("uk"), "London", 10, 3, 3, None),
    );
    hex_overrides.insert(
        sandbox_hex_id(0, 5),
        urban_capital_override(major_nation("usa"), "Washington", 10, 3, 3, None),
    );
    hex_overrides.insert(
        sandbox_hex_id(11, 0),
        urban_capital_override(
            major_nation("germany"),
            "Berlin",
            12,
            3,
            3,
            Some("continental"),
        ),
    );
    hex_overrides.insert(
        sandbox_hex_id(0, 2),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("canada")),
            city_name: Some("Ottawa".to_owned()),
            victory_points: 2,
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        sandbox_hex_id(1, 2),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("belgium")),
            city_name: Some("Brussels".to_owned()),
            victory_points: 3,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        sandbox_hex_id(0, 4),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("norway")),
            city_name: Some("Oslo".to_owned()),
            victory_points: 2,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        sandbox_hex_id(1, 4),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("norway")),
            port_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        sandbox_hex_id(5, 4),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("uk")),
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        sandbox_hex_id(8, 4),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            initial_owner: Some(major_nation("germany")),
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );

    for (column, owner, weather_slug) in [
        (1, major_nation("usa"), None),
        (5, major_nation("uk"), None),
        (7, major_nation("germany"), Some("continental")),
    ] {
        hex_overrides.insert(
            sandbox_hex_id(column, 5),
            CanonicalHexOverride {
                weather_zone_id: weather_slug.map(slug),
                initial_owner: Some(owner),
                port_level: 2,
                ..CanonicalHexOverride::default()
            },
        );
    }
    for (column, terrain, weather_slug, sea_slug) in [
        (2, TerrainType::Coastal, "atlantic", "sz_west"),
        (3, TerrainType::Ocean, "atlantic", "sz_mid"),
        (4, TerrainType::Coastal, "continental", "sz_east"),
        (6, TerrainType::Coastal, "continental", "sz_east"),
    ] {
        hex_overrides.insert(
            sandbox_hex_id(column, 5),
            CanonicalHexOverride {
                terrain: Some(terrain),
                weather_zone_id: Some(slug(weather_slug)),
                sea_zone_id: Some(slug(sea_slug)),
                ..CanonicalHexOverride::default()
            },
        );
    }
    for column in 8..=10 {
        hex_overrides.insert(
            sandbox_hex_id(column, 5),
            CanonicalHexOverride {
                weather_zone_id: Some(slug("continental")),
                initial_owner: Some(major_nation("germany")),
                ..CanonicalHexOverride::default()
            },
        );
    }
    hex_overrides.insert(
        sandbox_hex_id(11, 5),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            city_name: Some("Warsaw".to_owned()),
            victory_points: 4,
            ..CanonicalHexOverride::default()
        },
    );

    MapBundle {
        width: SANDBOX_WIDTH,
        height: SANDBOX_HEIGHT,
        default_terrain: TerrainType::Plains,
        default_weather_zone: slug("temperate"),
        default_sea_zone_id: None,
        sea_zones: sandbox_sea_zones(),
        hex_overrides,
    }
}

/// Builds canonical sandbox factions (`uk`, `usa`, `germany`, plus minors).
fn sandbox_factions() -> FactionsSpec {
    FactionsSpec {
        sides: BTreeMap::from([
            (
                slug("allies"),
                SideDef::Playable {
                    side: PlayableSide::Allies,
                },
            ),
            (
                slug("axis"),
                SideDef::Playable {
                    side: PlayableSide::Axis,
                },
            ),
            (slug("neutral_norway"), SideDef::Neutral),
            (slug("neutral_poland"), SideDef::Neutral),
        ]),
        major_powers: BTreeMap::from([
            (
                slug("uk"),
                MajorPowerDef {
                    side_id: slug("allies"),
                    initial_belligerent: true,
                    initial_morale_bps: 8_000,
                    initial_mobilization_bps: 6_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(0, 0),
                },
            ),
            (
                slug("usa"),
                MajorPowerDef {
                    side_id: slug("allies"),
                    initial_belligerent: false,
                    initial_morale_bps: 7_500,
                    initial_mobilization_bps: 3_000,
                    capitulation_threshold_bps: 1_500,
                    capital_hex: HexCoord::new(0, 5),
                },
            ),
            (
                slug("germany"),
                MajorPowerDef {
                    side_id: slug("axis"),
                    initial_belligerent: true,
                    initial_morale_bps: 8_500,
                    initial_mobilization_bps: 8_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(11, 0),
                },
            ),
        ]),
        minor_nations: BTreeMap::from([
            (
                slug("canada"),
                MinorNationDef {
                    side_id: slug("allies"),
                    controlling_major_power: Some(slug("uk")),
                    default_command_node_id: Some(slug("uk_theater_west")),
                    initial_belligerent: true,
                    initial_alignment: None,
                    initial_morale_bps: 7_500,
                    initial_mobilization_bps: 5_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(0, 2),
                    spawnable_midgame: false,
                },
            ),
            (
                slug("belgium"),
                MinorNationDef {
                    side_id: slug("allies"),
                    controlling_major_power: Some(slug("uk")),
                    default_command_node_id: Some(slug("uk_theater_reserve")),
                    initial_belligerent: true,
                    initial_alignment: None,
                    initial_morale_bps: 7_000,
                    initial_mobilization_bps: 4_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(1, 2),
                    spawnable_midgame: false,
                },
            ),
            (
                slug("norway"),
                MinorNationDef {
                    side_id: slug("neutral_norway"),
                    controlling_major_power: None,
                    default_command_node_id: None,
                    initial_belligerent: false,
                    initial_alignment: Some(InitialAlignment {
                        side: PlayableSide::Allies,
                        bps: 2_500,
                    }),
                    initial_morale_bps: 6_000,
                    initial_mobilization_bps: 2_000,
                    capitulation_threshold_bps: 3_000,
                    capital_hex: HexCoord::new(0, 4),
                    spawnable_midgame: false,
                },
            ),
            (
                slug("poland"),
                MinorNationDef {
                    side_id: slug("neutral_poland"),
                    controlling_major_power: None,
                    default_command_node_id: None,
                    initial_belligerent: false,
                    initial_alignment: None,
                    initial_morale_bps: 7_000,
                    initial_mobilization_bps: 4_000,
                    capitulation_threshold_bps: 2_500,
                    capital_hex: HexCoord::new(11, 5),
                    spawnable_midgame: true,
                },
            ),
        ]),
    }
}

/// Builds the hardware R&D tech catalog (`armor`).
fn sandbox_tech() -> TechSpec {
    TechSpec {
        tracks: BTreeMap::from([(
            slug("armor"),
            TechTrackDef {
                max_tier: 2,
                tier_costs_ic: vec![100, 200],
                tier_modifiers: vec![
                    TechTierModifiers {
                        attack_bonus_bps: 2_000,
                        defense_bonus_bps: 1_000,
                        movement_bonus: 1,
                        range_bonus: 0,
                        sensor_bonus: 1,
                        ic_efficiency_bps: 0,
                    },
                    TechTierModifiers {
                        attack_bonus_bps: 4_000,
                        defense_bonus_bps: 2_000,
                        movement_bonus: 2,
                        range_bonus: 0,
                        sensor_bonus: 2,
                        ic_efficiency_bps: 0,
                    },
                ],
            },
        )]),
        national_affinities: BTreeMap::new(),
        initial_tech_tiers: BTreeMap::new(),
    }
}

/// Builds ground, naval, and air unit catalogs matching `turn_engine`.
fn sandbox_unit_types() -> UnitTypesSpec {
    UnitTypesSpec {
        ground: BTreeMap::from([
            (
                slug("infantry_div"),
                GroundUnitTypeDef {
                    max_strength: 100,
                    soft_attack: 12,
                    hard_attack: 4,
                    hardness_bps: 1_500,
                    defense: 14,
                    movement_points: 4,
                    sensor_range: 1,
                    supply_use: 2,
                    fuel_use: 0,
                    ic_cost: 40,
                    manpower_cost: 1_000,
                    material_costs: material_map(&[("raw_materials", 10)]),
                    refit_material_costs: material_map(&[("raw_materials", 4)]),
                    tech_track: None,
                },
            ),
            (
                slug("armor_div"),
                GroundUnitTypeDef {
                    max_strength: 100,
                    soft_attack: 20,
                    hard_attack: 16,
                    hardness_bps: 7_000,
                    defense: 12,
                    movement_points: 5,
                    sensor_range: 1,
                    supply_use: 4,
                    fuel_use: 4,
                    ic_cost: 80,
                    manpower_cost: 800,
                    material_costs: material_map(&[("raw_materials", 12), ("steel", 8)]),
                    refit_material_costs: material_map(&[("raw_materials", 5), ("steel", 3)]),
                    tech_track: Some(slug("armor")),
                },
            ),
        ]),
        naval: BTreeMap::from([
            (
                slug("destroyer"),
                NavalShipTypeDef {
                    max_hp: 100,
                    surface_attack: 14,
                    anti_air: 8,
                    asw: 12,
                    armor: 6,
                    speed_knots: 6,
                    range_hexes: 8,
                    sensor_range: 1,
                    fuel_use: 2,
                    ship_class: NavalShipClass::Surface,
                    amphibious_capacity: 0,
                    ic_cost: 60,
                    manpower_cost: 300,
                    material_costs: material_map(&[("raw_materials", 8), ("steel", 6)]),
                    refit_material_costs: material_map(&[("steel", 4)]),
                    tech_track: None,
                },
            ),
            (
                slug("transport"),
                NavalShipTypeDef {
                    max_hp: 80,
                    surface_attack: 2,
                    anti_air: 2,
                    asw: 0,
                    armor: 2,
                    speed_knots: 4,
                    range_hexes: 10,
                    sensor_range: 1,
                    fuel_use: 1,
                    ship_class: NavalShipClass::Transport,
                    amphibious_capacity: 2,
                    ic_cost: 20,
                    manpower_cost: 150,
                    material_costs: material_map(&[("raw_materials", 4)]),
                    refit_material_costs: BTreeMap::new(),
                    tech_track: None,
                },
            ),
        ]),
        air: BTreeMap::from([(
            slug("fighter_wing"),
            AirWingTypeDef {
                max_strength: 100,
                air_attack: 18,
                ground_attack: 8,
                naval_attack: 6,
                strategic_bombing: 4,
                defense: 14,
                range_hexes: 5,
                sensor_range: 1,
                fuel_use: 2,
                ic_cost: 50,
                manpower_cost: 200,
                material_costs: material_map(&[("raw_materials", 6), ("aluminum", 4)]),
                refit_material_costs: material_map(&[("aluminum", 3)]),
                tech_track: None,
            },
        )]),
    }
}

/// Builds the 3-tier command tree and Turn-0 force placements matching `turn_engine`.
fn sandbox_oob() -> OobSpec {
    let command_nodes = [
        (
            "uk_high_command",
            "uk",
            None,
            CommandNodeKind::NationalHighCommand,
        ),
        (
            "uk_theater_reserve",
            "uk",
            Some("uk_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        ),
        (
            "uk_theater_west",
            "uk",
            Some("uk_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        ),
        (
            "uk_hq_west",
            "uk",
            Some("uk_theater_west"),
            CommandNodeKind::FieldHq {
                hex: HexCoord::new(1, 1),
            },
        ),
        (
            "usa_high_command",
            "usa",
            None,
            CommandNodeKind::NationalHighCommand,
        ),
        (
            "usa_theater_atlantic",
            "usa",
            Some("usa_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        ),
        (
            "germany_high_command",
            "germany",
            None,
            CommandNodeKind::NationalHighCommand,
        ),
        (
            "germany_theater_west",
            "germany",
            Some("germany_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        ),
        (
            "germany_hq_front",
            "germany",
            Some("germany_theater_west"),
            CommandNodeKind::FieldHq {
                hex: HexCoord::new(10, 1),
            },
        ),
    ]
    .into_iter()
    .map(|(node_slug, power_slug, parent_slug, kind)| {
        (
            slug(node_slug),
            CommandNodeDef {
                major_power_id: slug(power_slug),
                parent: parent_slug.map(slug),
                kind,
            },
        )
    })
    .collect();

    let ground_units = [
        (
            "uk_infantry_1",
            "infantry_div",
            major_nation("uk"),
            "uk_hq_west",
            (2, 1),
        ),
        (
            "uk_armor_1",
            "armor_div",
            major_nation("uk"),
            "uk_theater_west",
            (2, 2),
        ),
        (
            "canada_infantry_1",
            "infantry_div",
            minor_nation("canada"),
            "uk_theater_west",
            (0, 2),
        ),
        (
            "usa_infantry_1",
            "infantry_div",
            major_nation("usa"),
            "usa_theater_atlantic",
            (1, 5),
        ),
        (
            "germany_infantry_1",
            "infantry_div",
            major_nation("germany"),
            "germany_hq_front",
            (9, 1),
        ),
    ]
    .into_iter()
    .map(
        |(unit_slug, type_slug, owner_nation, node_slug, (column, row))| {
            (
                slug(unit_slug),
                GroundUnitPlacement {
                    unit_type_id: slug(type_slug),
                    owner_nation,
                    command_node_id: slug(node_slug),
                    hex: HexCoord::new(column, row),
                    strength_bps: BPS_SCALE,
                    experience_bps: 0,
                },
            )
        },
    )
    .collect();

    let port_ships = [
        (
            "uk_destroyer_1",
            "destroyer",
            major_nation("uk"),
            "uk_theater_west",
            (5, 5),
        ),
        (
            "uk_transport_1",
            "transport",
            major_nation("uk"),
            "uk_theater_west",
            (5, 5),
        ),
        (
            "germany_transport_1",
            "transport",
            major_nation("germany"),
            "germany_theater_west",
            (7, 5),
        ),
    ]
    .into_iter()
    .map(
        |(ship_slug, type_slug, owner_nation, node_slug, (column, row))| {
            (
                slug(ship_slug),
                PortShipPlacement {
                    unit_type_id: slug(type_slug),
                    owner_nation,
                    command_node_id: slug(node_slug),
                    port_hex: HexCoord::new(column, row),
                    hp_bps: BPS_SCALE,
                },
            )
        },
    )
    .collect();

    let air_wings = [
        (
            "uk_air_wing_1",
            major_nation("uk"),
            "uk_theater_west",
            (0, 0),
        ),
        (
            "germany_air_wing_1",
            major_nation("germany"),
            "germany_theater_west",
            (11, 0),
        ),
    ]
    .into_iter()
    .map(|(wing_slug, owner_nation, node_slug, (column, row))| {
        (
            slug(wing_slug),
            AirWingPlacement {
                unit_type_id: slug("fighter_wing"),
                owner_nation,
                command_node_id: slug(node_slug),
                airfield_hex: HexCoord::new(column, row),
                strength_bps: BPS_SCALE,
            },
        )
    })
    .collect();

    OobSpec {
        command_nodes,
        ground_units,
        port_ships,
        task_forces: BTreeMap::new(),
        air_wings,
        fixed_attachments: Vec::new(),
        minor_mobilization_forces: BTreeMap::new(),
    }
}

/// Builds baseline national stockpiles and factory rules matching `turn_engine`.
fn sandbox_economy() -> EconomySpec {
    EconomySpec {
        initial_stockpiles: BTreeMap::from([
            (
                slug("uk"),
                NationEconomyInit {
                    materials: material_map(&[
                        ("raw_materials", 160),
                        ("steel", 100),
                        ("aluminum", 60),
                    ]),
                    fuel: 240,
                    manpower: 5_000,
                },
            ),
            (
                slug("usa"),
                NationEconomyInit {
                    materials: material_map(&[
                        ("raw_materials", 240),
                        ("steel", 160),
                        ("aluminum", 80),
                    ]),
                    fuel: 400,
                    manpower: 9_000,
                },
            ),
            (
                slug("germany"),
                NationEconomyInit {
                    materials: material_map(&[
                        ("raw_materials", 150),
                        ("steel", 120),
                        ("aluminum", 60),
                    ]),
                    fuel: 180,
                    manpower: 6_000,
                },
            ),
        ]),
        factory_rules: FactoryRules {
            ic_per_military_factory: 10,
            input_recipe: material_map(&[("raw_materials", 4), ("steel", 2)]),
            conversion_ic_cost: 20,
            min_mobilization_bps_for_conversion: 4_000,
            new_military_factory_ic_cost: 50,
            mine_build_ic_cost: 30,
            infra_repair_ic_cost: 10,
        },
        deposit_hexes: BTreeMap::new(),
        convoy_routes: BTreeMap::new(),
    }
}

/// Builds baseline staff cycle and role bindings matching `sandbox_oob`.
fn sandbox_roles() -> RolesSpec {
    RolesSpec {
        staff_cycle: sandbox_staff_cycle(),
        power_roles: BTreeMap::from([
            (
                slug("uk"),
                build_power_roles(
                    "uk",
                    "uk_high_command",
                    &[
                        ("uk_theater_west_role", "uk_theater_west"),
                        ("uk_theater_reserve_role", "uk_theater_reserve"),
                    ],
                ),
            ),
            (
                slug("usa"),
                build_power_roles(
                    "usa",
                    "usa_high_command",
                    &[("usa_theater_role", "usa_theater_atlantic")],
                ),
            ),
            (
                slug("germany"),
                build_power_roles(
                    "germany",
                    "germany_high_command",
                    &[("germany_theater_role", "germany_theater_west")],
                ),
            ),
        ]),
    }
}

/// Constructs the canonical full-domain `12x6` [`ScenarioBundle`] shared across integration tests.
pub fn sandbox_bundle() -> ScenarioBundle {
    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "turn_engine_sandbox".to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            calendar: CalendarSpec {
                start_year: 1939,
                start_month: 9,
                start_day: 1,
                days_per_round: 14,
                max_rounds: 52,
            },
        },
        map: sandbox_map(),
        weather: sandbox_weather(),
        factions: sandbox_factions(),
        unit_types: sandbox_unit_types(),
        oob: sandbox_oob(),
        economy: sandbox_economy(),
        tech: sandbox_tech(),
        events: EventsSpec {
            events: BTreeMap::new(),
        },
        roles: sandbox_roles(),
    }
}

/// Constructs an alternate [`ScenarioBundle`] with a distinct `ScenarioBundleHash`.
pub fn alternate_sandbox_bundle() -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle.meta.scenario_id = "match_protocol_alternate_sandbox".to_owned();
    bundle
}

/// Constructs the 2-round multi-domain [`ScenarioBundle`] with belligerent USA and active
/// Atlantic convoy route matching `turn_engine`'s `wasm_parity` bundle bit-for-bit.
pub fn multi_domain_bundle() -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .initial_belligerent = true;
    bundle.economy.convoy_routes.insert(
        slug("atlantic_convoy"),
        ConvoyRouteDef {
            sender: slug("usa"),
            receiver: slug("uk"),
            origin_port: HexCoord::new(1, 5),
            dest_port: HexCoord::new(5, 5),
            sea_zone_path: vec![slug("sz_west"), slug("sz_mid"), slug("sz_east")],
            materials: material_map(&[("raw_materials", 40)]),
            fuel: 30,
        },
    );
    bundle
}

/// Returns the 3 power-turn action lists matching `turn_engine`'s `multi_domain_replay_steps`.
pub fn multi_domain_three_turns() -> [Vec<ProtocolReplayStep>; 3] {
    [
        vec![
            ProtocolReplayStep::BeginStage2 {},
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Economy {
                    action: EconomyAction::InvestResearch {
                        tech_track_id: slug("armor"),
                        ic_spend: safe_i64(10),
                    },
                },
            },
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Campaign {
                    action: CampaignAction::InfluenceMinor {
                        minor_nation_id: slug("norway"),
                        ic_spend: safe_i64(10),
                    },
                },
            },
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Ground {
                    action: GroundAction::ReassignCommand {
                        target: CommandableEntityRef::GroundUnit {
                            id: slug("uk_infantry_1"),
                        },
                        new_command_node_id: slug("uk_theater_reserve"),
                    },
                },
            },
            ProtocolReplayStep::FinishStage2 {},
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Ground {
                    action: GroundAction::MoveUnit {
                        unit_id: slug("uk_infantry_1"),
                        path: vec![HexCoord::new(3, 1)],
                    },
                },
            },
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::NavalAir {
                    action: NavalAirAction::AssembleTaskForce {
                        port_hex: HexCoord::new(5, 5),
                        ship_ids: vec![slug("uk_destroyer_1")],
                        sea_hex: HexCoord::new(6, 5),
                        command_node_id: slug("uk_theater_west"),
                        owner_nation: major_nation("uk"),
                    },
                },
            },
            ProtocolReplayStep::EndTurn {},
        ],
        vec![
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Ground {
                    action: GroundAction::EntrenchUnit {
                        unit_id: slug("usa_infantry_1"),
                    },
                },
            },
            ProtocolReplayStep::EndTurn {},
        ],
        vec![
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Ground {
                    action: GroundAction::MoveUnit {
                        unit_id: slug("germany_infantry_1"),
                        path: vec![HexCoord::new(8, 1)],
                    },
                },
            },
            ProtocolReplayStep::EndTurn {},
        ],
    ]
}

/// Builds a compact `4x2` two-power canonical [`ScenarioBundle`] (`uk` vs `germany`) supporting
/// fast 750-turn checkpoint-retention stress tests.
pub fn tiny_two_power_bundle(max_rounds: u32) -> ScenarioBundle {
    let transitions = BTreeMap::from([
        (Season::Spring, [10_000, 0, 0, 0]),
        (Season::Summer, [10_000, 0, 0, 0]),
        (Season::Autumn, [10_000, 0, 0, 0]),
        (Season::Winter, [10_000, 0, 0, 0]),
    ]);
    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "match_protocol_tiny_two_power".to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            calendar: CalendarSpec {
                start_year: 1939,
                start_month: 9,
                start_day: 1,
                days_per_round: 14,
                max_rounds,
            },
        },
        map: MapBundle {
            width: 4,
            height: 2,
            default_terrain: TerrainType::Plains,
            default_weather_zone: slug("temperate"),
            default_sea_zone_id: None,
            sea_zones: BTreeMap::new(),
            hex_overrides: BTreeMap::from([
                (
                    HexId(0),
                    urban_capital_override(major_nation("uk"), "London", 10, 2, 2, None),
                ),
                (
                    HexId(3),
                    urban_capital_override(major_nation("germany"), "Berlin", 10, 2, 2, None),
                ),
            ]),
        },
        weather: WeatherSpec {
            zones: BTreeMap::from([(
                slug("temperate"),
                WeatherZoneDef {
                    name: "Temperate".to_owned(),
                    initial_weather: WeatherState::Clear,
                    transitions,
                },
            )]),
        },
        factions: FactionsSpec {
            sides: BTreeMap::from([
                (
                    slug("allies"),
                    SideDef::Playable {
                        side: PlayableSide::Allies,
                    },
                ),
                (
                    slug("axis"),
                    SideDef::Playable {
                        side: PlayableSide::Axis,
                    },
                ),
            ]),
            major_powers: BTreeMap::from([
                (
                    slug("uk"),
                    MajorPowerDef {
                        side_id: slug("allies"),
                        initial_belligerent: true,
                        initial_morale_bps: 8_000,
                        initial_mobilization_bps: 6_000,
                        capitulation_threshold_bps: 2_000,
                        capital_hex: HexCoord::new(0, 0),
                    },
                ),
                (
                    slug("germany"),
                    MajorPowerDef {
                        side_id: slug("axis"),
                        initial_belligerent: true,
                        initial_morale_bps: 8_000,
                        initial_mobilization_bps: 6_000,
                        capitulation_threshold_bps: 2_000,
                        capital_hex: HexCoord::new(3, 0),
                    },
                ),
            ]),
            minor_nations: BTreeMap::new(),
        },
        unit_types: UnitTypesSpec {
            ground: BTreeMap::from([(
                slug("infantry_div"),
                GroundUnitTypeDef {
                    max_strength: 100,
                    soft_attack: 10,
                    hard_attack: 4,
                    hardness_bps: 1_000,
                    defense: 12,
                    movement_points: 4,
                    sensor_range: 1,
                    supply_use: 2,
                    fuel_use: 0,
                    ic_cost: 40,
                    manpower_cost: 1_000,
                    material_costs: material_map(&[("raw_materials", 10)]),
                    refit_material_costs: material_map(&[("raw_materials", 4)]),
                    tech_track: None,
                },
            )]),
            naval: BTreeMap::new(),
            air: BTreeMap::new(),
        },
        oob: OobSpec {
            command_nodes: BTreeMap::from([
                (
                    slug("uk_high_command"),
                    CommandNodeDef {
                        major_power_id: slug("uk"),
                        parent: None,
                        kind: CommandNodeKind::NationalHighCommand,
                    },
                ),
                (
                    slug("uk_theater_west"),
                    CommandNodeDef {
                        major_power_id: slug("uk"),
                        parent: Some(slug("uk_high_command")),
                        kind: CommandNodeKind::TheaterBranchCommand,
                    },
                ),
                (
                    slug("germany_high_command"),
                    CommandNodeDef {
                        major_power_id: slug("germany"),
                        parent: None,
                        kind: CommandNodeKind::NationalHighCommand,
                    },
                ),
                (
                    slug("germany_theater_west"),
                    CommandNodeDef {
                        major_power_id: slug("germany"),
                        parent: Some(slug("germany_high_command")),
                        kind: CommandNodeKind::TheaterBranchCommand,
                    },
                ),
            ]),
            ground_units: BTreeMap::new(),
            port_ships: BTreeMap::new(),
            task_forces: BTreeMap::new(),
            air_wings: BTreeMap::new(),
            fixed_attachments: Vec::new(),
            minor_mobilization_forces: BTreeMap::new(),
        },
        economy: EconomySpec {
            initial_stockpiles: BTreeMap::from([
                (
                    slug("uk"),
                    NationEconomyInit {
                        materials: material_map(&[("raw_materials", 100)]),
                        fuel: 100,
                        manpower: 5_000,
                    },
                ),
                (
                    slug("germany"),
                    NationEconomyInit {
                        materials: material_map(&[("raw_materials", 100)]),
                        fuel: 100,
                        manpower: 5_000,
                    },
                ),
            ]),
            factory_rules: FactoryRules {
                ic_per_military_factory: 10,
                input_recipe: material_map(&[("raw_materials", 2)]),
                conversion_ic_cost: 20,
                min_mobilization_bps_for_conversion: 4_000,
                new_military_factory_ic_cost: 50,
                mine_build_ic_cost: 30,
                infra_repair_ic_cost: 10,
            },
            deposit_hexes: BTreeMap::new(),
            convoy_routes: BTreeMap::new(),
        },
        tech: TechSpec {
            tracks: BTreeMap::new(),
            national_affinities: BTreeMap::new(),
            initial_tech_tiers: BTreeMap::new(),
        },
        events: EventsSpec {
            events: BTreeMap::new(),
        },
        roles: RolesSpec {
            staff_cycle: sandbox_staff_cycle(),
            power_roles: BTreeMap::from([
                (
                    slug("uk"),
                    build_power_roles(
                        "uk",
                        "uk_high_command",
                        &[("uk_theater_west_role", "uk_theater_west")],
                    ),
                ),
                (
                    slug("germany"),
                    build_power_roles(
                        "germany",
                        "germany_high_command",
                        &[("germany_theater_role", "germany_theater_west")],
                    ),
                ),
            ]),
        },
    }
}

/// Builds a sandbox [`ScenarioBundle`] where Turn-1 UK holds a pending decision that triggers
/// immediate mid-turn `Allies` victory (`ev_mid_turn_win` / `opt_victory`).
pub fn mid_turn_victory_bundle() -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_mid_turn_win"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: Some(DecisionSpec {
                target_major_power: slug("uk"),
                prompt_key: "prompt_mid_turn_win".to_owned(),
                default_option_id: slug("opt_victory"),
                options: BTreeMap::from([(
                    slug("opt_victory"),
                    DecisionOptionDef {
                        label_key: "label_victory".to_owned(),
                        effects: vec![EventEffect::TriggerVictory {
                            winner: PlayableSide::Allies,
                        }],
                    },
                )]),
            }),
            effects: Vec::new(),
        },
    );
    bundle
}

/// Builds a sandbox [`ScenarioBundle`] that declares Turn-0 instant `Allies` victory during
/// `TurnEngine::from_static_scenario`.
pub fn turn_zero_victory_bundle() -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_turn_zero_win"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::TriggerVictory {
                winner: PlayableSide::Allies,
            }],
        },
    );
    bundle
}

/// Returns the `RespondDecision` [`TurnAction`] triggering mid-turn `Allies` victory in
/// [`mid_turn_victory_bundle`].
pub fn mid_turn_victory_action() -> TurnAction {
    TurnAction::Campaign {
        action: CampaignAction::RespondDecision {
            event_id: slug("ev_mid_turn_win"),
            option_id: slug("opt_victory"),
        },
    }
}

/// Plays a non-`EndTurn` slice of `ProtocolReplayStep`s on `session` via its live mutators.
pub fn apply_protocol_steps_on_session(session: &mut MatchSession, steps: &[ProtocolReplayStep]) {
    for step in steps {
        match step {
            ProtocolReplayStep::BeginStage2 {} => session.begin_stage2().expect("begin stage2"),
            ProtocolReplayStep::FinishStage2 {} => {
                let _ = session.finish_stage2().expect("finish stage2");
            }
            ProtocolReplayStep::ApplyAction { action } => {
                let _ = session.apply_action(action).expect("apply action");
            }
            ProtocolReplayStep::EndTurn {} => {}
        }
    }
}

/// Returns the `SideId` for `"allies"`.
pub fn allies_side() -> SideId {
    slug("allies")
}

/// Returns the `SideId` for `"axis"`.
pub fn axis_side() -> SideId {
    slug("axis")
}
