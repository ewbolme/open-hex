---
sdd_report_id: CCR-fog_of_war
sdd_subsystem_id: fog_of_war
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
  - crates/fog_of_war/src/digest.rs
  - crates/fog_of_war/src/events.rs
  - crates/fog_of_war/src/overflow_tests.rs
  - crates/fog_of_war/src/projection.rs
  - crates/fog_of_war/src/testkit.rs
  - crates/fog_of_war/src/visibility.rs
iteration: 2
---

# Code Critic Report: `fog_of_war` (Iteration 2)

## 1. Executive Summary

* **Verdict**: `APPROVED` (`sdd_status: OK`, `0` Blockers)
* **Active Findings**: **0 `🔴 Blocker`**, **1 `🟡 Major`**, **0 `🟢 Nit`**
  * **In-Delta / Repair Regressions**: **0** (all Iteration 2 repairs and refactors introduced zero regressions, zero broken unchanged callers, and zero test tampering).
  * **`[EARLIER-ROUND MISS]` Findings**: **1 `🟡 Major`** (`CODE-022` in feature-gated `crates/fog_of_war/src/testkit.rs`, where `ReferenceEconomyValidator` and `execute_economy_action` allow `EconomyAction::InvestResearch` to push `tech_progress_ic` past `sim_core::MAX_JS_SAFE_INT`, mutating `WorldState` before `wrap_safe_i64` rejects subsequent projections).
* **Prior-Finding Closure (Iteration 1 -> Iteration 2)**: All 21 Iteration 1 findings (`CODE-001`–`CODE-021`) are accounted for one-to-one with direct code/test verification:
  * **20 `RESOLVED`**: `CODE-001` (`🔴 Blocker`), `CODE-002`–`CODE-004`, `CODE-006`–`CODE-016` (`🟡 Major`), and `CODE-017`–`CODE-021` (`🟢 Nit`).
  * **1 `HONORED` (Excluded from Active Counts & Verdict)**: `CODE-005` (`Cargo.toml` `serde_json 1.0.154` pin, `DEFERRED` per hermetic `--offline --locked` workspace policy; `security` confirmed zero `raw_value` or `bool`-keyed JSON map usage across all 7 target files).
  * **0 `PARTIAL`**, **0 `OPEN`**.
* **Lens & Coverage Telemetry**:
  * **Dispatched & Completed (5/5, 0 dropouts)**: `sdd_egm_code_auditor_authenticity` (`🟢 PASS`), `sdd_egm_code_auditor_security` (`🟢 PASS`), `sdd_egm_code_auditor_runtime_resilience` (`🟢 PASS`), `sdd_egm_code_auditor_general` (`1 🟡 Major`), `sdd_egm_code_auditor_contract_readability` (`🟢 PASS`).
  * **Pre-Dispatch Pruned (2/2)**: `sdd_egm_code_auditor_agentic_security` and `sdd_egm_code_auditor_prompt_governance` recorded `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (`design.md` declares `Eval Scope: None` and `TargetProductionFiles` contains zero prompt/agent blueprints).
  * **Context Compaction**: `CompactedAgents: []`, `UnknownCompactionAgents: []` (all 5 active auditors explicitly reported `compacted: false`).
  * **Clean Full-Audited Files (`CleanFullAuditedFiles`)**: 6/6 `full`-mode target files (`crates/fog_of_war/src/digest.rs`, `crates/fog_of_war/src/events.rs`, `crates/fog_of_war/src/overflow_tests.rs`, `crates/fog_of_war/src/projection.rs`, `crates/fog_of_war/src/testkit.rs`, `crates/fog_of_war/src/visibility.rs`). `crates/fog_of_war/src/session.rs` was audited cleanly in `delta` mode with `compacted: false` across all 5 active auditors and is excluded from `CleanFullAuditedFiles` per re-audit rollup policy (retaining its Iteration 1 clean mark).

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-022` | `🟡 Major` | `general` | `crates/fog_of_war/src/testkit.rs:424-448, 1125-1144` (`ReferenceEconomyValidator::validate`, `execute_economy_action`) | `[EARLIER-ROUND MISS]` `InvestResearch` exceeds `SafeI64` bounds and poisons subsequent projections |

### [🟡 Major] CODE-022: `[EARLIER-ROUND MISS]` `ReferenceEngine` `InvestResearch` Allows `tech_progress_ic` to Exceed `MAX_JS_SAFE_INT`, Mutating `WorldState` Before Stage 2 Refresh Fails and Poisoning Projections
* **Location**: `crates/fog_of_war/src/testkit.rs:424-448, 1125-1144` (`ReferenceEconomyValidator::validate`, `execute_economy_action`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```rust
            let next_progress = current_progress.checked_add(spend).ok_or_else(|| {
                FowError::new(FowErrorCode::IntegerOverflow, "tech_progress_ic overflow")
            })?;
            world
                .set_power_economy(&active_power, economy)
                .map_err(map_sim_core_error)?;
            world
                .set_tech_progress_ic(&active_power, tech_track_id, next_progress)
                .map_err(map_sim_core_error)
  ```
* **What's Wrong**:
  1. Starting from a valid, projectable `WorldState` where active power `uk` has `available_ic = 10` and `tech_progress_ic["uk"]["armor"] = sim_core::MAX_JS_SAFE_INT` (`9_007_199_254_740_991`)—or starting from `available_ic = MAX_JS_SAFE_INT`, `tech_progress_ic = 0` and applying two `InvestResearch` actions of `MAX_JS_SAFE_INT / 2 + 1` IC each—calling `engine.begin_stage2()` followed by `engine.apply_action(&TurnAction::Economy { action: EconomyAction::InvestResearch { tech_track_id: "armor", ic_spend: SafeI64::new(10).unwrap() } })` bypasses `SafeI64` bounds checks.
  2. `ReferenceEconomyValidator::validate` (`testkit.rs:424-448`) verifies only `ic_spend <= available_ic` and returns `Ok(())`. `execute_economy_action` (`testkit.rs:1135-1143`) checks `current_progress.checked_add(spend)` against `i64::MAX` instead of `SafeI64` (`MAX_JS_SAFE_INT`), so `next_progress = MAX_JS_SAFE_INT + 10` succeeds and mutates `WorldState` (debiting `available_ic` and writing `tech_progress_ic = MAX_JS_SAFE_INT + 10`).
  3. `FowSession::execute_action` (`session.rs:867-890`) then bumps `world_epoch`, invalidates caches, and runs `finalize_stage2_action` -> `refresh_stage2_validation_view` -> `build_economy_view` -> `wrap_safe_i64(MAX_JS_SAFE_INT + 10)`, returning `Err(ApplyActionError::Engine(FowErrorCode::IntegerOverflow))` **after** `WorldState` was mutated. `stage2_validation_view()` remains stale (still exposing pre-spend `available_ic`), and all subsequent `finish_stage2()`, `fow_view()`, `active_fow_view()`, `theater_fow_slice()`, and `observer_view()` calls fail permanently with `FowErrorCode::IntegerOverflow`. (In `TurnStart`/`LiveExecution`, `apply_action` returns `Ok(...)` while leaving the session permanently unprojectable.)
* **How to Fix**:
  1. In `ReferenceEconomyValidator::validate` (`testkit.rs:424-448`), check `view.tech_progress_ic(view.active_power(), tech_track_id).unwrap_or(0).checked_add(ic_spend.get()).and_then(|total| SafeI64::new(total).ok())` and reject overflow with `ValidationError::new(ValidationErrorCode::RuleViolation, ...)`.
  2. In `execute_economy_action` (`testkit.rs:1112-1144`), pre-validate `SafeI64::new(next_progress)` (as well as track existence and `spend > 0`), returning `FowErrorCode::IntegerOverflow` before calling `world.set_power_economy` or `world.set_tech_progress_ic`.
* **Tests to Add**: Add a boundary regression test in `crates/fog_of_war/tests/testkit_conformance.rs` seeding `tech_progress_ic` at `sim_core::MAX_JS_SAFE_INT` (with positive `available_ic`), calling `validate_action` and `apply_action` during Stage 2 for `EconomyAction::InvestResearch`, and asserting `ValidationErrorCode::RuleViolation`, unchanged `state_hash()`, unchanged `stage2_validation_view()`, and clean subsequent `fow_view()` projection.

### Minor / Nit Findings

*(None active in Iteration 2.)*

### Prior-Finding Closure

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :--- | :--- |
| `CODE-001` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`, `general`, and `security`: `ReferenceCampaignValidator::validate` (`crates/fog_of_war/src/testkit.rs:544-560`) rejects non-belligerent minor targets lacking a controller (`RuleViolation`) or with an inactive/non-belligerent controller (`BelligerentRequired`); `precheck_belligerency_transition` (`testkit.rs:983-1038`) and `execute_campaign_action` (`testkit.rs:1180-1213`) pre-check both `actor_nation` and `target` read-only before mutating `WorldState`; covered by `crates/fog_of_war/tests/testkit_conformance.rs:1185-1302`. |
| `CODE-002` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`, `general`, and `security`: `is_controlled_by_active_power` (`crates/fog_of_war/src/testkit.rs:80-92`) enforces `status.spawned && !status.capitulated` on aligned minors across all reference domain validators; covered by `crates/fog_of_war/tests/testkit_conformance.rs:1308-1400`. |
| `CODE-003` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`, `general`, and `security`: `synthesize_{economy,campaign,naval_air}_probe` (`testkit.rs:1855-1884`), `verify_stage2_domain_capability` (`2051-2078`), `verify_stage2_freeze_phase` (`2103-2112`), and `verify_live_execution_and_end_turn` (`2177-2194`) synthesize deterministic probes and unconditionally assert `DomainNotSupported` (plus Stage 2 `WrongTurnPhase` for naval/air) when disabled fixture actions are `None`; covered by `crates/fog_of_war/tests/testkit_conformance.rs:1406-1441`. |
| `CODE-004` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`, `general`, and `security`: `precheck_active_entity_command_node`, `precheck_ground_unit_spawn`, `precheck_port_ship_addition`, and `precheck_air_wing_addition` (`testkit.rs:1434-1576`) pre-validate all `sim_core` placement preconditions read-only before `world.allocate_*_id()` in `spawn_ground_unit`, `add_port_ship`, and `add_air_wing` (`testkit.rs:1615-1672`); covered by `crates/fog_of_war/tests/testkit_conformance.rs:1448-1534`. |
| `CODE-005` | `DEFERRED` | `HONORED` | Excluded from active counts and verdict per `DEFERRED` disposition (offline hermetic `--offline --locked` cut; deferred to online workspace dependency refresh per `DEC-016`/`DEC-024`). `security` confirmed `Cargo.toml` is untouched and zero target files exercise `serde_json` `raw_value` or `bool`-keyed JSON maps. |
| `CODE-006` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`, `general`, and `security`: `visibility::tests::probe_hex_visible_matches_derive_side_visibility_across_multi_chunk_boundaries` (`crates/fog_of_war/src/visibility.rs:1749-1813`) asserts bit-for-bit parity across all 1,024 hexes of a `32x32` (`2x2`-chunk) map covering all 8 persistent sensor sources (including `refit_tier`), transient reveals, and capitulated-nation (`france`) exclusion. |
| `CODE-007` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity` via `TestDiff` and `ModifiedTestFiles`: `validation_view_live_and_fow_view_match_across_redaction_and_negative_paths` (`crates/fog_of_war/tests/stage2_and_validation.rs:1388-1574`) asserts exact parity between `ValidationView::from_live` and `ValidationView::from_fow_view` across enemy/neutral diplomacy redactions, non-own `convoy_interdiction_bps`, unseen/spotted/unowned/OOB `hex_view`, embarked exclusion, cross-side lookups, enemy/OOB facility counts, and negative ZOC controls. |
| `CODE-008` | `ACCEPTED (MODIFIED)` | `RESOLVED` | Verified by `authenticity`, `general`, and `security`: `economy_safe_i64_bounds_reject_overflow_in_fow_view_and_observer_view` (`crates/fog_of_war/src/overflow_tests.rs:682-724`) proves `wrap_safe_i64` (`projection.rs:313-320`) fails closed with `FowErrorCode::IntegerOverflow` on `MAX_JS_SAFE_INT + 1` for `available_ic` and `tech_progress_ic` across `project_fow_view` and `project_live_observer_view`; rejected exhaustive test-double negative-permutation expansion honored. |
| `CODE-009` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `authenticity`, `general`, and `security`: all 14 fallible methods on `SimulationEngine` (`crates/fog_of_war/src/session.rs:1155-1284`) now document parameters, return semantics, and `# Errors`. |
| `CODE-010` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`: `tf_count` and `vis` in `crates/fog_of_war/src/digest.rs` were renamed to `task_force_count` (`333`) and `side_visibility` / `visibility_mask` (`374, 383, 432, 455, 512, 558, 590, 622, 660, 712, 768`). |
| `CODE-011` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `authenticity`, and `general`: `compute_chunk_digest` (`digest.rs:707-762`) and `compute_header_digest` (`1012-1026`) were decomposed into single-screen phase/section helpers sharing `crate::projection::classify_entity_visibility` and `chunk_hex_bounds`. |
| `CODE-012` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`: renamed to `TheaterSubtreeReferences` (`crates/fog_of_war/src/projection.rs:1278-1284`), `subtree_references` (`1332, 1606`), and `side_visibility` / `visibility_mask` (`86-124, 905, 1076, 1837, 2076, 2123, 2180, 2462`). |
| `CODE-013` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `authenticity`, and `general`: extracted shared `validate_theater_scope_fields` (`projection.rs:1194-1237`) and `RenderSliceChunkSource` / `assemble_render_slice` (`2160-2490`), and decomposed `build_fow_view`, `build_theater_fow_slice_from_fow_view`, and `project_live_chunk_bucket` into single-screen helpers. |
| `CODE-014` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`: renamed `dest_*` local variables in `crates/fog_of_war/src/testkit.rs` to `destination_coord`, `destination_hex_id`, `destination_static`, `destination_owner` (`159-192`), and `destination_hex` (`1071, 1240, 1311`). |
| `CODE-015` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability` and `general`: extracted shared `validate_movement_path` (`testkit.rs:112-145`) and `validate_friendly_facility_access` (`156-200`), per-domain executors (`1062-1367`), and conformance phase verifiers (`1832-2264`). |
| `CODE-016` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability` and `authenticity`: split `minimal_overflow_world` (`crates/fog_of_war/src/overflow_tests.rs:356-387`) into section builders (`49-353`) and extracted `seed_session_ceiling` / `run_mutator_expecting_overflow` (`409-492`). |
| `CODE-017` | `ACCEPTED` | `RESOLVED` | Verified by `runtime_resilience`, `authenticity`, `general`, and `security`: `FowSession::complete_turn` (`crates/fog_of_war/src/session.rs:1052-1056`) resets `stage = TurnStart`, clears `stage2`, advances `world_epoch`, and calls `invalidate_active_caches()` immediately after `advance_turn` succeeds in Step 3. |
| `CODE-018` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity` and `contract_readability`: `for_each_hex_in_radius` (`crates/fog_of_war/src/visibility.rs:249-256`) computes `raw_min_row`/`raw_max_row` once before skipping disjoint columns and clamping once. |
| `CODE-019` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability` and `authenticity`: `crates/fog_of_war/src/events.rs` extracted `filter_surprise_encounter` (`149-172`), `filter_facility_reconciled` (`176-201`), and `project_combat_side_force` (`398-420`). |
| `CODE-020` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`: `crates/fog_of_war/src/session.rs` extracted `capture_pre_live_snapshot`, `finalize_stage2_action`, and `finalize_live_action` (`402-448`) for `execute_action` (`837-904`), plus `snapshot_*` and `prune_and_rollover_side_logs` (`376-399, 452-472`) for `complete_turn` (`1023-1103`). |
| `CODE-021` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability` and `general`: `crates/fog_of_war/src/visibility.rs` split `apply_entity_sensors` (`646-651`) into domain-scoped helpers (`520-642`) and extracted shared `track_max_tier` (`702-706`) for `compute_max_sensor_range` (`710-743`). |

### Pre-Existing (Untouched, Non-Blocking)

No new `[PRE-EXISTING]` observations were reported in Iteration 2. The three Iteration 1 `contract_readability` `🟢 Nit` observations on untouched pre-cut `brownfield` files (`crates/scenario_schema/src/types/mod.rs`, `crates/sim_core/src/{math,state,static_scenario}.rs`, and `crates/xtask/src/lib.rs`) remain untouched outside Iteration 2's target scope and excluded from active counts and verdict.

---

## 3. Recommended Action Plan

1. **Optional Hardening for `CODE-022` (`🟡 Major`, `[EARLIER-ROUND MISS]` in `crates/fog_of_war/src/testkit.rs`)**:
   * Guard `tech_progress_ic + ic_spend` against `SafeI64` (`0..=sim_core::MAX_JS_SAFE_INT`) in both `ReferenceEconomyValidator::validate` (`testkit.rs:424-448`, returning `ValidationErrorCode::RuleViolation`) and `execute_economy_action` (`testkit.rs:1112-1144`, returning `FowErrorCode::IntegerOverflow` before calling `world.set_power_economy` or `world.set_tech_progress_ic`).
   * Add a regression test in `crates/fog_of_war/tests/testkit_conformance.rs` verifying that `InvestResearch` at `tech_progress_ic == MAX_JS_SAFE_INT` is rejected cleanly without mutating `WorldState` or poisoning `stage2_validation_view()` / `fow_view()`.
2. **Deferred Workspace Dependency Refresh (`CODE-005`, `HONORED`)**:
   * Bump workspace `serde_json` to `1.0.157` (or newer) during the coordinated online workspace dependency refresh (`DEC-016` / `DEC-024`).
