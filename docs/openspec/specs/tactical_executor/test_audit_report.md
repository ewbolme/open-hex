---
sdd_report_id: TAR-tactical_executor
sdd_subsystem_id: tactical_executor
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: []
---

# Test Audit Report — `tactical_executor` (Iteration 4 — Step 4.5 Amendment)

## Audit Summary

* **Verdict**: `APPROVED` (`BlockerCount == 0`; the Step 4.5 `IMPASSE_BROKEN_TEST` sea-reveal amendments in `crates/tactical_executor/tests/naval_air_execution.rs` and `crates/tactical_executor/tests/pathfinding.rs` are verified sound, isolated, non-vacuous, and contract-aligned across `G-4`, `INV-1`, and `INV-2` with zero spec conflicts or fidelity regressions; `3` non-blocking 🟡 Majors and `2` 🟢 Nits are recorded as follow-up hardening/maintainability items)
* **Counts**: `0` 🔴 Blockers | `3` 🟡 Majors | `2` 🟢 Nits (active) | `1` Pre-Existing Untouched Brownfield Nit (non-blocking, carried forward)
* **Active Finding Breakdown**: `1` in-delta Iteration 4 Major (`TEST-001`), `2` `[EARLIER-ROUND MISS]` active Majors (`TEST-002`–`TEST-003` on untouched lines of `new_in_cut` `naval_air_execution.rs`), and `2` in-delta Nits (`TEST-004`–`TEST-005`); `0` untouched-legacy `[PRE-EXISTING]` Blockers or Majors.
* **Dispatched Auditors**:
  * `sdd_egm_code_auditor_test_rigor` — Completed (`compacted: false`, `0` Blockers, `3` Majors, `1` Nit)
  * `sdd_egm_code_auditor_test_fidelity` — Completed (`compacted: false`, `🟢 PASS`)
  * `sdd_egm_code_auditor_test_maintainability` — Completed (`compacted: false`, `0` Blockers, `0` Majors, `1` Nit)
  * `sdd_egm_code_auditor_eval_rigor` — `🟢 FAST_PASS: No eval files to audit` (Design Section 4 declares zero `eval`-tier deliverables; purely deterministic cut).
* **Unchanged Carryover Note**: Ten unchanged test files (`crates/tactical_executor/tests/common/mod.rs`, `crates/tactical_executor/tests/wire_dtos.rs`, `crates/tactical_executor/tests/stage2_delta.rs`, `crates/tactical_executor/tests/plan_validation.rs`, `crates/tactical_executor/tests/ground_execution.rs`, `crates/tactical_executor/tests/transport_host.rs`, `crates/tactical_executor/tests/stdio_host.rs`, `crates/tactical_executor/tests/wasm_parity.rs`, `crates/xtask/tests/tactical_executor_codegen.rs`, and brownfield `crates/xtask/tests/fog_of_war_codegen.rs`) were pruned from the Iteration 4 Step 4.5 active delta and carried forward from Iteration 3. The 4 Iteration 3 non-blocking Majors deferred at Confirmation 1 (`TEST-001` in `stage2_delta.rs`, `TEST-002`/`TEST-004` in `ground_execution.rs`, `TEST-003` in `plan_validation.rs`), Iteration 3 Nits (`TEST-005`–`TEST-008`), and Iteration 2 deferred Nits (`TEST-013`, `TEST-015`, `TEST-036`) remain honored as deferred on untouched files.
* **Compaction & Coverage Rollup**:
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: `[]` (both active Iteration 4 delta files, `naval_air_execution.rs` and `pathfinding.rs`, were audited in `"delta"` mode with exact Step 4.5 diffs and zero compaction; all `11 / 11` `new_in_cut` test files previously completed clean `"full"` audits in Iteration 2).

---

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `TEST-001` | 🟡 Major | `test_rigor` | `crates/tactical_executor/tests/pathfinding.rs:742-809` | `de_tf_port_north` at `(8, 4)` misses `AdjacentSeaHex` spotted-seed exclusion |
| `TEST-002` | 🟡 Major | `test_rigor` | `crates/tactical_executor/tests/naval_air_execution.rs:324-527` | `[EARLIER-ROUND MISS]` Multi-turn `ConvoyMission` Step 2 fallback is untested |
| `TEST-003` | 🟡 Major | `test_rigor` | `crates/tactical_executor/tests/naval_air_execution.rs:943-953` | `[EARLIER-ROUND MISS]` Distant `NavalStrike` asserts `!path.is_empty()`, allowing `ExactHex` |

---

## Blocker Findings

None. All three Step 4.5 sea-reveal tests (`naval_air_execution.rs:532`, `naval_air_execution.rs:661`, `pathfinding.rs:714`) now enforce strict pre-reveal unspotted preconditions (`!spotted_task_forces.contains_key("de_tf_ambush")` and `unspotted_view.spotted_task_forces.is_empty()`), preserve `scenario_schema` canonical validity on per-test owned `ScenarioBundle` copies, and genuinely verify behavioral divergence strictly after mid-Phase-B movement or `apply_recon_sweep`.

---

## Major Findings

### [🟡 Major] TEST-001: `de_tf_port_north` at `(8, 4)` Is Not Adjacent to `(9, 5)` Under `odd_q`, Leaving `SeaGoalMode::AdjacentSeaHex` Spotted-Seed Exclusion Untested
* **Location**: `crates/tactical_executor/tests/pathfinding.rs:742-809` (`find_bounded_sea_path_uses_sea_backward_dijkstra_around_spotted_enemies_in_both_modes`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        "de_tf_port_north",
        "de_tf_dd_port_north",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(8, 4),
  ```
* **What's Wrong**:
  1. The fixture places `de_tf_port_north` at `(8, 4)` and Step 4.5 asserts `spotted_view.spotted_task_forces.len() == 2` (line 789) before querying `SeaGoalMode::AdjacentSeaHex` for port `HexCoord::new(9, 5)` (lines 805–806).
  2. Under `odd_q` coordinates (odd column `x = 9` shifted down), `(9, 5)` has `hex_distance((9, 5), (8, 5)) == 1` and `hex_distance((9, 5), (8, 4)) == 2`; `(8, 5)` is the **sole** sea neighbor of `(9, 5)`, so `(8, 4)` is never inspected as an `AdjacentSeaHex` seed (and is a dead end once `(7, 4)` is blocked).
  3. **Sabotage proof:** Deleting the spotted-enemy seed exclusion guard `&& !spatial_index.spotted_task_force_hexes.contains(&neighbor_hex)` in `crates/tactical_executor/src/pathfinding/sea.rs:188-190` (mandated by `design.md` §2.3.2 #4) still yields `seed_hexes = [(8, 5)]` and leaves the entire test suite passing.
* **How to Fix**:
  1. Add a dedicated `AdjacentSeaHex` backward-Dijkstra spotted-seed exclusion test (or assertion pair) targeting a coastal land hex with multiple sea neighbors where the closer or lower-`HexId` sea neighbors are occupied by spotted enemy Task Forces.
  2. For example, target `SeaGoalMode::AdjacentSeaHex` on `(7, 3)` (whose sea neighbors are `(6, 4)`, `(7, 4)`, and `(8, 4)`) from a `1 MP` task force at `(5, 5)`:

     | Spotted Enemy Placement | Expected `find_bounded_sea_path` Result |
     | :--- | :--- |
     | None (`(6, 4)` and `(7, 4)` unblocked) | `Some(vec![HexCoord::new(5, 4)])` (lower `HexId` `53 < 66`) |
     | Spotted enemies on `(6, 4)` and `(7, 4)` | `Some(vec![HexCoord::new(6, 5)])` (routing toward unblocked seed `(8, 4)`) |

     Deleting `sea.rs:188-190` would seed blocked `(6, 4)` (`d(5, 4) == d(6, 5) == 1`) and wrongly pick `(5, 4)`, failing the test deterministically.

### [🟡 Major] TEST-002: [EARLIER-ROUND MISS] Multi-Turn `ConvoyMission` Fallback Approach (`find_convoy_approach_path_indexed` Step 2) Is Never Exercised
* **Location**: `crates/tactical_executor/tests/naval_air_execution.rs:324-527` (`executor_phase_b_executes_convoy_clear_on_route_escort_raid_and_blocked_detours`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    // 4. Off-route `Escort` at `(5, 4)` (`sz_mid`, equidistant g=1 from `(6, 4)` HexId 54 and
    //    `(6, 5)` HexId 66 in `sz_east`): spotted enemy blocking `(6, 4)` must divert to `(6, 5)`.
    insert_task_force(
        &mut bundle,
        "uk_tf_d_detour",
  ```
* **What's Wrong**:
  1. `design.md` §2.3.3 #2 Phase B (`G-4`) defines a two-stage `ConvoyMission` (`Raid`/`Escort`) approach: Step 1 selects a directly reachable on-route sea hex within current `movement_points_remaining` (`sea.rs:378-443`), and Step 2 falls back when no on-route hex is directly reachable by selecting the nearest unblocked route-zone hex minimizing `(hex_distance, hex_id)` and calling `find_bounded_sea_path_indexed(..., SeaGoalMode::ExactHex)` (`sea.rs:445-486`).
  2. In `naval_air_execution.rs`, `uk_tf_d_detour` (`6 MP` at `(5, 4)`) reaches `(6, 5)` in 1 step via Step 1, and `uk_tf_blocked` (lines 454–527) has every route hex blocked so Step 2 returns `None`.
  3. **Sabotage proof:** Replacing the entire 42-line Step 2 fallback in `crates/tactical_executor/src/pathfinding/sea.rs:445-486` with `None` keeps all tests in `naval_air_execution.rs` passing.
* **How to Fix**:
  1. Add a Phase B `ConvoyMission` test where an off-route task force in an adjacent sea zone (`sz_west`) lacks sufficient MP to reach any unblocked on-route hex in one turn—for example, a `1 MP` UK destroyer at `(4, 4)` targeting `convoy_mid_east` (`sz_mid`, `sz_east`) while a spotted German task force blocks `(5, 4)`.
  2. Assert that `execute_theater_plan` commits `MoveTaskForce` with exact path `vec![HexCoord::new(4, 5)]` (stepping toward nearest unblocked route-zone hex `(6, 4)` via Step 2 backward Dijkstra), emits no `SetConvoyMission`, and leaves `response.degraded_objectives.is_empty()`.

### [🟡 Major] TEST-003: [EARLIER-ROUND MISS] Distant `NavalStrike` Approach Asserts Only `!path.is_empty()`, Allowing `ExactHex` Instead of `AdjacentSeaHex`
* **Location**: `crates/tactical_executor/tests/naval_air_execution.rs:943-953` (`executor_phase_b_approaches_distant_naval_strike_and_degrades_with_domain_not_supported_on_ground_slice`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
            action: NavalAirAction::MoveTaskForce {
                task_force_id,
                path,
            },
        } if task_force_id.as_str() == "uk_tf_strike" && !path.is_empty()
  ```
* **What's Wrong**:
  1. Although the test doc comment states that `NavalStrike` approaches `(8, 5)` via bounded `AdjacentSeaHex` movement (`design.md` §2.3.3 #2 Phase B, `G-4`), the assertion checks only `!path.is_empty()`.
  2. Because `uk_tf_strike` starts at `(4, 5)` with `6 MP` and `hex_distance((4, 5), (8, 5)) == 4`, it has enough movement points to enter `(8, 5)` directly.
  3. **Sabotage proof:** Routing `NavalObjective::NavalStrike` in `crates/tactical_executor/src/executor/naval_phase.rs:517-542` via `SeaGoalMode::ExactHex` (sailing onto `(8, 5)` instead of stopping at an adjacent sea hex) or emitting any non-empty path still passes this test.
* **How to Fix**:
  1. Replace the `!path.is_empty()` predicate with an exact canonical path assertion `assert_eq!(path, &vec![HexCoord::new(5, 4), HexCoord::new(6, 4), HexCoord::new(7, 4)])`, proving `AdjacentSeaHex` termination at distance 1 from `(8, 5)` without entering `(8, 5)`.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| `TEST-004` | `crates/tactical_executor/tests/naval_air_execution.rs:702-752` | `executor_phase_b_invalidates_sea_backward_dijkstra_cache_after_mid_phase_reveal` omits direct pre-reveal `find_bounded_sea_path` (`Some(vec![(5, 4), (6, 4)])`), `response.visibility_expanded`, `response.degraded_objectives.is_empty()`, and post-run `spotted_task_forces.contains_key("de_tf_ambush")` assertions. | Add the pre-reveal stateless baseline assertion for `uk_tf_b` and post-execution assertions on `visibility_expanded`, `degraded_objectives`, and `de_tf_ambush` spotting so the test is self-contained. |
| `TEST-005` | `crates/tactical_executor/tests/pathfinding.rs:716-725` (`crates/tactical_executor/tests/naval_air_execution.rs:55-67`) | The 10-line eastern UK port-clearing setup (`convoy_routes.clear()` + `(6, 3)`/`(7, 3)` override reset) is factored into `clear_eastern_uk_ports` in `naval_air_execution.rs` but copied inline in `pathfinding.rs` (`AGENTS.md` Layout / Tests shared-helper rules). | Move `clear_eastern_uk_ports(bundle: &mut ScenarioBundle)` into `crates/tactical_executor/tests/common/mod.rs` and call it from both `naval_air_execution.rs` and `pathfinding.rs`. |

---

### Pre-Existing (Untouched, Non-Blocking)

* **`[PRE-EXISTING]` `TEST-036` (Carried Forward from Iteration 1, `🟢 Nit`)** — `crates/xtask/tests/fog_of_war_codegen.rs:219-380`: Untouched brownfield sibling test `cut3_schemas_enforce_draft_2020_12_strict_objects_command_node_kind_and_scalars` (162 lines) combines strict-object, `RenderSlice`/`CommandNodeKind`, and scalar/regex checks. Deferred outside the Iteration 4 delta; not counted in `BlockerCount` or `MajorCount`.

---

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| `Step 4.5 (IMPASSE_BROKEN_TEST)` | `RESOLVED` | `naval_air_execution.rs:55-67, 532-656, 661-753` and `pathfinding.rs:714-810` clear `convoy_routes` and `(6, 3)`/`(7, 3)` ports on per-test `sandbox_bundle()` copies and enforce explicit pre-reveal unspotted and post-reveal spotted assertions, preserving `scenario_schema` validity and eliminating Turn 1 `FACILITY_SENSOR_RANGE` contamination and latent vacuity. |
| `Iter 3 TEST-001` | `HONORED (DEFERRED)` | Untouched `crates/tactical_executor/tests/stage2_delta.rs:158-163, 221-227` remained deferred at Confirmation 1 per Iteration 4 `PriorAuditContext`. |
| `Iter 3 TEST-002` | `HONORED (DEFERRED)` | Untouched `crates/tactical_executor/tests/ground_execution.rs:537-570` remained deferred at Confirmation 1 per Iteration 4 `PriorAuditContext`. |
| `Iter 3 TEST-003` | `HONORED (DEFERRED)` | Untouched `crates/tactical_executor/tests/plan_validation.rs:1381-1399` remained deferred at Confirmation 1 per Iteration 4 `PriorAuditContext`. |
| `Iter 3 TEST-004` | `HONORED (DEFERRED)` | Untouched `crates/tactical_executor/tests/ground_execution.rs:449-599` remained deferred at Confirmation 1 per Iteration 4 `PriorAuditContext`. |
| `Iter 3 TEST-005`–`TEST-008` | `HONORED (DEFERRED)` | Untouched non-blocking Iteration 3 Nits in `plan_validation.rs`, `transport_host.rs`, `ground_execution.rs`, and `stage2_delta.rs` remained outside the Step 4.5 delta. |
| `Iter 2 TEST-013`, `TEST-015` | `HONORED (DEFERRED)` | Untouched non-blocking Iteration 2 Nits carried forward as deferred. |
| `Iter 1 TEST-036` | `HONORED (DEFERRED)` | Untouched brownfield `crates/xtask/tests/fog_of_war_codegen.rs:219-380` carried forward as non-blocking `[PRE-EXISTING]` Nit. |
