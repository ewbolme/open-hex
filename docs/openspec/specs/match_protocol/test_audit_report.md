---
sdd_report_id: TAR-match_protocol
sdd_subsystem_id: match_protocol
review_dispatch: "rolling; peak 4/4; eligible 4; workload"
test_audit_verdict: CHANGES_REQUESTED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/match_protocol/tests/replay_session.rs
  - crates/match_protocol/tests/wasm_parity.rs
---

# Test Audit Report: `match_protocol` (Iteration 3)

## Audit Summary

* **Verdict**: `CHANGES_REQUESTED` (**1** `🔴 Blocker`, **4** `🟡 Major`, **0** active `🟢 Nit` + **2** deferred carryover `🟢 Nit`)
  * Both Iteration 2 `SPEC_AMBIGUITY` Blockers (`TEST-001`, `TEST-002`) are **RESOLVED** by the `G-2`, `G-5`, and `INV-4` amendments in `docs/openspec/specs/match_protocol/design.md`. No spec conflicts or ambiguities remain.
  * Active finding breakdown (all 19 target test files are `new_in_cut`): **1** `🔴 Blocker` in-delta / Iteration-2-partial (`TEST-001`), **3** `🟡 Major` in-delta (`TEST-002`, `TEST-003`, `TEST-005`), and **1** `🟡 Major` `[EARLIER-ROUND MISS]` (`TEST-004`).
* **Design Contract**: `docs/openspec/specs/match_protocol/design.md` (amended `G-2`, `G-5`, `INV-4`; pure-Rust deterministic cut; `Eval Scope: None`)
* **Repo Rules**: `AGENTS.md` + `DefaultRules` (applied to `sdd_egm_code_auditor_test_maintainability`; breaches capped at `🟡 Major`)
* **Pruned / Carryover Tiers**:
  * `sdd_egm_code_auditor_eval_rigor`: 🟢 FAST_PASS: No eval files to audit
  * Unchanged carryover files (outside `active_test_files`): `crates/match_protocol/src/unit_tests/mod.rs`, `crates/match_protocol/src/unit_tests/fixtures.rs` (Iteration 1/2 deferred Nit carried forward as `TEST-007`), `crates/match_protocol/src/unit_tests/internal_contracts.rs`, `crates/match_protocol/tests/common/mod.rs`, `crates/match_protocol/tests/common/records.rs`, `crates/match_protocol/tests/common/save_codec.rs`, `crates/match_protocol/tests/common/scenario.rs`, `crates/match_protocol/tests/common/synthetic.rs`, `crates/match_protocol/tests/protocol_steps_and_errors.rs`, `crates/match_protocol/tests/checkpoint_retention_and_recovery.rs`, `crates/match_protocol/tests/memory_envelopes.rs`, `crates/match_protocol/tests/session_lifecycle_and_privacy.rs` (Iteration 2 deferred Nit carried forward as `TEST-006`; also inspected as untouched sibling for amended `G-5`).
* **Dispatch & Compaction**:
  * `ReviewDispatch`: `rolling; peak 4/4; eligible 4; workload` (`practical_verification` re-dispatched because `DesignAmended` is `true`).
  * Active auditors: `sdd_egm_code_auditor_test_rigor`, `sdd_egm_code_auditor_test_maintainability`, `sdd_egm_code_auditor_test_fidelity`, `sdd_egm_code_auditor_practical_verification` — all 4 completed and explicitly reported `compacted: false`.
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: 2/7 active test files (`crates/match_protocol/tests/replay_session.rs`, `crates/match_protocol/tests/wasm_parity.rs`), which are the files with `ReadMode: "full"` this round. The other 5 modified files (`cinv3_scanner.rs`, `pbem_bundles_and_hash_chain.rs`, `save_container_framing_and_header.rs`, `save_container_validation.rs`, `staff_dispatches.rs`) had deterministic `ReadMode: "delta"` with `AttachDiff: true`.
* **Fidelity & Practical Verification**: `sdd_egm_code_auditor_test_fidelity` returned `🟢 PASS` and `sdd_egm_code_auditor_practical_verification` returned `🟢 PASS`.

---

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-001 | RESOLVED | `design.md` §2.2.5 explicitly pins `stage() != Stage2Strategic -> InvalidBoundary`, matching `tests/session_lifecycle_and_privacy.rs`. |
| TEST-002 | RESOLVED | `design.md` §2.4 Step 11 explicitly pins contiguous 1-based `1..=header.turn_seq -> InvalidFormat`, matching `tests/save_container_validation.rs`. |
| TEST-003 | RESOLVED | 1-entry `0`-before-`latest` admission and 3 unmasked reverse-priority recency probes (`5 > 0 > 2 > 1`) verified in `tests/replay_session.rs:426-527` and `tests/wasm_parity.rs:269-423`. |
| TEST-004 | RESOLVED | Unmasked missing Turn-0 (`[1, 2, 3]`) and missing latest (`[0, 1, 2]`) checkpoint checks verified in `tests/save_container_validation.rs:413-430`. |
| TEST-005 | PARTIAL | Turn-1 genesis/initial anchors added at `tests/save_container_validation.rs:891-902`, but adjacent `broken_chain_hash_without_recompute` (`903-908`) remains masked/bundled (new `TEST-001`). |
| TEST-006 | RESOLVED | `absent_memory_schema_version_when_memories_present` verified alongside explicit `null` at `tests/save_container_validation.rs:57-67`. |
| TEST-007 | RESOLVED | `match_id` `:`/`/` rejections, empty `idempotency_key`, and `"match-1:turn/1.0_ok"` control verified in `tests/cinv3_scanner.rs:266-310` and `tests/save_container_framing_and_header.rs:313-377`. |
| TEST-008 | RESOLVED | Local sealed Turn-1 dispatch recorded on `receiver` and asserted to survive Turns 2–3 `Applied` imports (`tests/pbem_bundles_and_hash_chain.rs:86-95,162-166,195-198`). |
| TEST-009 | RESOLVED | Intermediate `StateHashMismatch`, pre-turn/checkpoint-aligned `campaign_turn` `InvalidBoundary`, and tight-budget failing-jump recency atomicity verified (`tests/replay_session.rs:775-801,860-914`, `tests/save_container_validation.rs:931-953`). |
| TEST-010 | RESOLVED | `open_turn_campaign_turn_mismatch` added at `tests/staff_dispatches.rs:241-253`. |
| TEST-011 | RESOLVED | `temp_engine` renamed to `oracle_engine` and all 16 `\|b\|` closures renamed to `\|bundle\|` (`tests/pbem_bundles_and_hash_chain.rs:430-620`). |
| TEST-012 | RESOLVED | Split into 3 single-screen LRU parity tests with fixture helpers (`tests/wasm_parity.rs:87-129,269-459`); cross-file helper copy reported as `TEST-005`. |
| TEST-013 | RESOLVED | Split into 3 single-screen seeding/recency tests with fixture helpers (`tests/replay_session.rs:32-72,384-527`); cross-file helper copy reported as `TEST-005`. |
| TEST-014 | HONORED (DEFERRED) | Untouched carryover file `tests/session_lifecycle_and_privacy.rs` (`vp` abbreviations); carried forward as `TEST-006`. |
| TEST-015 | HONORED (DEFERRED) | Untouched carryover file `src/unit_tests/fixtures.rs` (`minimal_two_power_bundle` split); carried forward as `TEST-007`. |

---

## Finding Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🔴 Blocker | `test_rigor` | `tests/save_container_validation.rs:891-925` | Masked Step-11 chain test hides missing hash recompute and linking |
| TEST-002 | 🟡 Major | `test_rigor` | `tests/cinv3_scanner.rs:257-285` | MatchSession::new lacks CINV-3 CredentialRejected negative test on match_id |
| TEST-003 | 🟡 Major | `test_rigor` | `tests/replay_session.rs:397-405,448-527` | ReplaySession LRU suite omits exact-hit promotion and no-op non-promotion |
| TEST-004 | 🟡 Major | `test_rigor` | `tests/staff_dispatches.rs:322-334` | [EARLIER-ROUND MISS] Step 13 load owner test masks power check |
| TEST-005 | 🟡 Major | `test_maintainability` | `tests/replay_session.rs:58-72,863-868`, `tests/wasm_parity.rs:115-129` | Cross-file copy-pasted checkpoint-subsetting helper and inline repeat |
| TEST-006 | 🟢 Nit | `test_maintainability` | `tests/session_lifecycle_and_privacy.rs:27-171,335-404` | Deferred carryover Nit: two abbreviated vp names |
| TEST-007 | 🟢 Nit | `test_maintainability` | `src/unit_tests/fixtures.rs:78-326` | Deferred carryover Nit: optional split of 249-line fixture |

---

## Blocker Findings

### [🔴 Blocker] TEST-001: Masked Step-11 `broken_chain_hash_without_recompute` Hides Missing `chain_hash` Recomputation and Inter-Turn `prev_chain_hash` Linking
* **Location**: `crates/match_protocol/tests/save_container_validation.rs:891-925` (`save_container_step_11_rejects_structural_metadata_idempotency_and_chain_errors`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        (
            "broken_chain_hash_without_recompute",
            |_, body| body["turn_records"][0]["chain_hash"] = json!("3".repeat(64)),
            false,
            MatchProtocolErrorCode::HashChainCorrupted,
        ),
  ```
* **What's Wrong**:
  1. Mutating `body["turn_records"][0]["chain_hash"]` without recomputing breaks two Step 11 invariants at once: cryptographic recomputation (`compute_turn_chain_hash(record) == record.chain_hash`) and inter-turn continuity (`turn_records[1].prev_chain_hash == turn_records[0].chain_hash`).
  2. No other `from_save_bytes` test isolates either invariant independently, so two distinct broken implementations pass green: (a) omitting `compute_turn_chain_hash` recomputation in Step 11 (checking only `prev_chain_hash` links still rejects `broken_chain_hash_without_recompute` at index `1` while accepting tampered `turn_records[0].steps` or a forged final `chain_hash` matching `header.latest_chain_hash`), and (b) omitting inter-turn `prev_chain_hash` continuity for `turn_seq >= 2` (anchoring only index `0` to genesis and recomputing each record from its own `prev_chain_hash` still rejects `turn_one_prev_chain_hash_not_genesis` and `broken_chain_hash_without_recompute` while accepting a detached `turn_records[1..]` chain recomputed forward to `header.latest_chain_hash`).
* **How to Fix**:
  1. Replace or augment `broken_chain_hash_without_recompute` with two isolated `HashChainCorrupted` cases in `save_container_step_11_rejects_structural_metadata_idempotency_and_chain_errors`:
     - **Unmasked digest recomputation check:** Forge `body["turn_records"][2]["chain_hash"] = json!("3".repeat(64))` together with `header["latest_chain_hash"] = json!("3".repeat(64))` (`should_recompute_chain = false`)—or mutate `body["turn_records"][0]["steps"]` without changing any chain hash—so all `prev_chain_hash` links and Step 9 `latest_chain_hash` stay continuous and only `compute_turn_chain_hash` catches the tamper.
     - **Unmasked inter-turn `prev_chain_hash` link check:** Mutate `body["turn_records"][1]["prev_chain_hash"] = json!("cc".repeat(32))` and recompute only `turn_records[1..]`'s `chain_hash` values and `header["latest_chain_hash"]` from `"cc".repeat(32)` (leaving `turn_records[0]` anchored to genesis with its original valid `chain_hash`), so every record's self-hash is valid and only `turn_records[1].prev_chain_hash == turn_records[0].chain_hash` catches the break.

---

## Major Findings

### [🟡 Major] TEST-002: `MatchSession::new` Lacks a `CINV-3` (`CredentialRejected`) Negative Test on `match_id`
* **Location**: `crates/match_protocol/tests/cinv3_scanner.rs:257-285` (`match_id_and_idempotency_key_enforce_byte_caps_and_cinv3`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  /// Verifies `match_id` and `idempotency_key` enforce exact 128-byte caps, non-empty grammar
  /// (forbidding `:`/`/` in `match_id` while permitting them in `idempotency_key`), and `CINV-3`
  /// scanning on `MatchSession::new` and `MatchSession::end_turn` (`G-4`, `INV-3`, `§2.2.1`).
  #[test]
  fn match_id_and_idempotency_key_enforce_byte_caps_and_cinv3() {
  ```
* **Coverage Gap**:
  1. Despite the test doc comment and `design.md` §2.2.5 (`MatchSession::new`: "Validates `match_id` (`§2.2.1`) + `CINV-3`"), `MatchSession::new` only receives `InvalidFormat` grammar/cap violations and never a grammar-valid `CINV-3` secret.
  2. An implementation that checks `^[A-Za-z0-9._-]{1,128}$` while omitting `CINV-3` string scanning passes green while allowing API keys to be persisted as `match_id`.
* **Recommended Tests**:
  1. Add an unmasked `CredentialRejected` assertion on `MatchSession::new(scenario.clone(), "sk-matchsecret1", 753)` (whose characters all satisfy `^[A-Za-z0-9._-]{1,128}$`) inside `match_id_and_idempotency_key_enforce_byte_caps_and_cinv3`.

### [🟡 Major] TEST-003: `ReplaySession` Unified LRU Suite Omits Exact-Hit Recency Promotion and No-Op Recency Non-Mutation Checks
* **Location**: `crates/match_protocol/tests/replay_session.rs:397-405` and `448-527` (`replay_session_seeding_enforces_endpoint_first_two_and_three_snapshot_budgets`, `replay_session_seeding_enforces_reverse_priority_initial_recency`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    replay_two.jump_to_turn(0).expect("no-op jump to 0");
    assert_eq!(replay_two.cache_stats(), seeded_stats);
    replay_two.jump_to_turn(4).expect("latest 4 must hit");
    assert_eq!(replay_two.cache_stats().hits, 1);
    assert_eq!(replay_two.cache_stats().misses, 0);
  ```
* **Coverage Gap**:
  1. `design.md` §2.2.6 Step 6 requires `jump_to_turn` to touch monotonic `u64` LRU recency on both exact cache hits (`turn_seq`) and cached partial-replay bases (`key_turn_seq`), while Step 1 requires a no-op `jump_to_turn(current_turn_seq)` to leave recency untouched.
  2. Partial-replay base promotion and failing-jump non-promotion are verified, but no test checks eviction order after an exact cache hit (allowing FIFO-on-hit bugs) or after a no-op `jump_to_turn(0)` (allowing accidental promotion of `0` above `latest`).
* **Recommended Tests**:
  1. Add a tight-budget LRU hit-promotion test on `[0, 1, 2, 3, 5]` with `budget_five` (initial recency `5 > 0 > 3 > 2 > 1`) that calls `jump_to_turn(1)` (exact hit promoting `1` above `2`), then `jump_to_turn(4)` (miss from base `3` triggering eviction), and asserts `jump_to_turn(1)` hits while `jump_to_turn(2)` misses.
  2. In Probe 3 (`[0, 2, 5]`, `budget_three`, initial cursor `0`, recency `5 > 0 > 2`), call no-op `jump_to_turn(0)` before `jump_to_turn(3)` to prove no-op does not promote `0` above `5` (`0` is still evicted and `5` still hits).

### [🟡 Major] TEST-004: [EARLIER-ROUND MISS] Step 13 `turn_owner_mismatch_on_load` Bundles `side_id` and `major_power_id` Mismatches, Masking the Power Check
* **Location**: `crates/match_protocol/tests/staff_dispatches.rs:322-334` (`save_container_step_13_rejects_corrupt_dispatch_attribution_sequence_and_bounds`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        (
            "turn_owner_mismatch_on_load",
            json!([make_dispatch(
                1,
                1,
                1,
                "axis",
                "germany",
                "germany_high_command",
                "stage_strategic",
                "WrongOwner"
            )]),
        ),
  ```
* **What's Wrong**:
  1. On UK's Turn 1 (`active_side = Allies`, `active_power = "uk"`), injecting `"axis"` / `"germany"` violates both `side_id == record.active_side` and `major_power_id == record.active_power` simultaneously.
  2. Unlike write-side `sealed_turn_owner_mismatch` (line 214, using `"allies"` / `"usa"`), a Step 13 load implementation that checks only `dispatch.side_id == record.active_side` and omits `dispatch.major_power_id == record.active_power` still passes green while silently accepting cross-power same-side dispatches on load.
* **How to Fix**:
  1. Update `turn_owner_mismatch_on_load` (or add a dedicated `same_side_turn_owner_power_mismatch_on_load` case) using `side_id = "allies"` and `major_power_id = "usa"` on UK's Turn 1 so Step 13's `major_power_id == record.active_power` check is verified unmasked.

### [🟡 Major] TEST-005: Cross-File Copy-Pasted Checkpoint-Subsetting Helper (and Inline Repeat)
* **Location**: `crates/match_protocol/tests/replay_session.rs:58-72` (`repack_sparse_checkpoints_save`), `crates/match_protocol/tests/wasm_parity.rs:115-129` (`repack_sparse_parity_save`), `crates/match_protocol/tests/replay_session.rs:863-868` (`replay_session_failing_jump_does_not_touch_base_key_recency`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  fn repack_sparse_checkpoints_save(
      base_header: &Value,
      base_body: &Value,
      kept_turns: &[usize],
  ) -> Vec<u8> {
      let mut header_json = base_header.clone();
      let mut body_json = base_body.clone();
      let kept_checkpoints: Vec<Value> = kept_turns
          .iter()
          .map(|&turn_index| body_json["checkpoints"][turn_index].clone())
          .collect();
      body_json["checkpoints"] = Value::Array(kept_checkpoints);
      header_json["retained_checkpoint_count"] = json!(kept_turns.len());
      repack_save_container(&mut header_json, &body_json, true)
  }
  ```
* **What's Wrong**:
  1. `wasm_parity.rs:115-129` duplicates the exact same 15-line body under `repack_sparse_parity_save`, and `replay_session_failing_jump_does_not_touch_base_key_recency` (`replay_session.rs:863-868`) repeats the same checkpoint-filtering and `retained_checkpoint_count` update inline.
  2. Breaches `AGENTS.md` Layout rules: "Code used by more than one module lives in a shared module. Never copy a helper." and "Do not repeat a block of logic. Factor it into one function." (Both files already import save-framing helpers from `tests/common/save_codec.rs`.)
* **How to Fix**:
  1. Move a shared `retain_checkpoints(header_json: &mut Value, body_json: &mut Value, kept_turns: &[usize])` helper (and optionally `repack_sparse_checkpoints_save` built on top of it) into `crates/match_protocol/tests/common/save_codec.rs` alongside `repack_save_container`.
  2. Replace both local `repack_sparse_*` functions and the inline block at `replay_session.rs:863-868` with calls to the shared helper.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-006 | `tests/session_lifecycle_and_privacy.rs:27-171,335-404` | Deferred carryover Nit (prior `TEST-014`, untouched file): two identifiers abbreviate `victory_points` as `vp`. | Optionally rename to `expected_victory_points` and `end_turn_and_direct_mutator_failures_preserve_pending_steps_and_stage2_victory_points_mapping`. |
| TEST-007 | `src/unit_tests/fixtures.rs:78-326` | Deferred carryover Nit (prior `TEST-015`, untouched file): 249-line declarative `minimal_two_power_bundle` fixture spans multiple screens. | Optionally extract `minimal_factions`, `minimal_oob`, and `minimal_roles` helper builders. |

### Pre-Existing (Untouched, Non-Blocking)

None — all 19 target test files are `new_in_cut`.
