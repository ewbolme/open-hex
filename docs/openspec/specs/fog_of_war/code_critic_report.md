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
clean_full_audited_files: []
iteration: 3
---

# Code Critic Report: `fog_of_war` (Iteration 3)

## 1. Executive Summary

* **Verdict**: `APPROVED` (`sdd_status: OK`, `0` Blockers)
* **Active Findings**: **0 `🔴 Blocker`**, **2 `🟡 Major`**, **0 `🟢 Nit`**
  * **In-Delta / Repair Findings**: **1 `🟡 Major`** (`CODE-023` in `crates/fog_of_war/src/testkit.rs`, where the three newly added pre-mutation error guards inside `execute_economy_action` for `EconomyAction::InvestResearch` are reachable via `ReferenceEngine::with_validator` but are not exercised by any test in `TargetTestFiles`). Zero functional regressions and zero test tampering were found in the Iteration 3 diff.
  * **`[EARLIER-ROUND MISS]` Findings**: **1 `🟡 Major`** (`CODE-024` in new-in-cut `crates/fog_of_war/src/testkit.rs`, where `QueueProduction` accepts scenario unit definitions with `ic_cost > MAX_JS_SAFE_INT`, mutating `WorldState` before `wrap_safe_i64` rejects subsequent economy projections).
* **Prior-Finding Closure (Iteration 2 -> Iteration 3)**: Both tracked prior findings are accounted for one-to-one with direct code and diff verification:
  * **1 `RESOLVED`**: `CODE-022` (`🟡 Major`, `ACCEPTED`) — all five active critics verified that `checked_next_tech_progress`, `ReferenceEconomyValidator::validate`, and `execute_economy_action` enforce `0..=MAX_JS_SAFE_INT` before mutating `WorldState`, and `authenticity` and `general` verified the requested Stage 2 `RuleViolation` boundary regression test in `crates/fog_of_war/tests/testkit_conformance.rs` (with the follow-up `with_validator` executor-branch test gap tracked separately as `CODE-023`).
  * **1 `HONORED` (Excluded from Active Counts & Verdict)**: `CODE-005` (`Cargo.toml` `serde_json 1.0.154` pin, `DEFERRED` per hermetic `--offline --locked` workspace policy; `Cargo.toml` was untouched and unaffected by the Iteration 3 diff).
  * **0 `PARTIAL`**, **0 `OPEN`**.
* **Lens & Coverage Telemetry**:
  * **Dispatched & Completed (5/5, 0 dropouts)**: `sdd_egm_code_auditor_authenticity` (`1 🟡 Major`), `sdd_egm_code_auditor_security` (`🟢 PASS`), `sdd_egm_code_auditor_runtime_resilience` (`🟢 PASS`), `sdd_egm_code_auditor_general` (`1 🟡 Major`), `sdd_egm_code_auditor_contract_readability` (`🟢 PASS`).
  * **Pre-Dispatch Pruned (2/2)**: `sdd_egm_code_auditor_agentic_security` and `sdd_egm_code_auditor_prompt_governance` recorded `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (`design.md` declares `Eval Scope: None` and `TargetProductionFiles` contains zero prompt/agent blueprints).
  * **Context Compaction**: `CompactedAgents: []`, `UnknownCompactionAgents: []` (all 5 active auditors explicitly reported `compacted: false`).
  * **Clean Full-Audited Files (`CleanFullAuditedFiles`)**: `[]`. `crates/fog_of_war/src/testkit.rs` was audited cleanly in `delta` mode with `compacted: false` across all 5 active auditors and is excluded from `CleanFullAuditedFiles` per re-audit rollup policy (retaining its Iteration 2 clean full-audit mark).

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-023` | `🟡 Major` | `authenticity` | `crates/fog_of_war/src/testkit.rs:1136-1173` (`execute_economy_action`) | Untested `execute_economy_action` pre-mutation error branches via custom validators |
| `CODE-024` | `🟡 Major` | `general` | `crates/fog_of_war/src/testkit.rs:467-514, 967-985, 1181-1207` (`ReferenceEconomyValidator::validate`, `resolve_unit_ic_cost`, `execute_economy_action`) | `[EARLIER-ROUND MISS]` `QueueProduction` exceeds `SafeI64` bounds and poisons economy projections |

### [🟡 Major] CODE-023: Untested Pre-Mutation Error Branches in `execute_economy_action` Reachable via `ReferenceEngine::with_validator`
* **Location**: `crates/fog_of_war/src/testkit.rs:1136-1173` (`execute_economy_action`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
            let next_progress =
                checked_next_tech_progress(current_progress, spend).ok_or_else(|| {
                    FowError::new(FowErrorCode::IntegerOverflow, "tech_progress_ic overflow")
                })?;
  ```
* **What's Wrong**:
  1. The Iteration 3 repair introduces three defensive pre-mutation error branches inside `execute_economy_action` for `EconomyAction::InvestResearch`: `spend <= 0` returning `FowErrorCode::SimCoreError` (`testkit.rs:1136-1141`), missing `tech_track_id` returning `FowErrorCode::SimCoreError` (`testkit.rs:1142-1152`), and `checked_next_tech_progress(current_progress, spend)` returning `None` mapped to `FowErrorCode::IntegerOverflow` (`testkit.rs:1170-1173`).
  2. All three branches are reachable through the public `ReferenceEngine::with_validator` constructor whenever a caller supplies a custom or partial economy `DomainActionValidator`, and they exist specifically to preserve zero-mutation atomicity before `world.set_power_economy` runs (preventing `available_ic` drift or Stage 2 projection poisoning).
  3. The new regression test `reference_engine_invest_research_rejects_safe_i64_overflow_without_poisoning_views` (`crates/fog_of_war/tests/testkit_conformance.rs:1541-1629`) constructs `ReferenceEngine::new(world)` with `ReferenceEconomyValidator`, so `apply_action` short-circuits with `ApplyActionError::Validation(RuleViolation)` before `execute_economy_action` runs, leaving all three newly added executor error branches untested across `TargetTestFiles`.
* **How to Fix**: Add a targeted regression test using `ReferenceEngine::with_validator` with `CompositeActionValidator::new().with_economy(AllowAllValidator)` so `apply_action` reaches and verifies each pre-mutation error guard inside `execute_economy_action`.
* **Tests to Add**: In `crates/fog_of_war/tests/testkit_conformance.rs`, construct `ReferenceEngine::with_validator(world, CompositeActionValidator::new().with_economy(AllowAllValidator))` (reusing `common::AllowAllValidator`) in `Stage2Strategic` and invoke `apply_action` for `EconomyAction::InvestResearch` with (a) `ic_spend <= 0` (`0` and `-1`), (b) an unknown `tech_track_id`, and (c) `tech_progress_ic + ic_spend > MAX_JS_SAFE_INT`, asserting `ApplyActionError::Engine` with exact `FowErrorCode::SimCoreError` / `FowErrorCode::IntegerOverflow`, unchanged `state_hash()` and `available_ic`, and unpoisoned `stage2_validation_view()`, `finish_stage2()`, and `fow_view()`.

### [🟡 Major] CODE-024: `[EARLIER-ROUND MISS]` `QueueProduction` Accepts `ic_cost > MAX_JS_SAFE_INT`, Mutating `WorldState` and Poisoning All Economy Projections
* **Location**: `crates/fog_of_war/src/testkit.rs:467-514, 967-985, 1181-1207` (`ReferenceEconomyValidator::validate`, `resolve_unit_ic_cost`, `execute_economy_action`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```rust
                remaining_ic: ic_cost,
                total_ic: ic_cost,
            });
            world
                .set_production_queue(&active_power, queue)
  ```
* **What's Wrong**:
  1. A canonical `ScenarioBundle` declaring a ground, naval, or air unit type with `ic_cost = MAX_JS_SAFE_INT + 1` (`9_007_199_254_740_992`) passes `scenario_schema::validate_canonical_bundle` (`crates/scenario_schema/src/validate.rs:2019` checks only `costs.ic_cost < 0`) and `WorldState::from_scenario` (which initializes empty `production_queue`s, so `active_fow_view()` and `begin_stage2()` succeed cleanly).
  2. When submitting a valid `TurnAction::Economy { action: EconomyAction::QueueProduction { unit_type_id, target_hex, command_node_id, owner_nation } }` to `ReferenceEngine`, `ReferenceEconomyValidator::validate` (`testkit.rs:467-514`) checks `contains_key(unit_type_id)` and terrain/facility rules without validating that `ic_cost` fits within `0..=MAX_JS_SAFE_INT`, returning `Ok(())`.
  3. `execute_economy_action` (`testkit.rs:1181-1207`) reads the unchecked `ic_cost` via `resolve_unit_ic_cost` (`testkit.rs:967-985`), appends `ProductionQueueItem { remaining_ic: ic_cost, total_ic: ic_cost, .. }`, and commits it via `world.set_production_queue` (`sim_core::checkpoint::validate_production_queue_item` checks only `0 <= remaining_ic <= total_ic`).
  4. In `Stage2Strategic`, `FowSession::execute_action` then runs `refresh_stage2_validation_view` -> `build_economy_view` -> `to_production_queue_item_view` -> `wrap_safe_i64(item.remaining_ic)` (`crates/fog_of_war/src/projection.rs:612`), returning `FowErrorCode::IntegerOverflow` **after** `WorldState` has already been mutated and permanently poisoning `finish_stage2()`, `active_fow_view()`, `fow_view()`, and `observer_view()`. In `TurnStart`/`LiveExecution`, `apply_action` returns `Ok(...)` while leaving all subsequent view projections and future `begin_stage2()` calls permanently poisoned with `FowErrorCode::IntegerOverflow`.
* **How to Fix**:
  1. In `ReferenceEconomyValidator::validate` (`EconomyAction::QueueProduction`), look up the unit definition's `ic_cost` across `unit_types.{ground,naval,air}` and validate `ic_cost >= 0 && SafeI64::new(ic_cost).is_ok()`, returning `ValidationErrorCode::RuleViolation` if out of bounds.
  2. In `resolve_unit_ic_cost` (invoked before mutation in `execute_economy_action`), validate the resolved `ic_cost` against `0..=MAX_JS_SAFE_INT` via `SafeI64::new`, returning `FowErrorCode::IntegerOverflow` before mutating `WorldState`.
* **Tests to Add**: Add a regression test in `crates/fog_of_war/tests/testkit_conformance.rs` using a scenario unit type with `ic_cost = sim_core::MAX_JS_SAFE_INT + 1`, verifying that `QueueProduction` is rejected with `ValidationErrorCode::RuleViolation` under `ReferenceEconomyValidator` and with `FowErrorCode::IntegerOverflow` under `ReferenceEngine::with_validator(..., AllowAllValidator)` while preserving `state_hash()`, `stage2_validation_view()`, `finish_stage2()`, and `fow_view()`.

### Minor / Nit Findings

*(None active in Iteration 3.)*

### Prior-Finding Closure

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :--- | :--- |
| `CODE-022` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`, `security`, `runtime_resilience`, `general`, and `contract_readability`: `checked_next_tech_progress` (`crates/fog_of_war/src/testkit.rs:228-234`) enforces `0..=MAX_JS_SAFE_INT` via `checked_add`, `total >= 0`, and `SafeI64::new`; `ReferenceEconomyValidator::validate` (`testkit.rs:456-464`) rejects out-of-bounds progress with `ValidationErrorCode::RuleViolation`; `execute_economy_action` (`testkit.rs:1134-1180`) pre-checks `spend <= 0`, track existence, stockpile presence, `available_ic.checked_sub(spend)`, and `checked_next_tech_progress` prior to any `WorldState` mutation; backed by `reference_engine_invest_research_rejects_safe_i64_overflow_without_poisoning_views` (`crates/fog_of_war/tests/testkit_conformance.rs:1541-1629`). Follow-up test coverage for the three newly added executor error branches via `with_validator` is tracked separately as `CODE-023`. |
| `CODE-005` | `DEFERRED` | `HONORED` | Excluded from active counts and verdict per `DEFERRED` disposition (offline hermetic `--offline --locked` workspace policy; `DEC-016`/`DEC-024`). `security` and `general` confirmed `Cargo.toml` was outside target files and untouched by the Iteration 3 diff. |

### Pre-Existing (Untouched, Non-Blocking)

No new `[PRE-EXISTING]` observations were reported in Iteration 3. The three Iteration 1 `contract_readability` `🟢 Nit` observations on untouched pre-cut `brownfield` files (`crates/scenario_schema/src/types/mod.rs`, `crates/sim_core/src/{math,state,static_scenario}.rs`, and `crates/xtask/src/lib.rs`) remain untouched outside Iteration 3's target scope and excluded from active counts and verdict.

---

## 3. Recommended Action Plan

1. **Optional Hardening for `CODE-023` (`🟡 Major`, `crates/fog_of_war/tests/testkit_conformance.rs`)**:
   * Add a `ReferenceEngine::with_validator(..., AllowAllValidator)` regression test covering `InvestResearch` pre-mutation executor rejection for `ic_spend <= 0` (`SimCoreError`), unknown `tech_track_id` (`SimCoreError`), and `tech_progress_ic + ic_spend > MAX_JS_SAFE_INT` (`IntegerOverflow`), asserting unchanged `state_hash()` / `available_ic` and unpoisoned Stage 2 and FoW views.
2. **Optional Hardening for `CODE-024` (`🟡 Major`, `[EARLIER-ROUND MISS]` in `crates/fog_of_war/src/testkit.rs`)**:
   * Enforce `0..=MAX_JS_SAFE_INT` (`SafeI64`) on resolved unit `ic_cost` in both `ReferenceEconomyValidator::validate` (`RuleViolation`) and `resolve_unit_ic_cost` / `execute_economy_action` (`IntegerOverflow`) before mutating `WorldState`, with matching default-validator and `with_validator` regression tests.
3. **Deferred Workspace Dependency Refresh (`CODE-005`, `HONORED`)**:
   * Bump workspace `serde_json` to `1.0.157` (or newer) during the coordinated online workspace dependency refresh (`DEC-016` / `DEC-024`).
