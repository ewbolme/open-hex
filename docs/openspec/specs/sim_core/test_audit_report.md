---
sdd_report_id: TAR-sim_core
sdd_subsystem_id: sim_core
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: []
---

# Test Audit Report: `sim_core` (Iteration 3)

## Audit Summary

* **Verdict**: `APPROVED` (`0` 🔴 Blockers, `0` 🟡 Majors, `1` 🟢 Nit)
* **Active Finding Breakdown**: `0` in-delta / called-helper Blocker or Major findings (`1` in-delta `🟢 Nit`); `0` `[EARLIER-ROUND MISS]`; `0` `[PRE-EXISTING]`
* **Dispatched Auditors**:
  * `sdd_egm_code_auditor_test_rigor` (`compacted: false`) — `🟢 PASS`
  * `sdd_egm_code_auditor_test_fidelity` (`compacted: false`) — `🟢 PASS`
  * `sdd_egm_code_auditor_test_maintainability` (`compacted: false`) — `0` Blockers, `0` Majors, `1` Nit
* **Pruned Tiers**: `sdd_egm_code_auditor_eval_rigor` — `🟢 FAST_PASS: No eval files to audit` (`design.md` §4.3.2 declares a purely deterministic cut with zero eval deliverables)
* **Unchanged Carryover Files**: `7` unchanged files in `TargetTestFiles` carried forward cleanly from Iteration 2 (`crates/scenario_schema/tests/sim_core_compat.rs`, `crates/sim_core/tests/common/mod.rs`, `crates/sim_core/tests/common/reference.rs`, `crates/sim_core/tests/dtos_and_memory.rs`, `crates/xtask/tests/codegen_and_drift.rs`, `crates/xtask/tests/common/mod.rs`, `crates/xtask/tests/sim_core_codegen.rs`)
* **Compacted Agents**: `[]`
* **Unknown Compaction Agents**: `[]`
* **Clean Full-Audited Files**: `[]` *(all `6` active modified test files were audited cleanly in `delta` mode per `ReadMode` this round following clean `full`-mode audits in Iteration 2)*

---

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| **TEST-001** | 🟢 Nit | `test_maintainability` | `crates/sim_core/tests/determinism_and_math.rs:1158-1175`; `crates/sim_core/tests/wasm_parity.rs:87-122` | Duplicated inline `oracle_bps_draw` closure across native and WASM PRNG tests |

---

## Blocker Findings

None.

---

## Major Findings

None.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| **TEST-001** | `crates/sim_core/tests/determinism_and_math.rs:1158-1175`; `crates/sim_core/tests/wasm_parity.rs:87-122` | Both files define an identical 12-line `bps_bound` / `bps_threshold` / `oracle_bps_draw` rejection-sampling closure inline using `Box<dyn FnMut(u32) -> u64>` despite sharing `common/reference.rs`. | Extract a shared helper (e.g., `pub fn reference_draw_bps(mut draw_at: impl FnMut(u32) -> u64) -> (u16, u32)`) into `crates/sim_core/tests/common/reference.rs` and reuse it in both test files. |

---

### Pre-Existing (Untouched, Non-Blocking)

None — zero pre-existing non-blocking findings reported (`crates/xtask/tests/codegen_and_drift.rs` remains untouched, honoring the engineer's `REJECTED` disposition on Iteration 1 `TEST-026`).

---

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| **TEST-001** | `RESOLVED` | `crates/sim_core/tests/determinism_and_math.rs:1403, 1433-1435` expects `Ok(0)` for `apply_modifier_bps_u16(100, -10_001)` per §2.4.4 truncation-toward-zero, adds `-1` underflow checks `(10_000, -10_001)` and `(100, -10_100)`, and adds `scale_bps_i64(i64::MIN, 20_000) == Err(IntegerOverflow)`. |
| **TEST-002** | `RESOLVED` | `crates/sim_core/tests/determinism_and_math.rs:539-573, 644-660` isolates all three `from_checkpoint` diplomacy negatives without masking (`germany.belligerent = false`, aligned `norway` under `uk` set to `belligerent = false`, and `canada` controller changed to belligerent `usa` with reparented default command node and units). |
| **TEST-003** | `RESOLVED` | `crates/sim_core/tests/init_and_diplomacy.rs:511-533` asserts immediate post-depletion `movement_points_remaining == 0` / `has_acted == true` plus `UnknownEntity` negatives on `set_ground_unit_mp_and_acted` and `set_task_force_mp_and_acted`; `crates/sim_core/tests/cinv6_custody_and_roles.rs:844-859, 886-897` asserts updated `command_node_id` immediately after `reassign_command` across all four commandable domains. |
| **TEST-004** | `RESOLVED` | `crates/sim_core/tests/spatial_and_kernels.rs:917-923, 1058-1078` relaxes all four wrong-domain `UnitTypeId` queries (`is_hex_in_airfield_range`, `effective_ground_stats`, `effective_naval_stats`, `effective_air_stats`) to `matches!(error.code, SimErrorCode::InvalidStateTransition | SimErrorCode::UnknownEntity)`. |
| **TEST-005** | `RESOLVED` | Relaxed all three unpinned single-code assertions to contract-compliant sets: `cinv6_custody_and_roles.rs:270-273` (`ShipConservationViolation | DuplicateEntity`), `hex_economy_and_events.rs:80-83` (`InvalidStateTransition | InvalidTerrain`), and `hex_economy_and_events.rs:264-267` (`InvalidStateTransition | OutOfBounds`). |
| **TEST-006** | `RESOLVED` | `crates/sim_core/tests/determinism_and_math.rs:1112-1120, 1141-1187` adds `AiRngKey::draw_bounded_u64` zero-bound (unchanged cursor `7`) and `u64::MAX / 2 + 2` rejection-sampling checks plus exact reference-oracle `draw_bps` checks for both keys; `crates/sim_core/tests/wasm_parity.rs:87-130` adds matching reference-oracle `draw_bps` checks on `wasm32`. |
| **TEST-007** | `RESOLVED` | `crates/sim_core/tests/spatial_and_kernels.rs:715-720, 757-776, 1087-1226` pins `sea_zone_for_slot(SeaZoneSlot(0)) == Ok(&slug("sz_east"))`, exact ordered `convoy_route_sea_zones` slice + `UnknownEntity`, asymmetric `+2_500`/`+5_000` bps tech scaling across ground/naval/air, and `extreme_clamp` lower-bound clamping (`speed_knots == 1`, `range_hexes == 1`). |
| **TEST-008** | `RESOLVED` | `crates/sim_core/tests/spatial_and_kernels.rs:540-568` moves `uk_hq_spanning` on `state_64` from `(1, 1)` (chunk `(0, 0)`) to UK-owned `(35, 1)` (chunk `(2, 0)`), asserting `span_link` eviction from chunks `(0, 0)` and `(1, 0)`, retention in `(2, 0)`, and `verify_cinv6()`. |
| **TEST-009** | `RESOLVED` | `crates/sim_core/tests/cinv6_custody_and_roles.rs:440-488, 702-763` adds four isolated fail-closed `disband_task_force` negative cases and full-sink `sink_ships_in_task_force` verification (TF removal, descending `UnitId` embarked destruction, `combat_support` pruning, HQ subordinate purge); `crates/sim_core/tests/hex_economy_and_events.rs:133-142` adds positive `set_hex_infra_damage(..., 15)` value assertion. |
| **TEST-010** | `RESOLVED` | `crates/sim_core/tests/cinv6_custody_and_roles.rs:228-235, 276-282` builds a dual-port UK bundle (`port_level = 1` on UK coastal `(1, 1)`) and relocates `uk_cruiser_new` to friendly UK port `(1, 1)`. |
| **TEST-011** | `RESOLVED` | `crates/sim_core/tests/spatial_and_kernels.rs:340-365` verifies exact single-bit reciprocal `has_river`/`has_strait` masks on all 6 neighbor hexes across `HexDir::ALL`. |
| **TEST-012** (`determinism_and_math.rs`) | `RESOLVED` | `crates/sim_core/tests/determinism_and_math.rs:1323-1329` adds `seasoned.dilute_with_replacements(0, BPS_SCALE + 1, rookie)` expecting `SimErrorCode::OutOfBounds`. |
| **TEST-012** (`sim_core_compat.rs`) | `HONORED (REJECTED/DEFERRED)` | Engineer `DEFERRED` Nit on untouched sibling `crates/scenario_schema/tests/sim_core_compat.rs` to preserve byte-identical untouched test file. |
| **TEST-013** | `RESOLVED` | `destroyed_by_tf` renamed to `destroyed_by_task_force` (`crates/sim_core/tests/cinv6_custody_and_roles.rs:676, 680`). |
| **TEST-014** | `RESOLVED` | `transport_tf` renamed to `transport_task_force` (`crates/sim_core/tests/determinism_and_math.rs:703, 709`); `start_idx` renamed to `sim_start_index` / `ai_start_index` (`lines 1125-1155`). |
| **TEST-015** | `RESOLVED` | Unrelated trailing `StaticScenario::from_bundle` smoke check and unused import removed (`crates/sim_core/tests/determinism_and_math.rs:25, 1446`). |
| **TEST-016** | `RESOLVED` | `after_valid_econ` renamed to `after_valid_economy` (`crates/sim_core/tests/hex_economy_and_events.rs:204, 235`). |
| **TEST-017** | `RESOLVED` | `tf_ship` renamed to `task_force_ship` (`crates/sim_core/tests/init_and_diplomacy.rs:668, 679`). |
| **Iter 1 TEST-026** | `HONORED (REJECTED/DEFERRED)` | Standing engineer `REJECTED` disposition on untouched Cut 1 brownfield `crates/xtask/tests/codegen_and_drift.rs` honored. |
