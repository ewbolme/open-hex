---
sdd_report_id: TAR-turn_engine
sdd_subsystem_id: turn_engine
review_dispatch: "rolling; peak 4/4; eligible 4; none"
test_audit_verdict: CHANGES_REQUESTED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/turn_engine/src/unit_tests/epoch_headroom.rs", "crates/turn_engine/src/unit_tests/mod.rs", "crates/turn_engine/tests/common/mod.rs", "crates/turn_engine/tests/ground_parity_and_support.rs", "crates/turn_engine/tests/init_and_conformance.rs", "crates/turn_engine/tests/reconciliation_and_events.rs", "crates/turn_engine/tests/replay_and_soak.rs", "crates/turn_engine/tests/rollover_victory_and_poison.rs", "crates/turn_engine/tests/wasm_parity.rs"]
---

# Test Audit Report: `turn_engine` (Iteration 1)

## Audit Summary

* **Verdict**: `CHANGES_REQUESTED` (`8` Blocker, `9` Major, `3` Nit)
* **Design Contract**: `docs/openspec/specs/turn_engine/design.md`
* **ReviewDispatch**: `rolling; peak 4/4; eligible 4; none`
* **Auditor Outcomes**:
  * `sdd_egm_code_auditor_test_rigor` (`compacted: false`): 6 Blocker, 5 Major, 1 Nit (all 3 Nits merged into cross-lens entries below)
  * `sdd_egm_code_auditor_test_fidelity` (`compacted: false`): 2 Blocker, 1 Major, 0 Nit
  * `sdd_egm_code_auditor_test_maintainability` (`compacted: false`): 0 Blocker, 3 Major, 3 Nit
  * `sdd_egm_code_auditor_practical_verification` (`compacted: false`): `🟢 PASS` — pure-Rust offline deterministic suite (`Eval Scope: None`) exercises real `TurnEngine`, `FowSession`, `GroundSliceEngine`, `DeterministicTacticalExecutor`, and `wasm32-unknown-unknown` digests with zero mocks or simulated external environments
  * `sdd_egm_code_auditor_eval_rigor`: `🟢 FAST_PASS: No eval files to audit` (pruned; no `tests/eval/` files or `eval`-tier deliverables declared)
* **Compaction & Clean Full Audit**:
  * `compacted_agents`: `[]`
  * `unknown_compaction_agents`: `[]`
  * `clean_full_audited_files`: all 9 target test files (`crates/turn_engine/src/unit_tests/epoch_headroom.rs`, `crates/turn_engine/src/unit_tests/mod.rs`, `crates/turn_engine/tests/common/mod.rs`, `crates/turn_engine/tests/ground_parity_and_support.rs`, `crates/turn_engine/tests/init_and_conformance.rs`, `crates/turn_engine/tests/reconciliation_and_events.rs`, `crates/turn_engine/tests/replay_and_soak.rs`, `crates/turn_engine/tests/rollover_victory_and_poison.rs`, `crates/turn_engine/tests/wasm_parity.rs`)
* **Zero-Test Guardrail**: Passed (`9` unit/integration test files covering declared `unit, linter` tiers; no `eval` tier declared).
* **Cross-Lens Notes**: Zero opposing Blocker conflicts or `SPEC_AMBIGUITY` escalations. Findings from `sdd_egm_code_auditor_test_maintainability` remain capped at `🟡 Major` / `🟢 Nit`.

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🔴 Blocker | `sdd_egm_code_auditor_test_rigor` | `ground_parity_and_support.rs:291-355`, `rollover_victory_and_poison.rs:737-805` | Missing AttackHex pre-checks, error clearing, and post-write poison tests |
| TEST-002 | 🔴 Blocker | `sdd_egm_code_auditor_test_rigor` | `rollover_victory_and_poison.rs:584-628` | evaluate_victory flag never verified false at final round |
| TEST-003 | 🔴 Blocker | `sdd_egm_code_auditor_test_rigor` | `init_and_conformance.rs:18-29` | Zero negative validator tests for Economy, Campaign, NavalAir |
| TEST-004 | 🔴 Blocker | `sdd_egm_code_auditor_test_rigor` | `init_and_conformance.rs:182-222`, `rollover_victory_and_poison.rs:176-365` | Zero post-victory mutation rejection tests for MatchEnded |
| TEST-005 | 🔴 Blocker | `sdd_egm_code_auditor_test_rigor` | `reconciliation_and_events.rs:668-683` | Vacuous Turn-2 economy check and untested Step 9 skip |
| TEST-006 | 🔴 Blocker | `sdd_egm_code_auditor_test_rigor` | `replay_and_soak.rs:86-224` | Untested replay initialization, victory outcome, and engine error arms |
| TEST-007 | 🔴 Blocker | `sdd_egm_code_auditor_test_fidelity` | `ground_parity_and_support.rs:402-477` | SurpriseEncounter fixture halts on ZocContact before reaching defender |
| TEST-008 | 🔴 Blocker | `sdd_egm_code_auditor_test_fidelity` | `init_and_conformance.rs:300-339` | Error assertion bans "allies", rejecting static PlayableSide::Allies templates |
| TEST-009 | 🟡 Major | `sdd_egm_code_auditor_test_rigor` | `reconciliation_and_events.rs:262-318`, `rollover_victory_and_poison.rs:236-345` | Untested Step 1 reconciliation, minor pruning, owner-none, victory order |
| TEST-010 | 🟡 Major | `sdd_egm_code_auditor_test_rigor` | `rollover_victory_and_poison.rs:382-495`, `reconciliation_and_events.rs:84-184` | Missing Step 4a forwarding, Step 5 control, diplomatic supply refresh |
| TEST-011 | 🟡 Major | `sdd_egm_code_auditor_test_rigor` | `reconciliation_and_events.rs:800-833` | Headline log partitioning misses closures and stable relative ordering |
| TEST-012 | 🟡 Major | `sdd_egm_code_auditor_test_rigor` | `init_and_conformance.rs:182-206,272-296` | Weak render_slice revision check and missing u64::MAX-1 action_seq boundary |
| TEST-013 | 🟡 Major | `sdd_egm_code_auditor_test_rigor` | `rollover_victory_and_poison.rs:176-235` | Untested capitulated-power guard and Phase B victory economy skip |
| TEST-014 | 🟡 Major | `sdd_egm_code_auditor_test_fidelity` | `ground_parity_and_support.rs:483-615`, `reconciliation_and_events.rs:206-254` | Amphibious assault tests depend on unpinned Turn-2 storm weather |
| TEST-015 | 🟡 Major | `sdd_egm_code_auditor_test_maintainability`, `sdd_egm_code_auditor_test_rigor` | `replay_and_soak.rs:28-85,96-109,406-413`, `wasm_parity.rs:81-90,94-148,248-262` | Duplicated multi-domain bundle, steps, and loop across sibling files |
| TEST-016 | 🟡 Major | `sdd_egm_code_auditor_test_maintainability` | `rollover_victory_and_poison.rs:1-805` | Multi-job 805-line file bundles rollover, victory, cadence, and poisoning |
| TEST-017 | 🟡 Major | `sdd_egm_code_auditor_test_maintainability`, `sdd_egm_code_auditor_test_rigor` | `reconciliation_and_events.rs:503-682`, `init_and_conformance.rs:112-135`, `ground_parity_and_support.rs:294-348`, `rollover_victory_and_poison.rs:281-342,597-632` | Unrolled multi-behavior test methods across four integration test files |
| TEST-018 | 🟢 Nit | `sdd_egm_code_auditor_test_maintainability`, `sdd_egm_code_auditor_test_rigor` | `common/mod.rs:1079-1196,1306-1331,1380-1450` | Dead and single-file helpers remain in shared common/mod.rs |
| TEST-019 | 🟢 Nit | `sdd_egm_code_auditor_test_maintainability` | `ground_parity_and_support.rs:485-615`, `reconciliation_and_events.rs:686-785` | Two cohesive test functions exceed one screen length |
| TEST-020 | 🟢 Nit | `sdd_egm_code_auditor_test_maintainability` | `reconciliation_and_events.rs:504` | Single abbreviated parameter name event_def in test closure |

---

## Detailed Findings (Blockers & Majors)

### [🔴 Blocker] TEST-001: Missing `AttackHex` Pre-Check, Error-Path `combat_support` Clearing, and Post-Write `PreconditionFailed` / Phase B `SessionPoisoned` Coverage
* **Location**: `crates/turn_engine/tests/ground_parity_and_support.rs:291-355` (`invalid_attack_hex_rejects_without_running_support_or_poisoning_session`, `attack_hex_unconditionally_clears_stale_combat_support`) and `crates/turn_engine/tests/rollover_victory_and_poison.rs:737-805` (`apply_action_and_end_turn_faults_latch_session_poisoned_and_fail_closed`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  let validation_error = engine
      .apply_action(&TurnAction::Ground {
          action: GroundAction::AttackHex { attacker_id: slug("uk_assault_infantry"), target_hex: HexCoord::new(9, 1) },
      })
      .expect_err("non-adjacent AttackHex must fail validation");
  ```
  ```rust
  let fault_cases = [
      ("apply_action_respond_decision", decision_overflow_world.clone(), ..., FowErrorCode::IntegerOverflow),
      ("apply_action_assemble_task_force", assemble_overflow_world, ..., FowErrorCode::IntegerOverflow),
      ("end_turn_step_1_expired_decision", decision_overflow_world, ..., FowErrorCode::IntegerOverflow),
      ("end_turn_step_2_production_queue", build_production_queue_overflow_world(410), ..., FowErrorCode::IntegerOverflow),
      ("end_turn_step_3_post_write_capitulation", build_step_3_post_write_capitulation_fault_world(410), ..., FowErrorCode::SimCoreError),
  ];
  ```
* **Coverage Gap**:
  1. **Masked `AttackHex` read-only pre-checks (a)–(d):** `invalid_attack_hex_rejects_without_running_support_or_poisoning_session` only hits validator rejection (before the closure runs) and Step 1 `action_seq == u64::MAX` (before the `AttackHex` branch runs); neither reaches `AttackHex`'s four read-only pre-checks.
  2. **Zero `AttackHex` error-path tests:** `attack_hex_unconditionally_clears_stale_combat_support` only runs a succeeding `AttackHex`, and `fault_cases` contains zero `AttackHex` faults. Omitting `clear_ground_attack_support(world)` on `Err` or failing to latch `poisoned = true` after `resolve_ground_attack_support` mutates state passes green.
  3. **Zero post-write `PreconditionFailed` (`FowErrorCode::SimCoreError`) poison tests in `apply_action` or `end_turn` Step 1:** All four cases in `apply_action` and `end_turn` Steps 1–2 fail via `IntegerOverflow` (`next_entity_seq == u64::MAX`). Wrongly exempting `GroundErrorCode::PreconditionFailed` / `CampaignErrorCode::PreconditionFailed` from poisoning passes green.
  4. **Zero Phase B (`end_turn` rollover `mutate_world`) poison fault test:** Omitting `self.poisoned = true` on a Phase B fault after Phase A already committed Turn `T+1` passes green.
  5. **Zero `Stage2Strategic` + `SessionPoisoned` guard-precedence check:** All 5 poison cases start in `TurnStart`, so checking `stage == Stage2Strategic` before `is_poisoned()` in `victory_points()` (§2.2.1) or `end_turn()` (§2.3.3) passes green.
* **Recommended Tests**:
  1. Add a post-CAS `AttackHex` failure test (e.g., an armor attacker depleted of fuel during `resolve_ground_attack_support` so `execute_ground_action` returns `FowErrorCode::SimCoreError`) asserting `assert_poisoned_engine_fails_closed`, a crate-internal unit test verifying `self.session.world().turn_meta().combat_support.is_none()` on that error path, and a test reaching `AttackHex`'s read-only pre-checks confirming `SimCoreError`, zero mutation, and `!is_poisoned()`.
  2. Add post-write `PreconditionFailed` (`FowErrorCode::SimCoreError`) fault cases to `fault_cases` for `apply_action` (`RespondDecision` mutating then failing `SpawnUnit` on an occupied hex, and/or `MoveUnit` ambush/precondition fault), `end_turn` Step 1 (`resolve_expired_pending_decisions` with the same failing default option), and Phase B Step 8 (Round-2 `SpawnUnit` with `next_entity_seq == u64::MAX`).
  3. Run at least one `RespondDecision` poison case from `Stage2Strategic` (after `engine.begin_stage2()`) and assert `victory_points()` returns `SessionPoisoned` and `end_turn()` returns `SimCoreError` (not `StageViolation`).

### [🔴 Blocker] TEST-002: `evaluate_victory(world, is_end_of_round)` Flag Never Verified as `false` at `turn == max_rounds`
* **Location**: `crates/turn_engine/tests/rollover_victory_and_poison.rs:584-628` (`max_rounds_vp_tiebreak_triggers_without_advancing_turn_including_u32_max`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  let one_round_world = with_checkpoint_override(
      &WorldState::from_scenario(one_round_bundle, 409).expect("one_round_world"),
      |dynamic| {
          dynamic.turn_meta.active_side = PlayableSide::Axis;
          dynamic.turn_meta.active_power = slug("germany");
      },
  );
  let mut one_round_engine = TurnEngine::from_world_unmodified(one_round_world);
  ```
* **Coverage Gap**:
  1. Both `max_rounds == 1` and `max_rounds == u32::MAX` wrap checkpoints positioned directly on `germany` (final power of the final round), while all other tests use `max_rounds >= 4` and stop earlier. Passing `is_end_of_round = true` in `TurnEngine::new` (Step 2), `end_turn` Phase A Step 3 (mid-round), or `end_turn` Phase B Step 8 (start of final round) still passes every test green.
  2. Neither `max_rounds` fixture seeds an active convoy route, so skipping Steps 4(a)–4(b) convoys on `Err(GroundErrorCode::MaxRoundsReached)` (§2.3.3 Step 4) also passes green.
* **Recommended Tests**:
  1. Construct the `max_rounds == 1` scenario via `TurnEngine::from_scenario` (starting at Turn 1 `uk`) with an active convoy route; assert `victor().is_none()` after `TurnEngine::new`, `uk.end_turn()`, and `usa.end_turn()`, then assert `germany.end_turn()` executes Steps 4(a)–4(b) convoys and resolves the `VP` tiebreak (`victor() == Some(PlayableSide::Allies)`, `turn() == 1`, `next_turn == 1`).
  2. Add a `max_rounds == 2` rollover test advancing from Turn 1 `germany` to Turn 2 `uk`, asserting Phase B Step 8 keeps `victor().is_none()` upon entering Round 2.

### [🔴 Blocker] TEST-003: Zero Negative Validator Tests for Economy, Campaign, and NavalAir Domains
* **Location**: `crates/turn_engine/tests/init_and_conformance.rs:18-29` (`turn_engine_passes_four_domain_fog_of_war_conformance_suite`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  #[test]
  fn turn_engine_passes_four_domain_fog_of_war_conformance_suite() {
      let fixture = build_conformance_fixture(101);
      run_simulation_engine_conformance_suite( ... )
          .expect("TurnEngine must pass fog_of_war 4-domain SimulationEngine conformance suite");
  }
  ```
* **Coverage Gap**:
  1. `fog_of_war::testkit::run_simulation_engine_conformance_suite` submits only valid actions for enabled optional domains; its `WrongTurnPhase` rejection of `live_naval_air_action` during `Stage2Strategic` happens in `FowSession`'s stage gate before any domain validator runs.
  2. Across all 9 test files, only `GroundActionValidator` ever receives semantically invalid actions. Mounting pass-through `Ok(())` stubs for `EconomyActionValidator`, `CampaignActionValidator`, and `NavalAirActionValidator` passes green, allowing invalid actions to bypass `validate_action()` and poison `TurnEngine` inside `apply_action()` (`G-1`, `INV-3`).
* **Recommended Tests**:
  1. Add a table-driven negative validation test in `init_and_conformance.rs` covering all four domains in their legal stage: `EconomyAction::InvestResearch` exceeding `available_ic` (`Stage2Strategic`), `CampaignAction::DeclareWar` targeting same-side `usa` (`Stage2Strategic`), `GroundAction::MoveUnit` with an empty path (`LiveExecution`), and `NavalAirAction::MoveTaskForce` with an unknown `TaskForceId` or land destination (`LiveExecution`), asserting `validate_action` returns `Err(_)`, `apply_action` returns `Err(ApplyActionError::Validation(_))`, `state_hash()` is unchanged, and `!engine.is_poisoned()`.

### [🔴 Blocker] TEST-004: Zero Post-Victory Mutation Rejection Tests (`end_turn`, `apply_action`, `begin_stage2`)
* **Location**: `crates/turn_engine/tests/init_and_conformance.rs:182-222` (`observer_views_gate_pre_victory_and_unlock_after_victory`) and `crates/turn_engine/tests/rollover_victory_and_poison.rs:176-365`
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  let post_victory_engine = TurnEngine::from_world_unmodified(victorious_world);
  let observer_view = post_victory_engine.observer_view().expect("observer_view unlocks after victory");
  assert_eq!(observer_view.victor, Some(PlayableSide::Allies));
  ```
* **Coverage Gap**:
  1. Goal `G-7` and `design.md` §2.3.3 mandate zero-mutation, non-poisoning `FowErrorCode::MatchEnded` rejection on post-victory calls and exact `end_turn` guard precedence (`is_poisoned()` > `victor().is_some()` > `Stage2Strategic` > `world_epoch`).
  2. No test in the suite (nor `fog_of_war::testkit`) invokes `end_turn()`, `apply_action()`, or `begin_stage2()` after `victor().is_some()`. Omitting `end_turn()`'s pre-entry `victor().is_some()` guard and latching `poisoned = true` on `FowSession::complete_turn`'s `Err(MatchEnded)` passes green.
* **Recommended Tests**:
  1. Add a post-victory rejection test calling `begin_stage2()`, `apply_action(...)`, and `end_turn()` on a victorious `TurnEngine`, asserting `FowErrorCode::MatchEnded` (`ApplyActionError::Engine` for `apply_action`), unchanged `state_hash()`, `!is_poisoned()`, and continued availability of `observer_view()` and `victory_points()`.

### [🔴 Blocker] TEST-005: Vacuous Turn-2 Economy Assertion and Untested Step 9 Readiness/Mission Expiry in Capitulated-Power Skip Test
* **Location**: `crates/turn_engine/tests/reconciliation_and_events.rs:668-683` (`capitulated_opening_power_is_skipped_in_turn_one_and_round_rollover`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  let _ = turn2_engine.end_turn().expect("UK -> USA");
  let _ = turn2_engine.end_turn().expect("USA -> Germany");
  let rollover = turn2_engine.end_turn().expect("Turn 2 Step 8 UK capitulation must skip to USA in Step 9");
  assert_eq!(rollover.next_active_power, slug("usa"));
  assert_eq!(turn2_engine.world().expect("world").economy().stockpiles["usa"].available_ic, 30);
  ```
* **Coverage Gap**:
  1. Turn 1 `UK -> USA` already runs `start_power_economy_turn(world, "usa")`, setting `stockpiles["usa"].available_ic = 30`. Because USA takes zero actions on Turn 1, `available_ic` is already `30` before Turn-2 rollover, so omitting Phase B Step 10 or running it for capitulated `uk` still passes green.
  2. `usa_infantry_1.has_acted` is already `false` and USA holds no active directives or convoy missions, so a Step 9 loop calling only `world.advance_turn(...)` without `run_land_turn_transition` and `expire_power_missions` (§2.3.3 Step 9) passes green.
* **Recommended Tests**:
  1. During Turn 1 USA in Case 2, spend IC (e.g., `InvestResearch(armor, 10)` so `usa.available_ic == 20`), act with `usa_infantry_1` (e.g., `EntrenchUnit` so `has_acted == true`), and assign a USA-controlled air directive or convoy mission. After Turn 2 Step 8 capitulates `uk` and Step 9 skips to `usa`, assert `usa.available_ic == 30`, `!usa_infantry_1.has_acted`, and that USA's prior directive/mission expired.

### [🔴 Blocker] TEST-006: Untested `ReplayStepError::Initialization`, `ReplayOutcome.victor == Some(_)`, and Non-Validation `replay_steps` Failure Arms
* **Location**: `crates/turn_engine/tests/replay_and_soak.rs:86-224` (`replay_steps_and_from_static_scenario_reproduce_exact_multi_domain_hashes`, `replay_steps_preserves_forward_only_prefix_and_reports_exact_failing_index`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(from_static_outcome.final_active_power, slug("uk"));
  assert_eq!(from_static_outcome.victor, None);
  ```
  ```rust
  let stage_error = replay_steps(&mut stage_engine, &[ReplayStep::BeginStage2, ReplayStep::BeginStage2])
      .expect_err("duplicate BeginStage2 must fail at step_index 1");
  ```
* **Coverage Gap**:
  1. Every replay test ends with `victor == None`; hardcoding `victor: None` in `ReplayOutcome` passes green.
  2. `ReplayStepError::Initialization` (and `TurnEngine::from_static_scenario` / `TurnEngine::new` returning `TurnEngineErrorCode::Fow(_)`) is never exercised; panicking on initialization failure or returning `step_index != 0` passes green.
  3. Only `Action -> Validation` and `BeginStage2 -> Engine` failure arms are tested; `FinishStage2`, `EndTurn`, and `Action -> ApplyActionError::Engine` mappings (and empty `&[]` slice handling) are untested.
* **Recommended Tests**:
  1. Add a replay test reaching victory (e.g., via `RespondDecision` `TriggerVictory`), asserting `outcome.victor == Some(PlayableSide::Allies)` and exact `steps_applied`.
  2. Call `replay_from_static_scenario` with a `StaticScenario` whose Round-1 event fails inside `TurnEngine::new`'s `mutate_world` closure (e.g., `EventEffect::SpawnUnit` onto an occupied hex), asserting `ReplayError { step_index: 0, cause: ReplayStepError::Initialization(err) }` with `err.code == TurnEngineErrorCode::Fow(_)`.
  3. Add table-driven failure cases covering `FinishStage2` in `TurnStart` (`Engine(StageViolation)`), `EndTurn` during `Stage2Strategic` (`Engine(StageViolation)`), and `Action` at `action_seq == u64::MAX` / post-victory (`Engine(IntegerOverflow / MatchEnded)`), plus an empty `&[]` slice returning `steps_applied == 0`.

### [🔴 Blocker] TEST-007: Defective `SurpriseEncounter` Fixture Masked by Red Phase Halts on `ZocContact` Instead of Reaching Defender
* **Location**: `crates/turn_engine/tests/ground_parity_and_support.rs:402-477` (`surprise_encounter_never_invokes_combat_support`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
    let action_result = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![
                    HexCoord::new(3, 1),
                    HexCoord::new(4, 1),
                    HexCoord::new(5, 1),
                ],
            },
        })
        .expect("MoveUnit into unseen enemy must resolve SurpriseEncounter");

    assert_eq!(action_result.combat_reports.len(), 1);
  ```
* **What's Wrong**:
  1. Because `TurnEngine::new` currently panics with `unimplemented!()`, this fixture has never executed past initialization during Red and will deterministically fail against every compliant `TurnEngine` implementation.
  2. In `sandbox_world(205)`, `(4, 1)` and `(5, 1)` are adjacent odd-q Plains land hexes with no strait edge. When `ground_and_supply::execute_ground_action` simulates `path = [(3, 1), (4, 1), (5, 1)]` (`crates/ground_and_supply/src/executor.rs:600-636`), step 1 enters unoccupied `(4, 1)` (`is_terminal == false`), calls `adjacent_hostile_zoc_hexes(world, (4, 1), "uk")` (`crates/ground_and_supply/src/diplomacy.rs:159-201`), detects `germany_ambush_defender` at `(5, 1)`, returns `MoveUnitDisposition::ZocContact`, and halts at `(4, 1)` without entering `(5, 1)`. Thus `SurpriseEncounter` never triggers and `action_result.combat_reports` is empty.
* **How to Fix**:
  1. Prevent hostile ZOC from halting the move at `(4, 1)`: either add a symmetric strait edge between `(4, 1)` and `(5, 1)` (`adjacent_hostile_zoc_hexes` skips straits, and `1 + 1 + 2 = 4 <= 4` MP still fits `infantry_div`), or define a `sensor_range: 0` ground unit starting adjacent at `(4, 1)` and stepping directly onto unseen `(5, 1)`.

### [🔴 Blocker] TEST-008: Over-Constrained Non-Reflecting Error Assertion Rejects Compliant Static `PlayableSide::Allies` Templates
* **Location**: `crates/turn_engine/tests/init_and_conformance.rs:300-339` (`engine_and_replay_errors_never_reflect_entity_or_side_strings`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
    let forbidden_tokens = ["uk_infantry_1", "germany", "allies", "usa", "london"];

    let bad_turn_world = with_checkpoint_override(&sandbox_world(109), |dynamic| {
        dynamic.turn_meta.active_side = PlayableSide::Axis;
        dynamic.turn_meta.active_power = slug("germany");
    });
    let init_error = TurnEngine::new(bad_turn_world).expect_err("must reject Axis Turn-1 init");
    let init_text = init_error.to_string().to_ascii_lowercase();
    ...
    for token in forbidden_tokens {
        assert!(!init_text.contains(token), "init_error reflected {token}");
  ```
* **What's Wrong**:
  1. `design.md` §2.2.1 requires `active_side == PlayableSide::Allies` and §2.4 forbids reflecting runtime entity IDs, coordinates, or dynamic `SideId` strings in static `&'static str` error templates.
  2. Because the sandbox scenario's dynamic `SideId` slug (`"allies"`) collides with the hardcoded Rust enum variant `PlayableSide::Allies`, lowercasing `init_error.to_string()` and banning `"allies"` falsely rejects compliant static messages naming the precondition (cf. `"scenario must define at least one Allies major power"` in `crates/sim_core/src/checkpoint.rs:2059` and `TurnEngine::new`'s doc comment in `crates/turn_engine/src/lib.rs:148`).
* **How to Fix**:
  1. Remove the hardcoded ruleset enum token `"allies"` from `forbidden_tokens`, or test dynamic `SideId` non-reflection using a distinct non-dictionary slug such as `"coalition_blue_side"` / `"axis_custom_side"` while retaining entity/power/city sentinels (`"uk_infantry_1"`, `"germany"`, `"usa"`, `"london"`).

### [🟡 Major] TEST-009: Untested Cross-Domain Reconciliation & Short-Circuit Branches (Step 1, Minor Pruning, `owner.is_none()`, and Turn-1 Victory Ordering)
* **Location**: `crates/turn_engine/tests/reconciliation_and_events.rs:262-318` (`capitulation_reconciles_facilities_and_prunes_production_queues`) and `crates/turn_engine/tests/rollover_victory_and_poison.rs:236-345` (`trigger_victory_in_turn_one_init_short_circuits_opening_economy`, `step_1_expired_decision_victory_short_circuits_mid_round_and_end_of_round`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  /// Verifies `evaluate_capitulations` reconciles facilities hosting surviving allied forces, prunes
  /// capitulated production queues, and clears missions on capitulated major powers (`G-3`, `INV-4`).
  #[test]
  fn capitulation_reconciles_facilities_and_prunes_production_queues() {
  ```
  ```rust
  effects: vec![EventEffect::TriggerVictory { winner: PlayableSide::Allies }],
  ```
* **Coverage Gap**:
  1. **Step 1 reconciliation:** No test lets a pending decision expire with `TransferHexes` (port/airfield) or `SpawnUnit`; omitting §2.3.4 reconciliation in Phase A Step 1 passes green.
  2. **Minor-nation capitulation pruning (and missing mission fixture):** Only `NationId::Major` powers capitulate across all tests, so gating `prune_capitulated_production_orders` on `NationId::Major` passes green. Also, `capitulation_reconciles_facilities_and_prunes_production_queues` cites mission clearing in its doc comment yet seeds zero directives or convoy missions.
  3. **`owner.is_none()` skip (§2.3.4 Item 1):** Every reconciled `HexCaptured` facility has `owner == Some(_)`; returning an error on `owner.is_none()` passes green.
  4. **Turn-1 `TriggerVictory` ordering (§2.3.1 Step 2):** Only `TriggerVictory` fires; a `HexCaptured` facility emitted before `TriggerVictory` reconciling post-victory while `evaluate_capitulations` is skipped is untested.
  5. **Step 1 victory skipping Steps 2 and 4:** Neither fixture seeds a queued production item or active convoy route, so omitting the `victor.is_none()` guard before Step 2 or Step 4 passes green.
* **Recommended Tests**:
  1. Add focused tests for Step 1 expired-decision reconciliation/supply refresh, minor-nation capitulation pruning (preserving the controller's own orders), `owner.is_none()` facility skip without error, Turn-1 event transferring an airfield before `TriggerVictory` with a 0-morale power left uncapitulated, and Step 1 timeout victory leaving a queued production item and active convoy route untouched (plus seed directives/convoy missions where mission clearing is claimed).

### [🟡 Major] TEST-010: Missing Step 4a Convoy Forwarding, Step 5 Same-Side Interdiction Control, and `DeclareWar`/`MinorAligned` Supply-Refresh Coverage
* **Location**: `crates/turn_engine/tests/rollover_victory_and_poison.rs:382-495` (`round_end_convoys_resolve_operations_before_economic_routes`, `side_half_interdiction_expires_before_supply_and_power_missions_expire_on_entry`) and `crates/turn_engine/tests/reconciliation_and_events.rs:84-184`
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  let _ = engine
      .end_turn()
      .expect("round rollover executes convoy operations before convoy routes");
  ```
  ```rust
  // USA -> Germany starts Axis's side half: Step 5 expires Axis's prior interdiction on UK hex
  let transition = engine.end_turn().expect("USA -> Germany");
  ```
* **Coverage Gap**:
  1. **Step 4a forwarding untested:** The convoy rollover test has no escort (zero combat reports) and discards `EndTurnResult`, so dropping `outcome.events` / `outcome.combat_reports` from `resolve_convoy_operations` passes green.
  2. **Step 5 negative control missing:** Only `active_side != completed_side` (`USA -> Germany`) is tested. No test asserts `air_interdiction > 0` on a German hex survives a same-side `UK -> USA` transition, so expiring unconditionally on every `end_turn` passes green.
  3. **`CampaignAction` `WarEntered` / `MinorAligned` supply refresh untested:** No test invokes `CampaignAction::DeclareWar` or crosses `InfluenceMinor`'s join threshold, so dropping those variants from §2.3.4 Item 3's trigger in `apply_action` passes green.
* **Recommended Tests**:
  1. Add an Allied escort Task Force to the convoy rollover test and assert `end_turn_result.combat_reports` and `turn_event_log` contain the forwarded convoy engagement report/events.
  2. Add a same-side `UK -> USA` negative control asserting `air_interdiction` on a German hex stays non-zero until rollover back to `Allies`.
  3. Add a test applying `CampaignAction::DeclareWar` (or threshold-crossing `InfluenceMinor`) where diplomacy alters supply propagation, asserting `hex.supply_level` refreshes in the same `apply_action` closure.

### [🟡 Major] TEST-011: Headline-Event Log Prioritization Only Verified on `end_turn` Phase A and Does Not Assert Stable Intra-Group Ordering
* **Location**: `crates/turn_engine/tests/reconciliation_and_events.rs:800-833` (`large_capitulation_preserves_headline_events_ahead_of_bulk_hex_captures`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  let has_capitulated_headline = end_turn_result.turn_event_log.entries.iter().take(4)
      .any(|entry| matches!(entry.event, FilteredDomainEvent::NationCapitulated { .. }));
  let has_victory_headline = end_turn_result.turn_event_log.entries.iter().take(4)
      .any(|entry| matches!(entry.event, FilteredDomainEvent::VictoryTriggered { .. }));
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.5 mandates stable partitioning at every closure exit (`TurnEngine::new`, `apply_action`, `end_turn` Phase A, and `end_turn` Phase B). Omitting partitioning in `TurnEngine::new`, `apply_action`, and Phase B passes green.
  2. Checking `.take(4).any(...)` independently does not verify relative order (`NationCapitulated` before `VictoryTriggered`) or that every headline precedes the first `HexCaptured`, so an unstable or reversed partition passes green.
* **Recommended Tests**:
  1. Assert exact index ordering (`capitulated_idx < victory_idx < first_hex_captured_idx`) in `large_capitulation_preserves_headline_events_ahead_of_bulk_hex_captures`.
  2. Assert headline-ahead-of-`HexCaptured` stable ordering on `TurnEngine::new`, `apply_action` (`RespondDecision` emitting `TransferHexes` before `FacilityReconciled`/`WarEntered`), and `end_turn` Phase B (Round-2 event emitting `TransferHexes` before `WarEntered`).

### [🟡 Major] TEST-012: Weak `INV-5` `render_slice` Revision Passthrough Check and Missing `action_seq == u64::MAX - 1` Boundary
* **Location**: `crates/turn_engine/tests/init_and_conformance.rs:182-206` (`observer_views_gate_pre_victory_and_unlock_after_victory`) and `crates/turn_engine/tests/init_and_conformance.rs:272-296` (`action_seq_at_u64_max_rejects_atomically_without_poisoning`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  let initial_slice = pre_victory_engine
      .render_slice(&slug("allies"), viewport)
      .expect("render_slice must forward through FowSession");
  assert!(!initial_slice.chunks().is_empty());
  ```
  ```rust
  let overflow_world = with_checkpoint_override(&sandbox_world(108), |dynamic| {
      dynamic.turn_meta.action_seq = u64::MAX;
  });
  ```
* **Coverage Gap**:
  1. Despite citing `INV-5`, `observer_views_gate_pre_victory_and_unlock_after_victory` checks only `!initial_slice.chunks().is_empty()` once, without mutating state, comparing `state_revision` / dirty-chunk stamps, or confirming sub-viewport bounding.
  2. `action_seq_at_u64_max_rejects_atomically_without_poisoning` tests `u64::MAX` (reject) and `0` (accept), omitting `u64::MAX - 1` (must accept and advance to `u64::MAX`). An off-by-one guard like `action_seq.checked_add(2).is_none()` or `action_seq >= u64::MAX - 1` passes green.
* **Recommended Tests**:
  1. Mutate state with a live unit move and verify `render_slice` on a sub-viewport increments `state_revision`, bumps the dirty chunk's revision stamp, and excludes out-of-viewport chunks.
  2. Test `action_seq` boundaries explicitly:

  | Input `action_seq` | Expected Result |
  | :--- | :--- |
  | `u64::MAX - 1` | Action succeeds; `world().turn_meta().action_seq == u64::MAX` |
  | `u64::MAX` (next action) | Fails `FowErrorCode::IntegerOverflow`; unchanged `state_hash()`; `!is_poisoned()` |

### [🟡 Major] TEST-013: Untested Defensive Capitulated-`completed_power` Guard in `end_turn` Steps 1–2 and Missing Phase B Step 8 Victory Economy-Skip Assertion
* **Location**: `crates/turn_engine/tests/rollover_victory_and_poison.rs:176-235` (`phase_b_step_8_victory_keeps_turn_t_snapshot_and_updates_engine_state`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(engine.victor(), Some(PlayableSide::Axis));
  assert_eq!(engine.active_fow_view().expect("active_fow_view").victor, Some(PlayableSide::Axis));
  assert_eq!(engine.state_hash(), engine.world().expect("world").compute_hash());
  ```
* **Coverage Gap**:
  1. The test never asserts `stockpiles["uk"].available_ic == 0`, so omitting the `victor.is_none()` guard before Phase B Step 10 (`start_power_economy_turn`) passes green.
  2. `design.md` §2.3.3 Phase A Steps 1–2 mandate a defensive `!completed_power.capitulated` guard for checkpoint/fixture worlds wrapped with `from_world_unmodified` to skip `resolve_expired_pending_decisions` and `advance_power_production_queue`. No test calls `end_turn()` when `completed_power` is already capitulated.
* **Recommended Tests**:
  1. Assert `engine.world().expect("world").economy().stockpiles["uk"].available_ic == 0` in `phase_b_step_8_victory_keeps_turn_t_snapshot_and_updates_engine_state`.
  2. Add a checkpoint test via `from_world_unmodified` with `uk` already capitulated (`usa` surviving, `victor == None`, with a pending UK decision and UK queue item), asserting `end_turn()` succeeds cleanly (`!is_poisoned()`) and advances to `usa`.

### [🟡 Major] TEST-014: Amphibious Assault Fixtures Rely on Unpinned Turn-2 Storm Weather Rolls Across `sandbox_weather`
* **Location**: `crates/turn_engine/tests/ground_parity_and_support.rs:483-615` (`amphibious_assault_resolves_single_support_pass_and_clears_support`) and `crates/turn_engine/tests/reconciliation_and_events.rs:206-254` (`amphibious_assault_capture_reconciles_captured_port_ship`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
    let mut world = sandbox_world(206);
    ...
    let _ = engine.end_turn().expect("Turn 1 Germany -> Turn 2 UK");

    let _ = engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::SetAirDirective {
                air_wing_id: slug("uk_amphib_cas"),
                directive: sim_core::AirDirectiveKind::CloseAirSupport,
                target_hex: HexCoord::new(7, 5),
                radius_hexes: 1,
            },
        })
        .expect("set Turn 2 UK CAS directive");
  ```
* **What's Wrong**:
  1. Both tests roll `sandbox_world(...)` (`sandbox_weather()` Autumn weights `[4_000, 4_000, 1_000, 1_000]`) into Turn 2 (`1939-09-15`, `Season::Autumn`) before issuing `SetAirDirective` and `AmphibiousAssault`.
  2. Both `SnowBlizzard` and `RoughSeasStorm` satisfy `is_storm(...) == true` (`crates/naval_and_air_ops/src/weather.rs:10-15`), causing `rules::air::check_directive` and `rules::amphibious::check_landing` (`require_no_storm`) to reject those actions with `ValidationErrorCode::RuleViolation`. Neither seed (`206`: 36% storm odds across 2 zones; `303`: 20% on `continental`) has been run past Red's `unimplemented!()`.
* **How to Fix**:
  1. Pin Autumn weather transitions to `[10_000, 0, 0, 0]` (`Clear` 100%) on both amphibious scenario bundles, or construct the Turn-1 world with `uk_marines` / `uk_port_raiders` already embarked (`has_acted = false`) via `with_checkpoint_override` so both tests execute on guaranteed-`Clear` Turn 1.

### [🟡 Major] TEST-015: Duplicated Multi-Domain Replay Steps, Bundle Setup, and Step-Driver Loop Across Sibling Test Files
* **Location**: `crates/turn_engine/tests/replay_and_soak.rs:28-85,96-109,406-413` (`multi_domain_replay_steps`, `replay_steps_and_from_static_scenario_reproduce_exact_multi_domain_hashes`, `multi_domain_soak_with_tactical_executor_preserves_cinv6_and_replay_parity`) and `crates/turn_engine/tests/wasm_parity.rs:81-90,94-148,248-262` (`multi_domain_bundle`, `multi_domain_steps`, `wasm_land_only_turn_engine_matches_ground_slice_engine_and_pinned_digest`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`, `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  // replay_and_soak.rs:28-36 (duplicated verbatim in wasm_parity.rs:94-102)
  fn multi_domain_replay_steps() -> Vec<ReplayStep> {
      vec![
          // Turn 1 UK: Stage 2 economy + campaign + reassign, then live ground + naval.
          ReplayStep::BeginStage2,
          ReplayStep::Action(TurnAction::Economy {
              action: EconomyAction::InvestResearch {
  ```
* **What's Wrong**:
  1. Three blocks are copied across `replay_and_soak.rs` and `wasm_parity.rs`: the 54-line `multi_domain_replay_steps` / `multi_domain_steps` `Vec<ReplayStep>` fixture, the `multi_domain_bundle` setup (`usa.initial_belligerent = true` plus `add_atlantic_convoy_route`), and the 14-line manual `for step in &steps { match step { ... } }` loop.
  2. This breaches `AGENTS.md` § Layout ("Code used by more than one module lives in a shared module. Never copy a helper. Do not repeat a block of logic. Factor it into one function.") and risks silent divergence between replay and `wasm32` parity coverage.
* **How to Fix**:
  1. Move `multi_domain_bundle()`, `multi_domain_replay_steps()`, and a small generic `apply_replay_steps_manually<E: SimulationEngine>(engine: &mut E, steps: &[ReplayStep])` helper into `crates/turn_engine/tests/common/mod.rs` and call them from both files.

### [🟡 Major] TEST-016: Multi-Job Test File Combining Rollover, Victory, Cadence, and Session-Poisoning Write-Fence Suites
* **Location**: `crates/turn_engine/tests/rollover_victory_and_poison.rs:1-805` (`assert_poisoned_engine_fails_closed`, `PoisonFaultTrigger`, `build_pending_decision_overflow_world`, `build_production_queue_overflow_world`, `build_step_3_post_write_capitulation_fault_world`, and 9 `#[test]` functions)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  //! Round-rollover Phase A/B closure splitting, `TriggerVictory` short-circuiting across Turn-1
  //! init, Step 1 expired decisions, and `Stage2Strategic`, round-end convoy phase ordering,
  //! side-half interdiction and power-start mission expiry, once-per-round campaign event cadence,
  //! `max_rounds` VP tiebreak (including `u32::MAX`), and fail-closed `SessionPoisoned` write-fence
  //! enforcement (`G-2`, `G-7`, `INV-2`, `INV-3`, `INV-7`).
  ```
* **What's Wrong**:
  1. At 805 lines, this file bundles four distinct responsibilities: Phase A/B rollover splitting and transient-reveal clearing, `TriggerVictory` short-circuiting and `max_rounds` VP tiebreak, convoy/interdiction/event-cadence ordering, and a ~240-line `SessionPoisoned` write-fence suite (`assert_poisoned_engine_fails_closed` plus fault enum, three builders, and fault table).
  2. This breaches `AGENTS.md` § Layout ("One job per file. When a file starts doing a second job, split it.").
* **How to Fix**:
  1. Split `rollover_victory_and_poison.rs` into cohesive integration test files — at minimum extracting `tests/session_poisoning.rs` for the `SessionPoisoned` write-fence suite (and optionally separating `tests/round_cadence_and_convoys.rs` from `tests/rollover_and_victory.rs`).

### [🟡 Major] TEST-017: Unrolled Multi-Behavior Test Methods Across Four Integration Test Files
* **Location**:
  * `crates/turn_engine/tests/reconciliation_and_events.rs:503-623` (`spawn_unit_refreshes_adjacent_supply_in_turn_one_phase_b_and_respond_decision`)
  * `crates/turn_engine/tests/reconciliation_and_events.rs:628-682` (`capitulated_opening_power_is_skipped_in_turn_one_and_round_rollover`)
  * `crates/turn_engine/tests/init_and_conformance.rs:112-135` (`turn_engine_handles_zero_max_rounds_and_first_allied_power_capitulated`)
  * `crates/turn_engine/tests/ground_parity_and_support.rs:294-348` (`invalid_attack_hex_rejects_without_running_support_or_poisoning_session`)
  * `crates/turn_engine/tests/rollover_victory_and_poison.rs:281-342` (`step_1_expired_decision_victory_short_circuits_mid_round_and_end_of_round`)
  * `crates/turn_engine/tests/rollover_victory_and_poison.rs:597-632` (`max_rounds_vp_tiebreak_triggers_without_advancing_turn_including_u32_max`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`, `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
  // reconciliation_and_events.rs:503-504 (121-line test unrolling Cases 1, 2, and 3)
  #[test]
  fn spawn_unit_refreshes_adjacent_supply_in_turn_one_phase_b_and_respond_decision() {
      let build_frontier_bundle = |event_id: &str, event_def: DeclarativeEventDef| {
  ```
* **What's Wrong**:
  1. Six test functions violate `AGENTS.md` § Tests ("One behavior per test. Split a test that checks several.") by sequentially executing unrelated or duplicated sub-scenarios inside one test.
  2. In particular, `spawn_unit_refreshes_adjacent_supply_in_turn_one_phase_b_and_respond_decision` spans 121 lines across three separate entry points, and `turn_engine_handles_zero_max_rounds_and_first_allied_power_capitulated` bundles `max_rounds == 0` rejection with accepting `usa` when `uk` is already capitulated.
* **How to Fix**:
  1. Split each unrelated behavior into its own focused `#[test]` function (e.g., separate `max_rounds == 0` rejection from capitulated-first-Allies initialization), and parameterize symmetric case pairs with small tables/loops or focused helpers so each test fits comfortably on one screen and fails independently.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-018 | `crates/turn_engine/tests/common/mod.rs:1079-1196,1306-1331,1380-1450` | `spawn_port_ship` and `add_fixed_attachment` are unused (hidden by `#![allow(dead_code)]`); `add_axis_italy`, `add_axis_minor_hungary`, `add_usa_minor_philippines`, and `build_conformance_fixture` are used by only one test file each (`AGENTS.md` § Tests). | Remove dead `spawn_port_ship` and `add_fixed_attachment` (unless exercised by a new test such as coastal-battery/AA `AttackHex`), and consider moving single-file helpers into their sole caller to trim the 1,450-line module. |
| TEST-019 | `crates/turn_engine/tests/ground_parity_and_support.rs:485-615`, `crates/turn_engine/tests/reconciliation_and_events.rs:686-785` | Two cohesive single-purpose functions (`amphibious_assault_resolves_single_support_pass_and_clears_support` at ~130 lines and `build_large_capitulation_world` at ~100 lines) exceed one screen (`AGENTS.md` § Layout). | Extract amphibious-assault entity setup into a small local helper and factor repeated capital/minor hex-override entries in `build_large_capitulation_world` into a loop/helper. |
| TEST-020 | `crates/turn_engine/tests/reconciliation_and_events.rs:504` | Parameter name `event_def` abbreviates `definition` (`AGENTS.md` § Names). | Rename `event_def` to `event_definition`. |
