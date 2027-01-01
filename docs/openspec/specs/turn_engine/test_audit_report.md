---
sdd_report_id: TAR-turn_engine
sdd_subsystem_id: turn_engine
review_dispatch: "rolling; peak 3/4; eligible 3; workload"
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/turn_engine/src/unit_tests/write_fence.rs"]
---

# Test Audit Report: `turn_engine` (Iteration 4)

## Audit Summary

* **Verdict**: `APPROVED` (`0` Blocker, `2` Major, `2` carried-forward deferred Nit)
* **Design Contract**: `docs/openspec/specs/turn_engine/design.md`
* **ReviewDispatch**: `rolling; peak 3/4; eligible 3; workload`
* **Active Finding Breakdown**:
  * **In-delta / new-or-modified Iteration 4 files**: `0` Blocker, `1` Major (`TEST-001`, follow-up to Iteration 3 `TEST-002`), `0` Nit
  * **`[EARLIER-ROUND MISS]`**: `0` Blocker, `1` Major (`TEST-002`)
  * **Carried-forward deferred Nits (untouched sibling files)**: `2` Nit (`TEST-003` ← Iter 3 `TEST-004`, `TEST-004` ← Iter 3 `TEST-005`)
  * **`[PRE-EXISTING]` (pre-cut legacy)**: `0` (both active test files have `CutFileOrigin: "new_in_cut"`)
* **Auditor Outcomes**:
  * `sdd_egm_code_auditor_test_rigor` (`compacted: false`): `0` Blocker, `2` Major, `0` Nit
  * `sdd_egm_code_auditor_test_fidelity` (`compacted: false`): `0` Blocker, `1` Major (merged into `TEST-001`), `0` Nit
  * `sdd_egm_code_auditor_test_maintainability` (`compacted: false`): `🟢 PASS` (`0` Blocker, `0` Major, `0` Nit)
  * `sdd_egm_code_auditor_eval_rigor`: `🟢 FAST_PASS: No eval files to audit` (pruned; no `tests/eval/` files or `eval`-tier deliverables declared)
  * `sdd_egm_code_auditor_practical_verification`: `🟢 FAST_PASS (Carryover): Unchanged verification strategy` (pruned; Iteration 1 `🟢 PASS` carried forward with unchanged `BuildPlan` and no `DesignAmended`)
  * **Unchanged File Carryover**: All `14` unchanged test files (`crates/turn_engine/src/unit_tests/attack_and_reconciliation.rs`, `epoch_headroom.rs`, `fixtures.rs`, `mod.rs`, `crates/turn_engine/tests/capitulation_and_transfers.rs`, `common/mod.rs`, `ground_parity_and_support.rs`, `init_and_conformance.rs`, `replay_and_soak.rs`, `rollover_and_victory.rs`, `round_cadence_and_convoys.rs`, `session_poisoning.rs`, `supply_and_log_ordering.rs`, `wasm_parity.rs`) carried forward from prior passes.
* **Compaction & Clean Full Audit**:
  * `compacted_agents`: `[]`
  * `unknown_compaction_agents`: `[]`
  * `clean_full_audited_files`: `["crates/turn_engine/src/unit_tests/write_fence.rs"]` (excludes `delta`-audited `crates/turn_engine/tests/facility_reconciliation.rs` and the `14` `unchanged` carryover files).
* **Zero-Test Guardrail**: Passed (`16` unit/integration test files on disk covering declared `unit, linter` tiers; `2` active in Iteration 4 delta; no `eval` tier declared).
* **Cross-Lens Notes**: Zero `ESCALATE_SPEC_CONFLICT` or `SPEC_AMBIGUITY` escalations. Both `test_rigor` and `test_fidelity` independently flagged the same CAS/Air Superiority sector-geometry gap on `unoccupied_target_hex` (merged into `TEST-001`). Because `BlockerCount == 0`, the verdict is `APPROVED` despite the `2` active `🟡 Major` findings.

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :---: | :--- |
| `TEST-001` | `RESOLVED` | `facility_reconciliation.rs:139-174` asserts pre/post supply `100 -> 80` on transferred non-capital city Berlin `(11, 0)`, `85 -> 0` on untouched German `(10, 0)`, and `0 -> > 0` on `(4, 0)`, matching frozen `ground_and_supply::recompute_supply`, `campaign_and_events::hex_transfer`, and Pass 1/Pass 2 geometry (`test_rigor`, `test_fidelity`, `test_maintainability` all confirmed). |
| `TEST-002` | `PARTIAL` | `write_fence.rs:81-119` expands the `AttackHex` read-only pre-check test into a 3-case table (`out_of_bounds_target`, `missing_attacker`, `unoccupied_target_hex`), and the first two cases work cleanly, but `unoccupied_target_hex` `(1, 0)` falls outside the active `radius_hexes: 1` CAS/Air Superiority sector centered on `(3, 0)`; tracked as Iteration 4 `TEST-001`. |
| `TEST-003` | `RESOLVED` | `write_fence.rs:217-242` (`apply_action_economy_precondition_fault_in_stage2_latches_poisoned`) exercises `EconomyAction::InvestResearch` targeting an unknown tech track in `Stage2Strategic` and verifies `Engine(SimCoreError)` and `SessionPoisoned` precedence over `StageViolation` on `victory_points()` and `end_turn()`. |
| `TEST-004` | `HONORED (REJECTED/DEFERRED)` | Untouched sibling file (`replay_and_soak.rs:240-241`), deferred in Iteration 3; carried forward below as `TEST-003`. |
| `TEST-005` | `HONORED (REJECTED/DEFERRED)` | Untouched sibling file (`ground_parity_and_support.rs:471-475`), deferred in Iteration 3; carried forward below as `TEST-004`. |

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🟡 Major | `sdd_egm_code_auditor_test_rigor, sdd_egm_code_auditor_test_fidelity` | `write_fence.rs:38-51, 81-119` | `unoccupied_target_hex` (1, 0) lies outside active CAS/interception sector |
| TEST-002 | 🟡 Major | `sdd_egm_code_auditor_test_rigor` | `write_fence.rs:161-242` | `[EARLIER-ROUND MISS]` `TurnAction::NavalAir` executor poison latch untested |
| TEST-003 | 🟢 Nit | `sdd_egm_code_auditor_test_maintainability` | `replay_and_soak.rs:240-241` | Doc comment omits added `Validation(MatchEnded)` check (deferred) |
| TEST-004 | 🟢 Nit | `sdd_egm_code_auditor_test_maintainability` | `ground_parity_and_support.rs:471-475` | Extracted strait helper dropped ZOC rationale comment (deferred) |

---

## Detailed Findings (Blockers & Majors)

### [🟡 Major] TEST-001: `unoccupied_target_hex` (`(1, 0)`) Falls Outside Active CAS and Air Superiority Sector (Follow-Up to Iteration 3 `TEST-002`)
* **Location**: `crates/turn_engine/src/unit_tests/write_fence.rs:38-51, 81-119` (`build_fresh_supported_attack_world`, `apply_action_attack_hex_read_only_precheck_rejects_without_poisoning`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`, `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
  /// Builds a supported compact world identical to `build_spent_supported_attack_world` except
  /// `uk_attacker` is fresh (`has_acted == false`) so pre-checks guard active CAS/interception wings.
  fn build_fresh_supported_attack_world(match_seed: u64) -> WorldState {
  ```
  ```rust
      let cases = [
          ("out_of_bounds_target", "uk_attacker", HexCoord::new(99, 99)),
          ("missing_attacker", "missing_unit", HexCoord::new(3, 0)),
          ("unoccupied_target_hex", "uk_attacker", HexCoord::new(1, 0)),
      ];
  ```
  ```rust
          assert!(
              !support_air_combat_mutated_wings(engine.session.world()),
              "{case_label}: read-only pre-check must reject before CAS air combat runs"
          );
  ```
* **What's Wrong**:
  1. `build_fresh_supported_attack_world` inherits `uk_cas_wing` (`CloseAirSupport`) and `germany_airfield_wing_first` (`AirSuperiority`) from `build_spent_supported_attack_world` (`crates/turn_engine/src/unit_tests/fixtures.rs:486-505`), where both directives have `target_hex = (3, 0)` and `radius_hexes = 1`.
  2. In flat-top `odd-q` geometry (`sim_core::hex_distance`), `hex_distance((3, 0), (1, 0)) == 2` (`(3, -1, -2)` vs `(1, 0, -1)`), so `naval_and_air_ops::geometry::sector_covers((3, 0), 1, (1, 0))` returns `false`. Both `close_air_support_wings` and `standing_cover` return empty sets for `(1, 0)`.
  3. Consequently, on `"unoccupied_target_hex"`, `!support_air_combat_mutated_wings(engine.session.world())` (and `engine.state_hash() == hash_before` after `clear_ground_attack_support` clears shore bombardment) passes vacuously even if `TurnEngine` invoked `resolve_ground_attack_support(world, target_hex_id)` before checking `world.ground_unit_at(target_hex_id)`. If a defective implementation also cleared `combat_support` and returned an unpoisoned `SimCoreError`, the entire test would pass green; even if it poisoned, only `!engine.is_poisoned()` would catch it rather than CAS-mutation verification, contradicting `build_fresh_supported_attack_world`'s doc comment.
* **How to Fix**:
  1. In `build_fresh_supported_attack_world`, widen `radius_hexes` from `1` to `2` (within `MAX_AIR_DIRECTIVE_RADIUS_HEXES = 5`) on both `uk_cas_wing` and `germany_airfield_wing_first` directives (or re-center both directives on `(2, 0)` with `radius_hexes: 1`, which sits at `hex_distance == 1` from both `(1, 0)` and `(3, 0)`).
  2. Keep `(1, 0)` as the `unoccupied_target_hex` target so it stays adjacent to `uk_attacker` at `(2, 0)` and isolated to the missing-defender pre-check. With both wings covering `(1, 0)` and `(3, 0)`, any premature `resolve_ground_attack_support` call triggers real CAS interception (`MIN_EXCHANGE_LOSS_BPS = 100`) and fails both `state_hash() == hash_before` and `!support_air_combat_mutated_wings(...)`.

### [🟡 Major] TEST-002: [EARLIER-ROUND MISS] `TurnAction::NavalAir` Executor Error Poison Latch Untested in `apply_action_with_validator`
* **Location**: `crates/turn_engine/src/unit_tests/write_fence.rs:161-242` (`apply_action_precondition_faults_in_campaign_and_ground_latch_poisoned`, `apply_action_economy_precondition_fault_in_stage2_latches_poisoned`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  /// Verifies `apply_action_with_validator` latches `SessionPoisoned` when real
  /// `execute_campaign_action` (`RespondDecision` missing event) or `execute_ground_action`
  /// (`EntrenchUnit` on a spent unit) returns `PreconditionFailed` (`G-7`, `INV-3`).
  #[test]
  fn apply_action_precondition_faults_in_campaign_and_ground_latch_poisoned() {
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.2 requires `apply_action` to unconditionally latch `poisoned = true` on any `Err` from all four domain executors: `execute_ground_action`, `execute_economy_action`, `execute_campaign_action`, and `execute_naval_air_action` (`G-7`, `INV-3`).
  2. `write_fence.rs` now covers `Ground` (`AttackHex`, `EntrenchUnit`), `Campaign` (`RespondDecision`), and `Economy` (`InvestResearch`), but omits `TurnAction::NavalAir`. Because frozen `naval_and_air_ops::execute_naval_air_action` (`crates/naval_and_air_ops/src/entry_points.rs:64-81`) shares `rules::check_action` with `NavalAirActionValidator` and never errors on hidden forces, an executor `PreconditionFailed` fault in the `TurnAction::NavalAir` arm is unreachable through public `TurnEngine::apply_action`.
  3. If the `TurnAction::NavalAir` match arm in `apply_action_with_validator` returned `Err` without latching `self.poisoned = true`, the entire test suite would remain green.
* **Recommended Tests**:
  1. Add a `TurnAction::NavalAir` executor `PreconditionFailed` fault case driven through `apply_action_with_validator(&AcceptAllValidator, ...)`—for example `NavalAirAction::RebaseAirWing { air_wing_id: slug("missing_air_wing"), target_airfield_hex: HexCoord::new(0, 0) }` on `compact_unit_test_world`—and assert `ApplyActionError::Engine(FowErrorCode::SimCoreError)` and `assert_unit_engine_poisoned`.
  2. Per `AGENTS.md`, consider unifying `Campaign`, `Ground`, `Economy`, and `NavalAir` (with a `use_stage2: bool` column) into one 4-case table-driven test covering all four domain executor arms.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-003 | `crates/turn_engine/tests/replay_and_soak.rs:240-241` | *(Carried forward from Iteration 3 `TEST-004`, deferred on untouched sibling file.)* Doc comment for `replay_steps_maps_all_engine_error_arms_with_exact_step_index` still mentions only `ApplyActionError::Engine` and omits the added post-victory `ReplayStepError::Validation(ValidationErrorCode::MatchEnded)` check (lines 310-320). | Update the doc comment to note that post-victory `ReplayStep::Action` is verified to return `ReplayStepError::Validation(ValidationErrorCode::MatchEnded)` at `step_index == 0`. |
| TEST-004 | `crates/turn_engine/tests/ground_parity_and_support.rs:471-475` | *(Carried forward from Iteration 3 `TEST-005`, deferred on untouched sibling file.)* Extracting `build_strait_surprise_world` dropped the inline comment explaining why a symmetric strait edge is added between `(4, 1)` and `(5, 1)` (`AGENTS.md`). | Restore a one-line comment inside `build_strait_surprise_world` noting that the symmetric strait edge prevents hostile ZOC from halting the move at `(4, 1)`. |
