---
sdd_report_id: TAR-match_protocol
sdd_subsystem_id: match_protocol
review_dispatch: "rolling; peak 4/4; eligible 4; workload"
test_audit_verdict: CHANGES_REQUESTED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/match_protocol/src/unit_tests/fixtures.rs
  - crates/match_protocol/src/unit_tests/internal_contracts.rs
  - crates/match_protocol/src/unit_tests/mod.rs
  - crates/match_protocol/tests/checkpoint_retention_and_recovery.rs
  - crates/match_protocol/tests/cinv3_scanner.rs
  - crates/match_protocol/tests/common/mod.rs
  - crates/match_protocol/tests/memory_envelopes.rs
  - crates/match_protocol/tests/pbem_bundles_and_hash_chain.rs
  - crates/match_protocol/tests/protocol_steps_and_errors.rs
  - crates/match_protocol/tests/replay_session.rs
  - crates/match_protocol/tests/save_container_framing_and_header.rs
  - crates/match_protocol/tests/save_container_validation.rs
  - crates/match_protocol/tests/session_lifecycle_and_privacy.rs
  - crates/match_protocol/tests/staff_dispatches.rs
  - crates/match_protocol/tests/wasm_parity.rs
---

# Test Audit Report: `match_protocol` (Iteration 1)

## Audit Summary

* **Verdict**: `CHANGES_REQUESTED` (**5** `🔴 Blocker`, **20** `🟡 Major`, **8** `🟢 Nit`)
* **Design Contract**: `docs/openspec/specs/match_protocol/design.md` (pure-Rust deterministic cut; `Eval Scope: None`)
* **Repo Rules**: `AGENTS.md` + `DefaultRules` (applied to `sdd_egm_code_auditor_test_maintainability`; breaches capped at `🟡 Major`)
* **Pruned Tiers**:
  * `sdd_egm_code_auditor_eval_rigor`: 🟢 FAST_PASS: No eval files to audit
* **Dispatch & Compaction**:
  * `ReviewDispatch`: `rolling; peak 4/4; eligible 4; workload`
  * Active auditors: `sdd_egm_code_auditor_test_rigor`, `sdd_egm_code_auditor_test_maintainability`, `sdd_egm_code_auditor_test_fidelity`, `sdd_egm_code_auditor_practical_verification` — all 4 reported `compacted: false`.
  * `CleanFullAuditedFiles`: 15/15 target test files cleanly audited in `full` mode.
* **Cross-Lens Deduplication**:
  * `TEST-003` merges `test_rigor` (`🔴 Blocker`) and `test_fidelity` (`🔴 Blocker`) on `forged_genesis_frame` (`save_container_validation.rs:361-374`).
  * `TEST-004` merges `test_rigor` (`🔴 Blocker`) and `test_fidelity` (`🟢 Nit`) on the vacuous `"duplicate_key_shadowing"` fixture (`cinv3_scanner.rs:55-58`), keeping `test_rigor`'s untested `SaveBody` Step 7 and `SaveHeader` Step 4 scan gaps at `🔴 Blocker`.
  * All `sdd_egm_code_auditor_test_maintainability` findings are capped at `🟡 Major` or `🟢 Nit`.

## Finding Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🔴 Blocker | `test_rigor` | `tests/session_lifecycle_and_privacy.rs:94-141` | Eight public `RecordingSimulationEngine` methods remain completely untested and stubbed |
| TEST-002 | 🔴 Blocker | `test_rigor` | `tests/replay_session.rs:180-220`, `tests/wasm_parity.rs:235-272` | Constrained LRU seeding and initial-recency assertions are vacuous |
| TEST-003 | 🔴 Blocker | `test_rigor`, `test_fidelity` | `tests/save_container_validation.rs:361-374` | `forged_genesis_frame` omits chain recomputation and masks genesis anchor check |
| TEST-004 | 🔴 Blocker | `test_rigor`, `test_fidelity` | `tests/cinv3_scanner.rs:55-58`, `tests/save_container_validation.rs:31-147` | Vacuous duplicate-key test; Step 7 and Step 4 scans untested |
| TEST-005 | 🔴 Blocker | `test_fidelity` | `tests/cinv3_scanner.rs:181-191` | `depth_128` passing assertion exceeds `serde_json`'s 127-bracket default limit |
| TEST-006 | 🟡 Major | `test_rigor` | `tests/save_container_validation.rs:240-296,360-427,595-666` | Step 10 checkpoint checks untested; Step 9 and 11 cases masked |
| TEST-007 | 🟡 Major | `test_rigor` | `tests/pbem_bundles_and_hash_chain.rs:394-397,546-573` | Step 7 guard masked; weak `IdempotencyConflict` oracle; pruning untested |
| TEST-008 | 🟡 Major | `test_rigor` | `tests/session_lifecycle_and_privacy.rs:41-55,180-285` | `seal_terminal_turn`, `end_turn`, post-seal locks, and read forwarders under-tested |
| TEST-009 | 🟡 Major | `test_rigor` | `tests/staff_dispatches.rs:242-343`, `tests/cinv3_scanner.rs:86-195` | Step 13 caps/scans omitted; scanner lacks `model_id`, `match_id`, benign controls |
| TEST-010 | 🟡 Major | `test_rigor` | `tests/replay_session.rs:29-158,166-297` | `from_save_bytes` lacks dispatch, memory, Turn-0, corrupt-save, and FoW tests |
| TEST-011 | 🟡 Major | `test_fidelity` | `tests/pbem_bundles_and_hash_chain.rs:478-486` | `missing_end_turn_no_victory` keeps stale `post_state_hash`, bundling two Step 8 errors |
| TEST-012 | 🟡 Major | `test_maintainability` | `tests/common/mod.rs:1-2034` | Monolithic helper module with multi-screen builders and duplicated replay loop |
| TEST-013 | 🟡 Major | `test_maintainability` | `tests/save_container_validation.rs:479-515`, `tests/replay_session.rs:367-412` | Hash-chain JSON recomputation loop duplicated across two test files |
| TEST-014 | 🟡 Major | `test_maintainability` | `tests/pbem_bundles_and_hash_chain.rs:182-592` | Two multi-behavior mega-methods exceed one screen |
| TEST-015 | 🟡 Major | `test_maintainability` | `tests/replay_session.rs:33-508` | Three sprawling multi-behavior test methods in `replay_session.rs` |
| TEST-016 | 🟡 Major | `test_maintainability` | `tests/save_container_validation.rs:32-157,352-667` | Three multi-behavior test methods combine unrelated validation checks |
| TEST-017 | 🟡 Major | `test_maintainability` | `tests/cinv3_scanner.rs:259-443` | 185-line test bundles identifier, dispatch, provenance, and PBEM caps |
| TEST-018 | 🟡 Major | `test_maintainability` | `tests/session_lifecycle_and_privacy.rs:26-302` | Two test methods bundle unrelated forwarder, adapter, and sealing checks |
| TEST-019 | 🟡 Major | `test_maintainability` | `tests/protocol_steps_and_errors.rs:132-272` | Test combines serde casing checks with canary non-reflection checks |
| TEST-020 | 🟡 Major | `test_maintainability` | `tests/checkpoint_retention_and_recovery.rs:103-195` | `to_save_bytes` test chains five independent boundary sessions |
| TEST-021 | 🟡 Major | `test_maintainability` | `tests/staff_dispatches.rs:369-491` | Test bundles poison, Turn-0 victory, and mid-turn victory scenarios |
| TEST-022 | 🟡 Major | `test_maintainability` | `tests/memory_envelopes.rs:248-377` | Test bundles ownership, `verify_for_world`, and JSON envelope checks |
| TEST-023 | 🟡 Major | `test_maintainability` | `tests/replay_session.rs:195-245,365-380` | Seven abbreviated checkpoint variable names (`cp*`) violate `AGENTS.md` |
| TEST-024 | 🟡 Major | `test_maintainability` | `tests/wasm_parity.rs:212-220` | Three abbreviated checkpoint variable names (`cp0`, `cp2`, `cp4`) |
| TEST-025 | 🟡 Major | `test_maintainability` | `tests/session_lifecycle_and_privacy.rs:423-496` | Three abbreviated revision variable names (`*_rev`) violate `AGENTS.md` |
| TEST-026 | 🟢 Nit | `practical_verification` | `BuildPlan` item 3 | Name `cargo test --target wasm32-unknown-unknown -p match_protocol` explicitly |
| TEST-027 | 🟢 Nit | `test_rigor` | `tests/save_container_validation.rs:180-204` | Split `StaffDispatchRecord` outer unknown-field case from `DispatchProvenance` |
| TEST-028 | 🟢 Nit | `test_rigor` | `tests/memory_envelopes.rs:344-365` | Add `set_memory_envelope_json` side, digest, and version rejection cases |
| TEST-029 | 🟢 Nit | `test_fidelity` | `tests/wasm_parity.rs:238-241`, `tests/replay_session.rs:172-184` | Replace magic `+ 64` / `+ 512` LRU headroom with exact budget |
| TEST-030 | 🟢 Nit | `test_maintainability` | `tests/pbem_bundles_and_hash_chain.rs:380-400` | Rename abbreviated `dup` locals (`corrupt_dup_chain`, `conflict_dup`) |
| TEST-031 | 🟢 Nit | `test_maintainability` | `tests/common/mod.rs:48-60,645-649` | Remove unused `memory_schema_version_v1()` and `UnpackedSaveContainer::header_json` |
| TEST-032 | 🟢 Nit | `test_maintainability` | `tests/replay_session.rs:285-295,500-508` | Remove dead `let _ =` warning-suppression bindings |
| TEST-033 | 🟢 Nit | `test_maintainability` | `src/unit_tests/fixtures.rs:78-326` | Optional split of 249-line `minimal_two_power_bundle` fixture |

---

## Blocker Findings

### [🔴 Blocker] TEST-001: `RecordingSimulationEngine` Leaves 8 Public `SimulationEngine` Methods Completely Untested (Currently Stubbed)
* **Location**: `crates/match_protocol/tests/session_lifecycle_and_privacy.rs:94-141` (`recording_engine_mut_records_ok_steps_rejects_unkeyed_end_turn_and_preserves_validation_codes`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    // Record via scoped SimulationEngine adapter.
    {
        let mut recording = session.recording_engine_mut();
        recording.begin_stage2().expect("begin Stage 2");
        assert_eq!(
            recording.observer_view().expect_err("pre-terminal observer_view via adapter").code,
            FowErrorCode::ObserverNotAllowed
        );
  ```
* **Coverage Gap**:
  1. `RecordingSimulationEngine` is a public `SimulationEngine` adapter (`crates/match_protocol/src/session.rs:553-649`). Eight of its fallible public trait methods (`active_fow_view`, `fow_view`, `theater_fow_slice`, `render_slice`, `stage2_validation_view`, `turn_event_log`, `combat_reports`, and `validate_action`) currently return `Err(red_stub_fow_error())` / `Err(red_stub_validation_error())`, yet zero tests across the suite call any of them.
  2. `RecordingSimulationEngine::observer_render_slice` is only tested for `Err(ObserverNotAllowed)` pre-terminal—never `Ok` after sealed victory, nor `Err(ObserverNotAllowed)` on unsealed victory or poisoned state.
  3. The adapter's 9 metadata getters (`static_scenario`, `role_topology`, `turn`, `active_side`, `active_side_id`, `active_power`, `victor`, `stage`, `state_hash`) are never exercised. An implementation leaving all 8 fallible methods permanently stubbed and hardcoding `observer_render_slice` to `Err(ObserverNotAllowed)` would pass every test green.
* **Recommended Tests**:
  1. Exercise every `SimulationEngine` method through `session.recording_engine_mut()`: verify `validate_action` preserves typed `ValidationErrorCode` (`NotOwnedByActivePower` and `Ok` for valid own-power actions).
  2. Verify `active_fow_view`, `fow_view`, `theater_fow_slice`, `render_slice`, `turn_event_log`, `combat_reports`, and `stage2_validation_view` (both `Err(StageViolation)` at `TurnStart` and `Ok` inside Stage 2) return valid domain data matching `MatchSession`.
  3. Verify `observer_render_slice` returns `Err(ObserverNotAllowed)` on unsealed victory and poisoned state and `Ok(...)` after `seal_terminal_turn`, and assert all 9 adapter metadata getters match `session`.

### [🔴 Blocker] TEST-002: Vacuous Endpoint-First Seeding and Reverse-Priority Initial-Recency Tests in `ReplaySession` and `wasm_parity`
* **Location**: `crates/match_protocol/tests/replay_session.rs:180-220` (`replay_session_enforces_endpoint_first_seeding_target_only_lru_and_oversized_passthrough`), `crates/match_protocol/tests/wasm_parity.rs:235-272` (`wasm_replay_session_constrained_lru_eviction_matches_native_parity`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    let budget_three = single_snapshot_bytes * 3 + 512;
    let mut lru_replay =
        ReplaySession::from_save_bytes(scenario.clone(), &sparse_save, budget_three)
            .expect("open sparse replay with 3-snapshot budget");
    ...
    // Jump to 3 (miss): uses cached base key 2 (touching 2 -> recency becomes 2 > 4 > 0), then
    // inserts target 3 and evicts LRU entry 0 (proving initial recency had 4 > 0!).
    lru_replay.jump_to_turn(3).expect("jump to 3 via base 2");
  ```
* **What's Wrong**:
  1. Both `replay_session.rs` and `wasm_parity.rs` seed 3 checkpoints `[0, 2, 4]` into a budget large enough to fit all 3, then immediately call `jump_to_turn(3)`, which touches base key `2` and overwrites `2`'s initial recency before any eviction occurs. A broken naive ascending loop (`for cp in checkpoints { if cached_bytes + bytes <= max { insert(cp, recency++); } }`) gives initial recency `0 (r=1) < 2 (r=2) < 4 (r=3)`; jumping to `3` promotes `2` to `r=4`, inserts `3` (`r=5`), and evicts `0` (`r=1`), so `jump_to_turn(4)` hits and `jump_to_turn(0)` misses—passing both tests green while violating endpoint-first admission, skip-and-continue, and reverse-priority initial recency (`latest > 0 > descending`).
  2. `wasm_parity.rs` computes `turn0_bytes..turn4_bytes` and `expected_turn3_hash`/`expected_turn4_hash` dynamically at runtime instead of asserting against pinned native constants (`design.md` §4.3.1 #2) and does not verify target-only admission on `wasm32`.
* **How to Fix**:
  1. Test constrained seeding on a 5-checkpoint save `[0, 1, 2, 3, 4]` with a 2-snapshot budget (`0` and `4` admitted, interior skipped: `jump_to_turn(4)` hits while `jump_to_turn(1)` misses) and a 3-snapshot budget (`0`, `4`, and highest interior `3` admitted: `jump_to_turn(3)` hits while `jump_to_turn(1)` misses).
  2. Test reverse-priority initial recency (`latest > 0 > descending`) without touching the interior entry's recency first: on `[0, 2, 4]` with a 3-snapshot budget, call `jump_to_turn(1)` (touching base key `0`, making recency `0 > 4 > 2`), then assert `2` was evicted (`jump_to_turn(4)` hits, `jump_to_turn(2)` misses); keep the separate `jump_to_turn(3)` check to prove `latest > 0`.
  3. Test skip-and-continue where a descending interior checkpoint exceeds remaining budget (e.g., after `AssembleTaskForce` inflates one turn's `WorldDynamicState` bytes) while a smaller earlier checkpoint still fits and is admitted.
  4. In `wasm_parity.rs`, pin native `const` byte-size and hash literals for the LRU parity scenario and assert target-only admission (`0 -> 3` caches only `3`, leaving `1` a miss).

### [🔴 Blocker] TEST-003: `forged_genesis_frame` Omits `latest_chain_hash` Recomputation and Is Masked by `WorldState::from_checkpoint`
* **Location**: `crates/match_protocol/tests/save_container_validation.rs:361-374` (`save_container_step_10_validates_genesis_anchor_victor_and_checkpoint_invariants`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`, `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
    // 1. Forged Turn-0 genesis anchor (header.initial_state_hash disagrees with fresh TurnEngine).
    let (mut forged_genesis_header, mut forged_genesis_body, _) =
        build_synthetic_turn_zero_save(&scenario, "forged-genesis", 714);
    let fake_hash = "ab".repeat(32);
    forged_genesis_header["initial_state_hash"] = json!(fake_hash);
    forged_genesis_header["latest_state_hash"] = json!(fake_hash);
    forged_genesis_body["checkpoints"][0]["state_hash"] = json!(fake_hash);
    let forged_genesis_frame =
        repack_save_container(&mut forged_genesis_header, &mut forged_genesis_body, true);
  ```
* **What's Wrong**:
  1. **Step 4 / Step 9 conflict (`test_rigor`, `test_fidelity`):** `forged_genesis_header["latest_chain_hash"]` is never recomputed after mutating `initial_state_hash` to `fake_hash`. Under `design.md` §2.2.2 (`SaveHeader` `O(1)` self-consistency at Step 4) and §2.4 Step 9 (`latest_chain_hash` matches genesis `chain_hash` at `turn_seq == 0`), a spec-compliant decoder must reject this fixture with `InvalidFormat` before reaching Step 10 (`StateHashMismatch`).
  2. **Masked by `WorldState::from_checkpoint` (`test_rigor`):** Even after updating `latest_chain_hash`, `checkpoints[0].dynamic_state` still hashes to the real Turn-0 hash rather than `fake_hash`. Deleting the Step 10 Turn-0 genesis anchor check (`TurnEngine::from_static_scenario(scenario, match_seed)?.state_hash() == header.initial_state_hash`) would still fail `WorldState::from_checkpoint` with `StateHashMismatch`, leaving the test green.
* **How to Fix**:
  1. Mutate a valid dynamic field inside `checkpoints[0].dynamic_state` (e.g., adjust UK's starting fuel or `action_seq`), restore it via `WorldState::from_checkpoint`, and compute its genuine `forged_valid_hash = restored.compute_hash()`.
  2. Update `initial_state_hash`, `latest_state_hash`, `checkpoints[0].state_hash`, `checkpoints[0].dynamic_state`, and recompute `forged_genesis_header["latest_chain_hash"] = compute_expected_genesis_chain_hash(scenario.bundle_hash(), "forged-genesis", 714, forged_valid_hash)` before repacking, so Steps 1–9 and `WorldState::from_checkpoint` all pass and only the Step 10 genesis anchor check returns `StateHashMismatch`.

### [🔴 Blocker] TEST-004: Vacuous `CINV-3` `"duplicate_key_shadowing"` Test and Untested `SaveBody` Step 7 / `SaveHeader` Step 4 Scans
* **Location**: `crates/match_protocol/tests/cinv3_scanner.rs:55-58` (`streaming_raw_json_key_scanner_rejects_all_forbidden_keys_and_preserves_allowlisted_token_keys`), `crates/match_protocol/tests/save_container_validation.rs:31-147`, `crates/match_protocol/tests/save_container_framing_and_header.rs:145-290`
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`, `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
        (
            "duplicate_key_shadowing",
            r#"{"apiKey":"first","benign":"second"}"#,
        ),
  ```
* **What's Wrong**:
  1. **Vacuous duplicate-key shadowing test (`test_rigor`, `test_fidelity`):** `r#"{"apiKey":"first","benign":"second"}"#` uses two distinct keys rather than duplicate keys. A prohibited DOM-based `serde_json::Value` scanner (which overwrites earlier duplicate keys via last-key-wins, violating `design.md` §2.4) still sees `"apiKey"` and passes every `payload_utf8` test green.
  2. **Untested `SaveContainer` Step 7 (`test_rigor`):** Zero tests across all 15 files inject a forbidden key (including nested or duplicate-shadowed keys) or malformed UTF-8/JSON into decompressed `SaveBody` bytes. Deleting Step 7 entirely (letting Step 8 `deny_unknown_fields` emit `SerializationError` instead of `CredentialRejected`) passes green.
  3. **Untested `SaveContainer` Step 4 `SaveHeader` grammar & `CINV-3` string-value scans (`test_rigor`):** `inspect_save_header` / `from_save_bytes` are never tested with invalid `SaveHeader::match_id` or `SaveHeader::idempotency_key` grammar/caps (`InvalidFormat`) or `CINV-3` secret/URL values (`CredentialRejected`).
* **How to Fix**:
  1. Replace the vacuous case in `cinv3_scanner.rs` with true duplicate-key shadowing cases on both nested keys (`r#"{"section":{"apiKey":"v"},"section":{"safe":"ok"}}"#`) and secret string values (`r#"{"note":"sk-live12345","note":"benign"}"#`).
  2. Add tests in `save_container_validation.rs` for `SaveContainer` Step 7: a forbidden key (including nested and duplicate-shadowed keys) inside `SaveBody` returning `CredentialRejected` ahead of Step 8 `SerializationError`, and malformed UTF-8 / truncated JSON `SaveBody` bytes falling through to `SerializationError`.
  3. Add Step 4 `inspect_save_header` tests rejecting malformed/over-cap `match_id` and `idempotency_key` (`InvalidFormat`) and `CINV-3` secret/URL values in `SaveHeader::match_id` and `SaveHeader::idempotency_key` (`CredentialRejected`).

### [🔴 Blocker] TEST-005: `depth_128` Passing Assertion Contradicts `serde_json`'s Default Recursion Depth Limit (127 Max Nested Arrays)
* **Location**: `crates/match_protocol/tests/cinv3_scanner.rs:181-191` (`memory_payload_utf8_enforces_strict_json_parsing_and_decoded_escape_scanning`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
    let depth_129 = format!("{}{}", "[".repeat(129), "]".repeat(129));
    let depth_128 = format!("{}{}", "[".repeat(128), "]".repeat(128));

    // Depth 128 valid JSON passes.
    session
        .set_memory_envelope(
            &allies_side(),
            make_memory_envelope("allies", "uk", 1, MemoryBankKind::Strategic, &depth_128),
        )
        .expect("depth 128 JSON must pass");
  ```
* **What's Wrong**:
  1. `design.md` §2.4 specifies parsing `MemoryEnvelope::payload_utf8` within `serde_json`'s default depth limit (`128`), and `unbounded_depth` is not enabled in `crates/match_protocol/Cargo.toml`.
  2. In `serde_json::Deserializer` (`1.0`), `remaining_depth` starts at `128` and `check_recursion!` decrements `remaining_depth -= 1` on each opening `[` or `{` before checking `if remaining_depth == 0`. Thus `serde_json`'s default limit accepts at most **127** nested brackets and rejects the **128th** `[` with `RecursionLimitExceeded`. Every compliant Green implementation using default `serde_json::Deserializer` will reject `depth_128` with `MatchProtocolErrorCode::SerializationError` and fail this test (note: `design.md` §4.3.1's wording "depth-129 rejection" also overlooks this off-by-one, so the test should align with `serde_json`'s actual 127-pass / 128-reject boundary).
* **How to Fix**:
  1. Change the passing boundary fixture to 127 nested brackets (`"[".repeat(127) + &"]".repeat(127)`).
  2. Put `depth_128` (and optionally `depth_129`) in the `SerializationError` rejection table.

---

## Major Findings

### [🟡 Major] TEST-006: Untested Step 10 `WorldState::from_checkpoint` Hash/Seed Checks and Masked Step 9 / Step 11 Negative Cases
* **Location**: `crates/match_protocol/tests/save_container_validation.rs:240-296,360-427,595-666`
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        (
            "checkpoints_not_strictly_ascending",
            |_, body| {
                let first = body["checkpoints"][0].clone();
                body["checkpoints"][1] = first;
            },
            MatchProtocolErrorCode::InvalidFormat,
        ),
  ```
* **Coverage Gap**:
  1. **Step 10 `WorldState::from_checkpoint` untested:** Every non-genesis Step 10 test mutates `dynamic_state` and recomputes matching `state_hash` and `post_state_hash`, leaving `compute_hash() == cp.state_hash` (`StateHashMismatch`), `cp.state_hash == expected_hash` (`StateHashMismatch`), `dynamic_state.match_seed == header.match_seed` (`InvalidFormat`), and `WorldState::from_checkpoint` structural rejection untested—especially on interior checkpoints.
  2. **Masked Step 9 ascending check & missing Step 9 cases:** Setting `checkpoints = [0, 0]` when `header.turn_seq == 1` also violates `checkpoints.last().turn_seq == header.turn_seq`, masking the interior strictly-ascending check. `memory_envelopes.len() != header.memory_envelope_count` (`InvalidFormat`) and Turn-0 `latest_chain_hash != genesis_chain_hash` (`InvalidFormat`) are also untested.
  3. **Masked/missing Step 11 cases:** `base_body` has checkpoints `[0, 1, 2]`, so mutating `turn_records[0].campaign_turn = 0` or `turn_records[0].active_side = "axis"` simultaneously triggers checkpoint-aligned pre-turn metadata failure against `checkpoints[0]` (also `InvalidBoundary`). Non-decreasing `campaign_turn`, unknown `active_power`, and non-contiguous `turn_seq` (e.g., `[1, 3]`) are untested.
* **Recommended Tests**:
  1. Add Step 10 tests mutating an interior checkpoint's `dynamic_state` without updating `state_hash` (`StateHashMismatch`), mismatching `cp.state_hash` against `turn_records[cp.turn_seq - 1].post_state_hash` (`StateHashMismatch`), altering `dynamic_state.match_seed` with recomputed hashes (`InvalidFormat`), and supplying a `dynamic_state` rejected by `WorldState::from_checkpoint`.
  2. Test Step 9 strictly-ascending order on a 3-turn save using checkpoints `[0, 1, 1, 3]` or `[0, 2, 1, 3]` (preserving endpoints `0` and `header.turn_seq`), plus `memory_envelopes.len() != header.memory_envelope_count` and Turn-0 `latest_chain_hash` mismatch.
  3. Strip interior checkpoint `checkpoints[1]` from the 2-turn Step 11 fixture before testing `campaign_turn == 0`, decreasing `campaign_turn`, unknown `active_power`, `active_power` immutable-side mismatch, and non-contiguous `turn_seq` on `turn_records[1]`.

### [🟡 Major] TEST-007: Masked Step 7 `Stage2Strategic` Import Guard, Weak `IdempotencyConflict` Oracle, and Missing `import_turn_bundle_json` Precedence / Pruning Tests
* **Location**: `crates/match_protocol/tests/pbem_bundles_and_hash_chain.rs:394-397,546-573` (`import_turn_bundle_enforces_steps_1_through_8_precedence_idempotency_and_zero_mutation`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    receiver
        .record_staff_dispatch(make_dispatch(1, 2, 1, "allies", "usa", "usa_high_command", "stage_strategic", "Local open-turn USA dispatch"))
        .expect("record local open-turn dispatch");
    ...
    receiver.begin_stage2().expect("enter Stage 2 mid-turn");
    ...
    assert_eq!(
        receiver.import_turn_bundle(&turn2_bundle).expect_err("Stage2Strategic blocks next-turn import").code,
        MatchProtocolErrorCode::InvalidBoundary
    );
  ```
* **What's Wrong**:
  1. **Masked Step 7 `Stage2Strategic` & missing `pending_steps` isolation:** `receiver` still carries the unsealed Turn-2 dispatch from line 546 when `begin_stage2()` runs at line 560, so omitting both `stage() == TurnStart` and `pending_steps.is_empty()` in Step 7 still returns `InvalidBoundary`. Live `pending_steps` without unsealed dispatches is untested, and zero-mutation after the unsealed-dispatch failure is not asserted.
  2. **Weak `IdempotencyConflict` oracle:** `conflict_dup` only alters `idempotency_key`; checking only `committed.idempotency_key == bundle.header.idempotency_key` (ignoring `steps`, `campaign_turn`, `active_side`, `active_power`, `prev_chain_hash`, `prev_state_hash`, `post_state_hash`) passes green.
  3. **Missing precedence/pruning coverage:** `import_turn_bundle_json` is never called on a poisoned session with malformed/forbidden JSON to verify Step 1 (`SessionPoisoned`) precedes Step 2. In-memory `import_turn_bundle` only tests `protocol_version` (omitting `schema_version`, `ruleset_version`, `canonical_hash_version`); Step 7 pre-turn metadata only tests `active_power` (omitting `campaign_turn`, `active_side`); and checkpoint pruning (`<= 16`) during `import_turn_bundle` is never exercised.
* **How to Fix**:
  1. Test Step 7 `stage() == TurnStart`, live `pending_steps.is_empty()`, and unsealed local dispatches on separate clean sessions, asserting `current_turn_seq`, `state_hash`, and retained dispatches remain unchanged on each failure.
  2. Add `IdempotencyConflict` cases keeping the exact same `idempotency_key` (with recomputed valid `chain_hash`) while altering `steps`, `campaign_turn`, `active_side`, `active_power`, and `prev_chain_hash`.
  3. Call `poisoned_session.import_turn_bundle_json("{bad json")` and `poisoned_session.import_turn_bundle_json(r#"{"apiKey":"x"}"#)` asserting `SessionPoisoned`; cover all 4 version fields on in-memory `import_turn_bundle`, `campaign_turn`/`active_side` in Step 7, and importing 17+ turns into a peer session verifying `retained_checkpoint_count == 16`.

### [🟡 Major] TEST-008: Untested `seal_terminal_turn` Guards, `end_turn` Non-Poison Rollback, Post-Seal Mutation Lock, and Weak `MatchSession` Read-Forwarder Assertions
* **Location**: `crates/match_protocol/tests/session_lifecycle_and_privacy.rs:41-55,180-285`, `crates/match_protocol/tests/cinv3_scanner.rs:406-419`
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    assert!(session.victory_points().is_ok());
    assert!(!session.role_topology().major_powers.is_empty());
    assert!(session.active_fow_view().is_ok());
    assert!(session.fow_view(&allies_side()).is_ok());
  ```
* **Coverage Gap**:
  1. **`seal_terminal_turn` negative guards untested:** Only double-sealing and `u32::MAX` overflow are tested; calling `seal_terminal_turn` when `victor().is_none()` (`InvalidBoundary`), when `is_poisoned()` (`SessionPoisoned`), on Turn-0 instant victory (`InvalidBoundary`), or with an invalid/secret `idempotency_key` (`InvalidFormat`/`CredentialRejected` preserving `pending_steps`) is untested.
  2. **`end_turn` non-poison preservation & direct mutator failures untested:** `end_turn` is never tested during `Stage2Strategic`, and rejected `idempotency_key` checks in `cinv3_scanner.rs:406-419` run with empty `pending_steps`. Direct `MatchSession::begin_stage2`/`finish_stage2`/`apply_action` non-poison failures are never verified to preserve typed errors and leave `pending_steps` intact.
  3. **Post-seal mutation lock untested:** `begin_stage2`/`finish_stage2`/`apply_action`/`end_turn` rejection is only tested during the unsealed mid-turn victory window—never after `seal_terminal_turn` or on Turn-0 instant victory.
  4. **Weak `.is_ok()` read-forwarder assertions:** Checking only `.is_ok()` on `victory_points()`, `fow_view(&allies_side())`, `render_slice`, `turn_event_log`, `combat_reports`, and `observer_render_slice` while `active_side == Allies` allows hardcoded `(0, 0)` VP or ignoring `side`.
* **Recommended Tests**:
  1. Add negative tests for `seal_terminal_turn` (non-terminal, poisoned, Turn-0 instant victory, bad/secret `idempotency_key` preserving `pending_steps`).
  2. Test `end_turn` failure in Stage 2 and with non-empty `pending_steps` before a bad `idempotency_key` (verifying the next valid `end_turn` bundle retains recorded steps), plus direct `MatchSession` mutator non-poison errors.
  3. Verify post-victory mutation locks remain enforced after `seal_terminal_turn` and on Turn-0 victory, and assert exact `victory_points()` values, distinct Allies vs Axis `fow_view` projections, and `FowErrorCode::UnknownSide` on invalid `SideId`.

### [🟡 Major] TEST-009: `SaveContainer` Step 13 Omits Load-Time Byte-Cap, `CINV-3`, and Power/Side Validation Tests; `CINV-3` Scanner Missing `model_id`/`match_id` and Boundary Controls
* **Location**: `crates/match_protocol/tests/staff_dispatches.rs:242-343` (`save_container_step_13_rejects_corrupt_dispatch_attribution_sequence_and_bounds`), `crates/match_protocol/tests/cinv3_scanner.rs:86-195,330-442`
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    for (case_label, dispatches_json) in cases {
        ...
        let error = MatchSession::from_save_bytes(scenario.clone(), &framed)
            .expect_err("Step 13 invalid dispatch must fail");
        assert_eq!(error.code, MatchProtocolErrorCode::InvalidBoundary, "{case_label}");
    }
  ```
* **Coverage Gap**:
  1. `save_container_step_13_rejects_corrupt_dispatch_attribution_sequence_and_bounds` tests only 5 `InvalidBoundary` cases; omitting `MAX_DISPATCH_TEXT_BYTES`/`MAX_PROVIDER_OR_MODEL_ID_BYTES`/`MAX_FALLBACK_CAUSE_BYTES` (`InvalidFormat`), `CINV-3` scanning (`CredentialRejected`), or unknown `major_power_id`/immutable `side_id` checks on load passes green.
  2. In `cinv3_scanner.rs`, `DispatchProvenance::model_id` is never tested for `CINV-3` secrets/URLs (`CredentialRejected`), and standalone `encode_turn_bundle_json`/`decode_turn_bundle_json` are never tested with a `CINV-3` secret in `PbemTurnBundleHeader::match_id`.
  3. `cinv3_scanner.rs` lacks benign positive controls for non-authority `@` strings (e.g., `"contact unit@sector"`, `"//path/dir@tag"`, `"//note user@host"`) and non-exact-match benign JSON keys (e.g., `"secret_orders"`, `"authorized_by"`), allowing over-broad `.contains('@')` or `.contains("secret")` scanners to pass.
* **Recommended Tests**:
  1. Add Step 13 load cases for over-cap `summary_text`/`provider_id`/`model_id`/`fallback_cause` (`InvalidFormat`), `CINV-3` secrets/URLs in `summary_text` and `provenance` (`CredentialRejected`), and unknown `major_power_id` / immutable `side_id` mismatch (`InvalidBoundary`).
  2. Add `CINV-3` checks on `provenance.model_id` and `PbemTurnBundleHeader::match_id`, plus benign positive controls for non-authority `@` strings and benign substring JSON keys in `cinv3_scanner.rs`.

### [🟡 Major] TEST-010: `ReplaySession::from_save_bytes` Untested for Retained Dispatches/Memories, Turn-0 Endpoint Deduplication, Corrupt-Save Rejection, and Side-Specific FoW
* **Location**: `crates/match_protocol/tests/replay_session.rs:29-158,166-297`
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    let mut replay = ReplaySession::from_completed_session(&session, DEFAULT_REPLAY_CACHE_BYTES)
        .expect("sealed victorious session opens ReplaySession");
    ...
    assert_eq!(replay.staff_dispatches().len(), 1);
    assert_eq!(replay.memory_envelopes(), &[germany_intel.clone(), uk_intel.clone()]);
  ```
* **Coverage Gap**:
  1. Every `staff_dispatches`, `staff_dispatches_for_side`, `memory_envelopes`, and `memory_envelope` assertion runs solely against `from_completed_session`. Leaving both empty in `from_save_bytes` passes green.
  2. No test opens `ReplaySession::from_save_bytes` on a Turn-0 save (`latest_turn_seq == 0`) to confirm endpoint deduplication (`entries == 1`, single `cached_bytes` charge) or rejects a corrupt save container.
  3. `replay.fow_view(&allies_side())` and `replay.fow_view(&axis_side())` only assert `.is_ok()` without confirming distinct viewer-side projections.
* **Recommended Tests**:
  1. Open `ReplaySession::from_save_bytes` on a multi-turn save containing both Allies and Axis dispatches and memory envelopes, asserting all four dispatch/memory accessors return exact retained records.
  2. Add a Turn-0 save test asserting `latest_turn_seq() == 0`, `cache_stats().entries == 1`, and `step_forward()`/`step_backward()` return `ReplayTurnOutOfRange`; assert corrupt saves fail (`HashChainCorrupted`/`ScenarioMismatch`); and assert distinct Allies vs Axis `fow_view` projections.

### [🟡 Major] TEST-011: `missing_end_turn_no_victory` Fixture Leaves Stale `post_state_hash`, Bundling Two Step 8 Defects
* **Location**: `crates/match_protocol/tests/pbem_bundles_and_hash_chain.rs:478-486` (`import_turn_bundle_enforces_steps_1_through_8_precedence_idempotency_and_zero_mutation`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
    let mut missing_end_turn_no_victory = turn2_bundle.clone();
    missing_end_turn_no_victory.steps = vec![ProtocolReplayStep::ApplyAction {
        action: TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("usa_infantry_1"),
            },
        },
    }];
    refresh_bundle_chain_hash(&mut missing_end_turn_no_victory);
  ```
* **What's Wrong**:
  1. `missing_end_turn_no_victory` replaces `[EndTurn]` with `[ApplyAction(EntrenchUnit { usa_infantry_1 })]` while keeping `turn2_bundle.header.post_state_hash` (the post-`EndTurn` hash).
  2. `design.md` §2.4 Step 8 groups both `final_state_hash == post_state_hash` (`StateHashMismatch`) and the trailing-`EndTurn` rule (`InvalidBoundary`) without pinning intra-step tie-breaking, so a compliant implementation checking `post_state_hash` first will return `StateHashMismatch` and falsely fail this test.
* **How to Fix**:
  1. Compute the genuine post-`EntrenchUnit` `WorldStateHash` on a temporary `TurnEngine` and assign it to `missing_end_turn_no_victory.header.post_state_hash` before calling `refresh_bundle_chain_hash`.

### [🟡 Major] TEST-012: Monolithic Multi-Job Shared Helper Module with Multi-Screen Builders and Internal Step-Replay Duplication
* **Location**: `crates/match_protocol/tests/common/mod.rs:1-2034` (`common`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  //! Shared target-agnostic (`native` and `wasm32`) scenario builders, hash-chain reference
  //! oracles, `SaveContainer` frame helpers, and record factories reused across `match_protocol`
  //! integration tests.

  #![allow(dead_code)]
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` **Layout** ("One job per file", "Keep functions short enough to read on one screen", "Do not repeat a block of logic") and **Tests** ("Keep test helpers small"): bundles binary `OHSV` framing/DEFLATE codecs and SHA-256 oracles, synthetic `TurnEngine`-driven builders, dispatch/memory record factories, and full `ScenarioBundle` construction in one 2,034-line file with multi-screen builders (`sandbox_map` ~167 lines, `sandbox_oob` ~223 lines, `tiny_two_power_bundle` ~259 lines, `sandbox_unit_types` ~110 lines, `sandbox_factions` ~104 lines, `build_synthetic_multi_turn_save` ~112 lines, `build_genuinely_poisoned_session` ~121 lines).
  2. Duplicates the `for step in steps { match step { ... } }` replay loop between `build_synthetic_multi_turn_save` and `build_synthetic_turn_one_bundle`.
* **How to Fix**:
  1. Split `tests/common/` into cohesive submodules (`scenario.rs`, `save_codec.rs`, `records.rs`, `synthetic.rs`, re-exported from `common/mod.rs`), factor the shared `TurnEngine` step-execution loop into one private helper, and decompose oversized builders into focused helpers.

### [🟡 Major] TEST-013: Duplicated Hash-Chain Recomputation Logic Across Sibling Test Files
* **Location**: `crates/match_protocol/tests/save_container_validation.rs:479-515` (`recompute_chain`), `crates/match_protocol/tests/replay_session.rs:367-412` (`make_corrupt_turn2_save`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
    let recompute_chain = |header: &mut Value, body: &mut Value| {
        let mut prev_chain = DigestHex::from_hex(
            body["turn_records"][0]["prev_chain_hash"]
                .as_str()
                .expect("genesis chain"),
        )
        .expect("hex");
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` **Layout** ("Code used by more than one module lives in a shared module. Never copy a helper."). Both files copy-paste the same ~35-line JSON loop iterating `turn_records`, calling `compute_expected_turn_chain_hash`, rewriting `prev_chain_hash`/`chain_hash`, and updating `header["latest_chain_hash"]`.
* **How to Fix**:
  1. Extract a single `recompute_save_chain_hashes(header: &mut Value, body: &mut Value)` helper into `tests/common/` and invoke it from both files.

### [🟡 Major] TEST-014: Multi-Behavior Mega-Methods in `pbem_bundles_and_hash_chain.rs`
* **Location**: `crates/match_protocol/tests/pbem_bundles_and_hash_chain.rs:182-592` (`standalone_pbem_json_codec_enforces_size_caps_versions_streaming_keys_and_deny_unknown_fields`, `import_turn_bundle_enforces_steps_1_through_8_precedence_idempotency_and_zero_mutation`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  #[test]
  fn import_turn_bundle_enforces_steps_1_through_8_precedence_idempotency_and_zero_mutation() {
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` **Tests** ("One behavior per test") and **Layout** ("Keep functions short enough to read on one screen"): the import test spans 265 lines (poisoned-duplicate precedence, 17 inline failure mutations, unsealed local dispatch gating, mid-turn duplicate idempotency) and the codec test spans 141 lines (symmetric 16 MiB byte-cap checks allocating 700,000 elements, 9-case decode table, malformed JSON fallthrough, duplicate-key shadowing, outbound `match_id` check).
* **How to Fix**:
  1. Split into focused tests: symmetric `MAX_PBEM_BUNDLE_BYTES` encode/decode caps, Step 2 decode table + malformed/duplicate-key cases, outbound `encode_turn_bundle_json` grammar check, Step 1 poisoned-duplicate precedence, Steps 3–8 failure/rollback table, and unsealed dispatch / mid-turn duplicate idempotency.

### [🟡 Major] TEST-015: Multi-Behavior Sprawling Test Methods in `replay_session.rs`
* **Location**: `crates/match_protocol/tests/replay_session.rs:33-508` (`replay_session_constructors_metadata_cross_side_accessors_and_pre_terminal_observer`, `replay_session_enforces_endpoint_first_seeding_target_only_lru_and_oversized_passthrough`, `replay_session_out_of_range_and_failing_replay_jumps_preserve_cursor_stats_and_observer`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  #[test]
  fn replay_session_enforces_endpoint_first_seeding_target_only_lru_and_oversized_passthrough() {
  ```
* **What's Wrong**:
  1. All three methods breach `AGENTS.md` **Tests** ("One behavior per test") and **Layout** ("Keep functions short enough to read on one screen"): constructor test (145 lines), LRU test (140 lines combining 4 cache scenarios), and atomicity test (182 lines with an inline 46-line corrupt-save builder).
* **How to Fix**:
  1. Split into single-behavior tests: constructor gates, metadata/cross-side/observer inspection, one test per cache policy, out-of-range stepping, and table-driven failing-replay atomicity reusing the shared chain-recomputation helper (`TEST-013`).

### [🟡 Major] TEST-016: Multi-Behavior Test Methods in `save_container_validation.rs`
* **Location**: `crates/match_protocol/tests/save_container_validation.rs:32-157,352-667` (`save_header_version_matrix_and_streaming_precedence_enforce_exact_error_order`, `save_container_step_10_validates_genesis_anchor_victor_and_checkpoint_invariants`, `save_container_step_11_validates_records_without_replay_and_rejects_corrupt_history`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  #[test]
  fn save_container_step_11_validates_records_without_replay_and_rejects_corrupt_history() {
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` **Tests** ("One behavior per test") and **Layout** ("Keep functions short enough to read on one screen"): version-matrix test (126 lines), Step 10 test (102 lines), and Step 11 test (208 lines with inline 37-line `recompute_chain` closure).
* **How to Fix**:
  1. Keep each table-driven matrix on its own and split out positive non-replay proof, Turn-0 genesis anchor, bidirectional `victor` mismatch, and streaming duplicate-key/fallthrough checks into short tests.

### [🟡 Major] TEST-017: Multi-Behavior Test Method in `cinv3_scanner.rs`
* **Location**: `crates/match_protocol/tests/cinv3_scanner.rs:259-443` (`metadata_byte_caps_and_cinv3_apply_across_identifiers_provenance_and_pbem_codec`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  #[test]
  fn metadata_byte_caps_and_cinv3_apply_across_identifiers_provenance_and_pbem_codec() {
  ```
* **What's Wrong**:
  1. This 185-line test breaches `AGENTS.md` **Tests** ("One behavior per test") and **Layout** ("Keep functions short enough to read on one screen") by bundling `match_id` caps, dispatch/provenance exact-cap acceptance, 6 separate dispatch rejections, `idempotency_key` caps/URL rejection, and standalone `PBEM` bundle codec scanning.
* **How to Fix**:
  1. Split into `match_id_and_idempotency_key_enforce_byte_caps_and_cinv3`, table-driven `dispatch_and_provenance_enforce_byte_caps_and_cinv3`, and `pbem_codec_rejects_secret_idempotency_key`.

### [🟡 Major] TEST-018: Multi-Behavior Test Methods in `session_lifecycle_and_privacy.rs`
* **Location**: `crates/match_protocol/tests/session_lifecycle_and_privacy.rs:26-302` (`recording_engine_mut_records_ok_steps_rejects_unkeyed_end_turn_and_preserves_validation_codes`, `mid_turn_victory_locks_mutations_until_seal_terminal_turn_and_unlocks_observer_apis`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  #[test]
  fn recording_engine_mut_records_ok_steps_rejects_unkeyed_end_turn_and_preserves_validation_codes() {
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` **Tests** ("One behavior per test") and **Layout** ("Keep functions short enough to read on one screen"): the first test (132 lines) bundles 15 `CINV-2` forwarders, `validate_action`, adapter recording, and `victory_points()` mapping; the second (141 lines) bundles post-victory locks, gating, `seal_terminal_turn`, double-seal rejection, unlocked observer/replay, and peer import.
* **How to Fix**:
  1. Split into `cinv2_read_forwarders_and_validate_action_preserve_typed_errors`, `recording_engine_mut_records_ok_steps_and_rejects_unkeyed_end_turn`, `victory_points_in_stage2_maps_to_invalid_boundary`, `mid_turn_victory_locks_mutations_until_sealed`, and `seal_terminal_turn_unlocks_observer_and_imports_on_peer`.

### [🟡 Major] TEST-019: Multi-Behavior Test Combining Serde Format Checks and Canary Non-Reflection
* **Location**: `crates/match_protocol/tests/protocol_steps_and_errors.rs:132-272` (`error_codes_serialize_screaming_snake_case_and_errors_never_reflect_canaries`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  #[test]
  fn error_codes_serialize_screaming_snake_case_and_errors_never_reflect_canaries() {
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` **Tests** ("One behavior per test") and **Layout** ("Keep functions short enough to read on one screen"): mixes the 17-variant `SCREAMING_SNAKE_CASE` serde round-trip with five untrusted-input canary checks (and `tampered_save` checks `body_sha256` without a canary assertion).
* **How to Fix**:
  1. Split into `error_codes_serialize_screaming_snake_case`, table-driven `error_messages_never_reflect_untrusted_canary_tokens`, and move the flipped-body-byte `HashChainCorrupted` assertion to `save_container_framing_and_header.rs` if not already covered.

### [🟡 Major] TEST-020: Multi-Behavior Boundary Test in `checkpoint_retention_and_recovery.rs`
* **Location**: `crates/match_protocol/tests/checkpoint_retention_and_recovery.rs:103-195` (`to_save_bytes_enforces_turn_start_unsealed_dispatch_poison_and_sealed_victory_boundaries`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  #[test]
  fn to_save_bytes_enforces_turn_start_unsealed_dispatch_poison_and_sealed_victory_boundaries() {
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` **Tests** ("One behavior per test"): chains five independent sessions (`Stage2Strategic`, pending live step, unsealed open-turn dispatch, poisoned session, and unsealed vs sealed mid-turn victory round-trip) in one 93-line test.
* **How to Fix**:
  1. Split the sealed mid-turn victory round-trip into its own test and convert the four rejection cases into a compact table-driven test or focused individual tests.

### [🟡 Major] TEST-021: Multi-Behavior Poison and Sealed-Victory Gate Test in `staff_dispatches.rs`
* **Location**: `crates/match_protocol/tests/staff_dispatches.rs:369-491` (`dispatch_write_and_cross_side_read_obey_poison_and_sealed_victory_gates`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  #[test]
  fn dispatch_write_and_cross_side_read_obey_poison_and_sealed_victory_gates() {
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` **Tests** ("One behavior per test") and **Layout** ("Keep functions short enough to read on one screen"): bundles poisoned guards, Turn-0 instant victory open-turn rejection, and mid-turn victory pre-seal/post-seal gating into one 123-line method.
* **How to Fix**:
  1. Split into `poisoned_session_rejects_dispatch_write_and_cross_side_read`, `turn_zero_victory_rejects_open_turn_dispatch_and_unlocks_cross_side_read`, and `mid_turn_victory_gates_cross_side_dispatches_until_sealed`.

### [🟡 Major] TEST-022: Multi-Behavior Live Memory-Envelope Test in `memory_envelopes.rs`
* **Location**: `crates/match_protocol/tests/memory_envelopes.rs:248-377` (`live_memory_envelope_write_and_read_enforce_side_ownership_and_verify_for_world_mappings`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  #[test]
  fn live_memory_envelope_write_and_read_enforce_side_ownership_and_verify_for_world_mappings() {
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` **Tests** ("One behavior per test") and **Layout** ("Keep functions short enough to read on one screen"): this 130-line method bundles cross-side read/write ownership checks, a 6-case `verify_for_world` table, and `set_memory_envelope_json` validation.
* **How to Fix**:
  1. Split into `live_memory_envelope_enforces_caller_side_ownership`, `set_memory_envelope_maps_verify_for_world_errors`, and `set_memory_envelope_json_rejects_forbidden_keys_and_unknown_fields`.

### [🟡 Major] TEST-023: Seven Abbreviated Local Variable Names in `replay_session.rs`
* **Location**: `crates/match_protocol/tests/replay_session.rs:195-245,365-380` (`replay_session_enforces_endpoint_first_seeding_target_only_lru_and_oversized_passthrough`, `replay_session_out_of_range_and_failing_replay_jumps_preserve_cursor_stats_and_observer`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  let cp0 = body_json["checkpoints"][0].clone();
  let cp2 = body_json["checkpoints"][2].clone();
  let cp4 = body_json["checkpoints"][4].clone();
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` **Names** ("No dropped vowels and no abbreviations"): contains 7 abbreviated checkpoint names (`cp0`, `cp2`, `cp4`, `only_cp0`, `only_cp4`, and `cp0`, `cp3` in `make_corrupt_turn2_save`), plus shortened `prev_chain`/`prev_state`.
* **How to Fix**:
  1. Rename to `checkpoint_0`, `checkpoint_2`, `checkpoint_4`, `only_checkpoint_0`, `only_checkpoint_4`, `checkpoint_3` (and optionally `previous_chain_hash`/`previous_state_hash` when lifting the helper to `common/`).

### [🟡 Major] TEST-024: Three Abbreviated Local Variable Names in `wasm_parity.rs`
* **Location**: `crates/match_protocol/tests/wasm_parity.rs:212-220` (`wasm_replay_session_constrained_lru_eviction_matches_native_parity`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  let cp0 = body_json["checkpoints"][0].clone();
  let cp2 = body_json["checkpoints"][2].clone();
  let cp4 = body_json["checkpoints"][4].clone();
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` **Names** ("No dropped vowels and no abbreviations"): abbreviates `checkpoint` as `cp` in `cp0`, `cp2`, and `cp4`.
* **How to Fix**:
  1. Rename to `checkpoint_0`, `checkpoint_2`, and `checkpoint_4`.

### [🟡 Major] TEST-025: Three Abbreviated Local Variable Names in `session_lifecycle_and_privacy.rs`
* **Location**: `crates/match_protocol/tests/session_lifecycle_and_privacy.rs:423-496` (`fow_state_revision_resets_to_1_on_load_and_applied_import_but_not_on_duplicate`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  let initial_rev = sender
      .fow_view(&allies_side())
      .expect("rev 1")
      .state_revision;
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` **Names** ("No dropped vowels and no abbreviations"): abbreviates `revision` as `rev` in `initial_rev`, `bumped_rev`, and `mid_turn_rev` (`design.md` uses `state_revision`).
* **How to Fix**:
  1. Rename to `initial_revision`, `bumped_revision`, and `mid_turn_revision`.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-026 | `BuildPlan` item 3 | Lists `native/wasm32 clippy -D warnings` and `workspace cargo test` without naming the `wasm32` runtime parity test run (`design.md` §4.3.1 #2). | Explicitly include `cargo test --target wasm32-unknown-unknown -p match_protocol` in `BuildPlan` item 3. |
| TEST-027 | `tests/save_container_validation.rs:180-204` | Label `"staff_dispatch_and_provenance"` injects `"benign_extra"` only in `provenance`, leaving outer `StaffDispatchRecord` `deny_unknown_fields` untested. | Split into two table rows: one injecting `"benign_extra"` on `StaffDispatchRecord` and one on `DispatchProvenance`. |
| TEST-028 | `tests/memory_envelopes.rs:344-365` | Comment mentions digest errors, yet `set_memory_envelope_json` omits cross-side `caller_side`, tampered `payload_digest`, and `memory_schema_version = "2.0"` cases. | Add `set_memory_envelope_json` table rows verifying `InvalidBoundary`, `MemoryDigestMismatch`, and `IncompatibleVersion`. |
| TEST-029 | `tests/wasm_parity.rs:238-241`, `tests/replay_session.rs:172-184` | Fixed `+ 64` / `+ 512` LRU headroom assumes `turn3_bytes` fits after evicting Turn 0. | Set budget to `(turn0_bytes + turn2_bytes + turn4_bytes).max(turn2_bytes + turn3_bytes + turn4_bytes)` and assert it is below the 4-entry sum. |
| TEST-030 | `tests/pbem_bundles_and_hash_chain.rs:380-400` | Two locals abbreviate `duplicate` as `dup` (`corrupt_dup_chain`, `conflict_dup`). | Rename to `corrupt_duplicate_chain` and `conflicting_duplicate`. |
| TEST-031 | `tests/common/mod.rs:48-60,645-649` | `memory_schema_version_v1()` and `UnpackedSaveContainer::header_json` are unused across all 15 test files, masked by `#![allow(dead_code)]`. | Delete `memory_schema_version_v1()` and drop `header_json` from `UnpackedSaveContainer`. |
| TEST-032 | `tests/replay_session.rs:285-295,500-508` | Dead warning-suppression bindings `let _ = grow_header;` and `let _ = (&mut base_header, &mut base_body);`. | Destructure unused tuple elements as `_` and remove unnecessary `mut` modifiers. |
| TEST-033 | `src/unit_tests/fixtures.rs:78-326` | `minimal_two_power_bundle` is a clean 249-line declarative struct literal spanning multiple screens. | Optionally extract `minimal_factions`, `minimal_oob`, and `minimal_roles` helper builders. |
