---
sdd_report_id: CCR-ground_and_supply
sdd_subsystem_id: ground_and_supply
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
  - crates/ground_and_supply/src/executor.rs
  - crates/ground_and_supply/src/movement.rs
iteration: 2
---

# Code Critic Report: `ground_and_supply` (Iteration 2)

## 1. Executive Summary

* **Verdict**: `APPROVED` (`Status: OK`)
* **Active Finding Totals**: **0 🔴 Blocker**, **0 🟡 Major**, **0 🟢 Nit** (**0** in-delta/repair findings, **0** `[EARLIER-ROUND MISS]` findings).
* **Prior-Finding Closure**: All **9** active Iteration 1 findings (`CODE-001` through `CODE-009`) are verified `RESOLVED` with explicit code and test evidence across the active critic lenses; **1** untouched brownfield `DEFERRED` observation (`PRE-EXISTING`, `Cargo.toml:13`) is marked `HONORED` and excluded from active counts and verdict.
* **Swarm Execution & Lens Outcomes**:
  * `authenticity`: Completed (`compacted: false`) — `🟢 PASS` (0 findings). Audited `executor.rs` and `movement.rs` in `full` mode, `combat.rs`, `supply.rs`, and `validator.rs` in `delta` mode, and the complete 595-line `TestDiff` across `tests/calendar_and_weather.rs`, `tests/ground_execution.rs`, and `tests/validation_and_costs.rs`, confirming purely additive unmocked regression tests with zero test tampering and closure of `CODE-001` through `CODE-009`.
  * `security`: Completed (`compacted: false`) — `🟢 PASS` (0 findings). Verified elimination of the `CINV-2` rejection oracle (`CODE-001`), strict `ValidationView` allowlist parity in `has_active_controller` (`CODE-002`), fail-closed Phase 1 same-side occupancy rejection in `MoveFieldHq` (`CODE-003`), and clean closure of `CODE-006` through `CODE-009`; honored `DEFERRED` on brownfield `Cargo.toml:13`.
  * `runtime_resilience`: Completed (`compacted: false`) — `🟢 PASS` (0 findings). Verified panic-free arithmetic, bounded path/neighbor loops, two-phase atomicity, and closure of `CODE-001` through `CODE-003` and `CODE-006` through `CODE-009`.
  * `general`: Completed (`compacted: false`) — `🟢 PASS` (0 findings). Verified `diplomacy::resolve_active_controller` parity across `executor.rs` and `validator.rs`, zero behavioral drift across extracted helpers in `executor.rs`, and zero wrong behavior across all target files.
  * `contract_readability`: Completed (`compacted: false`) — `🟢 PASS` (0 findings). Verified `AGENTS.md` naming, doc-comment, and one-screen layout compliance and closure of `CODE-006`, `CODE-007`, `CODE-008`, and `CODE-009`.
  * `agentic_security`: Pruned pre-dispatch (`design.md` declares `Eval Scope: None` with zero prompt/skill/agent blueprint files in scope) — `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected`.
  * `prompt_governance`: Pruned pre-dispatch (`design.md` declares `Eval Scope: None` with zero prompt/skill/agent blueprint files in scope) — `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected`.
* **Compaction & Clean Full-Audit Rollup**:
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: `["crates/ground_and_supply/src/executor.rs", "crates/ground_and_supply/src/movement.rs"]` (both files marked `ReadMode: "full"` in Iteration 2 completed full-file review with `compacted: false` across all 5 active lenses; `combat.rs`, `supply.rs`, and `validator.rs` were audited cleanly in `delta` mode with `compacted: false` across all 5 active lenses and retain their Iteration 1 full-audit status).

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :---: | :--- | :--- | :--- |
| *(None)* | — | — | — | No active Blocker, Major, or Nit findings remain. |

### Prior-Finding Closure

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :---: | :--- |
| `CODE-001` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`, `security`, `runtime_resilience`, and `general`: `evaluate_occupied_move_step` (`crates/ground_and_supply/src/executor.rs:498-502`) now requires `resolve_active_controller(world, &occupant.owner_nation).is_ok()` alongside `can_attack_or_raid` before `plan_hostile_surprise_encounter`, falling through cleanly to `MoveUnitDisposition::NonHostileHalt` (`lines 525-530`); both capitulated-controller and active-controller branches are verified by additive tests in `crates/ground_and_supply/tests/ground_execution.rs:1318-1471`. |
| `CODE-002` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`, `security`, `runtime_resilience`, and `general`: `has_active_controller` (`crates/ground_and_supply/src/validator.rs:101-113`) verifies `spawned && !capitulated`, `controlling_major_power`, and `!controller.capitulated` strictly via `ValidationView::major_power_view` in exact parity with `diplomacy::resolve_active_controller`; `validate_attack_hex` (`lines 366-371`) rejects inactive/capitulated controllers with `ValidationErrorCode::RuleViolation`, covered in `crates/ground_and_supply/tests/validation_and_costs.rs:1230-1281`. |
| `CODE-003` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`, `security`, `runtime_resilience`, and `general`: `classify_field_hq_target_occupant` (`crates/ground_and_supply/src/executor.rs:1066-1100`, invoked in Phase 1 from `validate_move_field_hq_target:1104-1117`) rejects active same-side non-belligerent occupants with `GroundErrorCode::PreconditionFailed` and zero state mutation while permitting friendly-access co-location and preserving defensive recon halt for unseen non-friendly occupants; covered in `crates/ground_and_supply/tests/ground_execution.rs:1477-1513`. |
| `CODE-004` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity`: inspected `crates/ground_and_supply/src/turn_lifecycle.rs:120-184` (`validate_turn_transition_cursor`) alongside additive table-driven test `run_land_turn_transition_rejects_post_victory_skipped_backward_and_unknown_power_cursors` (`crates/ground_and_supply/tests/calendar_and_weather.rs:531-600`) exercising post-victory, skipped round (`1 -> 3` with `max_rounds >= 5`), backward round (`2 -> 1`), and unknown `MajorPowerId` with `GroundErrorCode::PreconditionFailed` and unchanged `WorldStateHash`. |
| `CODE-005` | `ACCEPTED (MODIFIED)` | `RESOLVED` | Verified by `authenticity`: additive table-driven tests cover all four `CommandableEntityRef` variants targeting `FieldHq` and unknown destination command nodes in validator (`crates/ground_and_supply/tests/validation_and_costs.rs:1309-1375`) and direct executor (`crates/ground_and_supply/tests/ground_execution.rs:1519-1589`), friendly-occupied `MoveFieldHq` in validator (`tests/validation_and_costs.rs:1286-1303`) and executor (`tests/ground_execution.rs:1496-1513`), and untested direct `EntrenchUnit`/`MoveFieldHq` precondition rejections (`tests/ground_execution.rs:1594-1658`). |
| `CODE-006` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `authenticity`, `security`, `runtime_resilience`, and `general`: `move_fuel_cost` (`crates/ground_and_supply/src/movement.rs:223-233`) and `attack_fuel_cost` (`lines 245-252`) doc comments now specify `fuel_use`/`mp_spent`/`max_mp` inputs, integer formulas, zero-input returns, and `max_mp == 0` / minimum-1 positive cost semantics. |
| `CODE-007` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `authenticity`, `security`, `runtime_resilience`, and `general`: `resolve_ground_combat` (`crates/ground_and_supply/src/combat.rs:1180-1218`) doc comment now documents `# Inputs & Preconditions`, `# Returns` (`GroundActionOutcome` events and `RawCombatReport`), and `# Errors`. |
| `CODE-008` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `authenticity`, `security`, `runtime_resilience`, and `general`: `crates/ground_and_supply/src/executor.rs` extracted `power_economy_stockpile` (`167-177`) and `power_fuel_stockpile` (`180-182`) across all fuel checks/deductions and split oversized `MoveUnit`/`MoveFieldHq` helpers into single-screen functions with zero behavioral drift. |
| `CODE-009` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `authenticity`, `security`, `runtime_resilience`, and `general`: renamed `direction_between_coords` to `direction_between_coordinates` (`crates/ground_and_supply/src/movement.rs:32,115,175`; `crates/ground_and_supply/src/combat.rs:22,775`) and `slot_ref` to `group_slot` (`crates/ground_and_supply/src/supply.rs:232-233`) with zero orphaned references. |
| `PRE-EXISTING` | `DEFERRED` | `HONORED` | Untouched brownfield workspace floor `Cargo.toml:13` (`serde_json = "1.0.154"`) lies outside `TargetProductionFiles` (`crates/ground_and_supply` has no `serde_json` production dependency) and remains deferred to a dedicated workspace dependency bump; excluded from active counts and verdict. |

---

### Pre-Existing (Untouched, Non-Blocking)

* **`Cargo.toml:13` (`[workspace.dependencies].serde_json = "1.0.154"`) — `DEFERRED` / `HONORED`:** Retained for tracking outside Cut 4 scope (`crates/ground_and_supply` has zero `serde_json` production dependency); excluded from `BlockerCount`, `MajorCount`, `NitCount`, and the `APPROVED` verdict.

---

## 3. Recommended Action Plan

1. **Proceed to Gate Completion**: All Iteration 1 findings (`CODE-001` through `CODE-009`) are verified closed with zero new Blocker, Major, or Nit defects across all 7 critic lenses (`Verdict: APPROVED`, `Status: OK`).
2. **Deferred Workspace Maintenance (Non-Blocking)**: Track the untouched root `Cargo.toml:13` `serde_json` floor bump (`>= 1.0.157` + `cargo update -p serde_json`) in a dedicated workspace dependency update outside Cut 4.
