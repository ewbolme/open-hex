//! Contract tests for strictly read-only [`ReplaySession`]: constructors (`from_save_bytes`,
//! sealed-victory-gated `from_completed_session`), constrained-budget non-evicting endpoint-first
//! baseline seeding and skip-and-continue, reverse-priority initial recency, unified
//! `max_cache_bytes` LRU eviction (target-only admission, Turn-0 regeneration without livelock,
//! oversized pass-through, no-op jumps), failing-replay zero-mutation atomicity,
//! `ReplayTurnOutOfRange` stepping, cross-side dispatch/memory inspection, and pre-terminal
//! `ReplayObserverSession` projections (`G-6`, `INV-1`, `INV-2`, `INV-4`, `RSK-083`, `RSK-134`).

mod common;

use common::{
    allies_side, alternate_sandbox_bundle, axis_side, build_genuinely_poisoned_session,
    build_synthetic_multi_turn_save, build_synthetic_turn_zero_save, major_nation, make_dispatch,
    make_memory_envelope, measure_dynamic_state_json_bytes, mid_turn_victory_action,
    mid_turn_victory_bundle, recompute_save_chain_hashes, repack_save_container, sandbox_bundle,
    sandbox_viewport, slug,
};
use match_protocol::{
    DEFAULT_REPLAY_CACHE_BYTES, MatchProtocolErrorCode, MatchSession, ProtocolReplayStep,
    ReplaySession,
};
use serde_json::json;
use sim_core::{
    GroundAction, HexCoord, MemoryBankKind, NavalAirAction, PlayableSide, StaticScenario,
    TurnAction,
};

/// Verifies `ReplaySession::from_completed_session` rejects poisoned sessions with
/// `SessionPoisoned` and non-terminal or unsealed mid-turn victory sessions with
/// `InvalidBoundary` (`G-6`, `INV-2`, `§2.2.6`).
#[test]
fn replay_session_from_completed_session_enforces_poison_and_sealed_victory_gates() {
    let (_, poisoned_session, _) =
        build_genuinely_poisoned_session("replay-poison", 780, false, false);
    assert_eq!(
        ReplaySession::from_completed_session(&poisoned_session, DEFAULT_REPLAY_CACHE_BYTES)
            .expect_err("poisoned session must fail from_completed_session")
            .code,
        MatchProtocolErrorCode::SessionPoisoned
    );

    let scenario =
        StaticScenario::from_bundle(mid_turn_victory_bundle()).expect("mid-turn victory scenario");
    let mut session = MatchSession::new(scenario, "replay-gates", 781).expect("new session");
    assert_eq!(
        ReplaySession::from_completed_session(&session, DEFAULT_REPLAY_CACHE_BYTES)
            .expect_err("non-terminal from_completed_session")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    let _ = session
        .apply_action(&mid_turn_victory_action())
        .expect("mid-turn victory");
    assert_eq!(
        ReplaySession::from_completed_session(&session, DEFAULT_REPLAY_CACHE_BYTES)
            .expect_err("unsealed mid-turn victory from_completed_session")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
}

/// Verifies `ReplaySession::from_completed_session` initializes at Turn 0 with cursor-relative
/// `victor()`, cross-side dispatches/memories, pre-terminal `ReplayObserverSession` ground truth,
/// and distinct Allies vs Axis `fow_view` projections (`G-6`, `INV-2`, `RSK-134`).
#[test]
fn replay_session_metadata_cross_side_accessors_and_pre_terminal_observer() {
    let scenario =
        StaticScenario::from_bundle(mid_turn_victory_bundle()).expect("mid-turn victory scenario");
    let mut session = MatchSession::new(scenario, "replay-victory-01", 781).expect("new session");
    let turn0_hash = session.state_hash();

    let uk_intel = make_memory_envelope("allies", "uk", 1, MemoryBankKind::Intel, r#"{"uk":1}"#);
    let germany_intel =
        make_memory_envelope("axis", "germany", 1, MemoryBankKind::Intel, r#"{"de":2}"#);
    session
        .set_memory_envelope(&allies_side(), uk_intel.clone())
        .expect("uk memory");
    session
        .set_memory_envelope(&axis_side(), germany_intel.clone())
        .expect("germany memory");
    session
        .record_staff_dispatch(make_dispatch(
            1,
            1,
            1,
            "allies",
            "uk",
            "uk_high_command",
            "stage_strategic",
            "Allies decisive directive",
        ))
        .expect("uk dispatch");

    let _ = session
        .apply_action(&mid_turn_victory_action())
        .expect("mid-turn victory");
    let _ = session
        .seal_terminal_turn("seal-replay-win")
        .expect("seal terminal victory");
    let turn1_hash = session.state_hash();

    let mut replay = ReplaySession::from_completed_session(&session, DEFAULT_REPLAY_CACHE_BYTES)
        .expect("sealed victorious session opens ReplaySession");

    assert_eq!(replay.match_id(), "replay-victory-01");
    assert_eq!(replay.match_seed(), 781_u64);
    assert_eq!(replay.latest_turn_seq(), 1);
    assert_eq!(replay.current_turn_seq(), 0);
    assert_eq!(replay.turn(), 1);
    assert_eq!(replay.active_side(), PlayableSide::Allies);
    assert_eq!(replay.active_power(), &slug("uk"));
    assert_eq!(replay.victor(), None);
    assert_eq!(replay.state_hash(), turn0_hash);
    assert!(!replay.role_topology().major_powers.is_empty());

    let initial_stats = replay.cache_stats();
    assert_eq!(initial_stats.hits, 0);
    assert_eq!(initial_stats.misses, 0);
    assert_eq!(initial_stats.entries, 2);
    assert!(initial_stats.cached_bytes > 0);
    assert_eq!(initial_stats.max_cache_bytes, DEFAULT_REPLAY_CACHE_BYTES);

    assert_eq!(replay.staff_dispatches().len(), 1);
    assert_eq!(replay.staff_dispatches_for_side(&allies_side()).len(), 1);
    assert!(replay.staff_dispatches_for_side(&axis_side()).is_empty());
    assert_eq!(
        replay.memory_envelopes(),
        &[germany_intel.clone(), uk_intel.clone()]
    );
    assert_eq!(
        replay.memory_envelope(&slug("uk"), MemoryBankKind::Intel),
        Some(&uk_intel)
    );
    assert_eq!(
        replay.memory_envelope(&slug("germany"), MemoryBankKind::Intel),
        Some(&germany_intel)
    );

    let pre_terminal_observer = replay
        .observer_view()
        .expect("pre-terminal observer_view must succeed in ReplaySession");
    assert_eq!(pre_terminal_observer.victor, None);
    assert!(
        pre_terminal_observer
            .ground_units
            .contains_key("uk_infantry_1")
    );
    assert!(
        pre_terminal_observer
            .ground_units
            .contains_key("germany_infantry_1")
    );
    assert!(replay.observer_render_slice(sandbox_viewport()).is_ok());

    let allies_view = replay.fow_view(&allies_side()).expect("allies replay fow");
    let axis_view = replay.fow_view(&axis_side()).expect("axis replay fow");
    assert_eq!(allies_view.viewing_side, allies_side());
    assert_eq!(axis_view.viewing_side, axis_side());
    assert!(
        allies_view
            .friendly_ground_units
            .contains_key("uk_infantry_1")
    );
    assert!(
        axis_view
            .friendly_ground_units
            .contains_key("germany_infantry_1")
    );
    assert!(
        replay
            .render_slice(&allies_side(), sandbox_viewport())
            .is_ok()
    );

    replay.step_forward().expect("step to turn 1");
    assert_eq!(replay.current_turn_seq(), 1);
    assert_eq!(replay.victor(), Some(PlayableSide::Allies));
    assert_eq!(replay.state_hash(), turn1_hash);

    replay.step_backward().expect("step back to turn 0");
    assert_eq!(replay.current_turn_seq(), 0);
    assert_eq!(replay.victor(), None);
    assert_eq!(replay.state_hash(), turn0_hash);
}

/// Verifies `ReplaySession::from_save_bytes` exposes retained cross-side dispatches and memory
/// envelopes and distinct Allies vs Axis `fow_view` projections (`G-6`, `INV-2`).
#[test]
fn replay_session_from_save_bytes_exposes_retained_dispatches_memories_and_distinct_fow() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut live_session =
        MatchSession::new(scenario.clone(), "replay-from-save-data", 785).expect("live session");

    let uk_intel = make_memory_envelope("allies", "uk", 1, MemoryBankKind::Intel, r#"{"uk":10}"#);
    let germany_intel =
        make_memory_envelope("axis", "germany", 1, MemoryBankKind::Intel, r#"{"de":20}"#);
    live_session
        .set_memory_envelope(&allies_side(), uk_intel.clone())
        .expect("store uk memory");
    live_session
        .set_memory_envelope(&axis_side(), germany_intel.clone())
        .expect("store germany memory");

    let _ = live_session.end_turn("t1-uk").expect("end turn 1 uk");
    let _ = live_session.end_turn("t2-usa").expect("end turn 2 usa");
    let _ = live_session.end_turn("t3-de").expect("end turn 3 germany");
    live_session
        .record_staff_dispatch(make_dispatch(
            1,
            1,
            1,
            "allies",
            "uk",
            "uk_high_command",
            "stage_strategic",
            "UK saved dispatch",
        ))
        .expect("uk dispatch");
    live_session
        .record_staff_dispatch(make_dispatch(
            2,
            3,
            1,
            "axis",
            "germany",
            "germany_high_command",
            "stage_strategic",
            "Germany saved dispatch",
        ))
        .expect("germany dispatch");

    let save_bytes = live_session.to_save_bytes().expect("encode save");
    let replay = ReplaySession::from_save_bytes(scenario, &save_bytes, DEFAULT_REPLAY_CACHE_BYTES)
        .expect("open ReplaySession from save");

    assert_eq!(replay.staff_dispatches().len(), 2);
    assert_eq!(replay.staff_dispatches_for_side(&allies_side()).len(), 1);
    assert_eq!(replay.staff_dispatches_for_side(&axis_side()).len(), 1);
    assert_eq!(
        replay.memory_envelopes(),
        &[germany_intel.clone(), uk_intel.clone()]
    );
    assert_eq!(
        replay.memory_envelope(&slug("uk"), MemoryBankKind::Intel),
        Some(&uk_intel)
    );
    assert_eq!(
        replay.memory_envelope(&slug("germany"), MemoryBankKind::Intel),
        Some(&germany_intel)
    );

    let allies_view = replay.fow_view(&allies_side()).expect("allies fow");
    let axis_view = replay.fow_view(&axis_side()).expect("axis fow");
    assert_eq!(allies_view.viewing_side, allies_side());
    assert_eq!(axis_view.viewing_side, axis_side());
    assert!(
        allies_view
            .friendly_ground_units
            .contains_key("uk_infantry_1")
    );
    assert!(
        !allies_view
            .friendly_ground_units
            .contains_key("germany_infantry_1")
    );
    assert!(
        axis_view
            .friendly_ground_units
            .contains_key("germany_infantry_1")
    );
    assert!(
        !axis_view
            .friendly_ground_units
            .contains_key("uk_infantry_1")
    );
}

/// Verifies `ReplaySession::from_save_bytes` deduplicates Turn-0 endpoints (`entries == 1`, single
/// `cached_bytes` charge, both steps `ReplayTurnOutOfRange`) and rejects corrupt or
/// scenario-mismatched saves (`G-6`, `INV-4`).
#[test]
fn replay_session_from_save_bytes_handles_turn_zero_deduplication_and_corrupt_saves() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let other_scenario =
        StaticScenario::from_bundle(alternate_sandbox_bundle()).expect("alternate scenario");
    let (_, turn_zero_body, turn_zero_save) =
        build_synthetic_turn_zero_save(&scenario, "replay-t0", 786);
    let turn0_bytes =
        measure_dynamic_state_json_bytes(&turn_zero_body["checkpoints"][0]["dynamic_state"]);

    let mut turn_zero_replay = ReplaySession::from_save_bytes(
        scenario.clone(),
        &turn_zero_save,
        DEFAULT_REPLAY_CACHE_BYTES,
    )
    .expect("Turn-0 save opens ReplaySession");
    assert_eq!(turn_zero_replay.latest_turn_seq(), 0);
    assert_eq!(turn_zero_replay.current_turn_seq(), 0);
    assert_eq!(turn_zero_replay.cache_stats().entries, 1);
    assert_eq!(turn_zero_replay.cache_stats().cached_bytes, turn0_bytes);
    assert_eq!(
        turn_zero_replay
            .step_forward()
            .expect_err("step_forward at Turn 0")
            .code,
        MatchProtocolErrorCode::ReplayTurnOutOfRange
    );
    assert_eq!(
        turn_zero_replay
            .step_backward()
            .expect_err("step_backward at Turn 0")
            .code,
        MatchProtocolErrorCode::ReplayTurnOutOfRange
    );

    assert_eq!(
        ReplaySession::from_save_bytes(other_scenario, &turn_zero_save, DEFAULT_REPLAY_CACHE_BYTES)
            .expect_err("wrong scenario must fail")
            .code,
        MatchProtocolErrorCode::ScenarioMismatch
    );
    let mut tampered_save = turn_zero_save;
    let last_index = tampered_save.len() - 1;
    tampered_save[last_index] ^= 0xFF;
    assert_eq!(
        ReplaySession::from_save_bytes(scenario, &tampered_save, DEFAULT_REPLAY_CACHE_BYTES)
            .expect_err("corrupt body_sha256 must fail")
            .code,
        MatchProtocolErrorCode::HashChainCorrupted
    );
}

/// Verifies constrained-budget non-evicting endpoint-first baseline seeding (`0`, `latest`, then
/// descending interior checkpoints) and exact reverse-priority initial recency (`latest > 0 >
/// descending`) without vacuous base-key overwriting (`G-6`, `INV-1`, `RSK-083`).
#[test]
fn replay_session_seeding_enforces_endpoint_first_admission_and_reverse_priority_recency() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let turns = [
        ("t1", vec![ProtocolReplayStep::EndTurn {}]),
        ("t2", vec![ProtocolReplayStep::EndTurn {}]),
        ("t3", vec![ProtocolReplayStep::EndTurn {}]),
        ("t4", vec![ProtocolReplayStep::EndTurn {}]),
    ];
    let (mut header_json, mut body_json, full_save) =
        build_synthetic_multi_turn_save(&scenario, "replay-seeding", 782, &turns);

    let turn0_bytes =
        measure_dynamic_state_json_bytes(&body_json["checkpoints"][0]["dynamic_state"]);
    let turn1_bytes =
        measure_dynamic_state_json_bytes(&body_json["checkpoints"][1]["dynamic_state"]);
    let turn2_bytes =
        measure_dynamic_state_json_bytes(&body_json["checkpoints"][2]["dynamic_state"]);
    let turn3_bytes =
        measure_dynamic_state_json_bytes(&body_json["checkpoints"][3]["dynamic_state"]);
    let turn4_bytes =
        measure_dynamic_state_json_bytes(&body_json["checkpoints"][4]["dynamic_state"]);

    // 1. 5-checkpoint save [0, 1, 2, 3, 4] with exact 2-snapshot budget -> admits 0 and 4 only.
    let budget_two = turn0_bytes + turn4_bytes;
    assert!(budget_two < turn0_bytes + turn1_bytes + turn4_bytes);
    let mut replay_two = ReplaySession::from_save_bytes(scenario.clone(), &full_save, budget_two)
        .expect("2-snapshot budget");
    assert_eq!(replay_two.cache_stats().entries, 2);
    assert_eq!(replay_two.cache_stats().cached_bytes, budget_two);
    replay_two.jump_to_turn(4).expect("latest 4 must hit");
    assert_eq!(replay_two.cache_stats().hits, 1);
    assert_eq!(replay_two.cache_stats().misses, 0);
    replay_two.jump_to_turn(1).expect("interior 1 must miss");
    assert_eq!(replay_two.cache_stats().misses, 1);

    // 2. 5-checkpoint save [0, 1, 2, 3, 4] with exact 3-snapshot budget -> admits 0, 4, and 3.
    let budget_three_descending = turn0_bytes + turn4_bytes + turn3_bytes;
    assert!(budget_three_descending < turn0_bytes + turn1_bytes + turn3_bytes + turn4_bytes);
    let mut replay_three =
        ReplaySession::from_save_bytes(scenario.clone(), &full_save, budget_three_descending)
            .expect("3-snapshot descending budget");
    assert_eq!(replay_three.cache_stats().entries, 3);
    replay_three
        .jump_to_turn(3)
        .expect("highest interior 3 must hit");
    assert_eq!(replay_three.cache_stats().hits, 1);
    assert_eq!(replay_three.cache_stats().misses, 0);
    replay_three
        .jump_to_turn(1)
        .expect("lower interior 1 must miss");
    assert_eq!(replay_three.cache_stats().misses, 1);

    // 3. Reverse-priority initial recency (4 > 0 > 2) on sparse save [0, 2, 4] with exact budget.
    let checkpoint_0 = body_json["checkpoints"][0].clone();
    let checkpoint_2 = body_json["checkpoints"][2].clone();
    let checkpoint_4 = body_json["checkpoints"][4].clone();
    body_json["checkpoints"] = json!([checkpoint_0, checkpoint_2, checkpoint_4]);
    header_json["retained_checkpoint_count"] = json!(3);
    let sparse_save = repack_save_container(&mut header_json, &body_json, true);

    let exact_three_budget = (turn0_bytes + turn2_bytes + turn4_bytes)
        .max(turn0_bytes + turn1_bytes + turn4_bytes)
        .max(turn2_bytes + turn3_bytes + turn4_bytes);
    assert!(exact_three_budget < turn0_bytes + turn1_bytes + turn2_bytes + turn4_bytes);
    assert!(exact_three_budget < turn0_bytes + turn2_bytes + turn3_bytes + turn4_bytes);

    // Probe A (proves 4 > 2): jump_to_turn(1) touches base key 0 (making 0 > 4 > 2) -> evicts 2.
    let mut recency_probe_a =
        ReplaySession::from_save_bytes(scenario.clone(), &sparse_save, exact_three_budget)
            .expect("probe A");
    let seeded_stats = recency_probe_a.cache_stats();
    recency_probe_a.jump_to_turn(0).expect("no-op jump to 0");
    assert_eq!(recency_probe_a.cache_stats(), seeded_stats);
    recency_probe_a
        .jump_to_turn(1)
        .expect("jump 0 -> 1 touches 0 and evicts 2");
    recency_probe_a
        .jump_to_turn(4)
        .expect("4 must survive and hit");
    assert_eq!(recency_probe_a.cache_stats().hits, 1);
    assert_eq!(recency_probe_a.cache_stats().misses, 1);
    recency_probe_a
        .jump_to_turn(2)
        .expect("evicted 2 must now miss");
    assert_eq!(recency_probe_a.cache_stats().hits, 1);
    assert_eq!(recency_probe_a.cache_stats().misses, 2);

    // Probe B (proves 4 > 0): jump_to_turn(3) touches base key 2 (making 2 > 4 > 0) -> evicts 0.
    let mut recency_probe_b =
        ReplaySession::from_save_bytes(scenario, &sparse_save, exact_three_budget)
            .expect("probe B");
    recency_probe_b
        .jump_to_turn(3)
        .expect("jump 0 -> 3 touches 2 and evicts 0");
    recency_probe_b
        .jump_to_turn(4)
        .expect("4 must survive and hit");
    assert_eq!(recency_probe_b.cache_stats().hits, 1);
    assert_eq!(recency_probe_b.cache_stats().misses, 1);
    recency_probe_b
        .jump_to_turn(0)
        .expect("evicted 0 must miss and regenerate");
    assert_eq!(recency_probe_b.cache_stats().hits, 1);
    assert_eq!(recency_probe_b.cache_stats().misses, 2);
}

/// Verifies constrained baseline seeding skips a descending interior checkpoint that exceeds
/// remaining budget and continues scanning to admit a smaller earlier checkpoint (`G-6`, `§2.2.6`).
#[test]
fn replay_session_seeding_skips_oversized_descending_checkpoint_and_continues() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let turns = [
        ("t1-uk", vec![ProtocolReplayStep::EndTurn {}]),
        ("t2-usa", vec![ProtocolReplayStep::EndTurn {}]),
        (
            "t3-germany-assemble",
            vec![
                ProtocolReplayStep::ApplyAction {
                    action: TurnAction::NavalAir {
                        action: NavalAirAction::AssembleTaskForce {
                            port_hex: HexCoord::new(7, 5),
                            ship_ids: vec![slug("germany_transport_1")],
                            sea_hex: HexCoord::new(6, 5),
                            command_node_id: slug("germany_theater_west"),
                            owner_nation: major_nation("germany"),
                        },
                    },
                },
                ProtocolReplayStep::EndTurn {},
            ],
        ),
        ("t4-uk", vec![ProtocolReplayStep::EndTurn {}]),
    ];
    let (_, body_json, save_bytes) =
        build_synthetic_multi_turn_save(&scenario, "replay-skip-continue", 787, &turns);

    let turn0_bytes =
        measure_dynamic_state_json_bytes(&body_json["checkpoints"][0]["dynamic_state"]);
    let turn2_bytes =
        measure_dynamic_state_json_bytes(&body_json["checkpoints"][2]["dynamic_state"]);
    let turn3_bytes =
        measure_dynamic_state_json_bytes(&body_json["checkpoints"][3]["dynamic_state"]);
    let turn4_bytes =
        measure_dynamic_state_json_bytes(&body_json["checkpoints"][4]["dynamic_state"]);
    assert!(
        turn3_bytes > turn2_bytes,
        "Turn 3 with newly assembled TaskForce must serialize strictly larger than Turn 2"
    );

    // Budget fits 0 + 4 + 2 exactly, so descending scan skips larger 3 and admits smaller 2.
    let skip_continue_budget = turn0_bytes + turn4_bytes + turn2_bytes;
    assert!(skip_continue_budget < turn0_bytes + turn4_bytes + turn3_bytes);

    let mut replay = ReplaySession::from_save_bytes(scenario, &save_bytes, skip_continue_budget)
        .expect("open skip-and-continue replay");
    assert_eq!(replay.cache_stats().entries, 3);
    assert_eq!(replay.cache_stats().cached_bytes, skip_continue_budget);

    replay
        .jump_to_turn(2)
        .expect("smaller Turn 2 must have been admitted after skipping Turn 3");
    assert_eq!(replay.cache_stats().hits, 1);
    assert_eq!(replay.cache_stats().misses, 0);

    replay.jump_to_turn(3).expect("skipped Turn 3 must miss");
    assert_eq!(replay.cache_stats().hits, 1);
    assert_eq!(replay.cache_stats().misses, 1);
}

/// Verifies target-only cache admission (never caching intermediate replayed turns) and zero-byte
/// budget Turn-0 regeneration without eviction livelock (`G-6`, `RSK-083`).
#[test]
fn replay_session_caches_target_only_and_regenerates_turn_zero_at_zero_budget() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let turns = [
        ("t1", vec![ProtocolReplayStep::EndTurn {}]),
        ("t2", vec![ProtocolReplayStep::EndTurn {}]),
        ("t3", vec![ProtocolReplayStep::EndTurn {}]),
        ("t4", vec![ProtocolReplayStep::EndTurn {}]),
    ];
    let (mut header_json, mut body_json, full_save) =
        build_synthetic_multi_turn_save(&scenario, "replay-target-only", 788, &turns);

    let only_checkpoint_0 = body_json["checkpoints"][0].clone();
    let only_checkpoint_4 = body_json["checkpoints"][4].clone();
    body_json["checkpoints"] = json!([only_checkpoint_0, only_checkpoint_4]);
    header_json["retained_checkpoint_count"] = json!(2);
    let endpoints_only_save = repack_save_container(&mut header_json, &body_json, true);

    let mut target_only = ReplaySession::from_save_bytes(
        scenario.clone(),
        &endpoints_only_save,
        DEFAULT_REPLAY_CACHE_BYTES,
    )
    .expect("endpoints-only replay");
    assert_eq!(target_only.cache_stats().entries, 2);
    target_only.jump_to_turn(3).expect("replay 0 -> 3");
    assert_eq!(target_only.cache_stats().entries, 3);
    target_only.jump_to_turn(1).expect("jump to uncached 1");
    assert_eq!(target_only.cache_stats().hits, 0);
    assert_eq!(target_only.cache_stats().misses, 2);

    let mut zero_cache =
        ReplaySession::from_save_bytes(scenario, &full_save, 0).expect("0-byte budget");
    assert_eq!(zero_cache.cache_stats().entries, 0);
    assert_eq!(zero_cache.cache_stats().cached_bytes, 0);
    zero_cache.jump_to_turn(3).expect("jump 0 -> 3");
    zero_cache.jump_to_turn(1).expect("jump 3 -> 1");
    zero_cache.jump_to_turn(0).expect("jump 1 -> 0");
    assert_eq!(zero_cache.cache_stats().entries, 0);
    assert_eq!(zero_cache.cache_stats().cached_bytes, 0);
    assert_eq!(zero_cache.cache_stats().hits, 0);
    assert_eq!(zero_cache.cache_stats().misses, 3);
}

/// Verifies a single target snapshot exceeding `max_cache_bytes` passes through without evicting
/// existing cached entries (`G-6`, `§2.2.6`).
#[test]
fn replay_session_skips_oversized_target_without_evicting_existing_cache() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (_, grow_body, grow_save) = build_synthetic_multi_turn_save(
        &scenario,
        "replay-passthrough",
        783,
        &[(
            "t1-assemble",
            vec![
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
        )],
    );
    let turn0_bytes =
        measure_dynamic_state_json_bytes(&grow_body["checkpoints"][0]["dynamic_state"]);
    let turn1_bytes =
        measure_dynamic_state_json_bytes(&grow_body["checkpoints"][1]["dynamic_state"]);
    assert!(turn1_bytes > turn0_bytes);

    let mut passthrough_replay = ReplaySession::from_save_bytes(scenario, &grow_save, turn0_bytes)
        .expect("open with budget exactly equal to Turn 0");
    assert_eq!(passthrough_replay.cache_stats().entries, 1);
    assert_eq!(passthrough_replay.cache_stats().cached_bytes, turn0_bytes);

    passthrough_replay
        .jump_to_turn(1)
        .expect("oversized Turn 1 must pass through without evicting Turn 0");
    assert_eq!(passthrough_replay.cache_stats().entries, 1);
    assert_eq!(passthrough_replay.cache_stats().cached_bytes, turn0_bytes);
    assert_eq!(passthrough_replay.cache_stats().misses, 1);

    passthrough_replay
        .jump_to_turn(0)
        .expect("Turn 0 must still be cached");
    assert_eq!(passthrough_replay.cache_stats().hits, 1);
    assert_eq!(passthrough_replay.cache_stats().misses, 1);
}

/// Verifies out-of-range `step_backward`, `step_forward`, and `jump_to_turn` return
/// `ReplayTurnOutOfRange` with zero mutation to cursor or `cache_stats()` (`G-6`, `INV-4`).
#[test]
fn replay_session_out_of_range_stepping_preserves_cursor_and_stats() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (_, _, base_save) = build_synthetic_multi_turn_save(
        &scenario,
        "replay-range",
        784,
        &[
            ("t1", vec![ProtocolReplayStep::EndTurn {}]),
            ("t2", vec![ProtocolReplayStep::EndTurn {}]),
            ("t3", vec![ProtocolReplayStep::EndTurn {}]),
        ],
    );

    let mut replay =
        ReplaySession::from_save_bytes(scenario, &base_save, DEFAULT_REPLAY_CACHE_BYTES)
            .expect("open replay");
    let stats_at_0 = replay.cache_stats();
    assert_eq!(
        replay.step_backward().expect_err("step_backward at 0").code,
        MatchProtocolErrorCode::ReplayTurnOutOfRange
    );
    assert_eq!(
        replay.jump_to_turn(4).expect_err("jump beyond latest").code,
        MatchProtocolErrorCode::ReplayTurnOutOfRange
    );
    assert_eq!(replay.current_turn_seq(), 0);
    assert_eq!(replay.cache_stats(), stats_at_0);

    replay.jump_to_turn(3).expect("jump to latest");
    let stats_at_3 = replay.cache_stats();
    assert_eq!(
        replay
            .step_forward()
            .expect_err("step_forward at latest")
            .code,
        MatchProtocolErrorCode::ReplayTurnOutOfRange
    );
    assert_eq!(replay.current_turn_seq(), 3);
    assert_eq!(replay.cache_stats(), stats_at_3);
}

/// Verifies failing-replay `jump_to_turn` leaves `current_turn_seq`, `cache_stats()`, and the
/// owned observer snapshot unchanged across `StateHashMismatch`, pre-turn `InvalidBoundary`, and
/// replay step `EngineError` (`G-6`, `INV-4`).
#[test]
fn replay_session_failing_replay_jump_preserves_cursor_stats_and_observer_atomically() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let (base_header, base_body, _) = build_synthetic_multi_turn_save(
        &scenario,
        "replay-atomicity",
        784,
        &[
            ("t1", vec![ProtocolReplayStep::EndTurn {}]),
            ("t2", vec![ProtocolReplayStep::EndTurn {}]),
            ("t3", vec![ProtocolReplayStep::EndTurn {}]),
        ],
    );

    let make_corrupt_turn2_save = |mutate_turn2: fn(&mut serde_json::Value)| -> Vec<u8> {
        let mut header = base_header.clone();
        let mut body = base_body.clone();
        let checkpoint_0 = body["checkpoints"][0].clone();
        let checkpoint_3 = body["checkpoints"][3].clone();
        body["checkpoints"] = json!([checkpoint_0, checkpoint_3]);
        header["retained_checkpoint_count"] = json!(2);
        mutate_turn2(&mut body);
        recompute_save_chain_hashes(&mut header, &mut body);
        repack_save_container(&mut header, &body, true)
    };

    let failing_saves: [(&str, Vec<u8>, MatchProtocolErrorCode); 3] = [
        (
            "divergent_post_state_hash",
            make_corrupt_turn2_save(|body| {
                let forged_hash = "de".repeat(32);
                body["turn_records"][1]["post_state_hash"] = json!(forged_hash);
                body["turn_records"][2]["prev_state_hash"] = json!(forged_hash);
            }),
            MatchProtocolErrorCode::StateHashMismatch,
        ),
        (
            "mismatched_pre_turn_active_power",
            make_corrupt_turn2_save(|body| {
                body["turn_records"][1]["active_power"] = json!("uk");
            }),
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "unplayable_action_step_in_turn_2",
            make_corrupt_turn2_save(|body| {
                body["turn_records"][1]["steps"] = serde_json::to_value(vec![
                    ProtocolReplayStep::ApplyAction {
                        action: TurnAction::Ground {
                            action: GroundAction::MoveUnit {
                                unit_id: slug("uk_infantry_1"),
                                path: vec![HexCoord::new(11, 5)],
                            },
                        },
                    },
                    ProtocolReplayStep::EndTurn {},
                ])
                .expect("encode bad steps");
            }),
            MatchProtocolErrorCode::EngineError,
        ),
    ];

    for (case_label, corrupt_save, expected_code) in failing_saves {
        let mut replay = ReplaySession::from_save_bytes(
            scenario.clone(),
            &corrupt_save,
            DEFAULT_REPLAY_CACHE_BYTES,
        )
        .expect("Step 11 must load save without O(T) replay");
        replay.jump_to_turn(1).expect("Turn 1 must replay cleanly");

        let cursor_before = replay.current_turn_seq();
        let stats_before = replay.cache_stats();
        let hash_before = replay.state_hash();
        let observer_before = replay.observer_view().expect("observer before failed jump");

        let error = replay
            .jump_to_turn(2)
            .expect_err("corrupt Turn 2 replay must fail");
        assert_eq!(error.code, expected_code, "{case_label}");
        assert_eq!(replay.current_turn_seq(), cursor_before, "{case_label}");
        assert_eq!(replay.cache_stats(), stats_before, "{case_label}");
        assert_eq!(replay.state_hash(), hash_before, "{case_label}");
        assert_eq!(
            replay.observer_view().expect("observer after failed jump"),
            observer_before,
            "{case_label}"
        );
    }
}
