---
sdd_report_id: CCR-tactical_executor
sdd_subsystem_id: tactical_executor
sdd_status: OK
sdd_code_verdict: APPROVED
active_agents:
  - sdd_egm_code_auditor_authenticity
  - sdd_egm_code_auditor_security
  - sdd_egm_code_auditor_runtime_resilience
  - sdd_egm_code_auditor_general
  - sdd_egm_code_auditor_contract_readability
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/tactical_executor/src/executor/air_phase.rs
  - crates/tactical_executor/src/executor/ground_phase.rs
  - crates/tactical_executor/src/executor/hq_phase.rs
  - crates/tactical_executor/src/executor/naval_phase.rs
  - crates/tactical_executor/src/host.rs
  - crates/tactical_executor/src/host/stdio.rs
  - crates/tactical_executor/src/pathfinding/land.rs
  - crates/tactical_executor/src/pathfinding/sea.rs
  - crates/tactical_executor/src/protocol_abi.rs
  - crates/tactical_executor/src/validation.rs
  - crates/tactical_executor/src/validation/naval.rs
iteration: 2
---

# Code Critic Swarm Report: `tactical_executor` (Iteration 2 — Repair Re-Audit)

## 1. Executive Summary

* **Verdict**: `APPROVED` (`0` Blocker, `0` Major, `1` Nit)
* **Swarm Status**: `OK` (`5` dispatched critics completed with zero dropouts; `2` GenAI/prompt lenses pruned upstream as `FAST_PASS`)
* **Active Finding Breakdown**:
  * **In-Delta / Repair Findings**: `1` (`0` Blocker, `0` Major, `1` Nit — `CODE-019`, an abbreviated helper struct name `NavalDedupClaims` introduced during the Iteration 2 `CODE-011` refactoring).
  * **`[EARLIER-ROUND MISS]` Findings**: `0`
  * **`[PRE-EXISTING]` (Untouched Brownfield) Observations**: `0`
* **Prior-Finding Closure (`Iteration 1 -> Iteration 2`)**: All `18/18` Iteration 1 findings are accounted for one-to-one: `17` accepted findings (`CODE-001`, `CODE-002`, `CODE-004`–`CODE-018`) are independently verified `RESOLVED` against current code, diffs, and tests, and `1` deferred brownfield finding (`CODE-003`) is `HONORED` and excluded from active counts and verdict.
* **Context Compaction & Audit Cleanliness**:
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: `11/11` files audited in `full` mode this round completed cleanly with `compacted: false` across all 5 dispatched critics (`air_phase.rs`, `ground_phase.rs`, `hq_phase.rs`, `naval_phase.rs`, `host.rs`, `host/stdio.rs`, `pathfinding/land.rs`, `pathfinding/sea.rs`, `protocol_abi.rs`, `validation.rs`, `validation/naval.rs`). The `3` files audited in `delta` mode (`dto/transport.rs`, `xtask/src/filesystem.rs`, `xtask/src/lib.rs`) are excluded from this round's `CleanFullAuditedFiles` list and retain their Iteration 1 clean marks with zero compactions or dropouts.
* **Overview**: All 14 modified production files and 4 modified test files (`+966/-0` strictly additive lines with zero deleted assertions, weakened bounds, or mock traps) cleanly close every accepted behavioral, security, test-coverage, readability, and naming finding from Iteration 1 while preserving exact deterministic behavior, panic-free runtime resilience, cross-file caller contracts, and dual-emitted `PROTOCOL_ABI_VERSION` parity.

### Lens Coverage Summary

| Critic Lens | Dispatch Mode | Compaction | Active Findings | Status |
| :--- | :--- | :--- | :--- | :--- |
| `authenticity` (`sdd_egm_code_auditor_authenticity`) | Dispatched (`11 full` + `3 delta` prod, `4` modified / `12` target test files) | `false` | `0` | `🟢 PASS` |
| `security` (`sdd_egm_code_auditor_security`) | Dispatched (`11 full` + `3 delta` prod files) | `false` | `0` | `🟢 PASS` |
| `runtime_resilience` (`sdd_egm_code_auditor_runtime_resilience`) | Dispatched (`11 full` + `3 delta` prod files) | `false` | `0` | `🟢 PASS` |
| `general` (`sdd_egm_code_auditor_general`) | Dispatched (`11 full` + `3 delta` prod files) | `false` | `0` | `🟢 PASS` |
| `contract_readability` (`sdd_egm_code_auditor_contract_readability`) | Dispatched (`11 full` + `3 delta` prod files) | `false` | `1` Nit | Completed |
| `agentic_security` (`sdd_egm_code_auditor_agentic_security`) | Pruned (`Eval Scope: None`, 0 prompt files) | N/A | `0` | `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` |
| `prompt_governance` (`sdd_egm_code_auditor_prompt_governance`) | Pruned (`Eval Scope: None`, 0 prompt files) | N/A | `0` | `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` |

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-019` | 🟢 Nit | `contract_readability` | `crates/tactical_executor/src/validation/naval.rs:64-66` (`NavalDedupClaims`) | Newly introduced NavalDedupClaims struct abbreviates Deduplication |

*(Zero `🔴 Blocker` and zero `🟡 Major` active findings.)*

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| `CODE-019` | `crates/tactical_executor/src/validation/naval.rs:64-66` (`NavalDedupClaims`) | Newly introduced Iteration 2 helper struct `struct NavalDedupClaims` abbreviates `Deduplication` to `Dedup`, which does not appear in `design.md` or an external interface (`AGENTS.md` Names rule; sibling `validation/ground.rs` spells out `deduplicate`). | Rename `NavalDedupClaims` to `NavalDeduplicationClaims` in `crates/tactical_executor/src/validation/naval.rs`. |

### Prior-Finding Closure

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :--- | :--- |
| `CODE-001` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`, `general`, `security`, and `runtime_resilience`: `execute_single_air_directive` (`crates/tactical_executor/src/executor/air_phase.rs:62-64`) returns `StepControl::Continue` immediately when `has_acted` is `true`, before inspecting `rebase_to_airfield` or dispatching `RebaseAirWing`. Covered by `executor_phase_a_skips_already_acted_air_wing_rebase_without_degraded_note` and positive control `executor_phase_a_rebases_ready_air_wing_to_other_friendly_airfield` (`crates/tactical_executor/tests/naval_air_execution.rs:1022-1086`). |
| `CODE-002` | `ACCEPTED` | `RESOLVED` | Verified by `security`, `authenticity`, `general`, and `runtime_resilience`: `check_generated_from_bundle` (`crates/xtask/src/lib.rs:841`) normalizes `out_dir` via `normalize_path_for_lstat` and passes it to `scan_managed_subdirectories` (`crates/xtask/src/lib.rs:795-813`), which checks `fs::symlink_metadata(normalized_out_dir)` and returns `Err(XtaskError::SymlinkRejected { path })` whenever `is_symlink_or_reparse(&metadata)` is true. Covered on real filesystems by `windows_check_generated_and_check_all_targets_reject_junction_out_dir` and `unix_check_generated_and_check_all_targets_reject_symlink_out_dir` (`crates/xtask/tests/tactical_executor_codegen.rs:834-906`). |
| `CODE-003` | `DEFERRED` | `HONORED` | Workspace `Cargo.toml:13` (`serde_json = "1.0.154"`) is untouched brownfield code outside Cut 5; no workspace crate enables `raw_value`, parses untrusted `Value`/`RawValue`, or deserializes into `bool`-keyed maps. Excluded from active counts and verdict per recorded deferral. |
| `CODE-004` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`: `crates/tactical_executor/tests/plan_validation.rs:1761-2253` adds real `ReferenceEngine` table-driven negative ownership tests (`EntityNotFound`/`ForeignOwner`/`OutOfSubtree`) for `AirWingObjective` (3 cases), `RelocateFieldHq` plus non-`FieldHq` `InvalidSpatialTarget` (4 cases), `NavalObjective` task forces, embark/disembark ground units, and port ships (12 cases), plus domain-isolated and full-bundle naval `RepeatPriorPlan` replay verifying `from_prior_plan: true` notes and sibling domain isolation. |
| `CODE-005` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`: `crates/tactical_executor/tests/ground_execution.rs:1773-1949` adds `executor_performs_post_move_attack_followup_across_postures` exercising real `GroundSliceEngine` Phase C Step-3 post-`MoveUnit` follow-up `AttackHex` across 4 cases (`Offensive`, `Balanced`, `Defensive` blocking enemy, and `Defensive` flank restraint), verifying `applied_actions` ordering, landing adjacency, and `combat_reports.len()`. |
| `CODE-006` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`: `crates/tactical_executor/tests/naval_air_execution.rs:1088-1208` adds `executor_phase_b_executes_step_two_partial_convoy_approach_without_setting_mission` with a 1-MP escort at `(8, 5)` (guaranteed Step-1 miss), asserting Step-2 nearest unblocked route-hex tie-breaking (`(6, 4)` -> step `(7, 4)`), spotted blocker diversion (`(6, 5)` -> step `(7, 5)`), parity with `find_bounded_sea_path`, zero degraded notes, and `convoy_mission == None`. |
| `CODE-007` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `general`, `authenticity`, `security`, and `runtime_resilience`: `EngineTransportHost::handle_request` (`crates/tactical_executor/src/host.rs:607-644`) dispatches to 12 concise `handle_*` methods (6–34 lines each), Stage 2a delta lookup is factored into `compute_current_stage2a_delta` (`host.rs:390-406`), and `error_response` (`host.rs:98-105`) is shared with `host/stdio.rs` (`host/stdio.rs:9, 120, 128, 137, 151`) with `static_error_response` removed. |
| `CODE-008` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `general`, `authenticity`, and `runtime_resilience`: `execute_single_ground_unit` (`ground_phase.rs:707-776`) and `execute_ground_phase` (`ground_phase.rs:890-956`) are decomposed into single-screen helpers (`read_ready_ground_unit_snapshot`, `try_move_ground_unit_toward_target`, `execute_ground_unit_followup`, `entrench_unclaimed_ready_units`, `execute_assigned_ground_units`, `sort_combined_arms_execution_order`), with repeated blocks factored into `try_attack_adjacent`, `try_entrench_unit`, `score_adjacent_attack_neighbor`, and `record_integer_overflow_halt`. |
| `CODE-009` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `general`, `authenticity`, and `runtime_resilience`: `validate_root_scope_and_subtree` (`validation.rs:339-352`) delegates to `validate_root_authority`, `validate_theater_ancestors`, and `collect_subtree_field_hqs`, and domain fallback resolution is factored into `resolve_domain_with_fallback` (`validation.rs:380-440`). |
| `CODE-010` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `general`, `authenticity`, and `runtime_resilience`: `execute_naval_phase` (`naval_phase.rs:536-588`) delegates to `execute_assemble_fleets`, `execute_task_force_mission`, and `approach_and_apply_naval_action`. |
| `CODE-011` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `general`, `authenticity`, and `runtime_resilience`: `sanitize_assemble_fleet` and `sanitize_task_force_mission` (`validation/naval.rs`) are split into focused helpers (`validate_assemble_fleet_spatial_and_owner`, `validate_assemble_fleet_ship`, `strip_assemble_fleet_ships`, `validate_sea_target_task_force_mission`, `validate_return_to_port_objective`, `sanitize_single_naval_mission`), and repeated `(task_force_id, unit_id)` claim checks are factored into `NavalDedupClaims::claim_task_force_and_unit` (see minor naming follow-up `CODE-019`). |
| `CODE-012` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `general`, `authenticity`, and `runtime_resilience`: `find_convoy_approach_path_indexed` (`pathfinding/sea.rs:535-572`) is split into `find_reachable_convoy_route_path` and `find_nearest_unblocked_convoy_route_hex`, and distance locals are expanded to `backward_distances`, `start_hex_distance`, and `candidate_hex_distance`. |
| `CODE-013` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `general`, and `authenticity`: Abbreviated distance locals in `crates/tactical_executor/src/pathfinding/land.rs:286-318` are expanded to `backward_distances`, `start_hex_distance`, and `candidate_hex_distance`. |
| `CODE-014` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `general`, and `authenticity`: Abbreviated distance locals in `crates/tactical_executor/src/executor/hq_phase.rs:110-135` are expanded to `current_distance_to_target`, `distance_to_current`, and `distance_to_target`. |
| `CODE-015` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`, `contract_readability`, `general`, and `security`: `EngineTransportErrorCode::ScenarioLoadFailed` doc comment (`crates/tactical_executor/src/dto/transport.rs:119-120`) reads `"Scenario directory/archive loading or base64 decoding failed."`, synced into `packages/protocol-types/generated/schemas/EngineTransportResponse.schema.json:1980`, with matching `PROTOCOL_ABI_VERSION` (`5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a`) in `crates/tactical_executor/src/protocol_abi.rs:5` and `packages/protocol-types/generated/ts/protocol_abi.ts:1`. |
| `CODE-016` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `general`, and `authenticity`: `tf_status` renamed to `task_force_status` (`crates/tactical_executor/src/executor/naval_phase.rs:90, 96, 262, 268`). |
| `CODE-017` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `general`, `security`, and `authenticity`: `child_iter` renamed to `child_entries` (`crates/xtask/src/filesystem.rs:293, 298`) and directory-entry inspection cleanly factored into `inspect_directory_entry` (`filesystem.rs:245-267`). |
| `CODE-018` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `general`, and `authenticity`: Inline `#[cfg(test)] mod tests` (`crates/xtask/src/lib.rs:1028-1030`) has module doc comment `/// Unit tests verifying xtask path normalization helpers.`. |

---

## 3. Recommended Action Plan

1. **Ready for Cut Completion (`APPROVED`)**: All `17` accepted Iteration 1 findings are verified closed with zero `🔴 Blocker` and zero `🟡 Major` active findings and zero regressions across all `5` active critic lenses.
2. **Optional Polish (`CODE-019`, `🟢 Nit`)**: Rename `NavalDedupClaims` to `NavalDeduplicationClaims` in `crates/tactical_executor/src/validation/naval.rs` if making any further edit before merge.
3. **Tracked Post-Cut Follow-Up (`CODE-003`, `DEFERRED`)**: Keep the workspace `serde_json` upgrade (`1.0.154` -> `1.0.157+`) tracked for the dedicated cross-cut dependency maintenance pass outside Cut 5.
