---
sdd_report_id: TAR-turn_engine
sdd_subsystem_id: turn_engine
review_dispatch: "rolling; peak 3/4; eligible 3; workload"
test_audit_verdict: CHANGES_REQUESTED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/turn_engine/src/unit_tests/attack_and_reconciliation.rs", "crates/turn_engine/src/unit_tests/mod.rs", "crates/turn_engine/src/unit_tests/write_fence.rs", "crates/turn_engine/tests/ground_parity_and_support.rs", "crates/turn_engine/tests/init_and_conformance.rs", "crates/turn_engine/tests/reconciliation_and_events.rs", "crates/turn_engine/tests/replay_and_soak.rs", "crates/turn_engine/tests/rollover_and_victory.rs", "crates/turn_engine/tests/round_cadence_and_convoys.rs", "crates/turn_engine/tests/session_poisoning.rs", "crates/turn_engine/tests/wasm_parity.rs"]
---

# Test Audit Report: `turn_engine` (Iteration 2)

## Audit Summary

* **Verdict**: `CHANGES_REQUESTED` (`4` Blocker, `4` Major, `3` Nit)
* **Design Contract**: `docs/openspec/specs/turn_engine/design.md`
* **ReviewDispatch**: `rolling; peak 3/4; eligible 3; workload`
* **Active Finding Breakdown**:
  * **In-delta / new-or-modified Iteration 2 files**: `4` Blocker (`TEST-001`–`TEST-004`), `3` Major (`TEST-005`, `TEST-006`, `TEST-008`), `2` Nit (`TEST-010`, `TEST-011`)
  * **`[EARLIER-ROUND MISS]` (`new_in_cut`, missed in Iteration 1)**: `1` Major (`TEST-007`), `1` Nit (`TEST-009`)
  * **`[PRE-EXISTING]` (pre-cut legacy)**: `0` (all `12` active test files have `CutFileOrigin: "new_in_cut"`)
* **Auditor Outcomes**:
  * `sdd_egm_code_auditor_test_rigor` (`compacted: false`): 1 Blocker, 3 Major, 1 Nit
  * `sdd_egm_code_auditor_test_fidelity` (`compacted: false`): 3 Blocker, 0 Major, 0 Nit
  * `sdd_egm_code_auditor_test_maintainability` (`compacted: false`): 0 Blocker, 1 Major, 3 Nit (shared-fixture Nit merged into `TEST-004`)
  * `sdd_egm_code_auditor_eval_rigor`: `🟢 FAST_PASS: No eval files to audit` (pruned; no `tests/eval/` files or `eval`-tier deliverables declared)
  * `sdd_egm_code_auditor_practical_verification`: `🟢 FAST_PASS (Carryover): Unchanged verification strategy` (pruned; Iteration 1 `🟢 PASS` carried forward with unchanged `BuildPlan` and no `DesignAmended`)
  * **Unchanged File Carryover**: `crates/turn_engine/src/unit_tests/epoch_headroom.rs` (`FileStatus: "unchanged"`) carried forward from Iteration 1 with zero prior findings.
* **Compaction & Clean Full Audit**:
  * `compacted_agents`: `[]`
  * `unknown_compaction_agents`: `[]`
  * `clean_full_audited_files`: all `11` active `"full"` files (excludes delta-audited `crates/turn_engine/tests/common/mod.rs` and unchanged carryover `crates/turn_engine/src/unit_tests/epoch_headroom.rs`).
* **Zero-Test Guardrail**: Passed (`13` unit/integration test files on disk covering declared `unit, linter` tiers; `12` active in Iteration 2 delta; no `eval` tier declared).
* **Cross-Lens Notes**: Zero `ESCALATE_SPEC_CONFLICT` or `SPEC_AMBIGUITY` escalations. Findings `TEST-002` and `TEST-003` supersede Iteration 1 `TEST-004`'s parenthetical `(ApplyActionError::Engine for apply_action)` guidance based on direct frozen `fog_of_war` source evidence (`crates/fog_of_war/src/session.rs:845-846`, `crates/fog_of_war/src/validation.rs:902-907`). `TEST-004` merges `test_fidelity`'s `🔴 Blocker` (anti-sibling-test-import isolation rule) with `test_maintainability`'s `🟢 Nit` (shared-fixture placement) and preserves `🔴 Blocker` without rank suppression. `sdd_egm_code_auditor_test_maintainability` delivered its report via host idle fallback after two `send_message` recipient-lookup failures; full payload verified intact with `compacted: false`.

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :---: | :--- |
| `TEST-001` | `PARTIAL` | `precheck_attack_hex_inputs` (`attack_and_reconciliation.rs:467-487`), Phase B Step 8 poison (`session_poisoning.rs:202-228, 286-291`), and `Stage2Strategic` + `SessionPoisoned` precedence (`session_poisoning.rs:310-328`) added; end-to-end post-write `PreconditionFailed` / `AttackHex` poisoning (`TEST-001`) and pre-error support-commit proof (`TEST-005`) remain open. |
| `TEST-002` | `RESOLVED` | `rollover_and_victory.rs:417-484` builds `max_rounds == 1` from Turn 1 `uk` with `atlantic_convoy` asserting `victor == None` until `germany` round-end (and convoys before tiebreak), plus `max_rounds == 2` rollover. |
| `TEST-003` | `RESOLVED` | `init_and_conformance.rs:267-329` exercises negative validation across all four domains (`Economy`, `Campaign`, `Ground`, `NavalAir`) in their legal stages with zero mutation and `!is_poisoned()`. |
| `TEST-004` | `PARTIAL` | `init_and_conformance.rs:469-518` rejects post-victory `begin_stage2`, `apply_action`, and `end_turn` without poisoning, but `apply_action` erroneously asserts `ApplyActionError::Engine(MatchEnded)` instead of `Validation(MatchEnded)` (`TEST-002`). |
| `TEST-005` | `RESOLVED` | `reconciliation_and_events.rs:972-1065` spends Turn 1 USA IC (`30 -> 20`), runs `EntrenchUnit`, and sets an air directive, making Turn 2 Step 9/10 assertions non-vacuous. |
| `TEST-006` | `PARTIAL` | `replay_and_soak.rs:69-164, 243-309` adds empty `&[]` slice, victory outcome, step-0 `Initialization`, and error arms, but `"action_post_victory"` erroneously asserts `ReplayStepError::Engine(MatchEnded)` instead of `Validation(MatchEnded)` (`TEST-003`). |
| `TEST-007` | `RESOLVED` | `ground_parity_and_support.rs:474-490` adds symmetric `strait_edges` (`HexDir::SE`/`NW`) on `(4, 1)`–`(5, 1)` so `uk_infantry_1` bypasses `ZocContact` and triggers `SurpriseAmbush`. |
| `TEST-008` | `RESOLVED` | `init_and_conformance.rs:99-137, 609-653` uses custom side slugs (`coalition_blue_side`, `axis_custom_side`) instead of banning `"allies"`. |
| `TEST-009` | `PARTIAL` | Minor pruning (`reconciliation_and_events.rs:612-655`), `owner.is_none()` skip (`attack_and_reconciliation.rs:553-574`), Turn-1 airfield-before-`TriggerVictory` (`rollover_and_victory.rs:163-228`), and Step 1 victory skipping queue/convoys (`rollover_and_victory.rs:234-371`) resolved; Step 1 `SpawnUnit` supply refresh remains masked (`TEST-006`). |
| `TEST-010` | `RESOLVED` | `round_cadence_and_convoys.rs:26-96, 163-182` adds `uk_escort_task_force` report forwarding and same-side `UK -> USA` interdiction control; `reconciliation_and_events.rs:413-458` verifies `DeclareWar` supply refresh. |
| `TEST-011` | `RESOLVED` | `reconciliation_and_events.rs:1148-1183, 1251-1323` asserts exact index ordering and cross-closure stable partitioning (`TurnEngine::new`, `RespondDecision`, Phase B). |
| `TEST-012` | `RESOLVED` | `init_and_conformance.rs:421-463, 567-600` verifies sub-viewport exclusion, `state_revision` / dirty `chunk_revision` bumps, and `action_seq == u64::MAX - 1 -> u64::MAX` boundaries. |
| `TEST-013` | `RESOLVED` | `rollover_and_victory.rs:96-157, 514-590` asserts `uk.available_ic == 0` on Phase B Step 8 victory and checks Steps 1–2 skipping an already-capitulated `completed_power`. |
| `TEST-014` | `RESOLVED` | `tests/common/mod.rs:1053-1059` adds `pin_autumn_weather_clear` (`Season::Autumn => [10_000, 0, 0, 0]`), called in both amphibious fixtures and Turn-2 directive test. |
| `TEST-015` | `RESOLVED` | `multi_domain_bundle`, `multi_domain_replay_steps`, and `apply_replay_steps_manually` factored into `tests/common/mod.rs:1079-1168` and reused by `replay_and_soak.rs` and `wasm_parity.rs`. |
| `TEST-016` | `RESOLVED` | `rollover_victory_and_poison.rs` split into `rollover_and_victory.rs` (590 lines), `round_cadence_and_convoys.rs` (276 lines), and `session_poisoning.rs` (328 lines). |
| `TEST-017` | `RESOLVED` | Multi-behavior test methods split into focused single-behavior tests across `init_and_conformance.rs`, `ground_parity_and_support.rs`, `reconciliation_and_events.rs`, `replay_and_soak.rs`, and `rollover_and_victory.rs`. |
| `TEST-018` | `RESOLVED` | Dead helpers (`spawn_port_ship`, `add_fixed_attachment`) removed from `tests/common/mod.rs` and single-file helpers moved to sole callers. |
| `TEST-019` | `PARTIAL` | Original two multi-screen functions shortened (`ground_parity_and_support.rs:573-647`, `reconciliation_and_events.rs:1148-1183`), though new/modified Iteration 2 functions remain 89–111 lines (`TEST-011`). |
| `TEST-020` | `RESOLVED` | `event_def` renamed to `event_definition` in `reconciliation_and_events.rs:162, 1212`. |

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🔴 Blocker | `sdd_egm_code_auditor_test_rigor` | `write_fence.rs:17-72`, `session_poisoning.rs:234-304` | Missing end-to-end PreconditionFailed and AttackHex session-poisoning tests |
| TEST-002 | 🔴 Blocker | `sdd_egm_code_auditor_test_fidelity` | `init_and_conformance.rs:484-494` | Post-victory apply_action asserts Engine(MatchEnded) instead of Validation(MatchEnded) |
| TEST-003 | 🔴 Blocker | `sdd_egm_code_auditor_test_fidelity` | `replay_and_soak.rs:287-309` | Post-victory ReplayStep::Action asserts Engine(MatchEnded) instead of Validation(MatchEnded) |
| TEST-004 | 🔴 Blocker | `sdd_egm_code_auditor_test_fidelity`, `sdd_egm_code_auditor_test_maintainability` | `write_fence.rs:10`, `attack_and_reconciliation.rs:351` | write_fence.rs imports shared fixture from sibling test module |
| TEST-005 | 🟡 Major | `sdd_egm_code_auditor_test_rigor` | `attack_and_reconciliation.rs:493-548` | Error-path combat_support teardown lacks proof support committed |
| TEST-006 | 🟡 Major | `sdd_egm_code_auditor_test_rigor` | `reconciliation_and_events.rs:361-408` | Step 1 supply refresh masked by Step 6 and TransferHexes |
| TEST-007 | 🟡 Major | `sdd_egm_code_auditor_test_rigor` | `reconciliation_and_events.rs:252-356` | [EARLIER-ROUND MISS] RespondDecision HexCaptured supply check starts supplied |
| TEST-008 | 🟡 Major | `sdd_egm_code_auditor_test_maintainability` | `reconciliation_and_events.rs:1-1323` | 1,323-line reconciliation_and_events.rs bundles four distinct test jobs |
| TEST-009 | 🟢 Nit | `sdd_egm_code_auditor_test_rigor` | `reconciliation_and_events.rs:523-606` | [EARLIER-ROUND MISS] Step 3 capitulation supply untested without Step 6 |
| TEST-010 | 🟢 Nit | `sdd_egm_code_auditor_test_maintainability` | `rollover_and_victory.rs`, `session_poisoning.rs`, `reconciliation_and_events.rs` | Seven duplicated ProductionQueueItem literals across three test files |
| TEST-011 | 🟢 Nit | `sdd_egm_code_auditor_test_maintainability` | `attack_and_reconciliation.rs`, `reconciliation_and_events.rs`, `ground_parity_and_support.rs`, `round_cadence_and_convoys.rs` | New and modified test functions span 89–111 lines |

---

## Detailed Findings (Blockers & Majors)

### [🔴 Blocker] TEST-001: Post-Write `PreconditionFailed` (`SimCoreError`) Poisoning in `apply_action` / `end_turn` Step 1 and `AttackHex` Poisoning Bypassed by Direct `run_write_fenced` Injection
* **Location**: `crates/turn_engine/src/unit_tests/write_fence.rs:17-72` (`run_write_fenced_latches_poison_on_post_write_precondition_errors`) and `crates/turn_engine/tests/session_poisoning.rs:234-304` (`apply_action_and_end_turn_faults_latch_session_poisoned_and_fail_closed`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        let returned = engine
            .run_write_fenced::<()>(Err(injected_error))
            .expect_err(case_label);
        assert_eq!(returned.code, FowErrorCode::SimCoreError, "{case_label}");
        assert!(engine.is_poisoned(), "{case_label}: must latch poisoned");
  ```
* **Coverage Gap**:
  1. `write_fence.rs` injects pre-constructed `Err(FowError)` literals directly into `engine.run_write_fenced(...)` without executing `apply_action` or `end_turn`.
  2. In `session_poisoning.rs:241-292`, every `apply_action` entry (`apply_action_respond_decision`, `apply_action_assemble_task_force`) and `end_turn_step_1_expired_decision` fails via `FowErrorCode::IntegerOverflow`; zero end-to-end cases trigger post-write `PreconditionFailed` (`FowErrorCode::SimCoreError`) in `apply_action` or `end_turn` Step 1, and zero tests trigger poisoning on `GroundAction::AttackHex`.
  3. **Counterexample**: An implementation whose `run_write_fenced` latches poison on `SimCoreError` (passing `write_fence.rs`) while mistakenly exempting `FowErrorCode::SimCoreError` inside `apply_action` / `end_turn` Step 1 (or omitting poisoning on `AttackHex` post-support faults) passes every current test green.
* **Recommended Tests**:
  1. Add end-to-end `session_poisoning.rs` table entries that trigger a real post-write `CampaignErrorCode::PreconditionFailed` (`FowErrorCode::SimCoreError`) through both `apply_action(CampaignAction::RespondDecision)` and `end_turn()` Step 1 (e.g., a pending decision option whose first effect mutates state via `EventEffect::GrantResources` and whose second effect fails post-write via `EventEffect::SpawnUnit` onto an occupied hex), asserting `FowErrorCode::SimCoreError` and `assert_poisoned_engine_fails_closed`.
  2. Add a test exercising `AttackHex` post-support/post-write poisoning through `TurnEngine` itself (via `TurnEngine`'s actual `AttackHex` write-fenced execution path or an end-to-end `apply_action(AttackHex)` fault), asserting `engine.is_poisoned() == true` and `engine.world()` returns `TurnEngineErrorCode::SessionPoisoned`.

### [🔴 Blocker] TEST-002: Post-Victory `apply_action` Test Rejects Compliant `FowSession::execute_action` `ApplyActionError::Validation(MatchEnded)` Error Arm
* **Location**: `crates/turn_engine/tests/init_and_conformance.rs:484-494` (`post_victory_mutations_reject_with_match_ended_without_poisoning`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
      let apply_error = engine
          .apply_action(&TurnAction::Ground {
              action: GroundAction::EntrenchUnit {
                  unit_id: slug("uk_infantry_1"),
              },
          })
          .expect_err("post-victory apply_action must fail");
      assert!(matches!(
          apply_error,
          ApplyActionError::Engine(ref fow_error) if fow_error.code == FowErrorCode::MatchEnded
      ));
  ```
* **What's Wrong**:
  1. Per `design.md` §2.2.2 and §2.3.2 (`G-1`, `INV-2`), a compliant `TurnEngine::apply_action` checks `self.is_poisoned()` and delegates directly to `FowSession::execute_action(&self.validator, action, |world| ...)` with zero duplicated validation logic (matching `GroundSliceEngine::apply_action` at `crates/ground_and_supply/src/engine.rs:178-180`).
  2. Frozen `FowSession::execute_action` (`crates/fog_of_war/src/session.rs:845-846`) runs `self.validate_action(validator, action).map_err(ApplyActionError::Validation)?` first, where `validate_with_guards` (`crates/fog_of_war/src/validation.rs:902-907`) checks `view.victor().is_some()` first and returns `ValidationErrorCode::MatchEnded`. A compliant `TurnEngine` therefore returns `ApplyActionError::Validation(ValidationError { code: ValidationErrorCode::MatchEnded })`, not `ApplyActionError::Engine(FowErrorCode::MatchEnded)`.
  3. This finding supersedes Iteration 1 `TEST-004`'s parenthetical `(ApplyActionError::Engine for apply_action)` phrasing based on direct frozen `fog_of_war` source verification; keeping `ApplyActionError::Engine` forces Green to duplicate `victor.is_some()` outside `FowSession::execute_action` and break `validate_action`/`apply_action` parity.
* **How to Fix**:
  1. Assert `ApplyActionError::Validation(ref validation_error) if validation_error.code() == ValidationErrorCode::MatchEnded` for post-victory `apply_action` (and optionally assert `validate_action` returns `ValidationErrorCode::MatchEnded`), while keeping `FowErrorCode::MatchEnded` assertions on `begin_stage2()` and `end_turn()`.

### [🔴 Blocker] TEST-003: Post-Victory `ReplayStep::Action` Test Expects `ReplayStepError::Engine(MatchEnded)` Instead of `Validation(MatchEnded)`
* **Location**: `crates/turn_engine/tests/replay_and_soak.rs:287-309` (`replay_steps_maps_all_engine_error_arms_with_exact_step_index`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
          (
              "action_post_victory",
              TurnEngine::from_world_unmodified(victorious_world),
              vec![entrench_step],
              0_usize,
              FowErrorCode::MatchEnded,
          ),
  ```
* **What's Wrong**:
  1. For the same frozen `FowSession::execute_action` precedence (`crates/fog_of_war/src/session.rs:845-846`, `crates/fog_of_war/src/validation.rs:902-907`, `design.md` §2.3.2 & §2.4), replaying `ReplayStep::Action(entrench)` on `victorious_world` fails in `validate_action` with `ApplyActionError::Validation(ValidationErrorCode::MatchEnded)`, which `replay_steps` maps directly to `ReplayStepError::Validation(ValidationErrorCode::MatchEnded)`—not `ReplayStepError::Engine(FowErrorCode::MatchEnded)`.
  2. This entry falsely rejects every compliant `TurnEngine` + `replay_steps` implementation. (The preceding `"action_at_u64_max_action_seq"` entry at lines 280-286 genuinely tests `ReplayStepError::Engine(FowErrorCode::IntegerOverflow)`.)
* **How to Fix**:
  1. Replace `"action_post_victory"` in the `ReplayStepError::Engine` table with a post-victory lifecycle step (`ReplayStep::BeginStage2` or `ReplayStep::EndTurn`, which returns `FowErrorCode::MatchEnded` -> `ReplayStepError::Engine(FowErrorCode::MatchEnded)`). If post-victory `ReplayStep::Action` coverage is retained, assert `ReplayStepError::Validation(ref err) if err.code() == ValidationErrorCode::MatchEnded` separately.

### [🔴 Blocker] TEST-004: Sibling Test Module Import in `unit_tests/write_fence.rs`
* **Location**: `crates/turn_engine/src/unit_tests/write_fence.rs:10` and `crates/turn_engine/src/unit_tests/attack_and_reconciliation.rs:351` (`compact_unit_test_world`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_fidelity` (`🔴 Blocker`), `sdd_egm_code_auditor_test_maintainability` (`🟢 Nit`)
* **Verbatim Evidence**:
  ```rust
  use super::attack_and_reconciliation::compact_unit_test_world;
  use crate::{TurnEngine, TurnEngineErrorCode};
  ```
* **What's Wrong**:
  1. `write_fence.rs` directly imports `compact_unit_test_world` from sibling test module `attack_and_reconciliation.rs`, which mixes four `#[test]` functions with 437 lines of inline compact world builders.
  2. This violates the anti-sibling-test-import isolation rule (flagged `🔴 Blocker` by `test_fidelity`) and `AGENTS.md` Layout ("One job per file"; "Code used by more than one module lives in a shared module"; noted `🟢 Nit` by `test_maintainability`).
* **How to Fix**:
  1. Move `slug`, `compact_hex_id`, `compact_power_roles`, `compact_unit_map`, `compact_unit_factions`, `compact_unit_types`, `compact_unit_oob`, and `compact_unit_test_world` into a dedicated non-test fixture helper module `crates/turn_engine/src/unit_tests/fixtures.rs` (declared as `mod fixtures;` in `crates/turn_engine/src/unit_tests/mod.rs`), and import `super::fixtures::compact_unit_test_world` in both `attack_and_reconciliation.rs` and `write_fence.rs`.

### [🟡 Major] TEST-005: Error-Path `combat_support` Teardown Test Never Verifies Support Committed Before Ground Combat Failed
* **Location**: `crates/turn_engine/src/unit_tests/attack_and_reconciliation.rs:493-548` (`execute_attack_hex_step_clears_combat_support_on_post_support_ground_error`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    let error = execute_attack_hex_step(&mut world, &slug("uk_attacker"), HexCoord::new(3, 0))
        .expect_err("spent attacker must fail execute_ground_action");
    assert_eq!(error.code, FowErrorCode::SimCoreError);
    assert!(
        world.turn_meta().combat_support.is_none(),
        "combat_support must be unconditionally cleared even when execute_ground_action fails"
    );
  ```
* **Coverage Gap**:
  1. `world.turn_meta().combat_support` starts `None`, and the test asserts no observable proof that `resolve_ground_attack_support` actually ran and populated `combat_support` before `execute_ground_action` failed.
  2. **Counterexample**: Rejecting `attacker.has_acted` inside `precheck_attack_hex_inputs` (before `resolve_ground_attack_support`) while omitting `clear_ground_attack_support(world)` on `Err` still returns `FowErrorCode::SimCoreError` with `combat_support == None` and passes green.
* **Recommended Tests**:
  1. Record `hash_before` and `uk_fuel_before` prior to `execute_attack_hex_step` (and configure an `AirSuperiority` directive on `germany_airfield_wing_first` targeting `(3, 0)` or seed a non-`None` `CombatSupportInput` sentinel beforehand). After `Err(FowErrorCode::SimCoreError)`, assert support executed and mutated state (`world.compute_hash() != hash_before` and `world.economy().stockpiles["uk"].fuel < uk_fuel_before` and/or interception damage) **and** that `world.turn_meta().combat_support.is_none()`.

### [🟡 Major] TEST-006: Step 1 Expired-Decision Supply Refresh Masked by Step 6 `run_land_turn_transition` and Bundled `TransferHexes`
* **Location**: `crates/turn_engine/tests/reconciliation_and_events.rs:361-408` (`step_1_expired_decision_reconciles_facility_and_refreshes_supply`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    let mut engine = TurnEngine::new(world).expect("init TurnEngine");
    let _ = engine
        .end_turn()
        .expect("UK end_turn expires Step 1 decision");
    ...
    assert_eq!(
        post_world
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("frontier hex (3, 0)")
            .supply_level,
        0,
        "Step 1 SpawnUnit ZOC must drop (3, 0) supply to 0"
    );
  ```
* **Coverage Gap**:
  1. **Masked by Step 6**: Because UK's Turn 1 `end_turn()` transitions normally (`UK -> USA`), Phase A Step 6 (`run_land_turn_transition`) unconditionally recomputes full-map supply in the same closure. Deleting `recompute_supply(world)` from Step 1 still leaves `(3, 0).supply_level == 0`.
  2. **Masked by bundled `TransferHexes`**: Bundling `EventEffect::TransferHexes` (`HexCaptured`) with `EventEffect::SpawnUnit` lets an implementation that triggers Step 1 supply refresh only on `HexCaptured` (omitting `ground_units.len()` growth) pass green.
* **Recommended Tests**:
  1. Separate Step 1 `TransferHexes` facility reconciliation from Step 1 `SpawnUnit`-only supply refresh. Test Step 1 `SpawnUnit`-only supply refresh on a turn where Step 4 exits early before Step 6 runs (e.g., `max_rounds == 1` at Germany's Turn 1 `end_turn()` with only `germany_frontier_spawn_effect()`), asserting `(3, 0).supply_level > 0` before `end_turn()`, Step 4 `MaxRoundsReached` victory exiting at `turn == 1`, and `(3, 0).supply_level == 0` afterward.

### [🟡 Major] TEST-007: [EARLIER-ROUND MISS] `RespondDecision` `HexCaptured` Supply-Refresh Assertion Starts Supplied From Berlin
* **Location**: `crates/turn_engine/tests/reconciliation_and_events.rs:252-356` (`respond_decision_in_stage2_reconciles_against_live_owner_and_refreshes_supply`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    assert!(
        post_world
            .hex_dynamic(sandbox_hex_id(8, 4))
            .expect("captured airfield")
            .supply_level
            > 0
    );
  ```
* **What's Wrong**:
  1. In `sandbox_map()` (`common/mod.rs:230-310`), `(8, 4)` is 5 unobstructed Plains hexes from Berlin `(11, 0)`, so `TurnEngine::new(world)` initializes `(8, 4).supply_level` to `25 > 0` *before* `RespondDecision` runs.
  2. Because `EventEffect::TransferHexes` flips ownership without zeroing cached `supply_level`, omitting `DomainEvent::HexCaptured` from `apply_action`'s §2.3.4 Item 3 supply-refresh trigger still leaves `(8, 4).supply_level == 25 > 0` and passes green. No other test verifies unmasked `HexCaptured`-only supply refresh in `RespondDecision`.
* **How to Fix**:
  1. Assert an observable pre-to-post supply transition caused by `TransferHexes` — e.g., assert `(11, 0)` (Berlin) has `supply_level == 100` before `RespondDecision` and `0` afterward when transferred as an isolated UK enclave, and/or transfer an initially unowned `0`-supply hex adjacent to UK territory asserting `0 -> > 0`.

### [🟡 Major] TEST-008: Multi-Job 1,323-Line Test File `reconciliation_and_events.rs` Bundles Four Distinct Responsibilities
* **Location**: `crates/turn_engine/tests/reconciliation_and_events.rs:1-1323`
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  //! Cross-domain event reconciliation: `HexCaptured` port/airfield reconciliation across ground,
  //! Stage 2 `RespondDecision` (including double-flipped hexes), Step 1 expired decisions,
  //! `AmphibiousAssault`, and `evaluate_capitulations`; `NationCapitulated` queue pruning (major
  //! and minor), defensive mission expiry, and surviving-minor `MinorAligned` transfer (including
  //! Phase B Step 9b); `EventEffect::SpawnUnit` and `CampaignAction::DeclareWar` supply refresh;
  //! capitulated-power skipping; and intra-closure headline-event log prioritization across all
  //! closures (`G-2`, `G-3`, `INV-2`, `INV-4`, `INV-7`).
  ```
* **What's Wrong**:
  1. At 1,323 lines and 9 local helper functions (more than double any other test file in `turn_engine` and larger than Iteration 1's `rollover_victory_and_poison.rs` split under `TEST-016`), this file breaches `AGENTS.md` Layout ("One job per file. When a file starts doing a second job, split it.").
  2. It bundles four distinct jobs: (1) facility capture reconciliation, (2) capitulation pruning and surviving-minor custody transfer, (3) `SpawnUnit` / `DeclareWar` supply refresh and capitulated-power skipping, and (4) intra-closure headline-event log prioritization.
* **How to Fix**:
  1. Split by responsibility matching `TEST-016` — e.g., `facility_reconciliation.rs`, `capitulation_and_transfers.rs`, and `supply_and_log_ordering.rs` — keeping single-file helpers local and promoting any shared helper (such as `add_axis_italy`) into `tests/common/mod.rs`.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-009 | `crates/turn_engine/tests/reconciliation_and_events.rs:523-606` | `[EARLIER-ROUND MISS]` Step 3 (`evaluate_capitulations`) `recompute_supply` (`design.md` §2.3.4 Item 3) is never verified without subsequent Step 6 `run_land_turn_transition`. | Add a case where a non-fatal Step 3 capitulation coincides with a Step 4 `max_rounds == 1` tiebreak victory (skipping Step 6) and assert the affected hex's `supply_level` updated. |
| TEST-010 | `crates/turn_engine/tests/rollover_and_victory.rs:234-289, 295-371, 514-590`; `session_poisoning.rs:141-164`; `reconciliation_and_events.rs:523-606, 612-655` | Seven inline `ProductionQueueItem` literals are duplicated across three integration test files (`AGENTS.md` Layout). | Extract a small `push_production_order` helper into `crates/turn_engine/tests/common/mod.rs` and reuse it at all six test sites. |
| TEST-011 | `attack_and_reconciliation.rs:252-348, 351-461`; `reconciliation_and_events.rs:252-356, 737-831, 972-1065`; `ground_parity_and_support.rs:472-567`; `round_cadence_and_convoys.rs:188-276` | Seven new/modified Iteration 2 functions span 89–111 lines, exceeding the one-screen guideline in `AGENTS.md` Layout. | Extract concise local setup helpers (e.g., `compact_unit_economy`, `compact_unit_roles`, `build_strait_surprise_world`, `build_step_9b_world`) so test and builder bodies fit on one screen. |
