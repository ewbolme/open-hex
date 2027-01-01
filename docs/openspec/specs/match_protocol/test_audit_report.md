---
sdd_report_id: TAR-match_protocol
sdd_subsystem_id: match_protocol
review_dispatch: "rolling; peak 4/4; eligible 4; workload"
test_audit_verdict: ESCALATE_SPEC_CONFLICT
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/match_protocol/tests/checkpoint_retention_and_recovery.rs
  - crates/match_protocol/tests/cinv3_scanner.rs
  - crates/match_protocol/tests/common/mod.rs
  - crates/match_protocol/tests/common/records.rs
  - crates/match_protocol/tests/common/save_codec.rs
  - crates/match_protocol/tests/common/scenario.rs
  - crates/match_protocol/tests/common/synthetic.rs
  - crates/match_protocol/tests/memory_envelopes.rs
  - crates/match_protocol/tests/pbem_bundles_and_hash_chain.rs
  - crates/match_protocol/tests/protocol_steps_and_errors.rs
  - crates/match_protocol/tests/replay_session.rs
  - crates/match_protocol/tests/save_container_validation.rs
  - crates/match_protocol/tests/session_lifecycle_and_privacy.rs
  - crates/match_protocol/tests/staff_dispatches.rs
  - crates/match_protocol/tests/wasm_parity.rs
---

# Test Audit Report: `match_protocol` (Iteration 2)

## Audit Summary

* **Verdict**: `ESCALATE_SPEC_CONFLICT` (**2** `🔴 Blocker`, **11** `🟡 Major`, **1** active `🟢 Nit` + **1** carryover `🟢 Nit`)
  * Two `🔴 Blocker` findings from `sdd_egm_code_auditor_test_fidelity` are explicitly tagged `SPEC_AMBIGUITY`, requiring upstream `docs/openspec/specs/match_protocol/design.md` clarification (or relaxed test assertions) before proceeding: `TEST-001` (`MatchSession::end_turn` in `Stage2Strategic`) and `TEST-002` (`SaveContainer` Step 11 `non_contiguous_turn_seq`).
  * Active `🟡 Major` breakdown (all files are `new_in_cut`): **4** in-delta / Iteration-1-partial (`TEST-003`, `TEST-011`, `TEST-012`, `TEST-013`) and **7** `[EARLIER-ROUND MISS]` (`TEST-004`–`TEST-010`).
* **Design Contract**: `docs/openspec/specs/match_protocol/design.md` (pure-Rust deterministic cut; `Eval Scope: None`)
* **Repo Rules**: `AGENTS.md` + `DefaultRules` (applied to `sdd_egm_code_auditor_test_maintainability`; breaches capped at `🟡 Major`)
* **Pruned / Carryover Tiers**:
  * `sdd_egm_code_auditor_eval_rigor`: 🟢 FAST_PASS: No eval files to audit
  * Unchanged carryover files (outside `active_test_files`): `crates/match_protocol/src/unit_tests/mod.rs`, `crates/match_protocol/src/unit_tests/fixtures.rs`, `crates/match_protocol/src/unit_tests/internal_contracts.rs` (Iteration 1 `TEST-033` carried forward as `TEST-015`).
* **Dispatch & Compaction**:
  * `ReviewDispatch`: `rolling; peak 4/4; eligible 4; workload` (`practical_verification` re-dispatched because `BuildPlan` updated to resolve Iteration 1 `TEST-026`).
  * Active auditors: `sdd_egm_code_auditor_test_rigor`, `sdd_egm_code_auditor_test_maintainability`, `sdd_egm_code_auditor_test_fidelity`, `sdd_egm_code_auditor_practical_verification` — all 4 reported `compacted: false`.
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: 15/16 active test files cleanly audited in `full` mode (`crates/match_protocol/tests/save_container_framing_and_header.rs` excluded because its deterministic `ReadMode` was `"delta"` with `AttachDiff: true`).
* **Practical Verification**: `sdd_egm_code_auditor_practical_verification` returned `🟢 PASS` (`TEST-026` **RESOLVED**).

---

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-001 | RESOLVED | All 23 `SimulationEngine` methods tested on `RecordingSimulationEngine` (`session_lifecycle_and_privacy.rs:177-329`). |
| TEST-002 | PARTIAL | 5-checkpoint seeding, skip-and-continue, target-only, and pinned `wasm32` digests fixed; `4 > 2 > 0` recency counterexample and 1-entry `0`-before-`latest` gap remain (`TEST-003`). |
| TEST-003 | RESOLVED | `forged_genesis_frame` builds valid `WorldState::from_checkpoint` Turn-0 state with recomputed genesis `chain_hash` (`save_container_validation.rs:459-494`). |
| TEST-004 | RESOLVED | True duplicate-key shadowing, Step 7 body scan/fallthrough, and Step 4 header identifier/`CINV-3` checks added (`cinv3_scanner.rs:53-61`, `save_container_validation.rs:114-212`, `save_container_framing_and_header.rs:296-347`). |
| TEST-005 | RESOLVED | Passing depth updated to `127` brackets; `depth_128` and `depth_129` assert `SerializationError` (`cinv3_scanner.rs:174-205`). |
| TEST-006 | RESOLVED | Step 10 interior checks, Step 9 `[0, 1, 1, 3]`/memory-count/Turn-0 chain, and stripped Step 11 checks added (see new `TEST-002`, `TEST-004`, `TEST-005`). |
| TEST-007 | RESOLVED | Isolated Step 7 guards, 6-field `IdempotencyConflict`, Step 1 JSON poison precedence, all 4 versions, `campaign_turn`/`active_side`, and 18-turn pruning added (`pbem_bundles_and_hash_chain.rs:348-793`). |
| TEST-008 | RESOLVED | Negative `seal_terminal_turn` guards, pending-step preservation, post-seal/Turn-0 locks, exact VP, distinct FoW, and `UnknownSide` added (see new `TEST-001` `SPEC_AMBIGUITY`). |
| TEST-009 | RESOLVED | Step 13 byte-caps/`CINV-3`/power-side, `model_id`/`match_id` scans, and benign `@`/substring-key controls added (`staff_dispatches.rs:319-475`, `cinv3_scanner.rs:76-82,146-166,355-426`). |
| TEST-010 | RESOLVED | `from_save_bytes` dispatches/memories/distinct FoW, Turn-0 deduplication/stepping, and corrupt-save checks added (`replay_session.rs:190-332`). |
| TEST-011 | RESOLVED | `missing_end_turn_no_victory` computes genuine post-`EntrenchUnit` `WorldStateHash` via `TurnEngine` (`pbem_bundles_and_hash_chain.rs:412-444`). |
| TEST-012 | RESOLVED | `tests/common/` split into `mod.rs`, `records.rs`, `save_codec.rs`, `scenario.rs`, and `synthetic.rs` with shared step-replay helpers. |
| TEST-013 | RESOLVED | Extracted `recompute_save_chain_hashes` into `tests/common/save_codec.rs:179-230` and reused in both files. |
| TEST-014 | RESOLVED | `pbem_bundles_and_hash_chain.rs` split into 10 focused/table-driven tests (new naming issue reported as `TEST-011`). |
| TEST-015 | PARTIAL | `replay_session.rs` split into 10 tests, but the seeding test grew to 105 lines bundling 3 behaviors (`TEST-013`; `wasm_parity.rs` similarly flagged in `TEST-012`). |
| TEST-016 | RESOLVED | `save_container_validation.rs` split into 12 focused/table-driven tests. |
| TEST-017 | RESOLVED | `cinv3_scanner.rs` split into 6 focused/table-driven tests. |
| TEST-018 | RESOLVED | `session_lifecycle_and_privacy.rs` split into 8 focused tests. |
| TEST-019 | RESOLVED | `protocol_steps_and_errors.rs` split into 3 focused/table-driven tests. |
| TEST-020 | RESOLVED | `checkpoint_retention_and_recovery.rs` split into 5 focused/table-driven tests. |
| TEST-021 | RESOLVED | `staff_dispatches.rs` split into 6 focused/table-driven tests. |
| TEST-022 | RESOLVED | `memory_envelopes.rs` split into 7 focused/table-driven tests. |
| TEST-023 | RESOLVED | All 7 abbreviated `cp*` locals in `replay_session.rs` renamed to `checkpoint_*`. |
| TEST-024 | RESOLVED | All 3 abbreviated `cp*` locals in `wasm_parity.rs` renamed to `checkpoint_*`. |
| TEST-025 | RESOLVED | All 3 abbreviated `*_rev` locals in `session_lifecycle_and_privacy.rs` renamed to `*_revision`. |
| TEST-026 | RESOLVED | `BuildPlan` item 3 explicitly names `cargo test --target wasm32-unknown-unknown -p match_protocol`. |
| TEST-027 | RESOLVED | `StaffDispatchRecord` and `DispatchProvenance` unknown-field test rows split in `save_container_validation.rs`. |
| TEST-028 | RESOLVED | `set_memory_envelope_json` covers cross-side `InvalidBoundary`, `MemoryDigestMismatch`, and `IncompatibleVersion`. |
| TEST-029 | RESOLVED | Exact LRU budgets replace magic `+ 64` / `+ 512` headroom in `replay_session.rs` and `wasm_parity.rs`. |
| TEST-030 | RESOLVED | Abbreviated `dup` locals renamed in `pbem_bundles_and_hash_chain.rs`. |
| TEST-031 | RESOLVED | Unused `memory_schema_version_v1()` and `UnpackedSaveContainer::header_json` removed from `tests/common/`. |
| TEST-032 | RESOLVED | Dead `let _ =` warning-suppression bindings removed from `replay_session.rs`. |
| TEST-033 | HONORED (DEFERRED) | Unchanged carryover file `src/unit_tests/fixtures.rs` outside `active_test_files`; carried forward as `TEST-015`. |

---

## Finding Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🔴 Blocker | `test_fidelity` | `tests/session_lifecycle_and_privacy.rs:365-371` | SPEC_AMBIGUITY: Stage-2 end_turn error code unpinned in design |
| TEST-002 | 🔴 Blocker | `test_fidelity` | `tests/save_container_validation.rs:850-855` | SPEC_AMBIGUITY: Step 11 non_contiguous_turn_seq error code unpinned in design |
| TEST-003 | 🟡 Major | `test_rigor` | `tests/replay_session.rs:365-442`, `tests/wasm_parity.rs:258-336` | LRU recency probes admit 4>2>0; 1-entry 0-before-latest untested |
| TEST-004 | 🟡 Major | `test_rigor` | `tests/save_container_validation.rs:402-406` | [EARLIER-ROUND MISS] Step 9 turn-zero masked; missing latest endpoint untested |
| TEST-005 | 🟡 Major | `test_rigor` | `tests/save_container_validation.rs:868-879` | [EARLIER-ROUND MISS] Step 11 turn_records[0] genesis anchor links untested |
| TEST-006 | 🟡 Major | `test_rigor` | `tests/save_container_validation.rs:50-56` | [EARLIER-ROUND MISS] Step 3 tests null key, not omitted key |
| TEST-007 | 🟡 Major | `test_rigor` | `tests/cinv3_scanner.rs:265-294`, `tests/save_container_framing_and_header.rs:296-347` | [EARLIER-ROUND MISS] Missing match_id/idempotency_key separator split and empty key |
| TEST-008 | 🟡 Major | `test_rigor` | `tests/pbem_bundles_and_hash_chain.rs:172-180` | [EARLIER-ROUND MISS] Applied import skips local sealed staff_dispatches check |
| TEST-009 | 🟡 Major | `test_rigor` | `tests/replay_session.rs:678-742` | [EARLIER-ROUND MISS] jump_to_turn omits intermediate hash, campaign_turn, recency atomicity |
| TEST-010 | 🟡 Major | `test_rigor` | `tests/staff_dispatches.rs:176-241` | [EARLIER-ROUND MISS] record_staff_dispatch omits open-turn campaign_turn mismatch test |
| TEST-011 | 🟡 Major | `test_maintainability` | `tests/pbem_bundles_and_hash_chain.rs:383-598` | Closure parameter b (16x) and temp_engine violate AGENTS.md |
| TEST-012 | 🟡 Major | `test_maintainability` | `tests/wasm_parity.rs:221-356` | 136-line wasm_parity LRU test bundles three distinct behaviors |
| TEST-013 | 🟡 Major | `test_maintainability` | `tests/replay_session.rs:338-442` | 105-line replay_session seeding test bundles three distinct behaviors |
| TEST-014 | 🟢 Nit | `test_maintainability` | `tests/session_lifecycle_and_privacy.rs:27-171,335-404` | Two abbreviated vp names in session_lifecycle_and_privacy.rs |
| TEST-015 | 🟢 Nit | `test_maintainability` | `src/unit_tests/fixtures.rs:78-326` | Carryover Nit: optional split of 249-line minimal_two_power_bundle fixture |

---

## Blocker Findings

### [🔴 Blocker] TEST-001: `SPEC_AMBIGUITY`: `MatchSession::end_turn` in `Stage2Strategic` Over-Constrains Unpinned Error Code (`InvalidBoundary` vs `EngineError`)
* **Location**: `crates/match_protocol/tests/session_lifecycle_and_privacy.rs:365-371` (`end_turn_and_direct_mutator_failures_preserve_pending_steps_and_stage2_vp_mapping`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
    assert_eq!(
        session
            .end_turn("stage2-end-turn")
            .expect_err("end_turn in Stage 2 must fail InvalidBoundary")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
  ```
* **What's Wrong**:
  1. `docs/openspec/specs/match_protocol/design.md` §2.2.5 explicitly pins `Fow(StageViolation) -> InvalidBoundary` for `MatchSession::victory_points()` and explicit `FowError` mappings for `ReplayObserverSession::load_replay_snapshot`, but never pins that mapping (nor `stage() != Stage2Strategic`) for `MatchSession::end_turn`.
  2. `end_turn`'s pre-mutation barrier enumerates only `!is_poisoned()`, `victor().is_none()`, `idempotency_key` (`§2.2.1`) + `CINV-3`, and `current_turn_seq.checked_add(1)`.
  3. A compliant Green-phase implementation that enforces §2.2.5's exact barrier, calls `self.engine.end_turn()`, and maps non-poison `Err(FowError)` to `MatchProtocolErrorCode::EngineError` (matching `crates/match_protocol/src/session.rs:378`) leaves `pending_steps` intact yet fails this write-locked test.
* **How to Fix**:
  1. Either amend `docs/openspec/specs/match_protocol/design.md` §2.2.5 `MatchSession::end_turn` to explicitly pin `stage() != Stage2Strategic` / `FowErrorCode::StageViolation -> InvalidBoundary` (matching `victory_points()`),
  2. Or, if intentionally left unpinned in `design.md`, accept `matches!(code, MatchProtocolErrorCode::InvalidBoundary | MatchProtocolErrorCode::EngineError)` at `session_lifecycle_and_privacy.rs:365-371` while keeping the assertion that `pending_steps` remain intact.

### [🔴 Blocker] TEST-002: `SPEC_AMBIGUITY`: `SaveContainer` Step 11 `non_contiguous_turn_seq` Over-Constrains Unpinned Error Code (`InvalidFormat` vs `InvalidBoundary`)
* **Location**: `crates/match_protocol/tests/save_container_validation.rs:850-855` (`save_container_step_11_rejects_structural_metadata_idempotency_and_chain_errors`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
        (
            "non_contiguous_turn_seq",
            |_, body| body["turn_records"][1]["turn_seq"] = json!(9),
            true,
            MatchProtocolErrorCode::InvalidFormat,
        ),
  ```
* **What's Wrong**:
  1. In `docs/openspec/specs/match_protocol/design.md` §2.4 `SaveContainer` Step 11, every check in the `Notes` column carries an explicit parenthesized error code except `contiguous 1-based 1..=header.turn_seq`, which appears only in the `Check` column without an assigned error code.
  2. `crates/match_protocol/src/error.rs:35` explicitly defines `InvalidBoundary` as covering "sequence boundaries", and `design.md` maps analogous `turn_seq`/sequence violations in `import_turn_bundle` Step 6 and `SaveContainer` Step 13 (`staff_dispatches`) to `InvalidBoundary` (while Step 9 `checkpoints` ascending maps to `InvalidFormat`).
  3. A compliant Green-phase implementation that rejects `record.turn_seq != expected_turn_seq` (`9 != 2`) with `MatchProtocolErrorCode::InvalidBoundary` satisfies `design.md` §2.4 Step 11 verbatim yet fails this write-locked test.
* **How to Fix**:
  1. Either amend `docs/openspec/specs/match_protocol/design.md` §2.4 Step 11 to explicitly pin `contiguous 1-based 1..=header.turn_seq` to `InvalidFormat` (or `InvalidBoundary`),
  2. Or, if left unpinned in `design.md`, accept `matches!(code, MatchProtocolErrorCode::InvalidFormat | MatchProtocolErrorCode::InvalidBoundary)` for `non_contiguous_turn_seq` in `save_container_validation.rs:850-855`.

---

## Major Findings

### [🟡 Major] TEST-003: `ReplaySession` Reverse-Priority Initial Recency Probes Still Admit `4 > 2 > 0` and Omit Single-Entry `0`-Before-`latest` Admission (`TEST-002` Partial)
* **Location**: `crates/match_protocol/tests/replay_session.rs:365-442` (`replay_session_seeding_enforces_endpoint_first_admission_and_reverse_priority_recency`), `crates/match_protocol/tests/wasm_parity.rs:258-336` (`wasm_replay_session_constrained_lru_eviction_matches_native_parity`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    // Probe A (proves 4 > 2): jump_to_turn(1) touches base key 0 (making 0 > 4 > 2) -> evicts 2.
    let mut recency_probe_a =
        ReplaySession::from_save_bytes(scenario.clone(), &sparse_save, exact_three_budget)
            .expect("probe A");
  ```
* **What's Wrong**:
  1. Probe A (`jump_to_turn(1)`) proves `4 > 2` and Probe B (`jump_to_turn(3)`) proves `4 > 0`, but neither probe pits `0` against an interior checkpoint (`2`) without touching one of them. An implementation that seeds `{0, 2, 4}` with naive ascending `SaveBody` recency (`0: ts=1, 2: ts=2, 4: ts=3`, i.e., `4 > 2 > 0`, violating `design.md` §2.2.6 requiring `latest > 0 > descending_interior`) passes both probes green: Probe A touches `0` (`{0:4, 4:3, 2:2}`, evicts `2`); Probe B touches `2` (`{2:4, 4:3, 0:1}`, evicts `0`).
  2. Relative recency between two interior checkpoints (`higher_interior > lower_interior`) is also untested.
  3. No test constrains `max_cache_bytes` to a 1-entry budget where both `0` and `latest` fit individually (`budget = turn4_bytes`, since `turn0_bytes < turn4_bytes`), so seeding `latest` before `0` passes every test.
* **How to Fix**:
  1. Add a 4-checkpoint sparse save `[0, 1, 2, 4]` (or 5-turn `[0, 1, 2, 3, 5]`) with an exact budget fitting all seeded entries: jumping to `4` on `[0, 1, 2, 3, 5]` touches `3`, leaving `{5, 0, 2, 1}` as untouched contenders; asserting `0`, `2`, and `5` hit while `1` misses proves `5 > 1`, `0 > 1`, and `2 > 1` (`higher_interior > lower_interior`). Mirror this probe in `tests/wasm_parity.rs`.
  2. Add a 1-entry budget case (`max_cache_bytes = turn4_bytes` on `[0, 1, 2, 3, 4]`) asserting `entries == 1`, `cached_bytes == turn0_bytes`, and `jump_to_turn(4)` is a cache miss (proving `0` is admitted ahead of `latest`).

### [🟡 Major] TEST-004: [EARLIER-ROUND MISS] Step 9 `checkpoints_missing_turn_zero` Is Masked by `[1, 1, 2, 3]` and Missing `header.turn_seq` Endpoint Is Untested
* **Location**: `crates/match_protocol/tests/save_container_validation.rs:402-406` (`save_container_step_9_enforces_all_header_vs_body_cross_checks`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        (
            "checkpoints_missing_turn_zero",
            |_, body| body["checkpoints"][0]["turn_seq"] = json!(1),
            MatchProtocolErrorCode::InvalidFormat,
        ),
  ```
* **What's Wrong**:
  1. Overwriting index `0` of `[0, 1, 2, 3]` with `1` yields `[1, 1, 2, 3]`, which violates strictly ascending order (`1 < 1` is false). Omitting `checkpoints.first().turn_seq == 0` while checking strictly ascending order still passes this test green.
  2. No test supplies a strictly ascending checkpoint list missing `header.turn_seq` (e.g., `[0, 1, 2]` with `header.turn_seq == 3`, `retained_checkpoint_count == 3`, and matching `latest_state_hash`). Omitting `checkpoints.last().turn_seq == header.turn_seq` allows restoring Turn 2's snapshot as Turn 3's live engine.
* **How to Fix**:
  1. Remove `body["checkpoints"][0]` (leaving strictly ascending `[1, 2, 3]`) and set `header["retained_checkpoint_count"] = json!(3)` for `checkpoints_missing_turn_zero`.
  2. Add `checkpoints_missing_latest_turn_seq`: remove `body["checkpoints"][3]` (leaving `[0, 1, 2]`), set `header["retained_checkpoint_count"] = json!(3)`, and set `header["latest_state_hash"] = body["checkpoints"][2]["state_hash"].clone()`, asserting `InvalidFormat`.

### [🟡 Major] TEST-005: [EARLIER-ROUND MISS] Step 11 `turn_records[0]` Genesis Anchor Links (`prev_chain_hash` and `prev_state_hash`) Are Untested
* **Location**: `crates/match_protocol/tests/save_container_validation.rs:868-879` (`save_container_step_11_rejects_structural_metadata_idempotency_and_chain_errors`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        (
            "broken_chain_hash_without_recompute",
            |_, body| body["turn_records"][0]["chain_hash"] = json!("3".repeat(64)),
            false,
            MatchProtocolErrorCode::HashChainCorrupted,
        ),
        (
            "broken_prev_state_hash_link",
            |_, body| body["turn_records"][1]["prev_state_hash"] = json!("4".repeat(64)),
            true,
            MatchProtocolErrorCode::StateHashMismatch,
        ),
  ```
* **Coverage Gap**:
  1. Only `turn_records[0]["chain_hash"]` (without recomputing) and `turn_records[1]["prev_state_hash"]` (index `1`) are corrupted.
  2. If Step 11 initializes its continuity loop from `turn_records[0].prev_chain_hash` and `turn_records[0].prev_state_hash` instead of anchoring record `0` to `(genesis_chain_hash, header.initial_state_hash)`, a self-consistent forged chain anchored off a fake genesis passes Steps 1–13.
* **Recommended Tests**:
  1. Add `turn_one_prev_chain_hash_not_genesis` (`should_recompute_chain = true`): set `body["turn_records"][0]["prev_chain_hash"] = json!("aa".repeat(32))` and assert `HashChainCorrupted`.
  2. Add `turn_one_prev_state_hash_not_initial` (`should_recompute_chain = true`): set `body["turn_records"][0]["prev_state_hash"] = json!("bb".repeat(32))` and assert `StateHashMismatch`.

### [🟡 Major] TEST-006: [EARLIER-ROUND MISS] Step 3 `missing_memory_schema_version_when_memories_present` Uses Explicit `null` Instead of an Omitted JSON Key
* **Location**: `crates/match_protocol/tests/save_container_validation.rs:50-56` (`save_header_version_matrix_rejects_incompatible_versions`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        (
            "missing_memory_schema_version_when_memories_present",
            |header| {
                header["memory_envelope_count"] = json!(1);
                header["memory_schema_version"] = Value::Null;
            },
        ),
  ```
* **What's Wrong**:
  1. `design.md` §2.2.2 requires `Option<T>` decode to accept explicit `null` or absent keys, and §2.4 Step 3 requires returning `IncompatibleVersion` ahead of `deny_unknown_fields` when `memory_envelope_count > 0` without valid `memory_schema_version`.
  2. Because `"memory_schema_version": null` remains present as a key, a streaming Step 3 visitor that checks `memory_schema_version` only inside its `"memory_schema_version"` match arm (rather than at end-of-map) passes green yet fails to return `IncompatibleVersion` when the key is omitted.
* **How to Fix**:
  1. Keep the explicit-`null` case and add `absent_memory_schema_version_when_memories_present`, removing `"memory_schema_version"` from the JSON object alongside `header["memory_envelope_count"] = json!(1)` and `header["future_field"] = json!(true)`, asserting `IncompatibleVersion`.

### [🟡 Major] TEST-007: [EARLIER-ROUND MISS] Identifier Grammar Tests Omit `match_id` vs `idempotency_key` `:`/`/` Separation and Empty `idempotency_key` Lower Bound
* **Location**: `crates/match_protocol/tests/cinv3_scanner.rs:265-294` (`match_id_and_idempotency_key_enforce_byte_caps_and_cinv3`), `crates/match_protocol/tests/save_container_framing_and_header.rs:296-347` (`save_header_step_4_rejects_bad_identifier_grammar_caps_and_cinv3_secrets`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    assert_eq!(
        MatchSession::new(scenario, "", 753)
            .expect_err("empty match_id")
            .code,
        MatchProtocolErrorCode::InvalidFormat
    );
  ```
* **Coverage Gap**:
  1. `design.md` §2.2.1 assigns `match_id` `^[A-Za-z0-9._-]{1,128}$` (no `:` or `/`) and `idempotency_key` `^[A-Za-z0-9._:/-]{1,128}$` (allows `:` and `/`, rejects `""`).
  2. No negative test puts `:` or `/` in `match_id` (`InvalidFormat`), no positive test passes a legal `idempotency_key` containing `:` and `/`, and no negative test passes `""` as an `idempotency_key` on `end_turn`, `seal_terminal_turn`, `SaveHeader`, or `PbemTurnBundle`.
* **Recommended Tests**:
  1. In `match_id_and_idempotency_key_enforce_byte_caps_and_cinv3` and `save_header_step_4_rejects_bad_identifier_grammar_caps_and_cinv3_secrets`, reject `match_id` containing `:` or `/` (e.g., `"match:1/2"`) with `InvalidFormat`, reject empty `idempotency_key` `""` with `InvalidFormat`, and add a positive control accepting `"match-1:turn/1.0_ok"` as an `idempotency_key`.

### [🟡 Major] TEST-008: [EARLIER-ROUND MISS] `import_turn_bundle` (`Applied`) Does Not Verify Local Sealed `staff_dispatches` Preservation
* **Location**: `crates/match_protocol/tests/pbem_bundles_and_hash_chain.rs:172-180` (`pbem_bundles_match_hash_chain_oracle_exclude_private_state_and_preserve_receiver_locals`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    assert_eq!(
        receiver
            .memory_envelope(&axis_side(), &slug("germany"), MemoryBankKind::Intel)
            .expect("receiver local memory survives"),
        Some(&receiver_memory)
    );
  ```
* **Coverage Gap**:
  1. `design.md` §2.2.5 and §4.3.1 require `import_turn_bundle` (`Applied`) to preserve both local `staff_dispatches` and local `memory_envelopes`.
  2. `receiver` checks only that its local `memory_envelope` survives `Applied` imports; no test records a local sealed `staff_dispatch` prior to an `Applied` import, so clearing `self.staff_dispatches` during commit passes green.
* **Recommended Tests**:
  1. After `receiver` imports Turn 1 (`Applied`), record a local sealed Turn-1 dispatch on `receiver`, import Turns 2 and 3 (`Applied`), and assert `receiver.staff_dispatches_for_side(&allies_side())` still contains that exact dispatch record.

### [🟡 Major] TEST-009: [EARLIER-ROUND MISS] `ReplaySession::jump_to_turn` Omits Intermediate `post_state_hash`, Pre-Turn `campaign_turn`, and Failed-Jump LRU Recency Atomicity Checks
* **Location**: `crates/match_protocol/tests/replay_session.rs:678-742` (`replay_session_failing_replay_jump_preserves_cursor_stats_and_observer_atomically`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        (
            "divergent_post_state_hash",
            make_corrupt_turn2_save(|body| {
                let forged_hash = "de".repeat(32);
                body["turn_records"][1]["post_state_hash"] = json!(forged_hash);
                body["turn_records"][2]["prev_state_hash"] = json!(forged_hash);
            }),
            MatchProtocolErrorCode::StateHashMismatch,
        ),
  ```
* **Coverage Gap**:
  1. **Intermediate `post_state_hash`:** Jumping `1 -> 2` replays only one turn, so verifying only the final target turn's `post_state_hash` passes green when an intermediate turn diverges.
  2. **Pre-turn `campaign_turn` equality:** Only `active_power` mismatch is tested (here and in Step 11 checkpoint alignment at `tests/save_container_validation.rs:896-906`), so omitting `record.campaign_turn == engine.turn()` passes green.
  3. **Failed-jump LRU recency atomicity:** Opening with `DEFAULT_REPLAY_CACHE_BYTES` (16 MiB) never triggers eviction after failure, so mutating base-key `1`'s LRU recency before `replay_steps` goes undetected.
* **Recommended Tests**:
  1. Add `intermediate_turn_divergent_post_state_hash` jumping `0 -> 2` on `[0, 3]` with Turn 1's `post_state_hash` (and Turn 2's `prev_state_hash`) forged while Turn 2's `post_state_hash` stays genuine, asserting `StateHashMismatch`.
  2. Add `mismatched_pre_turn_campaign_turn` (`turn_records[1..=2]` set to `campaign_turn = 2`) asserting `InvalidBoundary` (plus a matching Step 11 checkpoint-aligned `campaign_turn` check in `save_container_validation.rs`).
  3. Add a tight-budget failing-jump check where base key `1` is the LRU victim before `jump_to_turn(2)` fails, then trigger a valid cache-filling miss and assert key `1` is still evicted.

### [🟡 Major] TEST-010: [EARLIER-ROUND MISS] `record_staff_dispatch` Omits an Open-Turn `campaign_turn` Mismatch Negative Test
* **Location**: `crates/match_protocol/tests/staff_dispatches.rs:176-241` (`record_staff_dispatch_rejects_sequence_turn_campaign_side_and_owner_mismatches`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        (
            "campaign_turn_mismatch",
            make_dispatch(
                11,
                1,
                2,
                "allies",
                "uk",
                "uk_high_command",
                "stage_strategic",
                "CT2",
            ),
        ),
  ```
* **Coverage Gap**:
  1. `design.md` §2.2.2 validates `campaign_turn` on two branches: sealed turns (`turn_records[turn_seq - 1].campaign_turn`) and the open turn (`self.turn()`).
  2. `campaign_turn_mismatch` exercises only the sealed branch (`turn_seq == 1`), while `open_turn_owner_mismatch` (`turn_seq == 2`) uses valid `campaign_turn == 1`. Omitting the open-turn `dispatch.campaign_turn == self.turn()` check passes green.
* **Recommended Tests**:
  1. Add `open_turn_campaign_turn_mismatch` (`sequence = 11, turn_seq = 2, campaign_turn = 2, "allies", "usa"`) asserting `MatchProtocolErrorCode::InvalidBoundary`.

### [🟡 Major] TEST-011: Single-Letter Closure Parameter `b` (16x) and `temp_engine` Violate `AGENTS.md` Naming Rules
* **Location**: `crates/match_protocol/tests/pbem_bundles_and_hash_chain.rs:383-598` (`import_turn_bundle_steps_3_through_8_reject_invalid_bundles_with_zero_mutation`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  let mut temp_engine =
      TurnEngine::from_static_scenario(scenario.clone(), 771).expect("temp oracle engine");
  ...
  (
      "step3_schema_version",
      mutate_turn2(|b| b.header.schema_version = "2.0".to_owned(), false),
      MatchProtocolErrorCode::IncompatibleVersion,
  ),
  ```
* **What's Wrong**:
  1. Violates `AGENTS.md` Names rules in 17 places inside one function: `temp_engine` abbreviates `temporary`, and 16 closures in `cases` use single-letter non-loop-index parameter `b`.
* **How to Fix**:
  1. Rename `temp_engine` to `oracle_engine` (and update its expect string) and rename every `|b|` closure parameter to `|bundle|`.

### [🟡 Major] TEST-012: Multi-Behavior 136-Line LRU Parity Test Bundles Three Distinct Behaviors
* **Location**: `crates/match_protocol/tests/wasm_parity.rs:221-356` (`wasm_replay_session_constrained_lru_eviction_matches_native_parity`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  // 1. Endpoint-first constrained seeding on 5-checkpoint save [0, 1, 2, 3, 4] with 2-entry cap.
  let two_entry_budget = turn0_bytes + turn4_bytes;
  ...
  // 2. Reverse-priority initial recency (4 > 0 > 2) on sparse save [0, 2, 4] with exact budget.
  ...
  // 3. Target-only admission on [0, 4]: jumping 0 -> 3 caches only 3, leaving 1 a miss.
  ```
* **What's Wrong**:
  1. Spans 136 lines (multiple screens) and bundles three distinct LRU behaviors—endpoint-first 2-entry seeding, reverse-priority recency probes, and target-only admission—violating `AGENTS.md` ("One behavior per test", "Keep functions short enough to read on one screen").
* **How to Fix**:
  1. Extract a small `build_lru_parity_fixture()` helper returning the scenario, `header_json`, `body_json`, and `full_save` after checking `EXPECTED_LRU_SNAPSHOT_BYTES`/`EXPECTED_LRU_STATE_HASHES`, then split into three focused tests preserving all pinned constants and adding the stronger `TEST-003` probes.

### [🟡 Major] TEST-013: Multi-Behavior 105-Line Seeding Test Bundles Three Distinct Budget/Recency Scenarios
* **Location**: `crates/match_protocol/tests/replay_session.rs:338-442` (`replay_session_seeding_enforces_endpoint_first_admission_and_reverse_priority_recency`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  // 1. 5-checkpoint save [0, 1, 2, 3, 4] with exact 2-snapshot budget -> admits 0 and 4 only.
  let budget_two = turn0_bytes + turn4_bytes;
  ...
  // 2. 5-checkpoint save [0, 1, 2, 3, 4] with exact 3-snapshot budget -> admits 0, 4, and 3.
  ...
  // 3. Reverse-priority initial recency (4 > 0 > 2) on sparse save [0, 2, 4] with exact budget.
  ```
* **What's Wrong**:
  1. Spans 105 lines and bundles 2-snapshot endpoint-first admission, 3-snapshot descending admission, and sparse-save reverse-priority recency probes in one method, violating `AGENTS.md` ("One behavior per test", "Keep functions short enough to read on one screen").
* **How to Fix**:
  1. Extract the 5-checkpoint save and snapshot byte-size setup into a small local helper and split into focused one-screen tests (endpoint-first 2- & 3-snapshot constrained seeding, 1-entry `0`-before-`latest` admission, and reverse-priority initial recency probes covering `TEST-003`).

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-014 | `tests/session_lifecycle_and_privacy.rs:27-171,335-404` | Two identifiers abbreviate `victory_points` as `vp` (`expected_vp` and `..._stage2_vp_mapping`). | Rename to `expected_victory_points` and `end_turn_and_direct_mutator_failures_preserve_pending_steps_and_stage2_victory_points_mapping`. |
| TEST-015 | `src/unit_tests/fixtures.rs:78-326` | Carryover Nit (Iteration 1 `TEST-033`, untouched file): 249-line declarative `minimal_two_power_bundle` fixture spans multiple screens. | Optionally extract `minimal_factions`, `minimal_oob`, and `minimal_roles` helper builders. |

### Pre-Existing (Untouched, Non-Blocking)

None — all 19 target test files are `new_in_cut`.
