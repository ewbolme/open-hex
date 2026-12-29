---
sdd_report_id: TAR-economy_and_production
sdd_subsystem_id: economy_and_production
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/economy_and_production/tests/common/mod.rs
  - crates/economy_and_production/tests/common/sandbox_fixture.rs
  - crates/economy_and_production/tests/convoys.rs
  - crates/economy_and_production/tests/extraction_and_factories.rs
  - crates/economy_and_production/tests/industrial_actions.rs
  - crates/economy_and_production/tests/maintenance_actions.rs
  - crates/economy_and_production/tests/refit_actions.rs
  - crates/economy_and_production/tests/research_and_queue_actions.rs
  - crates/economy_and_production/tests/research_and_turn_start.rs
---

# Test Audit Report: `economy_and_production` (Iteration 3)

## Audit Summary

* **Verdict**: `APPROVED` (0 `🔴 Blocker`, 4 `🟡 Major`, 3 `🟢 Nit`)
* **Design Contract**: `docs/openspec/specs/economy_and_production/design.md` (Goals `G-1`–`G-6`, Invariants `INV-1`–`INV-6`)
* **Zero-Test Guardrail**: Passed (13 unit/integration test files on disk; `Eval Scope: None` in design Section 4.3.2)
* **Spec Conflict Escalation**: None (zero opposing Blocker demands and zero `SPEC_AMBIGUITY` escalations)
* **Delta Breakdown**: Of 4 active `🟡 Major` findings, `3` are in-delta on modified/new Iteration 3 files (`TEST-001`, `TEST-002`, `TEST-003`), `1` is `[EARLIER-ROUND MISS]` on untouched lines in a `new_in_cut` file (`TEST-004` in `extraction_and_factories.rs`), and `0` are `[PRE-EXISTING]` pre-cut legacy observations.
* **Unchanged / Pruned Notes**:
  * `sdd_egm_code_auditor_eval_rigor`: `🟢 FAST_PASS: No eval files to audit` (pruned; no eval-tier deliverables declared or present).
  * `crates/economy_and_production/tests/pure_helpers.rs`: `🟢 FAST_PASS (Carryover): Unchanged unit test file(s) carried forward from prior pass` (`FileStatus: "unchanged"`, excluded from `clean_full_audited_files`; prior Nit `TEST-012` honored as deferred).
  * `crates/economy_and_production/tests/validator_guards.rs`: `🟢 FAST_PASS (Carryover): Unchanged unit test file(s) carried forward from prior pass` (`FileStatus: "unchanged"`, excluded from `clean_full_audited_files`).
  * `crates/economy_and_production/tests/production_queue.rs`: `🟢 FAST_PASS (Carryover): Unchanged unit test file(s) carried forward from prior pass` (`FileStatus: "unchanged"`, excluded from `clean_full_audited_files`; prior Nit `TEST-013` honored as deferred).
  * `crates/economy_and_production/tests/wasm_parity.rs`: `🟢 FAST_PASS (Carryover): Unchanged unit test file(s) carried forward from prior pass` (`FileStatus: "unchanged"`, excluded from `clean_full_audited_files`).
* **Auditor Status**:
  * `sdd_egm_code_auditor_test_rigor`: Completed (`compacted: false`; 0 Blocker, 4 Major, 1 Nit)
  * `sdd_egm_code_auditor_test_fidelity`: Completed (`compacted: false`; `🟢 PASS`)
  * `sdd_egm_code_auditor_test_maintainability`: Completed (`compacted: false`; 0 Blocker, 0 Major, 2 Nit)
  * `sdd_egm_code_auditor_eval_rigor`: Pruned (`FAST_PASS`)
* **Compacted Agents**: None (`[]`)
* **Unknown Compaction Agents**: None (`[]`)
* **Clean Full-Audited Files**: All 9 active files in `ModifiedTestFiles` audited in `full` mode with zero compaction.
* **Prior-Finding Closure Summary**: Of 13 Iteration 2 findings, `11` are `RESOLVED` (`TEST-001`–`TEST-011`, including all 4 Blockers and all 7 Majors) and `2` are `HONORED (DEFERRED)` (`TEST-012`, `TEST-013` on untouched sibling files).
* **Clean Control Notes**: Real production artifacts and isolated faithful doubles verified across all 9 active files with zero state leaks or SUT bypasses; doc comments naming design goals/invariants, helper cohesion, naming rules (aside from `TEST-006`), and absence of hand-rolled parsers/stdout scrapers are clean across all 9 active files.

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🟡 Major | `test_rigor` | `convoys.rs:385-409` | Partial-interdiction convoy test omits sender and receiver stockpile assertions |
| TEST-002 | 🟡 Major | `test_rigor` | `refit_actions.rs:331-379`, `maintenance_actions.rs:25-86, 519-630` | Positive maintenance and refit tests omit active aligned-minor entities |
| TEST-003 | 🟡 Major | `test_rigor` | `industrial_actions.rs:166-184` | ConvertCivilianFactory omits belligerent allied-hex ownership rejection |
| TEST-004 | 🟡 Major | `test_rigor` | `extraction_and_factories.rs:130-171` | [EARLIER-ROUND MISS] Manpower replenishment omits belligerent-ally exclusion check |
| TEST-005 | 🟢 Nit | `test_rigor` | `maintenance_actions.rs:522-530, 577-582` | Embarked ground-unit negative test omits steel from UK stockpile |
| TEST-006 | 🟢 Nit | `test_maintainability` | `common/mod.rs:34,133` | Abbreviated Params and params names in LandUnitSpawnParams helper |
| TEST-007 | 🟢 Nit | `test_maintainability` | `maintenance_actions.rs:748-813` | Trailing in-place mutations in 161-line ship/air rejection test |

---

## Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-001 | RESOLVED | `world_with_uk_active` and `economy_sandbox_world_with_allied_france` in `common/sandbox_fixture.rs` validate the bundle, invoke `advance_turn(1, PlayableSide::Allies, slug("uk"))`, assert `active_power == "uk"`, and are used across all UK-active action tests adding `france` (`industrial_actions.rs`, `research_and_queue_actions.rs`, `maintenance_actions.rs`, `refit_actions.rs`). |
| TEST-002 | RESOLVED | `common::assert_accepted_and_execute` validates `FowSession::validate_action`, `validate_live_action`, and `validate_stage2_action` before `execute_economy_action`; positive tests for all 10 `EconomyAction` variants now execute through it (or explicit 3-path assertions in `refit_actions.rs`). |
| TEST-003 | RESOLVED | `research_and_queue_actions.rs` asserts full `ProductionQueueItem` struct equality (`unit_type_id`, `target_hex`, `command_node_id`, `owner_nation`, `remaining_ic`, `total_ic`) on all appended orders. |
| TEST-004 | RESOLVED | `maintenance_actions_reject_full_strength_ahead_of_insufficient_resources` supplies `(3, 1)`, `(5, 5)`, and `(0, 0)` to `65` and zeroes UK stockpiles before asserting `RuleViolation` across all three maintenance actions. |
| TEST-005 | RESOLVED | The 100% interdiction step in `convoys.rs` now asserts exact non-zero `shipped_*`, `lost_*`, USA stockpile deductions, and unchanged UK stockpiles. |
| TEST-006 | RESOLVED | `start_power_economy_turn_keys_variance_roll_by_turn_and_action_seq` selects a seed whose `(3, 7)` threshold strictly differs from `(1, 0)`, `(3, 0)`, and `(1, 7)`, isolating both `turn` and `action_seq`. |
| TEST-007 | RESOLVED | `industrial_actions.rs` now covers `BuildMilitaryFactory` `count: 2`, aligned-minor build and mine development, `BuildMilitaryFactory` `u16` overflow, and belligerent allied France `DevelopMine` `NotOwnedByActivePower` rejection. |
| TEST-008 | RESOLVED | `maintenance_actions.rs` and `refit_actions.rs` now cover positive belligerent allied France base maintenance/refit and `refit_tier == unlocked_tech_tier == 1` repeat-refit `RuleViolation` rejection. |
| TEST-009 | RESOLVED | `research_and_queue_actions.rs` now seeds 63 items, verifies the 64th succeeds via `assert_accepted_and_execute`, and verifies the 65th fails atomically. |
| TEST-010 | RESOLVED | `extraction_and_factories.rs` now sets `ic_per_military_factory = MAX_JS_SAFE_INT` with 2 military factories and asserts `nominal_ic`, `produced_ic`, `stockpile.available_ic`, and `fow_view` clamping. |
| TEST-011 | RESOLVED | `maintenance_and_refit_actions.rs` split cleanly into `maintenance_actions.rs` (8 focused tests, 813 lines) and `refit_actions.rs` (8 focused tests, 617 lines) on fresh worlds. |
| TEST-012 | HONORED (DEFERRED) | Untouched clean sibling file `pure_helpers.rs` carried forward without re-flagging. |
| TEST-013 | HONORED (DEFERRED) | Untouched clean sibling file `production_queue.rs` carried forward without re-flagging. |

---

## Blocker Findings

None.

---

## Major Findings

### [🟡 Major] TEST-001: Partial-Interdiction Convoy Test Never Asserts Sender or Receiver Stockpile Mutations
* **Location**: `crates/economy_and_production/tests/convoys.rs:385-409` (`resolve_convoy_routes_combines_port_damage_and_interdiction_with_conservation`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  // Reverse port damage asymmetry (`origin_damage 60 > dest_damage 20`) -> port_factor = 4_000.
  // Route payload is 60 raw_materials, 40 steel, 50 fuel -> 24 raw_materials, 16 steel, 20 fuel.
  let usa_before_total_loss = world.economy().stockpiles["usa"].clone();
  let uk_before_total_loss = world.economy().stockpiles["uk"].clone();
  ```
* **What's Wrong**:
  1. After the first `resolve_convoy_routes` call with partial interdiction (`3_333` bps: `shipped = {raw_materials: 32, steel: 21}, fuel = 27`; `delivered = {raw_materials: 21, steel: 14}, fuel = 18`), the test checks only the returned `ConvoyRouteOutcome` fields and snapshots `usa_before_total_loss` / `uk_before_total_loss` without asserting their values.
  2. In the saturation test (`lines 572-615`, `interdiction_bps = 2_000`), UK starts near `MAX_JS_SAFE_INT` so both `shipped` and `delivered` clamp to `MAX_JS_SAFE_INT`, and neither USA stockpiles nor UK `steel` are asserted.
  3. A defective `resolve_convoy_routes` implementation that reports accurate `delivered`/`lost` telemetry while crediting `shipped` (instead of `delivered`) to the receiver when `delivered > 0`—or deducting `delivered` (instead of `shipped`) from the sender—passes the entire `convoys.rs` suite green.
* **How to Fix**:
  1. Immediately after asserting `route.lost_fuel == 9` (lines 404-409), assert the exact post-partial-interdiction `WorldState` balances on `usa_before_total_loss` (`raw_materials == 208`, `steel == 139`, `aluminum == 80`, `fuel == 373` — deducted by `shipped`) and `uk_before_total_loss` (`raw_materials == 141`, `steel == 94`, `aluminum == 40`, `fuel == 218` — credited strictly by `delivered`, not `shipped`).

### [🟡 Major] TEST-002: Positive Maintenance and Refit Tests Never Exercise Active Aligned-Minor Entities
* **Location**: `crates/economy_and_production/tests/refit_actions.rs:331-379` (`refit_ground_unit_succeeds_on_supplied_belligerent_allied_hex`), `crates/economy_and_production/tests/maintenance_actions.rs:25-86, 519-630`
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  LandUnitSpawnParams {
      unit_slug: "uk_bef_armor",
      unit_type_slug: "armor_div",
      owner_nation: major_nation("uk"),
      command_node_slug: "uk_theater_west",
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.5 Shared Entity Maintenance Rules specifies that `ReinforceGroundUnit`, `RepairPortShip`, `ReinforceAirWing`, and `RefitEntity` accept entities owned by either `active_power` or an active, non-capitulated aligned minor controlled by `active_power` (spending `active_power`'s stockpiles and applying `active_power`'s `unlocked_tech_tier`).
  2. Across all 16 tests in `maintenance_actions.rs` and `refit_actions.rs`, every positive maintenance or refit target is owned by `Major("uk")`.
  3. In `refit_actions.rs`, no test ever targets an aligned-minor entity; in `maintenance_actions.rs`, `canada_infantry_1` appears only in negative tests asserting `EconomyErrorCode::PreconditionFailed` on `execute_economy_action`, so an implementation rejecting aligned-minor entities passes green.
* **Recommended Tests**:
  1. Add a positive `ReinforceGroundUnit` case via `assert_accepted_and_execute` on damaged, supplied `canada_infantry_1` in `maintenance_actions.rs`, verifying UK stockpile deductions and updated Canadian unit strength/XP.
  2. Add a positive `RefitEntity` case via `assert_accepted_and_execute` on a supplied `minor_nation("canada")`-owned `armor_div` in `refit_actions.rs`, verifying UK's unlocked `armor` tier upgrades the aligned-minor division's `refit_tier` and deducts UK's stockpiles.

### [🟡 Major] TEST-003: `ConvertCivilianFactory` Omits Belligerent Allied-Hex Ownership Rejection
* **Location**: `crates/economy_and_production/tests/industrial_actions.rs:166-184` (`factory_actions_reject_illegal_preconditions_atomically`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  "allied France hex forbidden",
  200,
  EconomyAction::BuildMilitaryFactory {
      hex: HexCoord::new(4, 3),
      count: 1,
  },
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.5 and §3.3 require `ConvertCivilianFactory`, `BuildMilitaryFactory`, and `DevelopMine` to reject belligerent allied hexes (requiring controlling-power ownership rather than `can_share_friendly_access`).
  2. While `factory_actions_reject_illegal_preconditions_atomically` pairs `ConvertCivilianFactory` and `BuildMilitaryFactory` across capitulated minor, zero count, insufficient IC, and `u16` overflow checks, the belligerent allied France `(4, 3)` rejection (where Paris already has `civilian_factories: 2`) is tested only for `BuildMilitaryFactory`.
  3. If production code accidentally gates `ConvertCivilianFactory` on `can_share_friendly_access`, capitulated Belgium `(1, 2)` still fails (`can_share_friendly_access == false`) and the suite stays green.
* **Recommended Tests**:
  1. Add a paired table entry in `factory_actions_reject_illegal_preconditions_atomically` for `EconomyAction::ConvertCivilianFactory { hex: HexCoord::new(4, 3), count: 1 }` with `available_ic = 200`, expecting `ValidationErrorCode::NotOwnedByActivePower` and `EconomyErrorCode::PreconditionFailed`.

### [🟡 Major] TEST-004: [EARLIER-ROUND MISS] Manpower Replenishment Never Verifies Belligerent-Ally Exclusion
* **Location**: `crates/economy_and_production/tests/extraction_and_factories.rs:130-171` (`start_power_economy_turn_includes_active_minor_factories_and_excludes_capitulated_and_allies`, `start_power_economy_turn_replenishes_manpower_from_major_and_active_aligned_minors`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  // UK owns 2 factories on London + active Canada's 1 factory = 3 factories -> 30 IC.
  // Capitulated Belgium (2 factories + chromium deposit) and ally France (1 factory + tungsten
  // deposit) must be excluded.
  assert_eq!(report.nominal_ic, 30);
  assert_eq!(report.produced_ic, 30);
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.1 restricts deposits, factories, and manpower replenishment strictly to hexes owned by `power` or an active aligned minor controlled by `power` (excluding belligerent allies).
  2. `start_power_economy_turn_replenishes_manpower_from_major_and_active_aligned_minors` (lines 152-171) uses `economy_sandbox_world(103)` where the only other Allied major power (`usa`) is pre-war neutral (`can_share_friendly_access == false`), while `start_power_economy_turn_includes_active_minor_factories_and_excludes_capitulated_and_allies` (lines 93-147) adds belligerent ally `france` (Paris = `8` VP at `5_000` bps -> `400` manpower) but asserts only factory IC and deposit extraction—never `report.manpower_gained` or `stockpile.manpower`.
  3. A buggy implementation scoping manpower replenishment via `can_share_friendly_access` instead of controlling-power ownership passes green.
* **Recommended Tests**:
  1. Assert `assert_eq!(report.manpower_gained, 700);` and `assert_eq!(world.economy().stockpiles["uk"].manpower, 5_700);` in `start_power_economy_turn_includes_active_minor_factories_and_excludes_capitulated_and_allies` (verifying Paris's `8` VP is excluded alongside capitulated Belgium's `3` VP).

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-005 | `crates/economy_and_production/tests/maintenance_actions.rs:522-530, 577-582` | `uk_armor_1` (`armor_div`) requires `steel`, so seeding only `raw_materials: 40` leaves UK short of `steel` during the embarked ground-unit rejection case. | Seed `material_map(&[("raw_materials", 40), ("steel", 20)])` in `reinforce_ground_unit_rejects_state_supply_and_access_violations`. |
| TEST-006 | `crates/economy_and_production/tests/common/mod.rs:34,133` | `AGENTS.md` prohibits abbreviations not used by the design or external interfaces (`LandUnitSpawnParams` / `params` abbreviate `Parameters` / `parameters`; 2 names, below the 3-name Major threshold). | When next touching `common/mod.rs`, rename `LandUnitSpawnParams` -> `LandUnitSpawnParameters` and `params` -> `parameters`. |
| TEST-007 | `crates/economy_and_production/tests/maintenance_actions.rs:748-813` | `repair_port_ship_and_reinforce_air_wing_reject_state_supply_and_access_violations` (161 lines) performs four sequential in-place mutations on the same `world` after its 6-case rejection loop. | Optionally split `RepairPortShip` and `ReinforceAirWing` rejection checks into separate tests or clone `world` per trailing phase. |
