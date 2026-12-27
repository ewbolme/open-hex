---
sdd_report_id: TAR-fog_of_war
sdd_subsystem_id: fog_of_war
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: []
---

# Test Audit Report: `fog_of_war` (Iteration 4)

## Audit Summary

* **Verdict**: `APPROVED`
* **Active Finding Counts**: `0` 🔴 Blockers, `1` 🟡 Major, `0` new 🟢 Nits (`3` prior Majors and `4` prior Nits `HONORED (DEFERRED)` under `DEC-022` carried forward below)
  * **Active Blocker/Major Split**: `0` in-delta / called-helper vs. `1` `[EARLIER-ROUND MISS]` (`0` 🔴 Blockers, `1` 🟡 Major); `0` `[PRE-EXISTING]` observations.
* **Step 4.5 Broken-Test Amendment Verification**: Verified clean (`0` regressions). Amending `crates/fog_of_war/tests/stage2_and_validation.rs:523` from `hex_id(2, 2)` to `hex_id(2, 3)` satisfies `odd-q` adjacency to port `(1, 2)` on `TerrainType::Coastal` (`hex_distance == 1`), moves `uk_destroyer_1` (`sensor_range = 2`) out of persistent range of `(4, 1)` (`hex_distance == 3 > 2`) so `(4, 1)` stays strictly `HexVisibility::Transient`, preserves persistent spotting of `germany_task_force_1` at `(3, 0)` via `usa_destroyer_1` at `(1, 0)`, and preserves every existing parity assertion without weakening.
* **Dispatched Auditors**:
  * `sdd_egm_code_auditor_test_rigor` — completed (`compacted: false`; 1 active test file in `delta` mode; `0` Blockers, `1` `[EARLIER-ROUND MISS]` Major)
  * `sdd_egm_code_auditor_test_fidelity` — completed (`compacted: false`; 1 active test file in `delta` mode; `🟢 PASS`)
  * `sdd_egm_code_auditor_test_maintainability` — completed (`compacted: false`; 1 active test file in `delta` mode; `🟢 PASS`)
  * `sdd_egm_code_auditor_eval_rigor` — `🟢 FAST_PASS: No eval files to audit` (purely deterministic cut; zero `eval`-tier deliverables declared in `docs/openspec/specs/fog_of_war/design.md` §4)
* **Unchanged Files Carried Forward**: `crates/fog_of_war/tests/common/mod.rs`, `crates/fog_of_war/tests/events_and_combat_reports.rs`, `crates/fog_of_war/tests/observer.rs`, `crates/fog_of_war/tests/projections_and_allowlists.rs`, `crates/fog_of_war/tests/revisions_and_render_slice.rs`, `crates/fog_of_war/tests/testkit_conformance.rs`, `crates/fog_of_war/tests/visibility_and_recon.rs`, `crates/fog_of_war/tests/wasm_parity.rs`, `crates/sim_core/tests/chunk_refs.rs`, `crates/xtask/tests/common/mod.rs`, `crates/xtask/tests/fog_of_war_codegen.rs`, and `crates/xtask/tests/sim_core_codegen.rs` remained unchanged from Iteration 3 (`0` active Blockers; deferred `DEC-022` items preserved below).
* **Compaction Telemetry**: `CompactedAgents: []`, `UnknownCompactionAgents: []`, `CleanFullAuditedFiles: []` (the sole active file `crates/fog_of_war/tests/stage2_and_validation.rs` was cleanly re-audited in `delta` mode following its prior clean full audit).

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| Step 4.5 (`IMPASSE_BROKEN_TEST`) | RESOLVED | `crates/fog_of_war/tests/stage2_and_validation.rs:523` changed `hex_id(2, 2)` -> `hex_id(2, 3)` (`hex_distance((1, 2), (2, 3)) == 1`, `hex_distance((2, 3), (4, 1)) == 3 > 2`), keeping `(4, 1)` strictly `HexVisibility::Transient` with zero regressions or oracle weakening. |
| Iter 3 `TEST-001` | HONORED (DEFERRED) | Deferred under Confirmation 1 (`DEC-022`); `crates/fog_of_war/tests/observer.rs` unchanged in Iteration 4; carried forward in Deferred Majors section below. |
| Iter 3 `TEST-002` | HONORED (DEFERRED) | Deferred under Confirmation 1 (`DEC-022`); `crates/fog_of_war/tests/observer.rs` unchanged in Iteration 4; carried forward in Deferred Majors section below. |
| Iter 3 `TEST-003` | HONORED (DEFERRED) | Deferred under Confirmation 1 (`DEC-022`); `crates/fog_of_war/tests/revisions_and_render_slice.rs` unchanged in Iteration 4; carried forward in Deferred Majors section below. |
| Iter 3 `TEST-004` | HONORED (DEFERRED) | Deferred under Confirmation 1 (`DEC-022`); `crates/fog_of_war/tests/observer.rs` unchanged in Iteration 4; carried forward in Minor / Nit table below. |
| Iter 3 `TEST-005` | HONORED (DEFERRED) | Deferred under Confirmation 1 (`DEC-022`); `crates/fog_of_war/tests/revisions_and_render_slice.rs` unchanged in Iteration 4; carried forward in Minor / Nit table below. |
| Iter 3 `TEST-006` | HONORED (DEFERRED) | Deferred under Confirmation 1 (`DEC-022`); `crates/fog_of_war/tests/common/mod.rs` unchanged in Iteration 4; carried forward in Minor / Nit table below. |
| Iter 3 `TEST-007` | HONORED (DEFERRED) | Deferred under Confirmation 1 (`DEC-022`); `crates/sim_core/tests/chunk_refs.rs` unchanged in Iteration 4; carried forward in Minor / Nit table below. |

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🟡 Major | `test_rigor` | `crates/fog_of_war/tests/stage2_and_validation.rs:573-700` | [EARLIER-ROUND MISS] Missing negative redaction controls on inline live ValidationView accessors |

---

## 🔴 Blocker Findings

None.

---

## 🟡 Major Findings

### [🟡 Major] TEST-001: [EARLIER-ROUND MISS] Missing negative redaction/isolation controls on inline `ValidationView::from_live` accessors
* **Location**: `crates/fog_of_war/tests/stage2_and_validation.rs:573-700` (`validation_view_matches_fow_view_with_exact_value_equality_across_all_accessors`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        assert_eq!(
            view.major_power_view(&slug("uk")),
            Some(fow_view.diplomacy.major_powers["uk"].clone())
        );
  ```
* **What's Wrong**:
  1. `major_power_view` (line 574) and `minor_nation_view` (line 578) query only friendly `"uk"` and `"canada"`. Sabotaging `include_private = true` in `crates/fog_of_war/src/validation.rs:166,188` leaks enemy `morale_bps`, `mobilization_bps`, and non-friendly `default_command_node_id` during live validation while passing green.
  2. `hex_view` (line 623) queries only persistent friendly `(0, 1)`, omitting both an `Unseen` enemy-owned hex (such as `(7, 0)`, verifying dynamic field redaction to `None` while retaining public `owner`) and an `Unseen` unowned hex (such as `(7, 4)`, verifying `None` elision in `validation.rs:449`).
  3. `friendly_ground_unit_at` (lines 675–678), `friendly_port_ship_count` (line 679), and `friendly_air_wing_count` (line 680) query only friendly hexes `(1, 1)`, `(1, 2)`, and `(0, 1)`. Removing `is_nation_active_on_side` in `validation.rs:604,655,682` leaks detailed enemy units or counts enemy port ships and air wings while passing green.
  4. `is_hex_in_spotted_enemy_zoc` (lines 685–700) checks `Ok(true)` on spotted-adjacent `(5, 1)` plus `OutOfBounds`/`UnknownPower`, but omits an `Ok(false)` control adjacent to an unspotted enemy unit (such as `(6, 2)`, adjacent to unseen `germany_reserve_1` at `(7, 2)`). Replacing `self.spotted_ground_unit_at` with authoritative `world.ground_unit_at` in `validation.rs:730` leaks unseen enemy positions via ZOC while passing green.
* **How to Fix**:
  1. Inside `assert_view_parity`, add diplomacy redaction controls: assert `view.major_power_view(&slug("germany")) == Some(fow_view.diplomacy.major_powers["germany"].clone())` (with `morale_bps == None` and `mobilization_bps == None`) and `view.minor_nation_view(&slug("norway")) == Some(fow_view.diplomacy.minor_nations["norway"].clone())` (with private fields `None`).
  2. Add `hex_view` redaction and sparse-elision controls: assert `view.hex_view(hex_id(7, 0)) == fow_view.hex_view(hex_id(7, 0)).cloned()` (`HexVisibility::Unseen` with redacted dynamic fields) and `view.hex_view(hex_id(7, 4)) == None`.
  3. Add enemy-hex isolation controls for friendly entity accessors: assert `view.friendly_ground_unit_at(hex_id(4, 1)) == None`, `view.friendly_port_ship_count(hex_id(4, 0)) == 0`, and `view.friendly_air_wing_count(hex_id(7, 0)) == 0`.
  4. Add an unspotted-enemy ZOC control: assert `view.is_hex_in_spotted_enemy_zoc(&scenario, hex_id(6, 2), &slug("uk")) == Ok(false)` so unspotted `germany_reserve_1` at `(7, 2)` does not project ZOC.

---

### Deferred Majors Carried Forward (`DEC-022`, Unmodified Files — Non-Blocking)

The three non-blocking Majors from Iteration 3 remain `HONORED (DEFERRED)` under Confirmation 1 (`DEC-022`) on unmodified files and are preserved here for audit-trail continuity without being counted in Iteration 4 active `MajorCount`:

| Deferred ID | Auditor | Location | Deferred Issue Summary | Recommended Remediation |
| :--- | :--- | :--- | :--- | :--- |
| Iter 3 `TEST-001` | `test_rigor` | `crates/fog_of_war/tests/observer.rs:40-51, 122-151` | `ObserverView` test verifies `stockpiles` keys and `canada.default_command_node_id`, leaving `unlocked_tech_tier`, `tech_progress_ic`, `production_queue`, `convoy_interdiction_bps`, `minor_nations` morale/mobilization, and non-active-side `combat_support` unasserted. | Seed Axis tech/production/convoy interdiction and Axis `CombatSupportInput`, and assert exact unmasked values on all `ObserverView` economy, diplomacy (`germany`, `norway`), and `combat_support` fields. |
| Iter 3 `TEST-002` | `test_rigor` | `crates/fog_of_war/tests/observer.rs:61-67, 266-271` | Standalone `FowTracker::project_live_observer_view` is exercised only pre-victory, and `project_live_observer_render_slice` compares only `.chunks()` rather than full slice parity (header, revision, overlays). | Call `tracker.project_live_observer_view(session.world())` post-victory asserting equality with `observer_view`, and assert full `assert_eq!(tracker_observer_slice, observer_slice)`. |
| Iter 3 `TEST-003` | `test_rigor` | `crates/fog_of_war/tests/revisions_and_render_slice.rs:357-418` | Multi-chunk `34x20` sub-viewport `RenderSlice` test checks `chunk_id`, `chunk_x`, `chunk_y`, `chunk5.hexes.len() == 8`, and top-level overlays, but omits per-chunk entity bucket isolation (`detailed_*`/`spotted_*`), `chunk5` tile coord bounds, and `chunk0.hexes.len() == 256`. | Assert `chunk5` tile coords lie in `(32..=33, 16..=19)` with empty entity buckets, `chunk0.hexes.len() == 256`, and Chunk 0's Allied entities appear in `chunk0` buckets. |

---

### Minor / Nit Findings

No new Nits were introduced in Iteration 4. The four deferred Nits from Iterations 1–3 (`HONORED (DEFERRED)` under `DEC-022`) are carried forward below:

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| Iter 3 `TEST-004` | `crates/fog_of_war/tests/observer.rs:23-303` *(Deferred under `DEC-022`)* | Expanded end-to-end test grew to 281 lines covering pre-victory gating, `ObserverView` unmasking, JSON canaries, and `observer_render_slice` parity (`AGENTS.md` Layout/Tests). | Optionally split into focused pre-victory gating, `ObserverView` unmasking, and `observer_render_slice` parity tests sharing a small world-seeding helper. |
| Iter 3 `TEST-005` | `crates/fog_of_war/tests/revisions_and_render_slice.rs:23-36` *(Deferred under `DEC-022`)* | Duplicates the 12-line closure-backed `DomainActionValidator` stub defined as `ParityValidator` in `crates/fog_of_war/tests/stage2_and_validation.rs:58-71` (`AGENTS.md` Layout). | Optionally move a single shared `ClosureValidator` into `crates/fog_of_war/tests/common/mod.rs` and import it in both files. |
| Iter 3 `TEST-006` | `crates/fog_of_war/tests/common/mod.rs:226-538, 852-1107` *(Deferred under `DEC-022`)* | Declarative fixture builders `baseline_map` (313 lines) and `baseline_oob` (256 lines) exceed one-screen length (`AGENTS.md` Layout). | Optionally factor per-region map rows and per-side OOB slices into small private data helpers if expanded further. |
| Iter 3 `TEST-007` | `crates/sim_core/tests/chunk_refs.rs:108-194` *(Deferred under `DEC-022`)* | Multi-chunk test uses a square `2x2` chunk grid and only asserts diagonal `ChunkId(3)` (`(1, 1)`), missing row-major stride verification on off-diagonal chunks. | Query off-diagonal `ChunkId(1)` (`(1, 0)`) and `ChunkId(2)` (`(0, 1)`) (ideally on a non-square chunk grid). |
