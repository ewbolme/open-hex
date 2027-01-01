//! Synthetic `TurnEngine`-backed save, `PBEM` bundle, and poisoned `MatchSession` builders
//! shared across `match_protocol` integration tests.

use std::sync::Arc;

use fog_of_war::{ApplyActionError, FowErrorCode, SimulationEngine};
use match_protocol::{
    CommittedTurnRecord, MatchSession, PROTOCOL_VERSION, PbemTurnBundle, PbemTurnBundleHeader,
    ProtocolReplayStep,
};
use serde_json::{Value, json};
use sim_core::{
    CANONICAL_HASH_VERSION, DigestHex, GroundAction, HexCoord, MemoryBankKind, NavalAirAction,
    PlayableSide, RULESET_VERSION, SCHEMA_VERSION, StaticScenario, TurnAction, WorldDynamicState,
    WorldState, WorldStateHash,
};
use turn_engine::TurnEngine;

use super::records::{make_dispatch, make_memory_envelope};
use super::save_codec::{
    compute_expected_genesis_chain_hash, compute_expected_turn_chain_hash, format_match_seed_hex,
    repack_save_container,
};
use super::scenario::{major_nation, sandbox_bundle, slug};

/// Executes a slice of [`ProtocolReplayStep`] entries directly on a frozen [`TurnEngine`].
pub fn apply_protocol_steps_on_engine(engine: &mut TurnEngine, steps: &[ProtocolReplayStep]) {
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
}

/// Plays a non-`EndTurn` slice of [`ProtocolReplayStep`]s on `session` via live mutators.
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

/// Builds a canonical JSON `SaveHeader` object for synthetic save builders.
#[allow(clippy::too_many_arguments)]
fn build_header_json(
    scenario: &Arc<StaticScenario>,
    match_id: &str,
    match_seed: u64,
    turn_seq: u32,
    idempotency_key: Value,
    initial_state_hash: WorldStateHash,
    latest_state_hash: WorldStateHash,
    latest_chain_hash: DigestHex,
    retained_checkpoint_count: u32,
    victor: Option<PlayableSide>,
) -> Value {
    json!({
        "schema_version": SCHEMA_VERSION,
        "protocol_version": PROTOCOL_VERSION,
        "ruleset_version": RULESET_VERSION,
        "canonical_hash_version": CANONICAL_HASH_VERSION,
        "memory_schema_version": Value::Null,
        "scenario_bundle_hash": scenario.bundle_hash(),
        "match_id": match_id,
        "match_seed": format_match_seed_hex(match_seed),
        "turn_seq": turn_seq,
        "idempotency_key": idempotency_key,
        "initial_state_hash": initial_state_hash,
        "latest_state_hash": latest_state_hash,
        "latest_chain_hash": latest_chain_hash,
        "body_sha256": DigestHex([0; 32]),
        "retained_checkpoint_count": retained_checkpoint_count,
        "retained_dispatch_count": 0_u32,
        "memory_envelope_count": 0_u32,
        "victor": victor,
    })
}

/// Builds a spec-compliant Turn-0 `SaveContainer` directly from frozen `TurnEngine`.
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
    let mut header_json = build_header_json(
        scenario,
        match_id,
        match_seed,
        0,
        Value::Null,
        initial_hash,
        initial_hash,
        genesis_chain,
        1,
        engine.victor(),
    );
    let framed_bytes = repack_save_container(&mut header_json, &body_json, true);
    (header_json, body_json, framed_bytes)
}

/// Executes one synthetic turn on `engine` and returns its sealed record and checkpoint JSON.
fn execute_synthetic_turn(
    engine: &mut TurnEngine,
    turn_seq: u32,
    idempotency_key: &str,
    steps: &[ProtocolReplayStep],
    previous_state_hash: WorldStateHash,
    previous_chain_hash: DigestHex,
) -> (CommittedTurnRecord, Value) {
    let campaign_turn = engine.turn();
    let active_side = engine.active_side();
    let active_power = engine.active_power().clone();
    apply_protocol_steps_on_engine(engine, steps);

    let post_state_hash = engine.state_hash();
    let chain_hash = compute_expected_turn_chain_hash(
        previous_chain_hash,
        turn_seq,
        campaign_turn,
        active_side,
        &active_power,
        idempotency_key,
        previous_state_hash,
        post_state_hash,
        steps,
    );
    let record = CommittedTurnRecord {
        turn_seq,
        campaign_turn,
        active_side,
        active_power,
        idempotency_key: idempotency_key.to_owned(),
        prev_state_hash: previous_state_hash,
        post_state_hash,
        prev_chain_hash: previous_chain_hash,
        chain_hash,
        steps: steps.to_vec(),
    };
    let checkpoint_json = json!({
        "turn_seq": turn_seq,
        "state_hash": post_state_hash,
        "dynamic_state": engine.world().expect("world").to_dynamic_state(),
    });
    (record, checkpoint_json)
}

/// Builds a spec-compliant multi-turn `SaveContainer` directly from frozen `TurnEngine`.
pub fn build_synthetic_multi_turn_save(
    scenario: &Arc<StaticScenario>,
    match_id: &str,
    match_seed: u64,
    turns: &[(&str, Vec<ProtocolReplayStep>)],
) -> (Value, Value, Vec<u8>) {
    let mut engine = TurnEngine::from_static_scenario(scenario.clone(), match_seed)
        .expect("fresh TurnEngine must initialize");
    let initial_hash = engine.state_hash();
    let mut previous_state_hash = initial_hash;
    let mut previous_chain_hash = compute_expected_genesis_chain_hash(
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
        let (record, checkpoint_json) = execute_synthetic_turn(
            &mut engine,
            (turn_index + 1) as u32,
            idempotency_key,
            steps,
            previous_state_hash,
            previous_chain_hash,
        );
        previous_state_hash = record.post_state_hash;
        previous_chain_hash = record.chain_hash;
        turn_records.push(record);
        checkpoints.push(checkpoint_json);
    }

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
    let mut header_json = build_header_json(
        scenario,
        match_id,
        match_seed,
        turns.len() as u32,
        latest_key,
        initial_hash,
        previous_state_hash,
        previous_chain_hash,
        checkpoints.len() as u32,
        engine.victor(),
    );
    let framed_bytes = repack_save_container(&mut header_json, &body_json, true);
    (header_json, body_json, framed_bytes)
}

/// Builds a spec-compliant Turn-1 [`PbemTurnBundle`] directly from frozen `TurnEngine`.
pub fn build_synthetic_turn_one_bundle(
    scenario: &Arc<StaticScenario>,
    match_id: &str,
    match_seed: u64,
    idempotency_key: &str,
    steps: Vec<ProtocolReplayStep>,
) -> PbemTurnBundle {
    let mut engine = TurnEngine::from_static_scenario(scenario.clone(), match_seed)
        .expect("fresh TurnEngine must initialize");
    let previous_state_hash = engine.state_hash();
    let previous_chain_hash = compute_expected_genesis_chain_hash(
        scenario.bundle_hash(),
        match_id,
        match_seed,
        previous_state_hash,
    );
    let (record, _) = execute_synthetic_turn(
        &mut engine,
        1,
        idempotency_key,
        &steps,
        previous_state_hash,
        previous_chain_hash,
    );

    PbemTurnBundle {
        header: PbemTurnBundleHeader {
            schema_version: SCHEMA_VERSION.to_owned(),
            protocol_version: PROTOCOL_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            scenario_bundle_hash: scenario.bundle_hash(),
            match_id: match_id.to_owned(),
            turn_seq: record.turn_seq,
            campaign_turn: record.campaign_turn,
            active_side: record.active_side,
            active_power: record.active_power,
            idempotency_key: record.idempotency_key,
            prev_state_hash: record.prev_state_hash,
            post_state_hash: record.post_state_hash,
            prev_chain_hash: record.prev_chain_hash,
            chain_hash: record.chain_hash,
        },
        steps: record.steps,
    }
}

/// Builds a valid Turn-3 save whose Round-2 UK checkpoint sets `next_entity_seq = u64::MAX`.
fn build_overflow_armed_turn_three_save(
    scenario: &Arc<StaticScenario>,
    match_id: &str,
    match_seed: u64,
) -> (Vec<u8>, WorldStateHash) {
    let turns = [
        ("seed-turn-1", vec![ProtocolReplayStep::EndTurn {}]),
        ("seed-turn-2", vec![ProtocolReplayStep::EndTurn {}]),
        ("seed-turn-3", vec![ProtocolReplayStep::EndTurn {}]),
    ];
    let (mut header_json, mut body_json, _) =
        build_synthetic_multi_turn_save(scenario, match_id, match_seed, &turns);

    let mut dynamic_state: WorldDynamicState =
        serde_json::from_value(body_json["checkpoints"][3]["dynamic_state"].clone())
            .expect("decode turn 3 dynamic state");
    dynamic_state.turn_meta.next_entity_seq = u64::MAX;
    let restored_world = WorldState::from_checkpoint(scenario.clone(), dynamic_state.clone())
        .expect("checkpoint with u64::MAX next_entity_seq must validate");
    let clean_checkpoint_hash = restored_world.compute_hash();

    let previous_chain = DigestHex::from_hex(
        body_json["turn_records"][2]["prev_chain_hash"]
            .as_str()
            .expect("prev_chain_hash"),
    )
    .expect("valid hex");
    let previous_state = WorldStateHash::from_hex(
        body_json["turn_records"][2]["prev_state_hash"]
            .as_str()
            .expect("prev_state_hash"),
    )
    .expect("valid hex");
    let updated_chain_hash = compute_expected_turn_chain_hash(
        previous_chain,
        3,
        1,
        PlayableSide::Axis,
        &slug("germany"),
        "seed-turn-3",
        previous_state,
        clean_checkpoint_hash,
        &[ProtocolReplayStep::EndTurn {}],
    );

    body_json["checkpoints"][3]["state_hash"] = Value::String(clean_checkpoint_hash.to_hex());
    body_json["checkpoints"][3]["dynamic_state"] =
        serde_json::to_value(&dynamic_state).expect("encode dynamic state");
    body_json["turn_records"][2]["post_state_hash"] = Value::String(clean_checkpoint_hash.to_hex());
    body_json["turn_records"][2]["chain_hash"] = Value::String(updated_chain_hash.to_hex());
    header_json["latest_state_hash"] = Value::String(clean_checkpoint_hash.to_hex());
    header_json["latest_chain_hash"] = Value::String(updated_chain_hash.to_hex());
    let save_bytes = repack_save_container(&mut header_json, &body_json, true);
    (save_bytes, clean_checkpoint_hash)
}

/// Builds a genuinely poisoned `MatchSession` black-box by loading an overflow-armed Turn-3 save,
/// optionally recording a pending step and unsealed dispatch, and triggering `AssembleTaskForce`.
pub fn build_genuinely_poisoned_session(
    match_id: &str,
    match_seed: u64,
    add_pending_step: bool,
    add_unsealed_dispatch: bool,
) -> (Arc<StaticScenario>, MatchSession, WorldStateHash) {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (save_bytes, clean_checkpoint_hash) =
        build_overflow_armed_turn_three_save(&scenario, match_id, match_seed);

    let mut session = MatchSession::from_save_bytes(scenario.clone(), &save_bytes)
        .expect("valid Turn-3 save with next_entity_seq=u64::MAX must load");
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
        ApplyActionError::Engine(ref fow_error) if fow_error.code == FowErrorCode::IntegerOverflow
    ));
    assert!(
        session.is_poisoned(),
        "session must now be genuinely poisoned"
    );

    (scenario, session, clean_checkpoint_hash)
}
