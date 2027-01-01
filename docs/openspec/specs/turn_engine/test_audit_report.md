---
sdd_report_id: TAR-turn_engine
sdd_subsystem_id: turn_engine
review_dispatch: "rolling; peak 3/4; eligible 3; workload"
test_audit_verdict: CHANGES_REQUESTED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/turn_engine/src/unit_tests/attack_and_reconciliation.rs", "crates/turn_engine/src/unit_tests/fixtures.rs", "crates/turn_engine/src/unit_tests/mod.rs", "crates/turn_engine/src/unit_tests/write_fence.rs", "crates/turn_engine/tests/capitulation_and_transfers.rs", "crates/turn_engine/tests/facility_reconciliation.rs", "crates/turn_engine/tests/supply_and_log_ordering.rs"]
---

# Test Audit Report: `turn_engine` (Iteration 3)

## Audit Summary

* **Verdict**: `CHANGES_REQUESTED` (`1` Blocker, `2` Major, `2` Nit)
* **Design Contract**: `docs/openspec/specs/turn_engine/design.md`
* **ReviewDispatch**: `rolling; peak 3/4; eligible 3; workload`
* **Active Finding Breakdown**:
  * **In-delta / new-or-modified Iteration 3 files**: `1` Blocker (`TEST-001`), `2` Major (`TEST-002`, `TEST-003`), `2` Nit (`TEST-004`, `TEST-005`)
  * **`[EARLIER-ROUND MISS]`**: `0`
  * **`[PRE-EXISTING]` (pre-cut legacy)**: `0` (all `14` active test files have `CutFileOrigin: "new_in_cut"`)
* **Auditor Outcomes**:
  * `sdd_egm_code_auditor_test_rigor` (`compacted: false`): `0` Blocker, `2` Major, `0` Nit
  * `sdd_egm_code_auditor_test_fidelity` (`compacted: false`): `1` Blocker, `0` Major, `0` Nit
  * `sdd_egm_code_auditor_test_maintainability` (`compacted: false`): `0` Blocker, `0` Major, `2` Nit
  * `sdd_egm_code_auditor_eval_rigor`: `🟢 FAST_PASS: No eval files to audit` (pruned; no `tests/eval/` files or `eval`-tier deliverables declared)
  * `sdd_egm_code_auditor_practical_verification`: `🟢 FAST_PASS (Carryover): Unchanged verification strategy` (pruned; Iteration 1 `🟢 PASS` carried forward with unchanged `BuildPlan` and no `DesignAmended`)
  * **Unchanged File Carryover**: `crates/turn_engine/src/unit_tests/epoch_headroom.rs` and `crates/turn_engine/tests/wasm_parity.rs` (`FileStatus: "unchanged"`) carried forward from prior passes with zero findings.
* **Compaction & Clean Full Audit**:
  * `compacted_agents`: `[]`
  * `unknown_compaction_agents`: `[]`
  * `clean_full_audited_files`: all `7` active `"full"` files (excludes the `7` `"delta"`-audited files and `2` `"unchanged"` carryover files).
* **Zero-Test Guardrail**: Passed (`16` unit/integration test files on disk covering declared `unit, linter` tiers; `14` active in Iteration 3 delta; no `eval` tier declared).
* **Cross-Lens Notes**: Zero `ESCALATE_SPEC_CONFLICT` or `SPEC_AMBIGUITY` escalations. Finding `TEST-001` supersedes Iteration 2 `TEST-007`'s parenthetical Berlin `(11, 0)` `100 -> 0` remediation example based on direct frozen `ground_and_supply` source evidence (`crates/ground_and_supply/src/supply.rs:277-306`, `crates/campaign_and_events/src/hex_transfer.rs:116-123`).

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :---: | :--- |
| `TEST-001` | `RESOLVED` | `write_fence.rs:21-181` drives real `TurnEngine::apply_action_with_validator` (`crates/turn_engine/src/lib.rs:200-208`) via `AcceptAllValidator` across `AttackHex` out-of-bounds pre-check, `AttackHex` post-support `PreconditionFailed`, `RespondDecision` `PreconditionFailed`, and `EntrenchUnit` `PreconditionFailed`, alongside the 6 end-to-end fault cases in `session_poisoning.rs:226-323`. (Two newly surfaced gaps in rewritten `write_fence.rs` are tracked as `TEST-002` and `TEST-003`.) |
| `TEST-002` | `RESOLVED` | `init_and_conformance.rs:470-528` asserts `ValidationErrorCode::MatchEnded` / `ApplyActionError::Validation(MatchEnded)` on post-victory `validate_action` and `apply_action`, and `FowErrorCode::MatchEnded` on `begin_stage2` and `end_turn`. |
| `TEST-003` | `RESOLVED` | `replay_and_soak.rs:288-320` tests `"end_turn_post_victory"` under `ReplayStepError::Engine(FowErrorCode::MatchEnded)` and separately asserts post-victory `ReplayStep::Action` returns `ReplayStepError::Validation(ValidationErrorCode::MatchEnded)` at `step_index == 0`. |
| `TEST-004` | `RESOLVED` | Shared unit fixtures extracted into non-test `crates/turn_engine/src/unit_tests/fixtures.rs:1-543`; `attack_and_reconciliation.rs:9-12` and `write_fence.rs:12-15` import only from `super::fixtures` with zero sibling test-module imports. |
| `TEST-005` | `RESOLVED` | `fixtures.rs:475-543`, `attack_and_reconciliation.rs:45-65`, and `write_fence.rs:91-125` add German `AirSuperiority` interception over `(3, 0)` and assert hash mutation, air-wing loss/destruction, and `combat_support.is_none()`. |
| `TEST-006` | `RESOLVED` | Split into `facility_reconciliation.rs:191-229` (Step 1 `TransferHexes` airfield reconciliation) and `supply_and_log_ordering.rs:429-472` (Step 1 `SpawnUnit`-only supply refresh on `max_rounds == 1`, exiting via Step 4 tiebreak without Step 6). |
| `TEST-007` | `PARTIAL` | `facility_reconciliation.rs:130-186` verifies `0 -> > 0` on `(4, 0)`, but the new Berlin `(11, 0)` `100 -> 0` assertion (`lines 158-162`) contradicts frozen `ground_and_supply::recompute_supply` (`80`, not `0`); tracked as `TEST-001`. |
| `TEST-008` | `RESOLVED` | `reconciliation_and_events.rs` split into `facility_reconciliation.rs` (288 lines), `capitulation_and_transfers.rs` (455 lines), and `supply_and_log_ordering.rs` (733 lines) with zero dropped test scenarios or sibling imports. |
| `TEST-009` | `RESOLVED` | `supply_and_log_ordering.rs:478-547` (`step_3_capitulation_refreshes_supply_without_step_6`) verifies ZOC-cleared supply recovery (`0 -> > 0` on `(8, 0)`) before Step 4 `max_rounds == 1` tiebreak exits without Step 6. |
| `TEST-010` | `RESOLVED` | `tests/common/mod.rs:1217-1238` extracts `push_production_order`, replacing all 7 duplicated `ProductionQueueItem` literals across `capitulation_and_transfers.rs:265,317,325`, `rollover_and_victory.rs:261,326,539`, and `session_poisoning.rs:150`. |
| `TEST-011` | `RESOLVED` | Local setup helpers extracted across `fixtures.rs`, `ground_parity_and_support.rs`, `facility_reconciliation.rs`, `capitulation_and_transfers.rs`, `supply_and_log_ordering.rs`, and `round_cadence_and_convoys.rs` so all 7 previously 89–111-line functions fit on one screen. |

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🔴 Blocker | `sdd_egm_code_auditor_test_fidelity` | `facility_reconciliation.rs:158-162` | Berlin (11, 0) supply == 0 contradicts frozen recompute_supply (80) |
| TEST-002 | 🟡 Major | `sdd_egm_code_auditor_test_rigor` | `write_fence.rs:63-85` | AttackHex write-fence test omits missing-attacker and unoccupied-target cases |
| TEST-003 | 🟡 Major | `sdd_egm_code_auditor_test_rigor` | `write_fence.rs:127-181` | TurnAction::Economy executor error poison latch untested in apply_action |
| TEST-004 | 🟢 Nit | `sdd_egm_code_auditor_test_maintainability` | `replay_and_soak.rs:240-241` | Doc comment omits added Validation(MatchEnded) replay check |
| TEST-005 | 🟢 Nit | `sdd_egm_code_auditor_test_maintainability` | `ground_parity_and_support.rs:471-475` | Extracted strait helper dropped comment explaining ZOC rationale |

---

## Detailed Findings (Blockers & Majors)

### [🔴 Blocker] TEST-001: `respond_decision_in_stage2` Asserts Berlin `(11, 0)` Supply Drops to `0`, Contradicting Frozen `ground_and_supply::recompute_supply` (`80`)
* **Location**: `crates/turn_engine/tests/facility_reconciliation.rs:158-162` (`respond_decision_in_stage2_reconciles_against_live_owner_and_refreshes_supply`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
    assert_eq!(
        supply_at(post_world, 11, 0),
        0,
        "isolated transferred Berlin (11, 0) must drop from 100 to 0 supply"
    );
  ```
* **What's Wrong**:
  1. In `sandbox_map()` (`crates/turn_engine/tests/common/mod.rs:253-262`), Berlin `(11, 0)` is authored via `urban_capital_override` with `city_name: Some("Berlin")` and `victory_points: 12` (with `infra_damage == 0` and `air_interdiction == 0`). When `RespondDecision` transfers `(11, 0)` from `germany` to `uk`, `campaign_and_events::hex_transfer::apply_hex_transfer_subpass_a` (`crates/campaign_and_events/src/hex_transfer.rs:116-123`) sets `(11, 0).supply_level = 0` without adding `infra_damage`, and a compliant `TurnEngine` then invokes `ground_and_supply::recompute_supply(world)` per `design.md` §2.3.2 Step 3 and §2.3.4 Item 3.
  2. Inside frozen `crates/ground_and_supply/src/supply.rs:277-306` (`primary_source_capacity`), any active-group owned land hex with `scenario.city_name(hex).is_some() || static_hex.victory_points > 0` receives `base_capacity = base_capacity.max(80)` regardless of whether it is that owner's own capital. With zero `infra_damage` and zero `air_interdiction`, `recompute_supply` deterministically writes `supply_level = 80` onto `(11, 0)` (a `100 -> 80` drop from active German capital to non-capital UK-held city).
  3. Asserting `supply_at(post_world, 11, 0) == 0` rejects every compliant `TurnEngine` implementation in Green (`left: 80, right: 0`), and would pass only if `TurnEngine` violated `design.md` §2.3.4 Item 3 by skipping `recompute_supply` after `TransferHexes` zeroed the hex. This supersedes Iteration 2 `TEST-007`'s suggested `100 -> 0` Berlin example.
* **How to Fix**:
  1. Replace `supply_at(post_world, 11, 0) == 0` with `assert_eq!(supply_at(post_world, 11, 0), 80, ...)` (verifying the `100 -> 80` drop and proving `recompute_supply` ran after `TransferHexes` reset `(11, 0)` to `0`) alongside `supply_at(post_world, 4, 0) > 0` (`0 -> 40`).
  2. To also verify an unmasked `> 0 -> 0` drop caused strictly by `recompute_supply` (rather than `TransferHexes`'s own zeroing), assert that untouched German-owned `(10, 0)` drops from `85` pre-decision to `0` post-decision once Berlin `(11, 0)` leaves German control (Germany's remaining port `(7, 5)` is `7` hexes away, outside its `4`-hex Pass 1 reach and `6`-hex distance to `germany_hq_front` at `(10, 1)`). Update the test docstring and file header comment (`lines 3, 128`) accordingly.

### [🟡 Major] TEST-002: `AttackHex` Write-Fence Pre-Check Test Exercises Only Out-of-Bounds Target, Leaving Combatant Pre-Check Wiring Unverified
* **Location**: `crates/turn_engine/src/unit_tests/write_fence.rs:63-85` (`apply_action_attack_hex_read_only_precheck_rejects_without_poisoning`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
            &TurnAction::Ground {
                action: GroundAction::AttackHex {
                    attacker_id: slug("uk_attacker"),
                    target_hex: HexCoord::new(99, 99),
                },
  ```
* **Coverage Gap**:
  1. `apply_action_attack_hex_read_only_precheck_rejects_without_poisoning` only invokes `TurnEngine::apply_action_with_validator` with an out-of-bounds target `(99, 99)` on `compact_unit_test_world(710)` (which has no active CAS/interceptor directives).
  2. Although `precheck_attack_hex_inputs` is unit-tested in isolation in `attack_and_reconciliation.rs:19-39`, a `TurnEngine::apply_action_with_validator` that checks only `world.hex_id(target_hex)` and omits calling `precheck_attack_hex_inputs` before `resolve_ground_attack_support` passes green—even though a missing attacker or unoccupied in-bounds target on a CAS-supported hex would execute `resolve_ground_attack_support`, commit air-combat losses, and latch `SessionPoisoned` in violation of `design.md` §2.3.2.
* **Recommended Tests**:
  1. Expand `apply_action_attack_hex_read_only_precheck_rejects_without_poisoning` into a table covering three cases on a supported compact world where `uk_cas_wing` and `germany_airfield_wing_first` cover `(3, 0)` (with `uk_attacker.has_acted == false` so the unoccupied-target case is unmasked), asserting `ApplyActionError::Engine(FowErrorCode::SimCoreError)`, `!engine.is_poisoned()`, `engine.state_hash() == hash_before`, and `!support_air_combat_mutated_wings(engine.session.world())`:

     | Case | Input (`attacker_id`, `target_hex`) | Expected Result |
     | :--- | :--- | :--- |
     | `out_of_bounds_target` | `("uk_attacker", (99, 99))` | `Engine(SimCoreError)`, unpoisoned, unchanged hash & wings |
     | `missing_attacker` | `("missing_unit", (3, 0))` | `Engine(SimCoreError)`, unpoisoned, unchanged hash & wings |
     | `unoccupied_target_hex` | `("uk_attacker", (1, 0))` | `Engine(SimCoreError)`, unpoisoned, unchanged hash & wings |

### [🟡 Major] TEST-003: `TurnAction::Economy` Executor Error Poison Latch Untested in `apply_action`
* **Location**: `crates/turn_engine/src/unit_tests/write_fence.rs:127-181` (`apply_action_precondition_faults_in_campaign_and_ground_latch_poisoned`)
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
  1. `design.md` §2.3.2 requires `apply_action` to unconditionally latch `poisoned = true` on any `Err` from `execute_ground_action`, `execute_economy_action`, `execute_campaign_action`, or `execute_naval_air_action`.
  2. Across `write_fence.rs` and `session_poisoning.rs`, `apply_action` error poisoning covers `Ground`, `Campaign`, and `NavalAir`, but `TurnAction::Economy` (`execute_economy_action`) has zero error-poisoning coverage (`session_poisoning.rs`'s `end_turn_step_2_production_queue` exercises `advance_power_production_queue` inside `end_turn`, not `execute_economy_action` inside `apply_action`). A `TurnEngine::apply_action_with_validator` that omits latching `poisoned = true` in the `TurnAction::Economy` arm passes the suite green.
* **Recommended Tests**:
  1. Add a `TurnAction::Economy` fault case to `write_fence.rs`: enter `Stage2Strategic` via `engine.begin_stage2()`, call `apply_action_with_validator(&AcceptAllValidator, &TurnAction::Economy { action: EconomyAction::InvestResearch { tech_track_id: slug("nonexistent_track"), ic_spend: SafeI64::new(10).expect("valid safe integer") } })`, and assert `ApplyActionError::Engine(FowErrorCode::SimCoreError)` and `assert_unit_engine_poisoned(&mut engine, "economy_invest_unknown_track")`.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-004 | `crates/turn_engine/tests/replay_and_soak.rs:240-241` | Doc comment for `replay_steps_maps_all_engine_error_arms_with_exact_step_index` still mentions only `ApplyActionError::Engine` and omits the added post-victory `ReplayStepError::Validation(ValidationErrorCode::MatchEnded)` check (lines 310-320). | Update the doc comment to note that post-victory `ReplayStep::Action` is verified to return `ReplayStepError::Validation(ValidationErrorCode::MatchEnded)` at `step_index == 0`. |
| TEST-005 | `crates/turn_engine/tests/ground_parity_and_support.rs:471-475` | Extracting `build_strait_surprise_world` dropped the inline comment explaining why a symmetric strait edge is added between `(4, 1)` and `(5, 1)` (`AGENTS.md`). | Restore a one-line comment inside `build_strait_surprise_world` noting that the symmetric strait edge prevents hostile ZOC from halting the move at `(4, 1)`. |
