---
sdd_report_id: TAR-match_protocol
sdd_subsystem_id: match_protocol
review_dispatch: "rolling; peak 3/4; eligible 3; workload"
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/match_protocol/tests/common/mod.rs
---

# Test Audit Report: `match_protocol` (Iteration 4)

## Audit Summary

* **Verdict**: `APPROVED` (**0** `🔴 Blocker`, **1** active `🟡 Major`, **0** active `🟢 Nit` + **2** deferred carryover `🟢 Nit`)
  * All **5** Iteration 3 active findings (`TEST-001` through `TEST-005`) are **RESOLVED** and verified by all relevant specialist auditors. Zero Blockers and zero spec conflicts/ambiguities remain.
  * Active finding breakdown (all 19 target test files are `new_in_cut`): **0** in-delta/called-helper findings, and **1** `🟡 Major` `[EARLIER-ROUND MISS]` (`TEST-001`).
  * Per synthesis verdict rules (`BlockerCount == 0`), `test_audit_verdict` is `APPROVED`; `TEST-001` is recorded as a non-blocking `🟡 Major` gap for optional hardening or a follow-up test pass.
* **Design Contract**: `docs/openspec/specs/match_protocol/design.md` (`G-1`–`G-7`, `INV-1`–`INV-6`; pure-Rust deterministic cut; `Eval Scope: None`)
* **Repo Rules**: `AGENTS.md` + `DefaultRules` (applied to `sdd_egm_code_auditor_test_maintainability`; breaches capped at `🟡 Major`)
* **Pruned / Carryover Tiers**:
  * `sdd_egm_code_auditor_eval_rigor`: 🟢 FAST_PASS: No eval files to audit
  * `sdd_egm_code_auditor_practical_verification`: 🟢 FAST_PASS (Carryover): Unchanged verification strategy
  * Unchanged carryover files (outside `active_test_files`): `crates/match_protocol/src/unit_tests/mod.rs`, `crates/match_protocol/src/unit_tests/fixtures.rs` (deferred Nit carried forward as `TEST-003`), `crates/match_protocol/src/unit_tests/internal_contracts.rs`, `crates/match_protocol/tests/common/records.rs`, `crates/match_protocol/tests/common/scenario.rs`, `crates/match_protocol/tests/common/synthetic.rs`, `crates/match_protocol/tests/protocol_steps_and_errors.rs`, `crates/match_protocol/tests/save_container_framing_and_header.rs`, `crates/match_protocol/tests/checkpoint_retention_and_recovery.rs`, `crates/match_protocol/tests/memory_envelopes.rs`, `crates/match_protocol/tests/session_lifecycle_and_privacy.rs` (deferred Nit carried forward as `TEST-002`), `crates/match_protocol/tests/pbem_bundles_and_hash_chain.rs`.
* **Dispatch & Compaction**:
  * `ReviewDispatch`: `rolling; peak 3/4; eligible 3; workload`
  * Active auditors: `sdd_egm_code_auditor_test_rigor`, `sdd_egm_code_auditor_test_maintainability`, `sdd_egm_code_auditor_test_fidelity` — all 3 completed and explicitly reported `compacted: false`.
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: 1/7 active test files (`crates/match_protocol/tests/common/mod.rs`), which is the sole file assigned deterministic `ReadMode: "full"` (`AttachDiff: false`). The other 6 active test files (`cinv3_scanner.rs`, `common/save_codec.rs`, `replay_session.rs`, `save_container_validation.rs`, `staff_dispatches.rs`, `wasm_parity.rs`) had deterministic `ReadMode: "delta"` with `AttachDiff: true`.
* **Clean Lenses**: `sdd_egm_code_auditor_test_maintainability` returned `🟢 PASS` and `sdd_egm_code_auditor_test_fidelity` returned `🟢 PASS`.

---

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-001 | RESOLVED | Replaced masked `broken_chain_hash_without_recompute` with isolated `unmasked_forged_final_chain_hash_digest` and `unmasked_broken_inter_turn_prev_chain_hash_link` using `recompute_save_chain_hashes_from(..., 1)` (`tests/save_container_validation.rs:898-918`, `tests/common/save_codec.rs:202-263`). |
| TEST-002 | RESOLVED | Added grammar-valid `MatchSession::new(scenario, "sk-matchsecret1", 753)` asserting `MatchProtocolErrorCode::CredentialRejected` (`tests/cinv3_scanner.rs:283-288`). |
| TEST-003 | RESOLVED | Added `replay_session_exact_hit_promotes_entry_recency_above_untouched_peers` and no-op `jump_to_turn(0)` non-promotion check in reverse-priority probes (`tests/replay_session.rs:481-567`). |
| TEST-004 | RESOLVED | Added `same_side_cross_power_owner_mismatch_on_load` (`"allies"` / `"usa"` on UK's Turn 1) isolating Step 13 `major_power_id` owner verification (`tests/staff_dispatches.rs:335-347`). |
| TEST-005 | RESOLVED | Extracted shared `retain_checkpoints` and `repack_sparse_checkpoints_save` in `tests/common/save_codec.rs` (re-exported via `tests/common/mod.rs`) and replaced duplicate helpers and inline slicing across `replay_session.rs`, `save_container_validation.rs`, and `wasm_parity.rs`. |
| TEST-006 | HONORED (DEFERRED) | Untouched carryover file `tests/session_lifecycle_and_privacy.rs` (`vp` abbreviations); carried forward as `TEST-002`. |
| TEST-007 | HONORED (DEFERRED) | Untouched carryover file `src/unit_tests/fixtures.rs` (`minimal_two_power_bundle` split); carried forward as `TEST-003`. |

---

## Finding Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🟡 Major | `test_rigor` | `tests/staff_dispatches.rs:374-398` | [EARLIER-ROUND MISS] Step 13 load sequence check omits decreasing order |
| TEST-002 | 🟢 Nit | `test_maintainability` | `tests/session_lifecycle_and_privacy.rs:27-171,335-404` | Deferred carryover Nit: two abbreviated vp names |
| TEST-003 | 🟢 Nit | `test_maintainability` | `src/unit_tests/fixtures.rs:78-326` | Deferred carryover Nit: optional split of 249-line fixture |

---

## Major Findings

### [🟡 Major] TEST-001: [EARLIER-ROUND MISS] Step 13 Load Sequence Monotonicity Missing Decreasing-Order Boundary Case
* **Location**: `crates/match_protocol/tests/staff_dispatches.rs:374-398` (`save_container_step_13_rejects_corrupt_dispatch_attribution_sequence_and_bounds`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
                    "Two"
                ),
                make_dispatch(
                    2,
                    1,
  ```
* **Coverage Gap**:
  1. While live `record_staff_dispatch` tests both `duplicate_sequence` (`10 -> 10`) and `decreasing_sequence` (`10 -> 9`), the Step 13 `SaveContainer` load table only covers `non_monotonic_sequence_on_load` with duplicate sequences `[2, 2]` and omits a strictly decreasing pair `[2, 1]`.
  2. A defective Step 13 implementation that validates `sequence` uniqueness via a `BTreeSet<u32>` (mirroring Step 12's `memory_envelopes` uniqueness check) or checks `dispatch.sequence != previous_sequence` instead of strictly ascending `dispatch.sequence > previous_sequence` passes green, allowing out-of-order dispatches (`[2, 1]`) to load and corrupt subsequent live monotonicity checks.
* **Recommended Tests**:
  1. Add a `decreasing_sequence_on_load` case to `cases` in `save_container_step_13_rejects_corrupt_dispatch_attribution_sequence_and_bounds` with valid Turn-1 UK dispatches ordered `[sequence: 2, sequence: 1]` and assert `MatchProtocolErrorCode::InvalidBoundary`, verifying both `==` and `<` violate the strictly ascending `>` rule (`design.md` §2.2.2 and §2.4 Step 13).

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-002 | `tests/session_lifecycle_and_privacy.rs:27-171,335-404` | Deferred carryover Nit (Iteration 3 `TEST-006`, untouched file): two identifiers abbreviate `victory_points` as `vp`. | Optionally rename to `expected_victory_points` and `end_turn_and_direct_mutator_failures_preserve_pending_steps_and_stage2_victory_points_mapping`. |
| TEST-003 | `src/unit_tests/fixtures.rs:78-326` | Deferred carryover Nit (Iteration 3 `TEST-007`, untouched file): 249-line declarative `minimal_two_power_bundle` fixture spans multiple screens. | Optionally extract `minimal_factions`, `minimal_oob`, and `minimal_roles` helper builders. |

### Pre-Existing (Untouched, Non-Blocking)

None — all 19 target test files are `new_in_cut`.
