---
sdd_report_id: TAR-campaign_and_events
sdd_subsystem_id: campaign_and_events
review_dispatch: "rolling; peak 4/4; eligible 4; none"
test_audit_verdict: CHANGES_REQUESTED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/campaign_and_events/src/unit_tests/calendar.rs", "crates/campaign_and_events/src/unit_tests/command_node_resolution.rs", "crates/campaign_and_events/src/unit_tests/mod.rs", "crates/campaign_and_events/src/unit_tests/static_effects.rs", "crates/campaign_and_events/tests/campaign_actions_influence_and_decisions.rs", "crates/campaign_and_events/tests/campaign_actions_validation_and_war.rs", "crates/campaign_and_events/tests/capitulation_engine.rs", "crates/campaign_and_events/tests/common/mod.rs", "crates/campaign_and_events/tests/common/sandbox_fixture.rs", "crates/campaign_and_events/tests/errors_fow_and_conditions.rs", "crates/campaign_and_events/tests/events_and_decisions_engine.rs", "crates/campaign_and_events/tests/victory_engine.rs", "crates/campaign_and_events/tests/wasm_parity.rs"]
---

# Test Audit Report — `campaign_and_events` (Iteration 1)

## Audit Summary

* **Verdict**: `CHANGES_REQUESTED` (`8` 🔴 Blocker, `17` 🟡 Major, `7` 🟢 Nit)
* **Review Dispatch**: `rolling; peak 4/4; eligible 4; none`
* **Design Contract**: `docs/openspec/specs/campaign_and_events/design.md` (`Eval Scope: None`)
* **Repository Rules**: `AGENTS.md` (plus `DefaultRules` for `sdd_egm_code_auditor_test_maintainability`)
* **Zero-Test Guardrail**: Passed (`13` unit/integration test files present; zero `eval`-tier deliverables declared)
* **Dispatched Auditors (all completed, `compacted: false`)**:
  * `sdd_egm_code_auditor_test_rigor`
  * `sdd_egm_code_auditor_test_maintainability` (findings strictly capped at 🟡 Major / 🟢 Nit)
  * `sdd_egm_code_auditor_test_fidelity`
  * `sdd_egm_code_auditor_practical_verification`
* **Pruned Auditors**:
  * `sdd_egm_code_auditor_eval_rigor`: 🟢 FAST_PASS: No eval files to audit

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🔴 Blocker | `test_rigor`, `test_fidelity` | `tests/events_and_decisions_engine.rs:173-200,278-281` | `SetBelligerent` masked into a no-op and never asserted |
| TEST-002 | 🔴 Blocker | `test_rigor` | `tests/errors_fow_and_conditions.rs:285-303,473-494,554-563,762-780` | `evaluate_condition` misses off-diagonal `Any`/`All`, strict `>=`, and recursion depth |
| TEST-003 | 🔴 Blocker | `test_rigor` | `tests/campaign_actions_influence_and_decisions.rs:39-43` | `RespondDecision` misses untriggered prompts and multi-option selection |
| TEST-004 | 🔴 Blocker | `test_rigor` | `tests/capitulation_engine.rs:38-42` | `evaluate_capitulations` misses low-morale intact capitals and `< threshold` cases |
| TEST-005 | 🔴 Blocker | `test_rigor` | `tests/victory_engine.rs:51-55,126-188` | `evaluate_victory` misses partial side capitulation and `turn > max_rounds` |
| TEST-006 | 🔴 Blocker | `test_rigor`, `test_fidelity` | `tests/campaign_actions_validation_and_war.rs:249-290,412-415` | `DeclareWar` misses `(true, false)`, controller priority, and minor guards |
| TEST-007 | 🔴 Blocker | `test_rigor` | `tests/campaign_actions_influence_and_decisions.rs:201-253` | `InfluenceMinor` never tests Axis `-10_000` threshold alignment |
| TEST-008 | 🔴 Blocker | `test_rigor` | `tests/events_and_decisions_engine.rs:348-352` | Recurring `one_shot: false` events never verified to re-fire |
| TEST-009 | 🟡 Major | `test_rigor`, `test_fidelity` | `tests/campaign_actions_validation_and_war.rs:174,191-195,208-216` | Precedence test zero-IC `RuleViolation` never activates `InsufficientResources` |
| TEST-010 | 🟡 Major | `practical_verification` | `tests/wasm_parity.rs:306-323` | `wasm_parity.rs` never compares native vs `wasm32` hashes across targets |
| TEST-011 | 🟡 Major | `test_fidelity` | `tests/errors_fow_and_conditions.rs:452-462` | Unexecuted fixture passes `Some(bps: 0)` instead of `None` |
| TEST-012 | 🟡 Major | `test_rigor` | `tests/events_and_decisions_engine.rs:766-872` | `TransferHexes` omits friendly transfers, duplicates, HQ priority, destroyed unit |
| TEST-013 | 🟡 Major | `test_rigor` | `src/unit_tests/command_node_resolution.rs:165-169` | `SpawnUnit` misses minor default node, air wings, foreign HQ |
| TEST-014 | 🟡 Major | `test_rigor` | `tests/events_and_decisions_engine.rs:891-893` | Missing pass-wide event headroom/calendar atomicity and timeout victory halt |
| TEST-015 | 🟡 Major | `test_rigor` | `tests/events_and_decisions_engine.rs:212-216` | Missing effect no-ops, non-clamping mobilization, zero-material strip, controller check |
| TEST-016 | 🟡 Major | `test_rigor` | `tests/capitulation_engine.rs:258-262` | Capitulation masks conqueror priority; omits neutral and HQ evacuation checks |
| TEST-017 | 🟡 Major | `test_rigor` | `src/unit_tests/calendar.rs:61-65` | Calendar omits years `<= 0`, `i32::MIN`, large `elapsed_days`, invalid dates |
| TEST-018 | 🟡 Major | `test_maintainability` | `tests/errors_fow_and_conditions.rs:1-781` | Multi-job file bundles error mapping, `FowSession`, and conditions |
| TEST-019 | 🟡 Major | `test_maintainability` | `tests/campaign_actions_influence_and_decisions.rs:1-636` | Multi-job file bundles `InfluenceMinor` and `RespondDecision` tests |
| TEST-020 | 🟡 Major | `test_maintainability` | `tests/campaign_actions_influence_and_decisions.rs:31-53` | Inline `DecisionSpec` boilerplate repeated across five test files |
| TEST-021 | 🟡 Major | `test_maintainability` | `tests/common/sandbox_fixture.rs:967-1207` | Duplicated nation helpers and oversized builders in `sandbox_fixture.rs` |
| TEST-022 | 🟡 Major | `test_maintainability` | `tests/events_and_decisions_engine.rs` | Three sprawling multi-behavior mega-methods in `events_and_decisions_engine.rs` |
| TEST-023 | 🟡 Major | `test_maintainability` | `tests/capitulation_engine.rs` | Sprawling cascade mega-method and duplicated hex-transfer loop |
| TEST-024 | 🟡 Major | `test_maintainability` | `tests/errors_fow_and_conditions.rs` | Sprawling multi-behavior `annotate_campaign_events` lifecycle test |
| TEST-025 | 🟡 Major | `test_maintainability` | `tests/campaign_actions_influence_and_decisions.rs` | Multi-behavior `RespondDecision` masking and happy-path test |
| TEST-026 | 🟢 Nit | `test_rigor`, `test_fidelity`, `test_maintainability` | `tests/errors_fow_and_conditions.rs:187-238` | `PHASE_*` constants unasserted; empty `complete_turn` victory; dead binding |
| TEST-027 | 🟢 Nit | `test_fidelity` | `tests/events_and_decisions_engine.rs:447-465` | Hardcoded undocumented allocator IDs `"dyn_u_1"` and `"dyn_u_2"` |
| TEST-028 | 🟢 Nit | `practical_verification` | `BuildPlan` (`Step 4c`) | Step 4c leaves `wasm32` `--lib` clippy check implicit |
| TEST-029 | 🟢 Nit | `test_maintainability` | `tests/common/mod.rs` | Unused `power_roles` re-export, single-file helpers, `params` abbreviation |
| TEST-030 | 🟢 Nit | `test_maintainability` | `tests/campaign_actions_validation_and_war.rs` | Borderline two-job file and four unrolled guard checks |
| TEST-031 | 🟢 Nit | `test_maintainability` | `src/unit_tests/{mod.rs,command_node_resolution.rs,static_effects.rs}` | Long fixture and long table-driven unit test functions |
| TEST-032 | 🟢 Nit | `test_maintainability` | `tests/wasm_parity.rs` | Long `build_expected_campaign_world` analytical oracle helper |

---

## Blocker Findings

### [🔴 Blocker] TEST-001: `EventEffect::SetBelligerent` Is Masked Into a No-Op and Never Verified
* **Location**: `crates/campaign_and_events/tests/events_and_decisions_engine.rs:173-200,278-281` (`evaluate_campaign_events_applies_core_effects_clamps_saturates_and_enforces_one_shot`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`, `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
    add_axis_italy(&mut bundle, false);
    add_italy_minor_albania(&mut bundle, false);
    ...
    let mut world = world_with_uk_active(bundle, 402);
    world
        .capitulate_nation(&major_nation("italy"))
        .expect("capitulate Italy so ev_03 skips prompt registration");
  ```
* **What's Wrong**:
  1. `ev_01_diplomacy_and_gauges` is the sole execution of `EventEffect::SetBelligerent` across all 13 test files (targeting `albania` under `italy`), yet line 279 capitulates `italy` *before* `evaluate_campaign_events` runs so `ev_03_capitulated_target_prompt` skips prompt registration.
  2. Per `design.md` §2.3.3 #1, `SetBelligerent` on an aligned minor whose `controlling_major_power` is capitulated must be a graceful no-op. Lines 292–354 also assert nothing about `albania.belligerent`, `italy.belligerent`, or `first_report.events`. Replacing `EventEffect::SetBelligerent` with an empty `{}` stub passes the entire suite green.
* **How to Fix**:
  1. Decouple the fixtures: e.g., add `add_allied_france(&mut bundle)` and capitulate `france` for `ev_03_capitulated_target_prompt` while leaving `italy` active.
  2. Add dedicated `SetBelligerent` tests covering: (a) a non-belligerent `MajorPower` with 2+ aligned active minors flipping all to `belligerent = true` and emitting `DomainEvent::WarEntered` in ascending `MinorNationId` order; (b) a non-belligerent aligned minor whose active controller is `!belligerent` flipping the controller first and propagating `WarEntered` to controller and active siblings; and (c) explicit graceful no-ops (zero mutation, zero `WarEntered`, `Ok`) for unspawned, capitulated, already-belligerent, unaligned-minor, and capitulated-controller targets.

### [🔴 Blocker] TEST-002: `evaluate_condition` Misses Off-Diagonal `Any`/`All` Cases, Strict `>=` Boundaries, `AlignmentAtLeast`, and `All`/`Any` Depth Recursion
* **Location**: `crates/campaign_and_events/tests/errors_fow_and_conditions.rs:285-303,473-494,554-563,762-780` (`evaluate_condition_evaluates_all_ten_variants_across_true_and_false_states`, depth test; also `tests/wasm_parity.rs:48`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        (
            "Any disjunction true when second child holds",
            ConditionExpr::Any {
                conditions: vec![
                    ConditionExpr::TurnAtLeast { turn: 10 },
  ```
* **Coverage Gap**:
  1. `Any`: Only `Any([false, true]) -> true` is tested for valid inputs; hardcoding `ConditionExpr::Any { .. } => Ok(true)` passes 100% green.
  2. `All`: Only `All([true, true]) -> true` and `All([false, true]) -> false` exist; evaluating only `conditions[0]` passes 100% green.
  3. `TurnAtLeast` and `DateAtLeast`: Every `true` evaluation checks exact equality (`1 == 1`, `2 == 2`, `1939-09-15 == 1939-09-15`, including `wasm_parity.rs:48`), never `current > target`; swapping `>=` for `==` passes green.
  4. `AlignmentAtLeast`: Unaligned `norway` (`Allies 2_500`) is never tested at `Allies 2_499` (`>`, so `==` passes) or `Axis 1` / `Axis 2_500` (dropping `a.side == *side` passes).
  5. `MAX_CONDITION_DEPTH`: Lines 762–780 wrap solely with `Not`; omitting `depth + 1` in `All`/`Any` recursion passes green.
* **Recommended Tests**:
  1. Add the table cases below plus depth-8 (accepted) vs depth-9 (rejected) trees constructed via `All` and `Any` nodes:

     | Input | Expected Result |
     | :--- | :--- |
     | `Any([false, false])` | `Ok(false)` |
     | `Any([true, false])` | `Ok(true)` |
     | `All([true, false])` | `Ok(false)` |
     | `TurnAtLeast { turn: 1 }` on Turn 2 | `Ok(true)` |
     | `DateAtLeast { 1939, 9, 14 }` on Turn 2 | `Ok(true)` |
     | `AlignmentAtLeast { norway, Allies, 2_499 }` (at Allies 2_500) | `Ok(true)` |
     | `AlignmentAtLeast { norway, Axis, 1 }` (at Allies 2_500) | `Ok(false)` |

### [🔴 Blocker] TEST-003: `RespondDecision` Never Tests Un-Triggered Own/Same-Side Prompts or Non-Default Option Selection
* **Location**: `crates/campaign_and_events/tests/campaign_actions_influence_and_decisions.rs:39-43` (`make_decision_event` and `RespondDecision` / `resolve_expired_pending_decisions` tests)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
            default_option_id: slug(option_slug),
            options: BTreeMap::from([(
                slug(option_slug),
                DecisionOptionDef {
                    label_key: format!("label_{option_slug}"),
  ```
* **Coverage Gap**:
  1. Every test targeting `uk` (active power) or `usa` (same-side ally) pre-populates `set_pending_decision` before calling `RespondDecision`. Checking `prompt.target_major_power == active_power` instead of `pending_decisions`—allowing execution of un-triggered or replayed decisions—passes 100% green.
  2. Every `DecisionSpec` in the test suite has exactly one option equal to `default_option_id`. Ignoring `action.option_id` in `RespondDecision`, or picking `options.values().next()` instead of `default_option_id` in `resolve_expired_pending_decisions`, passes 100% green.
* **Recommended Tests**:
  1. Use multi-option `DecisionSpec` fixtures (`opt_alpha`, `opt_beta` with `default_option_id = opt_beta` and distinct observable effects) and assert: (a) `RespondDecision` selecting non-default `opt_alpha` applies `opt_alpha` and not `opt_beta`; (b) `resolve_expired_pending_decisions` applies `opt_beta`, not lexicographically-first `opt_alpha`.
  2. Test `RespondDecision` on an un-triggered and an already-answered `uk` event (fails with `RuleViolation` / `PreconditionFailed`, zero mutation) and an un-triggered same-side `usa` event (fails with `RuleViolation`, not `NotOwnedByActivePower`, with bit-identical `CampaignError` to an absent or opposing-side prompt).

### [🔴 Blocker] TEST-004: `evaluate_capitulations` Misses Belligerent Low Morale With Intact Capital and `< threshold` Occupied Capital
* **Location**: `crates/campaign_and_events/tests/capitulation_engine.rs:38-42` (`evaluate_capitulations_enforces_match_ended_and_eligibility_thresholds`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    world
        .set_nation_morale_bps(&minor_nation("belgium"), 2_001)
        .expect("set Belgium morale 1 bps above capitulation_threshold_bps (2_000)");

    let noop_report = evaluate_capitulations(&mut world).expect("no eligible capitulations");
  ```
* **Coverage Gap**:
  1. No belligerent nation ever has `0 < morale_bps <= capitulation_threshold_bps` with an intact (or same-side/neutral/capitulated-occupied) capital, so sabotaging Rule (b) from `morale_bps == 0` to `morale_bps <= capitulation_threshold_bps` passes 100% green.
  2. Every Rule (a) capitulation sets morale to exact `2_000 == capitulation_threshold_bps` rather than strictly below it, so replacing `<=` with `==` or omitting the non-capitulated opposing-`PlayableSide` occupier check passes green.
* **Recommended Tests**:
  1. Add control and boundary cases:

     | Input | Expected Result |
     | :--- | :--- |
     | Belligerent `germany` or `uk`, own capital intact, `morale_bps = 1` and `== threshold` | Does NOT capitulate |
     | Nation with `morale_bps <= threshold`, capital held by same-side ally, neutral minor, or capitulated enemy | Does NOT capitulate |
     | Nation with opposing-side-occupied capital, `morale_bps = 1_500` (`0 < morale < 2_000`) | Capitulates |

### [🔴 Blocker] TEST-005: `evaluate_victory` Never Tests Partial Side Capitulation (`any` vs `all`) or `turn > max_rounds`
* **Location**: `crates/campaign_and_events/tests/victory_engine.rs:51-55,126-188` (`evaluate_victory_declares_winner_on_total_side_capitulation_and_double_extinction`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        (
            "all Allies major powers capitulated awards Axis",
            &["uk", "usa"][..],
            PlayableSide::Axis,
            5,
  ```
* **Coverage Gap**:
  1. `victory_engine.rs` never runs `evaluate_victory` when only one major power on a multi-major side has capitulated (`uk` out while `usa` remains active), so replacing `active_allies == 0` with `any_allies_major_capitulated` passes 100% green.
  2. All `max_rounds` positive tests run at exact `turn == max_rounds` (`2 == 2`), never `turn > max_rounds`, so replacing `turn >= max_rounds` with `turn == max_rounds` passes 100% green.
* **Recommended Tests**:
  1. Capitulate `uk` while `usa` stays active (and separately `germany` while `italy` stays active) and assert `winner == None`, empty `events`, and zero `WorldState` mutation.
  2. Test Rule 2 at `turn = max_rounds + 1` (`3 > 2`) with `is_end_of_round = true`.

### [🔴 Blocker] TEST-006: `DeclareWar` Omits `(true, false)` Belligerency, `opposing_controller` Priority, and Unmasked Minor Rejection Guards
* **Location**: `crates/campaign_and_events/tests/campaign_actions_validation_and_war.rs:249-290,412-415` (`declare_war_rejections_preserve_validator_executor_parity_and_world_hash`, `declare_war_on_neutral_minor_selects_belligerent_controller_mobilizes_and_emits_exact_events`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`, `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
    let mut bundle = campaign_sandbox_bundle();
    add_axis_italy(&mut bundle, true);
    add_italy_minor_albania(&mut bundle, true);
    let mut world = world_with_uk_active(bundle, 203);
    world
        .capitulate_nation(&major_nation("italy"))
        .expect("capitulate Italy while Albania remains uncapitulated for guard test");
  ```
* **What's Wrong**:
  1. **Missing `(active=true, target=false)` off-diagonal**: Belligerent `uk` declaring war on non-belligerent opposing `italy` or `albania` is untested; replacing `!(active.belligerent && target.belligerent)` with `!active.belligerent` passes green.
  2. **Masked `opposing_controller` priority and untested non-belligerent flip**: Because `"germany" < "italy"`, ignoring `p.belligerent` still picks `"germany"` in line 412–415. Flipping a *non-belligerent* chosen `opposing_controller` (and propagating `WarEntered` to its aligned minors before neutral `MinorAligned` -> `WarEntered`) is also untested.
  3. **Masked/missing minor rejection guards**: Lines 251–252 initialize `italy` and `albania` with `initial_belligerent = true` while `uk` is also belligerent, so both capitulated-target cases simultaneously fail mutual belligerency with the exact same error codes (`RuleViolation` / `PreconditionFailed`). Capitulated minor targets (with active controller or neutral `norway`) and already-belligerent opposing aligned minors (`uk` -> `hungary`) are untested.
* **How to Fix**:
  1. Initialize `add_axis_italy(&mut bundle, false)` and `add_italy_minor_albania(&mut bundle, false)` in `declare_war_rejections_preserve_validator_executor_parity_and_world_hash` so `!target.capitulated` and `!target_controller.capitulated` are the sole failing guards; add capitulated minor and already-belligerent aligned-minor (`uk` -> `hungary`) rejection cases.
  2. Add a test where belligerent `uk` declares war on non-belligerent `italy` (and `albania`), asserting no duplicate `uk` `WarEntered` while `italy` and its aligned minors flip.
  3. Add neutral `DeclareWar` tests where belligerent `italy` beats non-belligerent `germany` (`"germany" < "italy"`), and where all opposing majors are non-belligerent (verifying chosen controller and aligned minors flip before neutral `MinorAligned` -> `WarEntered`).

### [🔴 Blocker] TEST-007: `InfluenceMinor` Never Tests Axis (`-10_000`) Threshold Alignment
* **Location**: `crates/campaign_and_events/tests/campaign_actions_influence_and_decisions.rs:201-253` (`influence_minor_reaching_threshold_aligns_belligerent_minor_and_consumes_excess_ic`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    let outcome = assert_campaign_action_accepted_and_execute(
        &mut uk_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(MAX_JS_SAFE_INT),
  ```
* **Coverage Gap**:
  1. Both threshold-join tests run as Allies (`uk`, `usa`, `+10_000`), while Axis (`germany`) only shifts to `None` and `Axis 500`. Checking `updated_signed == 10_000` instead of handling `-10_000` passes 100% green.
* **Recommended Tests**:
  1. Add a test where Axis (`germany`) spends IC reaching `-9_950` (must NOT join) and then `-10_000` (must emit `MinorAligned` under `germany`, `WarEntered` with `side_id: axis`, `alignment == None`, and mobilize dormant forces).

### [🔴 Blocker] TEST-008: Recurring (`one_shot: false`) Campaign Events Are Never Verified to Re-Fire
* **Location**: `crates/campaign_and_events/tests/events_and_decisions_engine.rs:348-352` (`evaluate_campaign_events_applies_core_effects_clamps_saturates_and_enforces_one_shot`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    // Second pass: one_shot ev_01/ev_03 do not re-fire, and pending ev_02 does not duplicate.
    let second_report =
        evaluate_campaign_events(&mut world).expect("second evaluate_campaign_events pass");
    assert!(second_report.triggered_events.is_empty());
    assert!(second_report.registered_decisions.is_empty());
  ```
* **Coverage Gap**:
  1. `ev_02_recurring_decision` is the only `one_shot: false` event in the entire suite, and it remains in `pending_decisions` on pass 2. The test never asserts `!fired_one_shot_events.contains("ev_02_recurring_decision")` or runs a pass after clearing it (nor tests a promptless `one_shot: false` event), so unconditionally marking every triggered event in `fired_one_shot_events` passes 100% green.
* **Recommended Tests**:
  1. Assert `!world.diplomacy_weather().fired_one_shot_events.contains("ev_02_recurring_decision")`, clear the pending decision (or add a promptless `one_shot: false` event), re-run `evaluate_campaign_events` with the condition still true, and assert it re-fires while `one_shot: true` events stay suppressed.

---

## Major Findings

### [🟡 Major] TEST-009: Precedence Test `"RuleViolation zero IC beats InsufficientResources"` Never Activates `InsufficientResources`
* **Location**: `crates/campaign_and_events/tests/campaign_actions_validation_and_war.rs:174,191-195,208-216` (`campaign_action_validator_and_executor_enforce_error_precedence_table`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`, `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
    set_power_available_ic(&mut world, "uk", 5);
    ...
        (
            "RuleViolation zero IC beats InsufficientResources",
            CampaignAction::InfluenceMinor {
                minor_nation_id: slug("norway"),
                ic_spend: safe_i64(0),
            },
  ```
* **What's Wrong**:
  1. With `uk.available_ic == 5` and `ic_spend == 0`, `5 >= 0` satisfies the IC check, so `InsufficientResources` is not violated. Reversing `InsufficientResources` ahead of `RuleViolation` in `CampaignActionValidator` passes 100% green.
* **How to Fix**:
  1. Test an action violating both guards simultaneously—such as `InfluenceMinor { minor_nation_id: slug("canada"), ic_spend: safe_i64(500) }` when `available_ic == 5`—and assert `ValidationErrorCode::RuleViolation` (not `InsufficientResources`).

### [🟡 Major] TEST-010: `wasm_parity.rs` Never Compares Native `x86_64` and `wasm32` `WorldStateHash` Values Across Targets
* **Location**: `crates/campaign_and_events/tests/wasm_parity.rs:306-323` (`wasm_multi_phase_campaign_playthrough_matches_independent_reference_hash`)
* **Auditor(s)**: `sdd_egm_code_auditor_practical_verification`
* **Verbatim Evidence**:
  ```rust
    assert_eq!(first_hashes, second_hashes);
    assert_eq!(
        first_world.compute_hash(),
        expected_reference.compute_hash(),
        "playthrough must match independent sim_core reference WorldStateHash bit-for-bit"
    );
  ```
* **What's Wrong**:
  1. `build_expected_campaign_world(901)` runs on the *same* target architecture as `run_campaign_playthrough(901)`. Native checks `native_impl == native_ref`; `wasm32` checks `wasm_impl == wasm_ref`. Shared `usize`/architecture-width divergence in `campaign_and_events`, `sim_core`, or `compute_hash` passes silently on both targets despite `design.md` §4.3.1 #2 requiring cross-target parity.
* **How to Fix**:
  1. Keep `expected_reference` equality and also assert `first_hashes` (or at least final `first_world.compute_hash()`) against a fixed `WorldStateHash` constant captured from the native run after implementation (or explicitly emit and diff native vs `wasm32` hashes in Step 4c).

### [🟡 Major] TEST-011: Unexecuted Fixture Passes `Some(InitialAlignment { bps: 0 })` Instead of `None` for `alignment: None`
* **Location**: `crates/campaign_and_events/tests/errors_fow_and_conditions.rs:452-462` (`evaluate_condition_evaluates_all_ten_variants_across_true_and_false_states`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_fidelity`
* **Verbatim Evidence**:
  ```rust
    // Verify neutral minor with `alignment: None` still satisfies threshold_bps == 0 and fails >= 1.
    world
        .set_minor_alignment(
            &slug("norway"),
            Some(InitialAlignment {
                side: PlayableSide::Allies,
                bps: 0,
            }),
        )
        .expect("normalize Norway alignment to None");
  ```
* **What's Wrong**:
  1. Per `design.md` §2.3.2, `campaign_and_events` itself normalizes `0` alignment to `None`. Passing `Some(InitialAlignment { bps: 0 })` without asserting `.alignment.is_none()` either panics at Green if `sim_core` rejects `bps == 0`, or silently tests `Some(..., bps: 0)` instead of `None`.
* **How to Fix**:
  1. Pass `None` directly (`world.set_minor_alignment(&slug("norway"), None).expect("clear Norway alignment")`) and assert `world.diplomacy_weather().minor_nations["norway"].alignment.is_none()`.

### [🟡 Major] TEST-012: `TransferHexes` Omits Friendly Transfers, Self/Duplicate No-Ops, `FieldHq` Rules, and Destroyed-Unit Assertions
* **Location**: `crates/campaign_and_events/tests/events_and_decisions_engine.rs:766-872` (`transfer_hexes_two_sub_pass_evacuates_units_colocated_hqs_attachments_and_resets_supply`, `transfer_hexes_last_hex_field_hq_removal_reparents_all_four_subordinate_kinds`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    assert_ne!(
        colocated_field_hq_coord, front_field_hq_coord,
        "co-located FieldHqs should spread onto distinct friendly hexes when available"
    );
  ```
* **Coverage Gap**:
  1. Friendly transfers (`can_share_friendly_access == true`), already-owned hexes (zero `HexCaptured`, preserved `supply_level`), duplicate coords in one batch, and unspawned/capitulated `new_owner` no-ops are untested.
  2. `FieldHq` evacuation preference (`has_field_hq == false` over closer `true`), stacking when all friendly hexes hold HQs, and exclusion of hexes with non-friendly ground units are untested.
  3. Lines 775–872 never assert `!world.entities().ground_units.contains_key("germany_infantry_1")` after annexing Germany's last hex.
* **Recommended Tests**:
  1. Add friendly `TransferHexes` (`canada -> uk` or `uk -> belligerent usa`) asserting units, HQs, attachments, and non-zero `supply_level` stay intact while `HexCaptured` emits.
  2. Add same-owner, duplicate-coord, and unspawned/capitulated `new_owner` cases; test HQ empty-over-closer-occupied preference and HQ stacking fallback; assert `germany_infantry_1` is destroyed in the last-hex annexation test.

### [🟡 Major] TEST-013: `SpawnUnit` & `resolve_spawn_command_node` Miss Minor Default Node, Air-Wing Spawns, and Foreign `FieldHq` Filtering
* **Location**: `crates/campaign_and_events/src/unit_tests/command_node_resolution.rs:165-169` (`resolve_spawn_command_node_follows_exact_fallback_priority_chain`); `crates/campaign_and_events/tests/events_and_decisions_engine.rs:558-575`
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        ResolveNodeCase {
            label: "NationalHighCommand requested and removed owner_default fall back to lowest TheaterBranchCommand",
            command_nodes: &full_tree,
            requested_slug: Some("uk_high_command"),
            owner_default_slug: Some("uk_hq_removed"),
  ```
* **Coverage Gap**:
  1. Every integration `SpawnUnit` targets `major_nation("uk")`, so passing `owner_default = None` unconditionally passes green.
  2. Neither `SpawnUnit` nor `minor_mobilization_forces` spawns an air wing (`fighter_wing`, requiring `airfield_level > 0`).
  3. `command_node_resolution.rs` omits `owner_default = Some("uk_high_command")`, non-lowest `TheaterBranchCommand` as `requested`, `FieldHq` as `owner_default`, and a foreign `FieldHq` sorting below `uk_hq_alpha` in `field_hq_only_tree`.
* **Recommended Tests**:
  1. Add an integration `SpawnUnit` test for aligned minor `canada` (`default_command_node_id: Some("uk_theater_west")`) with `command_node_id: None`, plus an air-wing spawn test (primary airfield placement and graceful skip with zero friendly airfields).
  2. Add the four missing rows (`owner_default = uk_high_command`, `requested = uk_theater_beta`, `owner_default = uk_hq_front`, foreign `germany_hq_00` in `field_hq_only_tree`) to `command_node_resolution.rs`.

### [🟡 Major] TEST-014: `evaluate_campaign_events` Omits Pass-Wide Headroom/Calendar Atomicity; Timeout Omits `TriggerVictory` Halt
* **Location**: `crates/campaign_and_events/tests/events_and_decisions_engine.rs:891-893` (`resolve_expired_pending_decisions_aborts_atomically_on_cumulative_headroom_overflow`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    let overflow_error = resolve_expired_pending_decisions(&mut tight_world, &slug("uk"))
        .expect_err("cumulative +4 spawns must overflow pass-wide headroom check");
    assert_eq!(overflow_error.code, CampaignErrorCode::IntegerOverflow);
  ```
* **Coverage Gap**:
  1. `evaluate_campaign_events` has no test for pass-wide cumulative `next_entity_seq` overflow across candidate events (excluding `fired_one_shot_events`, `pending_decisions`, and unchosen `decision_prompt.options`), nor upfront Phase-1 calendar-overflow abort before earlier events fire.
  2. `resolve_expired_pending_decisions` never tests an earlier expiring decision's `TriggerVictory` halting subsequent pending decisions.
* **Recommended Tests**:
  1. Add near-`u64::MAX` cumulative headroom and upfront calendar-overflow tests on `evaluate_campaign_events` verifying zero mutation.
  2. Add a two-decision timeout test where the first decision's default option triggers `TriggerVictory` and the second stays pending with its effects unapplied.

### [🟡 Major] TEST-015: `EventEffect` Omits Runtime No-Ops, Non-Clamping `AdjustMobilization`, Zero-Material Strip, and `SpawnMinorNation` Controller Check
* **Location**: `crates/campaign_and_events/tests/events_and_decisions_engine.rs:212-216`; `crates/campaign_and_events/src/unit_tests/static_effects.rs:111-119`
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
                EventEffect::AdjustMobilization {
                    nation: major_nation("usa"),
                    delta_bps: 9_000,
                },
                EventEffect::AdjustMobilization {
  ```
* **Coverage Gap**:
  1. `AdjustMobilization` only tests saturating deltas (`+9_000`, `-9_000`).
  2. Runtime graceful no-ops for `DeclareWar`, `AlignMinor`, `SpawnMinorNation`, `SpawnUnit`, `AdjustMorale`, `AdjustMobilization`, and `GrantResources` are untested.
  3. `GrantResources` never tests stripping zero-quantity `materials` entries (`("steel", 0)`), and `static_effects.rs` omits `SpawnMinorNation` with unknown `controlling_major_power`.
* **Recommended Tests**:
  1. Add non-clamping `AdjustMobilization` assertions (`3_000 + 750 == 3_750`, `5_000 - 500 == 4_500`), a dedicated graceful no-op test across those seven variants, a zero-quantity `GrantResources` material test, and an unknown-controller `SpawnMinorNation` row in `static_effects.rs`.

### [🟡 Major] TEST-016: `evaluate_capitulations` Masks Conqueror Selection Priorities and Omits Neutral & Phase 2b-ii `FieldHq`/Batch Checks
* **Location**: `crates/campaign_and_events/tests/capitulation_engine.rs:258-262` (`evaluate_capitulations_falls_back_to_surviving_allied_major_when_opposing_side_eliminated`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    assert_eq!(
        world
            .nation_for_slot(london_owner_slot)
            .expect("resolve slot"),
        &major_nation("usa")
  ```
* **Coverage Gap**:
  1. Conqueror Rule (i) vs (ii) is masked (`germany` is the only surviving Axis major on capital-occupation tests); Rule (ii)'s belligerent-first preference is masked (`"uk" < "usa"` lexicographically).
  2. Unaligned neutral capitulation (`norway`, including `conqueror_power == None`), surviving-ally `FieldHq` global ascending `CommandNodeId` evacuation, and excluding Phase-1 batch nations from friendly evacuation targets are untested.
* **Recommended Tests**:
  1. Add tests where: (a) belligerent `italy` occupies London while belligerent `germany` survives (`italy` wins Rule (i)); (b) `uk` collapses via morale 0 with non-belligerent `germany` and belligerent `italy` surviving (`italy` wins Rule (ii)); (c) unaligned `norway` capitulates under Rule (a); and (d) surviving-ally `FieldHq`s evacuate in ascending `CommandNodeId` order without landing on batch nations' hexes.

### [🟡 Major] TEST-017: `campaign_date_for_turn` Omits Astronomical Years `<= 0`, `i32::MIN`, `elapsed_days > u32::MAX`, and Leap/31-Day Invalids
* **Location**: `crates/campaign_and_events/src/unit_tests/calendar.rs:61-65` (`campaign_date_for_turn_maps_leap_years_centuries_and_rollovers`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        (
            "1900 non-leap century skips Feb 29",
            make_calendar(1900, 2, 28, 1),
            2,
            CampaignCalendarDate {
  ```
* **Coverage Gap**:
  1. Every test uses `year >= 1900` and `elapsed_days <= 14`. Truncating `/` instead of `.div_euclid(400)` on negative years, `i32` underflow at `i32::MIN`, `u32` overflow on `elapsed_days`, and invalid `1940-02-30` / `1939-01-32` all pass green.
* **Recommended Tests**:
  1. Add cases for `0000-02-28 -> 02-29 -> 03-01`, `-1-12-31 -> 0000-01-01`, `-100-02-28 -> 03-01`, `-400-02-28 -> 02-29`, `i32::MIN-01-01` (turn 1), `turn = 100_000, days_per_round = 50_000`, and invalid `1940-02-30` / `1939-01-32`.

### [🟡 Major] TEST-018: Multi-Job Test File Bundling Error Mapping, `FowSession` Lifecycle, and Condition Evaluation
* **Location**: `crates/campaign_and_events/tests/errors_fow_and_conditions.rs:1-781` (module)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  //! Integration tests for `From<CampaignError> for FowError`, `annotate_campaign_events` across
  //! `FowSession::{execute_action, mutate_world, complete_turn}`, and `evaluate_condition` across
  //! all 10 `ConditionExpr` variants, full-AST pre-validation, invalid dates, and `MAX_CONDITION_DEPTH`
  //! (`G-1`, `G-4`, `INV-1`, `INV-2`).
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` ("One job per file"): bundles error conversion, `FowSession` event annotation/redaction, and `evaluate_condition` AST testing in one 781-line file.
* **How to Fix**:
  1. Split into focused files (e.g., `error_conversion.rs`, `fow_event_annotation.rs`, and `condition_evaluator.rs`).

### [🟡 Major] TEST-019: Multi-Job Test File Bundling `InfluenceMinor` and `RespondDecision` Actions
* **Location**: `crates/campaign_and_events/tests/campaign_actions_influence_and_decisions.rs:1-636` (module)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  //! Integration tests for `CampaignAction::InfluenceMinor` and `CampaignAction::RespondDecision`
  //! covering validation/execution parity, signed alignment math, threshold joining, `CINV-2`
  //! enemy-prompt masking without error-message oracles, and `next_entity_seq` headroom
  //! (`G-2`, `G-3`, `INV-2`, `INV-3`, `INV-4`).
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` ("One job per file"): combines 5 `InfluenceMinor` tests and 4 `RespondDecision` tests with disjoint fixtures and contracts.
* **How to Fix**:
  1. Split into `campaign_action_influence_minor.rs` and `campaign_action_respond_decision.rs`.

### [🟡 Major] TEST-020: Repeated Inline `DecisionSpec` / `DeclarativeEventDef` Construction Across Five Test Files
* **Location**: `crates/campaign_and_events/tests/campaign_actions_influence_and_decisions.rs:31-53` (repeated inline in `campaign_actions_validation_and_war.rs`, `capitulation_engine.rs`, `events_and_decisions_engine.rs` [5 sites], and `wasm_parity.rs`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  fn make_decision_event(
      target_power_slug: &str,
      option_slug: &str,
      effects: Vec<EventEffect>,
  ) -> DeclarativeEventDef {
  ```
* **What's Wrong**:
  1. Breaches `AGENTS.md` ("Code used by more than one module lives in a shared module. Never copy a helper."): identical `DeclarativeEventDef` + `DecisionSpec` boilerplate is copy-pasted ~9 times across 4 sibling files.
* **How to Fix**:
  1. Move a small shared `make_decision_event` (supporting multiple options to pair with `TEST-003`) into `tests/common/mod.rs` and reuse it from all 5 files.

### [🟡 Major] TEST-021: Duplicated Nation-Addition Helpers and Oversized Builder Functions in `sandbox_fixture.rs`
* **Location**: `crates/campaign_and_events/tests/common/sandbox_fixture.rs:967-1207` (`add_allied_france`, `add_axis_italy`, `add_axis_minor_hungary`, `add_italy_minor_albania`, `add_usa_minor_philippines`, `apply_named_hex_overrides`, `sandbox_unit_types`, `sandbox_oob`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  /// Adds belligerent Axis aligned minor `hungary` under `germany` owning capital `(8, 2)`.
  pub fn add_axis_minor_hungary(bundle: &mut ScenarioBundle) {
      bundle.factions.minor_nations.insert(
          slug("hungary"),
          MinorNationDef {
  ```
* **What's Wrong**:
  1. The 3 `add_*_minor_*` helpers duplicate the same aligned-minor block, and `add_allied_france`/`add_axis_italy` duplicate the same major-power block.
  2. `apply_named_hex_overrides` (~128 lines), `sandbox_unit_types` (~116 lines), and `sandbox_oob` (~148 lines) exceed one screen (`AGENTS.md`).
* **How to Fix**:
  1. Factor into `add_major_power(bundle, parameters)` and `add_aligned_minor(bundle, parameters)`, and split the oversized builders into focused sub-helpers.

### [🟡 Major] TEST-022: Sprawling Multi-Behavior Mega-Methods in `events_and_decisions_engine.rs`
* **Location**: `crates/campaign_and_events/tests/events_and_decisions_engine.rs` (`evaluate_campaign_events_applies_core_effects_clamps_saturates_and_enforces_one_shot` ~179 lines; `transfer_hexes_two_sub_pass_evacuates_units_colocated_hqs_attachments_and_resets_supply` ~159 lines; `fow_session_cinv2_visibility_canaries_refresh_across_war_spawn_and_transfer` ~125 lines)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  #[test]
  fn evaluate_campaign_events_applies_core_effects_clamps_saturates_and_enforces_one_shot() {
      let mut bundle = campaign_sandbox_bundle();
      add_axis_italy(&mut bundle, false);
      add_italy_minor_albania(&mut bundle, false);
  ```
* **What's Wrong**:
  1. All three functions bundle multiple independent behaviors and run well past one screen (`AGENTS.md`: "One behavior per test"), which also caused the `SetBelligerent` fixture masking in `TEST-001`.
* **How to Fix**:
  1. Split each mega-method into focused single-behavior tests (separate gauge clamping, `GrantResources`, `one_shot`, capitulated-target prompt skip; separate `TransferHexes` evacuation vs supply reset; separate war-entry vs spawn vs attachment-removal `CINV-2` canaries).

### [🟡 Major] TEST-023: Sprawling Mega-Method and Duplicated Hex-Transfer Loop in `capitulation_engine.rs`
* **Location**: `crates/campaign_and_events/tests/capitulation_engine.rs` (`evaluate_capitulations_cascades_controlling_major_cleans_resources_and_refreshes_fow` ~182 lines; duplicated loop across the two simultaneous-collapse tests)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  #[test]
  fn evaluate_capitulations_cascades_controlling_major_cleans_resources_and_refreshes_fow() {
      let mut bundle = campaign_sandbox_bundle();
      bundle.events.events.insert(
          slug("ev_uk_decision"),
  ```
* **What's Wrong**:
  1. The ~182-line cascade test mixes cascade ordering, resource cleanup, `FowView` canary revocation, turn advancement, Stage 2 entry, and `Stage2ValidationView` `supply_level == 0`; the two simultaneous-collapse tests duplicate the full-grid hex-reassignment loop (`AGENTS.md`).
* **How to Fix**:
  1. Split cascade order/cleanup from `FowSession`/`Stage2ValidationView` visibility and supply refresh, and extract a shared `reassign_power_hexes_except` helper.

### [🟡 Major] TEST-024: Sprawling Multi-Behavior Test in `errors_fow_and_conditions.rs`
* **Location**: `crates/campaign_and_events/tests/errors_fow_and_conditions.rs` (`annotate_campaign_events_redacts_minor_command_nodes_across_fow_session_lifecycle` ~149 lines)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  // Sanity check: CampaignActionValidator type is directly usable without CompositeActionValidator.
  let _direct_validator = CampaignActionValidator;
  ```
* **What's Wrong**:
  1. Bundles four distinct checks (`annotate_campaign_events` attribution, `execute_action` `MinorAligned` redaction, `mutate_world` `MinorSpawned` redaction, and `complete_turn` victory emission) into one ~149-line test (see also `TEST-026` regarding the empty victory emission and dead `_direct_validator` binding).
* **How to Fix**:
  1. Split into four concise single-behavior tests and remove the dead `_direct_validator` binding.

### [🟡 Major] TEST-025: Multi-Behavior `RespondDecision` Masking & Happy-Path Test
* **Location**: `crates/campaign_and_events/tests/campaign_actions_influence_and_decisions.rs` (`respond_decision_masks_enemy_prompts_without_cinv2_error_oracle` ~131 lines)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  #[test]
  fn respond_decision_masks_enemy_prompts_without_cinv2_error_oracle() {
      let mut bundle = campaign_sandbox_bundle();
      bundle.events.events.insert(
  ```
* **What's Wrong**:
  1. Combines enemy-prompt masking across three validation views, bit-identical error comparison across untriggered vs pending enemy prompts, and a happy-path UK acceptance check in one ~131-line test (`AGENTS.md`).
* **How to Fix**:
  1. Keep `CINV-2` enemy-prompt masking focused on rejection parity (sharing a small `assert_validation_rejected_across_views` helper) and test UK's own pending-decision acceptance separately.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-026 | `tests/errors_fow_and_conditions.rs:187-238` | Four `PHASE_*` `SimPhaseId` constants are never asserted; `complete_turn` claims `VictoryTriggered` emission but emits empty `events`; retains unused `_direct_validator` binding (`test_rigor`, `test_fidelity`, `test_maintainability`). | Assert exact `SimPhaseId` values for all four `PHASE_*` constants, capitulate `germany` (or reach `max_rounds`) so `VictoryTriggered` is actually logged, and delete `_direct_validator`. |
| TEST-027 | `tests/events_and_decisions_engine.rs:447-465` | Directly indexes undocumented `sim_core` allocator ID literals `"dyn_u_1"` and `"dyn_u_2"` (`test_fidelity`). | Look up spawned units via `world.ground_unit_at_coord(...)` and assert `poland_unit_id < czech_unit_id` (or derive expected IDs via `allocate_unit_id()` on a clone). |
| TEST-028 | `BuildPlan` (`Step 4c`) | Leaves `design.md` §4.3.1 #2's `cargo clippy --target wasm32-unknown-unknown -p campaign_and_events --lib -- -D warnings` check implicit (`practical_verification`). | List the `wasm32` `--lib` clippy command explicitly in Step 4c. |
| TEST-029 | `tests/common/mod.rs` | Unused `power_roles` re-export (`#[allow(unused_imports)]`), several single-consumer `add_*` exports, and abbreviated `params` parameter (`test_maintainability`). | Remove unused `power_roles` re-export, rename `params` to `parameters`, and keep single-file helpers local unless shared after parameterization. |
| TEST-030 | `tests/campaign_actions_validation_and_war.rs` | Borderline two-job file (`CampaignActionValidator` precedence + `DeclareWar`) and 4 unrolled guard checks in `direct_validator_trait_enforces_match_ended_not_active_power_and_domain_guards` (`test_maintainability`). | Optionally split validator guards into `campaign_action_validator.rs` and convert the 4 numbered guards to a table-driven test. |
| TEST-031 | `src/unit_tests/{mod.rs,command_node_resolution.rs,static_effects.rs}` | Oversized `minimal_static_scenario` (~276 lines, single caller), inline trees in `command_node_resolution.rs` (~169 lines), and combined valid+23-row invalid table in `static_effects.rs` (~268 lines) (`test_maintainability`). | Split `minimal_static_scenario` into section helpers (or move beside `static_effects.rs`), extract tree builders, and split valid vs invalid effect tests. |
| TEST-032 | `tests/wasm_parity.rs` | `build_expected_campaign_world` spans ~137 lines across all 5 scripted phases (`test_maintainability`). | Optionally extract per-phase helper functions so each stays within one screen. |
