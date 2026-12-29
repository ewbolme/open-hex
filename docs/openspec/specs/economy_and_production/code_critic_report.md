---
sdd_report_id: CCR-economy_and_production
sdd_subsystem_id: economy_and_production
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
  - crates/economy_and_production/src/actions.rs
  - crates/economy_and_production/src/convoys.rs
  - crates/economy_and_production/src/diplomacy.rs
  - crates/economy_and_production/src/extraction.rs
  - crates/economy_and_production/src/lib.rs
  - crates/economy_and_production/src/production_queue.rs
  - crates/economy_and_production/src/research.rs
  - crates/economy_and_production/src/templates.rs
  - crates/economy_and_production/src/validation.rs
iteration: 2
---

# Code Critic Swarm Report: `economy_and_production` (Iteration 2)

## 1. Executive Summary

* **Verdict**: `APPROVED` (`0` 🔴 Blocker, `0` 🟡 Major, `1` 🟢 Nit)
* **Status**: `OK` (`0` dropped agents, `0` compacted agents, `0` unknown compaction statuses)
* **Scope**: Full Iteration 2 repair re-audit of 9 target `new_in_cut` production files under `crates/economy_and_production/src/` (8 modified, 1 new `templates.rs`) plus 13 test files (routed to `authenticity`), verified against `docs/openspec/specs/economy_and_production/design.md`, `AGENTS.md` (with `DefaultRules` applied to `contract_readability`), and all 16 `ACCEPTED` Iteration 1 findings (`CODE-001`–`CODE-016`).
* **Repair Breakdown & Audit Cleanliness**:
  * **Prior Findings**: All `16/16` Iteration 1 findings (`CODE-001`–`CODE-016`) are verified `RESOLVED` against current source code with explicit line-level evidence.
  * **Active Findings**: `1` in-delta/repair finding (`CODE-017`, `🟢 Nit`, newly introduced during Iteration 2's refactor) and `0` `[EARLIER-ROUND MISS]` findings.
  * **Compaction & Clean Coverage**: `CompactedAgents: []`, `UnknownCompactionAgents: []`, and `CleanFullAuditedFiles`: all `9/9` target production files (`actions.rs`, `convoys.rs`, `diplomacy.rs`, `extraction.rs`, `lib.rs`, `production_queue.rs`, `research.rs`, `templates.rs`, `validation.rs`) were audited in `full` mode by all 5 dispatched critics with explicit `compacted: false`.
* **Key Takeaway**: Iteration 2 cleanly resolved every Iteration 1 Major and Nit finding—including `CODE-011`'s `0..=MAX_JS_SAFE_INT` lower-bound guard before stockpile commit and all 15 `AGENTS.md` readability/modularity items—with zero regressions, zero security/FoW issues, zero correctness defects, and zero Blockers or Majors. Only one minor duplication Nit (`MaintenanceTargetRef` copied in `actions.rs` and `validation.rs`) remains.

### Lens Rollup

| Lens | Status | Compaction | Blockers | Majors | Nits | Notes |
| :--- | :--- | :--- | :---: | :---: | :---: | :--- |
| `authenticity` | Findings | `false` | 0 | 0 | 1 | Verified all 16 prior findings fixed, 13 test suites, and `wasm32` parity; flagged `MaintenanceTargetRef` duplication. |
| `security` | `🟢 PASS` | `false` | 0 | 0 | 0 | Verified zero regressions, FoW isolation, auth/diplomacy gates, and `CODE-011` bounds check. |
| `runtime_resilience` | `🟢 PASS` | `false` | 0 | 0 | 0 | Verified `CODE-011` closed; checked math, termination, and fail-closed commit ordering hold. |
| `general` | `🟢 PASS` | `false` | 0 | 0 | 0 | Verified all 16 prior findings fixed; zero demonstrated correctness defects against `design.md`. |
| `contract_readability` | Findings | `false` | 0 | 0 | 1 | Verified all 15 prior `contract_readability` findings `RESOLVED`; flagged `MaintenanceTargetRef` duplication. |
| `agentic_security` | `🟢 FAST_PASS` | Pruned | 0 | 0 | 0 | `Eval Scope: None`; zero prompt/skill/agent blueprint files in target set. |
| `prompt_governance` | `🟢 FAST_PASS` | Pruned | 0 | 0 | 0 | `Eval Scope: None`; zero prompt/skill/agent blueprint files in target set. |

---

## 2. Findings Matrix

### Prior-Finding Closure

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :---: | :--- |
| `CODE-001` | `ACCEPTED` | `RESOLVED` | `clone_power_stockpile` defined once in `crates/economy_and_production/src/diplomacy.rs:14-29` and called across `actions.rs` (`337`, `386`, `436`, `492`, `581`, `700`, `967`, `1106`), `extraction.rs:401`, and `production_queue.rs:678` (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-002` | `ACCEPTED` | `RESOLVED` | Private executor doc comments in `crates/economy_and_production/src/actions.rs` (`300-301`, `354-355`, `403-404`, `454-455`, `571-572`, `719-720`, `1042-1043`, `1180-1181`) summarize concrete rules, checks, and mutations (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-003` | `ACCEPTED` | `RESOLVED` | Private validator doc comments in `crates/economy_and_production/src/validation.rs` (`348-349`, `395-396`, `410`, `453-454`, `512-513`, `654-655`, `876-877`, `921-922`) enumerate concrete domain checks (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-004` | `ACCEPTED` | `RESOLVED` | Three-domain reinforce/repair execution consolidated in `actions.rs` via `MaintenanceTargetRef` (`28-32`), `MaintenanceCommitTarget` (`46-62`), `ResolvedMaintenanceTarget` (`65-75`), `resolve_maintenance_target` (`913-928`), `ensure_maintenance_target_eligible` (`931-950`), `stage_reinforce_deduction_and_xp` (`953-1007`), `commit_reinforce_target` (`1011-1040`), and `execute_reinforce_target` (`1044-1080`) (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-005` | `ACCEPTED` | `RESOLVED` | Shared factory validation extracted to `validate_factory_ic_and_capacity` (`validation.rs:299-346`); three-domain entity lookup and checks consolidated in `resolve_maintenance_candidate_view` (`821-837`), `validate_maintenance_control_hex_and_acted` (`841-874`), and `validate_reinforce_target` (`878-919`) (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-006` | `ACCEPTED` | `RESOLVED` | `evaluate_tech_track_tick` (`research.rs:157-206`, 50 lines) split via `compute_updated_track_progress` (`36-66`), `draw_tech_variance_bps` (`70-99`), and `roll_track_breakthrough` (`103-153`); all functions fit on one screen (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-007` | `ACCEPTED` | `RESOLVED` | `execute_queue_production` (`actions.rs:721-775`, 55 lines) split via `validate_queue_production_target` (`602-639`), `validate_queue_production_rules` (`643-692`), and `stage_queue_production_stockpile` (`695-717`); refit split via `resolve_maintenance_target` (`913-928`), domain resolvers (`778-910`), `stage_refit_update` (`1084-1134`), `commit_refit_target` (`1138-1178`), and `execute_refit_entity` (`1182-1202`) (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-008` | `ACCEPTED` | `RESOLVED` | `validate_queue_production` (`validation.rs:656-700`, 45 lines) delegates to `validate_production_facility` (`570-611`) and `validate_production_resources_and_queue_cap` (`615-652`); candidate resolution split into `resolve_ground_candidate_view` (`704-742`), `resolve_port_ship_candidate_view` (`746-780`), `resolve_air_wing_candidate_view` (`783-817`), and `resolve_maintenance_candidate_view` (`821-837`) (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-009` | `ACCEPTED` | `RESOLVED` | `advance_power_production_queue` (`production_queue.rs:670-704`, 35 lines) delegates to `apply_fifo_ic_funding` (`499-524`), `plan_completed_queue_item` (`528-568`), `plan_queue_deployments` (`572-618`), per-domain staging helpers (`386-463`), `stage_completed_deployment` (`466-495`), and `commit_planned_deployments` (`621-652`) (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-010` | `ACCEPTED` | `RESOLVED` | `evaluate_active_route` (`convoys.rs:405-462`, 58 lines) delegates to `compute_convoy_transfer` (`299-328`), `settle_route_materials` (`332-374`), and `settle_route_fuel` (`378-401`) (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-011` | `ACCEPTED` | `RESOLVED` | `compute_invested_research_progress` (`actions.rs:562-568`) enforces `!(0..=MAX_JS_SAFE_INT).contains(&updated_progress)` returning `EconomyErrorCode::IntegerOverflow` strictly prior to `world.set_power_economy` (`592`) and `world.set_tech_progress_ic` (`595`) in `execute_invest_research` (`573-599`), matching `validation.rs:559-564` (verified by `runtime_resilience`, `security`, `authenticity`, `general`). |
| `CODE-012` | `ACCEPTED` | `RESOLVED` | Redundant `affinity_bps == 0` guard collapsed into a single `if updated_progress == 0` branch with a two-line explanatory comment in `research.rs:191-195` (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-013` | `ACCEPTED` | `RESOLVED` | Duplicated convoy transfer formula factored into `compute_convoy_transfer` (`convoys.rs:299-328`) returning named `ConvoyTransferOutcome` (`87-91`), reused by both `settle_route_materials` (`332-374`) and `settle_route_fuel` (`378-401`) (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-014` | `ACCEPTED` | `RESOLVED` | `UnitDomain` (`templates.rs:8-15`), `UnitTemplateRef` (`19-30`), and `resolve_unit_template` (`34-65`) extracted into new `crates/economy_and_production/src/templates.rs`, declared at `lib.rs:26`, and removed from `diplomacy.rs` (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-015` | `ACCEPTED` | `RESOLVED` | Unnamed 4-tuple return type of `stage_reinforce_deduction_and_xp` (`actions.rs:953-1007`) replaced with named `StagedReinforceUpdate` struct (`actions.rs:78-83`) (verified by `contract_readability`, `authenticity`, `general`). |
| `CODE-016` | `ACCEPTED` | `RESOLVED` | One-line explanatory comments added above discarded `effective_naval_stats` (`production_queue.rs:421-425`) and `effective_air_stats` (`446-450`) stat-validation calls (verified by `contract_readability`, `authenticity`, `general`). |

### Active Findings Index

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-017` | 🟢 Nit | `authenticity / contract_readability` | `crates/economy_and_production/src/actions.rs:28-43`, `crates/economy_and_production/src/validation.rs:84-99` (`MaintenanceTargetRef`) | Duplicated `MaintenanceTargetRef` enum and `From` impl across two modules |

*(Zero `🔴 Blocker` and zero `🟡 Major` findings.)*

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| `CODE-017` | `crates/economy_and_production/src/actions.rs:28-43`, `crates/economy_and_production/src/validation.rs:84-99` (`MaintenanceTargetRef`) | (`authenticity / contract_readability`, in-delta Iteration 2) Identical private `MaintenanceTargetRef<'a>` enum and `impl<'a> From<&'a RefitEntityRef> for MaintenanceTargetRef<'a>` definitions were introduced in both `actions.rs` and `validation.rs`. The type depends only on `sim_core::{AirWingId, RefitEntityRef, ShipId, UnitId}`, creating a minor breach of `AGENTS.md`'s shared-helper layout rule and a small future validator/executor drift surface. | Move `pub(crate) enum MaintenanceTargetRef<'a>` and its `From<&'a RefitEntityRef>` impl into a shared crate-private module (e.g., `src/templates.rs` or `src/types.rs`) and import it from both `src/actions.rs` and `src/validation.rs`. |

### Pre-Existing (Untouched, Non-Blocking)

* No new `[PRE-EXISTING]` items were raised on Iteration 2's 9 `new_in_cut` target files.
* Iteration 1's untouched `brownfield` workspace note on `Cargo.toml:13` (`serde_json = "1.0.154"`, unused directly by `economy_and_production`) remains outside Iteration 2's target file set and excluded from active counts and verdict; track bumping it to `>= 1.0.157` in separate workspace dependency maintenance.

---

## 3. Recommended Action Plan

1. **Ready to Merge (`APPROVED`, Zero Blockers / Zero Majors)**: All `16/16` Iteration 1 findings (`CODE-001`–`CODE-016`) are verified `RESOLVED`, all `9/9` Iteration 2 target files are cleanly full-audited with zero compaction, and no correctness, authenticity, security, or runtime-resilience defects remain.
2. **Optional Polish (`CODE-017`, `🟢 Nit`)**: Deduplicate `MaintenanceTargetRef<'a>` and its `From<&'a RefitEntityRef>` implementation into `crates/economy_and_production/src/templates.rs` (or `types.rs`) as `pub(crate)` and import it in `actions.rs` and `validation.rs`.
3. **Separate Workspace Dependency Maintenance**: Track upgrading root `Cargo.toml:13` `serde_json` to `>= 1.0.157` outside this cut.
