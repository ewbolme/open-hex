//! Contract tests for strictly read-only [`ReplaySession`]: constructors (`from_save_bytes`,
//! sealed-victory-gated `from_completed_session`), constrained-budget non-evicting endpoint-first
//! baseline seeding, unified `max_cache_bytes` LRU eviction (monotonic recency, target-only
//! admission, Turn-0 regeneration without livelock, oversized pass-through, no-op jumps),
//! failing-replay zero-mutation atomicity, `ReplayTurnOutOfRange` stepping, cross-side dispatch
//! and memory inspection, and pre-terminal `ReplayObserverSession` projections (`G-6`, `INV-1`,
//! `INV-2`, `INV-4`, `RSK-083`, `RSK-134`).

mod common;

use common::{
    allies_side, axis_side, build_genuinely_poisoned_session, build_synthetic_multi_turn_save,
    compute_expected_turn_chain_hash, major_nation, make_dispatch, make_memory_envelope,
    measure_dynamic_state_json_bytes, mid_turn_victory_action, mid_turn_victory_bundle,
    repack_save_container, sandbox_bundle, sandbox_viewport, slug,
};
use match_protocol::{
    DEFAULT_REPLAY_CACHE_BYTES, MatchProtocolErrorCode, MatchSession, ProtocolReplayStep,
    ReplaySession,
};
use serde_json::json;
use sim_core::{
    DigestHex, GroundAction, HexCoord, MemoryBankKind, NavalAirAction, PlayableSide,
    StaticScenario, TurnAction, WorldStateHash,
};

/// Verifies `ReplaySession::from_save_bytes` and `from_completed_session` enforce sealed-victory
/// and poison gates, initialize at `current_turn_seq == 0` with `hits == 0` / `misses == 0`,
/// expose match-level and cursor-relative metadata (including `victor()` reflecting the cursor),
/// expose cross-side dispatches and memories, and allow pre-terminal `observer_view` projections
/// (`G-6`, `INV-2`, `RSK-134`).
#[test]
fn replay_session_constructors_metadata_cross_side_accessors_and_pre_terminal_observer() {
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
    let mut session =
        MatchSession::new(scenario.clone(), "replay-victory-01", 781).expect("new session");
    let turn0_hash = session.state_hash();

    // Non-terminal live session cannot open ReplaySession::from_completed_session.
    assert_eq!(
        ReplaySession::from_completed_session(&session, DEFAULT_REPLAY_CACHE_BYTES)
            .expect_err("non-terminal from_completed_session")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    // Record cross-side memories and Allies dispatch, then seal Turn 1 victory.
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
    assert_eq!(
        ReplaySession::from_completed_session(&session, DEFAULT_REPLAY_CACHE_BYTES)
            .expect_err("unsealed mid-turn victory from_completed_session")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    let _ = session
        .seal_terminal_turn("seal-replay-win")
        .expect("seal terminal victory");
    let turn1_hash = session.state_hash();

    let mut replay = ReplaySession::from_completed_session(&session, DEFAULT_REPLAY_CACHE_BYTES)
        .expect("sealed victorious session opens ReplaySession");

    // Match-level and initial cursor-relative metadata at turn_seq == 0.
    assert_eq!(replay.match_id(), "replay-victory-01");
    assert_eq!(replay.match_seed(), 781_u64);
    assert_eq!(replay.latest_turn_seq(), 1);
    assert_eq!(replay.current_turn_seq(), 0);
    assert_eq!(replay.turn(), 1);
    assert_eq!(replay.active_side(), PlayableSide::Allies);
    assert_eq!(replay.active_power(), &slug("uk"));
    assert_eq!(
        replay.victor(),
        None,
        "cursor-relative victor() must be None at pre-terminal Turn 0 even for a finished match"
    );
    assert_eq!(replay.state_hash(), turn0_hash);
    assert!(!replay.role_topology().major_powers.is_empty());

    let initial_stats = replay.cache_stats();
    assert_eq!(initial_stats.hits, 0);
    assert_eq!(initial_stats.misses, 0);
    assert_eq!(initial_stats.entries, 2);
    assert!(initial_stats.cached_bytes > 0);
    assert_eq!(initial_stats.max_cache_bytes, DEFAULT_REPLAY_CACHE_BYTES);

    // Cross-side dispatches & memories accessible even at Turn 0.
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

    // Pre-terminal ReplayObserverSession projection succeeds at Turn 0 (victor == None) and
    // exposes unmasked units from both sides alongside faction-scoped views.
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
    assert!(replay.fow_view(&allies_side()).is_ok());
    assert!(replay.fow_view(&axis_side()).is_ok());
    assert!(
        replay
            .render_slice(&allies_side(), sandbox_viewport())
            .is_ok()
    );

    // Stepping forward updates cursor-relative victor() to Some(Allies); stepping back resets None.
    replay.step_forward().expect("step to turn 1");
    assert_eq!(replay.current_turn_seq(), 1);
    assert_eq!(replay.victor(), Some(PlayableSide::Allies));
    assert_eq!(replay.state_hash(), turn1_hash);

    replay.step_backward().expect("step back to turn 0");
    assert_eq!(replay.current_turn_seq(), 0);
    assert_eq!(replay.victor(), None);
    assert_eq!(replay.state_hash(), turn0_hash);
}

/// Verifies constrained-budget non-evicting endpoint-first baseline seeding (`0`, `latest`,
/// descending; `latest > 0 > descending` initial recency; zero endpoint self-eviction), target-only
/// admission, base-key recency touch, Turn-0 regeneration without livelock, single-entry-exceeds-cap
/// pass-through, and no-op `jump_to_turn(current_turn_seq)` (`G-6`, `INV-1`, `RSK-083`).
#[test]
fn replay_session_enforces_endpoint_first_seeding_target_only_lru_and_oversized_passthrough() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let turns = [
        ("t1", vec![ProtocolReplayStep::EndTurn {}]),
        ("t2", vec![ProtocolReplayStep::EndTurn {}]),
        ("t3", vec![ProtocolReplayStep::EndTurn {}]),
        ("t4", vec![ProtocolReplayStep::EndTurn {}]),
    ];
    let (mut header_json, mut body_json, full_save) =
        build_synthetic_multi_turn_save(&scenario, "replay-lru", 782, &turns);

    // Measure exact single-snapshot byte size via typed canonical WorldDynamicState JSON.
    let single_snapshot_bytes =
        measure_dynamic_state_json_bytes(&body_json["checkpoints"][0]["dynamic_state"]);

    // 1. Keep checkpoints [0, 2, 4] so Turn 1 and Turn 3 require replay, and cap budget at
    // 3 snapshots (+ small headroom): seeding must admit 0, 4, 2 with initial recency 4 > 0 > 2.
    let cp0 = body_json["checkpoints"][0].clone();
    let cp2 = body_json["checkpoints"][2].clone();
    let cp4 = body_json["checkpoints"][4].clone();
    body_json["checkpoints"] = json!([cp0, cp2, cp4]);
    header_json["retained_checkpoint_count"] = json!(3);
    let sparse_save = repack_save_container(&mut header_json, &body_json, true);

    let budget_three = single_snapshot_bytes * 3 + 512;
    let mut lru_replay =
        ReplaySession::from_save_bytes(scenario.clone(), &sparse_save, budget_three)
            .expect("open sparse replay with 3-snapshot budget");
    let seeded_stats = lru_replay.cache_stats();
    assert_eq!(seeded_stats.entries, 3);
    assert_eq!(seeded_stats.hits, 0);
    assert_eq!(seeded_stats.misses, 0);
    assert!(seeded_stats.cached_bytes <= budget_three);

    // No-op jump to current_turn_seq (0) leaves stats and recency untouched.
    lru_replay.jump_to_turn(0).expect("no-op jump to 0");
    assert_eq!(lru_replay.cache_stats(), seeded_stats);

    // Jump to 3 (miss): uses cached base key 2 (touching 2 -> recency becomes 2 > 4 > 0), then
    // inserts target 3 and evicts LRU entry 0 (proving initial recency had 4 > 0!).
    lru_replay.jump_to_turn(3).expect("jump to 3 via base 2");
    assert_eq!(lru_replay.cache_stats().entries, 3);
    assert_eq!(lru_replay.cache_stats().hits, 0);
    assert_eq!(lru_replay.cache_stats().misses, 1);

    // Jump to 4 MUST be a cache hit (4 survived while 0 was evicted).
    lru_replay.jump_to_turn(4).expect("jump to 4 must hit");
    assert_eq!(lru_replay.cache_stats().hits, 1);
    assert_eq!(lru_replay.cache_stats().misses, 1);

    // Jump to 0 MUST be a cache miss (0 was evicted and now regenerates from StaticScenario).
    lru_replay.jump_to_turn(0).expect("jump to 0 regenerates");
    assert_eq!(lru_replay.cache_stats().hits, 1);
    assert_eq!(lru_replay.cache_stats().misses, 2);

    // 2. Target-only admission: with checkpoints [0, 4] and generous budget, jumping 0 -> 3 must
    // cache ONLY 3 (never intermediate 1 or 2), so jumping 3 -> 1 must be a miss.
    let mut endpoints_only_header = header_json.clone();
    let mut endpoints_only_body = body_json.clone();
    let only_cp0 = endpoints_only_body["checkpoints"][0].clone();
    let only_cp4 = endpoints_only_body["checkpoints"][2].clone();
    endpoints_only_body["checkpoints"] = json!([only_cp0, only_cp4]);
    endpoints_only_header["retained_checkpoint_count"] = json!(2);
    let endpoints_only_save =
        repack_save_container(&mut endpoints_only_header, &endpoints_only_body, true);

    let mut target_only = ReplaySession::from_save_bytes(
        scenario.clone(),
        &endpoints_only_save,
        DEFAULT_REPLAY_CACHE_BYTES,
    )
    .expect("endpoints-only replay");
    assert_eq!(target_only.cache_stats().entries, 2);
    target_only.jump_to_turn(3).expect("replay 0 -> 3");
    assert_eq!(
        target_only.cache_stats().entries,
        3,
        "target-only admission must cache only target 3, never intermediates 1 or 2"
    );
    target_only.jump_to_turn(1).expect("jump to intermediate 1");
    assert_eq!(target_only.cache_stats().hits, 0);
    assert_eq!(target_only.cache_stats().misses, 2);

    // 3. Zero-byte budget (max_cache_bytes == 0): regenerates Turn 0 without livelock.
    let mut zero_cache =
        ReplaySession::from_save_bytes(scenario.clone(), &full_save, 0).expect("0-byte budget");
    assert_eq!(zero_cache.cache_stats().entries, 0);
    assert_eq!(zero_cache.cache_stats().cached_bytes, 0);
    zero_cache
        .jump_to_turn(3)
        .expect("jump 0 -> 3 with 0 cache");
    zero_cache
        .jump_to_turn(1)
        .expect("jump 3 -> 1 with 0 cache");
    zero_cache
        .jump_to_turn(0)
        .expect("jump 1 -> 0 with 0 cache");
    assert_eq!(zero_cache.cache_stats().entries, 0);
    assert_eq!(zero_cache.cache_stats().cached_bytes, 0);
    assert_eq!(zero_cache.cache_stats().hits, 0);
    assert_eq!(zero_cache.cache_stats().misses, 3);

    // 4. Single-entry-exceeds-cap pass-through: build a save where Turn 1 (after AssembleTaskForce)
    // is strictly larger in canonical JSON bytes than Turn 0; set budget == size(Turn 0), so
    // seeding admits Turn 0 and skips Turn 1, and jumping to Turn 1 skips caching Turn 1 WITHOUT
    // evicting Turn 0!
    let (grow_header, grow_body, grow_save) = build_synthetic_multi_turn_save(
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
    let _ = grow_header;
    let turn0_size =
        measure_dynamic_state_json_bytes(&grow_body["checkpoints"][0]["dynamic_state"]);
    let turn1_size =
        measure_dynamic_state_json_bytes(&grow_body["checkpoints"][1]["dynamic_state"]);
    assert!(
        turn1_size > turn0_size,
        "Turn 1 with assembled TaskForce must serialize larger than Turn 0"
    );

    let mut passthrough_replay = ReplaySession::from_save_bytes(scenario, &grow_save, turn0_size)
        .expect("open with budget exactly equal to Turn 0");
    assert_eq!(passthrough_replay.cache_stats().entries, 1);
    assert_eq!(passthrough_replay.cache_stats().cached_bytes, turn0_size);

    passthrough_replay
        .jump_to_turn(1)
        .expect("oversized Turn 1 must pass through without evicting Turn 0");
    assert_eq!(passthrough_replay.cache_stats().entries, 1);
    assert_eq!(passthrough_replay.cache_stats().cached_bytes, turn0_size);
    assert_eq!(passthrough_replay.cache_stats().misses, 1);

    passthrough_replay
        .jump_to_turn(0)
        .expect("Turn 0 must still be cached after oversized Turn 1 pass-through");
    assert_eq!(passthrough_replay.cache_stats().hits, 1);
    assert_eq!(passthrough_replay.cache_stats().misses, 1);
}

/// Verifies `ReplayTurnOutOfRange` boundaries and failing-replay `jump_to_turn` zero-mutation
/// atomicity across `StateHashMismatch`, pre-turn metadata `InvalidBoundary`, and replay step
/// `EngineError` (`G-6`, `INV-4`).
#[test]
fn replay_session_out_of_range_and_failing_replay_jumps_preserve_cursor_stats_and_observer() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let turns = [
        ("t1", vec![ProtocolReplayStep::EndTurn {}]),
        ("t2", vec![ProtocolReplayStep::EndTurn {}]),
        ("t3", vec![ProtocolReplayStep::EndTurn {}]),
    ];
    let (mut base_header, mut base_body, base_save) =
        build_synthetic_multi_turn_save(&scenario, "replay-atomicity", 784, &turns);

    // 1. Out-of-range boundaries leave cursor and cache_stats unchanged.
    let mut normal_replay =
        ReplaySession::from_save_bytes(scenario.clone(), &base_save, DEFAULT_REPLAY_CACHE_BYTES)
            .expect("open normal replay");
    let stats_at_0 = normal_replay.cache_stats();
    assert_eq!(
        normal_replay
            .step_backward()
            .expect_err("step_backward at 0")
            .code,
        MatchProtocolErrorCode::ReplayTurnOutOfRange
    );
    assert_eq!(
        normal_replay
            .jump_to_turn(4)
            .expect_err("jump beyond latest_turn_seq")
            .code,
        MatchProtocolErrorCode::ReplayTurnOutOfRange
    );
    assert_eq!(normal_replay.current_turn_seq(), 0);
    assert_eq!(normal_replay.cache_stats(), stats_at_0);

    normal_replay.jump_to_turn(3).expect("jump to latest");
    let stats_at_3 = normal_replay.cache_stats();
    assert_eq!(
        normal_replay
            .step_forward()
            .expect_err("step_forward at latest")
            .code,
        MatchProtocolErrorCode::ReplayTurnOutOfRange
    );
    assert_eq!(normal_replay.current_turn_seq(), 3);
    assert_eq!(normal_replay.cache_stats(), stats_at_3);

    // Helper to strip interior checkpoints [1, 2] so Turn 2 MUST be replayed lazily, then
    // recompute Turn 2 & Turn 3 chain hashes so Step 11 loads cleanly.
    let make_corrupt_turn2_save = |mutate_turn2: &dyn Fn(&mut serde_json::Value)| -> Vec<u8> {
        let mut header = base_header.clone();
        let mut body = base_body.clone();
        let cp0 = body["checkpoints"][0].clone();
        let cp3 = body["checkpoints"][3].clone();
        body["checkpoints"] = json!([cp0, cp3]);
        header["retained_checkpoint_count"] = json!(2);

        mutate_turn2(&mut body);

        let mut prev_chain = DigestHex::from_hex(
            body["turn_records"][0]["prev_chain_hash"]
                .as_str()
                .expect("genesis chain"),
        )
        .expect("hex");
        for index in 0..3 {
            let record = &mut body["turn_records"][index];
            record["prev_chain_hash"] = json!(prev_chain);
            let turn_seq = record["turn_seq"].as_u64().expect("turn_seq") as u32;
            let campaign_turn = record["campaign_turn"].as_u64().expect("campaign_turn") as u32;
            let active_side: PlayableSide =
                serde_json::from_value(record["active_side"].clone()).expect("active_side");
            let active_power = slug(record["active_power"].as_str().expect("active_power"));
            let idempotency_key = record["idempotency_key"]
                .as_str()
                .expect("idempotency_key")
                .to_owned();
            let prev_state =
                WorldStateHash::from_hex(record["prev_state_hash"].as_str().expect("prev_state"))
                    .expect("hex");
            let post_state =
                WorldStateHash::from_hex(record["post_state_hash"].as_str().expect("post_state"))
                    .expect("hex");
            let steps: Vec<ProtocolReplayStep> =
                serde_json::from_value(record["steps"].clone()).expect("steps");
            let next_chain = compute_expected_turn_chain_hash(
                prev_chain,
                turn_seq,
                campaign_turn,
                active_side,
                &active_power,
                &idempotency_key,
                prev_state,
                post_state,
                &steps,
            );
            record["chain_hash"] = json!(next_chain);
            prev_chain = next_chain;
        }
        header["latest_chain_hash"] = json!(prev_chain);
        repack_save_container(&mut header, &body, true)
    };

    // 2. Failing-replay cases on jump_to_turn(2): StateHashMismatch, InvalidBoundary, EngineError.
    let failing_saves: [(&str, Vec<u8>, MatchProtocolErrorCode); 3] = [
        (
            "divergent_post_state_hash",
            make_corrupt_turn2_save(&|body| {
                let forged_hash = "de".repeat(32);
                body["turn_records"][1]["post_state_hash"] = json!(forged_hash);
                body["turn_records"][2]["prev_state_hash"] = json!(forged_hash);
            }),
            MatchProtocolErrorCode::StateHashMismatch,
        ),
        (
            "mismatched_pre_turn_active_power",
            make_corrupt_turn2_save(&|body| {
                body["turn_records"][1]["active_power"] = json!("uk");
            }),
            MatchProtocolErrorCode::InvalidBoundary,
        ),
        (
            "unplayable_action_step_in_turn_2",
            make_corrupt_turn2_save(&|body| {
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

    // Silence unused-mut warning cleanly.
    let _ = (&mut base_header, &mut base_body);
}
