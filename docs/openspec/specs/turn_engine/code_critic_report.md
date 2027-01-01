---
sdd_report_id: CCR-turn_engine
sdd_subsystem_id: turn_engine
sdd_status: OK
review_dispatch: "rolling; peak 4/4; eligible 5; none"
sdd_code_verdict: APPROVED
active_agents: [sdd_egm_code_auditor_authenticity, sdd_egm_code_auditor_runtime_resilience, sdd_egm_code_auditor_general, sdd_egm_code_auditor_security, sdd_egm_code_auditor_contract_readability]
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: [crates/turn_engine/Cargo.toml, crates/turn_engine/src/engine.rs, crates/turn_engine/src/error.rs, crates/turn_engine/src/lib.rs, crates/turn_engine/src/lifecycle.rs, crates/turn_engine/src/reconciliation.rs, crates/turn_engine/src/replay.rs]
iteration: 1
---

# Code Critic Report: `turn_engine` (Iteration 1)

## 1. Executive Summary

Iteration 1 full-file audit of `crates/turn_engine` (7 `new_in_cut` production files plus 16 test files routed to `authenticity`) completed with **0 `🔴 Blocker`**, **5 `🟡 Major`**, and **5 `🟢 Nit`** unique findings after symbol deduplication across 5 responding critics. Because no Blockers or persistent critic dropouts occurred, `sdd_status` is **`OK`** and `sdd_code_verdict` is **`APPROVED`**.

* **Verdict:** `APPROVED` (0 Blockers; 5 Majors and 5 Nits recommended for cleanup).
* **Review Dispatch:** `rolling; peak 4/4; eligible 5; none` (Wave 1 launched `authenticity`, `runtime_resilience`, `general`, and `security`; `contract_readability` refilled immediately on `runtime_resilience` completion).
* **Pre-Dispatch Pruning (2 lenses):**
  * `sdd_egm_code_auditor_prompt_governance`: `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (`design.md` declares `Eval Scope: None`, and `TargetProductionFiles` contains zero prompt/skill/agent blueprint files).
  * `sdd_egm_code_auditor_agentic_security`: `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (same pruning condition).
* **Lens Summary:**
  * `authenticity`: 2 `🟡 Major`, 2 `🟢 Nit` (1 merged into `CODE-010`). Zero mock traps, hardcoded stubs, or test tampering.
  * `runtime_resilience`: 1 `🟡 Major` (merged with `security` into `CODE-001`), 1 `🟢 Nit`.
  * `general`: `🟢 PASS: No Defects Demonstrated`.
  * `security`: 1 `🟢 Nit` (merged with `runtime_resilience` into `CODE-001`). Zero Blocker or Major security defects.
  * `contract_readability`: 2 `🟡 Major`, 3 `🟢 Nit` (1 merged into `CODE-010`).
* **Finding Breakdown (Iteration 1 Full Audit):** 10 active findings (`0` Blocker, `5` Major, `5` Nit) on `new_in_cut` code; `0` `[EARLIER-ROUND MISS]`; `0` `[PRE-EXISTING]`.
* **Compaction & Clean Full Audit Status:**
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: `crates/turn_engine/Cargo.toml`, `crates/turn_engine/src/engine.rs`, `crates/turn_engine/src/error.rs`, `crates/turn_engine/src/lib.rs`, `crates/turn_engine/src/lifecycle.rs`, `crates/turn_engine/src/reconciliation.rs`, `crates/turn_engine/src/replay.rs`

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| CODE-001 | 🟡 Major | runtime_resilience / security | `crates/turn_engine/src/reconciliation.rs:57-63` (`reconcile_captured_facilities`) | Silent lookup error skipping in facility reconciliation |
| CODE-002 | 🟡 Major | authenticity | `crates/turn_engine/src/reconciliation.rs:198-202` (`execute_attack_hex_fenced`) | Untested support error and write-fence branch in AttackHex |
| CODE-003 | 🟡 Major | authenticity | `crates/turn_engine/src/error.rs:91-95` (`map_sim_error`) | Untested IntegerOverflow error mapping in map_sim_error |
| CODE-004 | 🟡 Major | contract_readability | `crates/turn_engine/src/lifecycle.rs:100-109, 224-233` (`run_round_start_campaign_events`, `run_end_turn_phase_a`) | Duplicated capitulation, reconciliation, and victory block |
| CODE-005 | 🟡 Major | contract_readability | `crates/turn_engine/src/engine.rs:34-36` (`TurnEngine`) | Undocumented poisoned-session contract on TurnEngine struct |
| CODE-006 | 🟢 Nit | runtime_resilience | `crates/turn_engine/src/lifecycle.rs:122-130, 269-282` (`run_turn_one_init`, `run_end_turn_phase_b`) | Capitulated-power skip loops lack defensive iteration bounds |
| CODE-007 | 🟢 Nit | contract_readability | `crates/turn_engine/src/lifecycle.rs:246-250, 279-285` (`run_end_turn_phase_a`, `run_end_turn_phase_b`) | Duplicated cursor-transition sequence across Phase A and B |
| CODE-008 | 🟢 Nit | contract_readability | `crates/turn_engine/src/engine.rs:79-80, 95-99, 124-128` (`dispatch_action_in_closure`) | Duplicated event extraction and facility reconciliation snippet |
| CODE-009 | 🟢 Nit | authenticity | `crates/turn_engine/src/reconciliation.rs:89-93` (`reconcile_campaign_pass`) | Unused run_supply_refresh parameter always passed as true |
| CODE-010 | 🟢 Nit | authenticity / contract_readability | `crates/turn_engine/src/engine.rs:38-39` (`TurnEngine::session`) | Redundant allow(dead_code) attribute on active session field |

### [🟡 Major] CODE-001: Silent Lookup Error Skipping in `reconcile_captured_facilities`
* **Location**: `crates/turn_engine/src/reconciliation.rs:57-63` (`reconcile_captured_facilities`)
* **Contributing Lenses**: `runtime_resilience / security`
* **Verbatim Evidence**:
  ```rust
        let Ok(hex_id) = world.hex_id(*hex) else {
            continue;
        };
        let Ok(static_hex) = world.static_scenario().static_hex(hex_id) else {
            continue;
        };
  ```
* **What's Wrong**: If an internally emitted `DomainEvent::HexCaptured` carries an out-of-bounds `hex` coordinate or references a `HexId` missing from `StaticScenario`, these `let Ok(...) = ... else { continue; }` guards silently swallow the `SimError` and skip facility reconciliation for that hex. Unlike the subsequent `world.hex_dynamic(hex_id)` and `world.nation_for_slot(live_owner_slot)` lookups (lines 70–80), which fail closed and trigger the enclosing write-fence poison latch, silent skipping masks upstream invariant violations or internal state corruption and could leave ships or air wings unreconciled inside a captured port or airfield (`design.md` §2.3.4 Item 1 authorizes skipping only `owner.is_none()`, not lookup errors). Because `reconcile_captured_facilities` is `pub(crate)` and receives events only from trusted domain crates, untrusted callers cannot exploit this path directly, but defense-in-depth fail-closed consistency is broken.
* **How to Fix**: Propagate `world.hex_id(*hex)` and `world.static_scenario().static_hex(hex_id)` errors explicitly using `.map_err(...) ?` with the same `SimError`-to-`FowError` mapping helper used on lines 70–80, so corrupted `HexCaptured` coordinates or missing static hex metadata fail closed and latch `SessionPoisoned` while keeping the intentional `owner_slot.is_none()` skip intact.
* **Tests to Add**: Add a unit test verifying that a `HexCaptured` event with an out-of-bounds coordinate (or missing static hex metadata) returns `Err(FowError { code: FowErrorCode::SimCoreError, .. })` instead of silently succeeding.

### [🟡 Major] CODE-002: Untested `resolve_ground_attack_support` Error & Write-Fence Branch in `execute_attack_hex_fenced`
* **Location**: `crates/turn_engine/src/reconciliation.rs:198-202` (`execute_attack_hex_fenced`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
        Err(naval_error) => {
            clear_ground_attack_support(world);
            let should_poison = naval_error.code != NavalAirErrorCode::PreconditionFailed;
            return Err((FowError::from(naval_error), should_poison));
        }
  ```
* **What's Wrong**: No test in `TargetTestFiles` exercises the `Err(naval_error)` arm of `resolve_ground_attack_support` inside `execute_attack_hex_fenced`. Existing `AttackHex` error tests either fail earlier in `precheck_attack_hex_inputs` (`unit_tests/write_fence.rs`, `unit_tests/attack_and_reconciliation.rs`), reject before the closure at the validator or `action_seq == u64::MAX` guard (`tests/ground_parity_and_support.rs`), or succeed through `resolve_ground_attack_support` and fail later in `execute_ground_action`. In addition, the crate-internal test hook `execute_attack_hex_step` (`crates/turn_engine/src/reconciliation.rs:237-243`) discards `should_poison` via `.map_err(|(error, _)| error)`. As a result, both the unconditional `clear_ground_attack_support(world)` teardown on support failure and the `design.md` §2.3.2 rule keeping `should_poison == false` strictly on `NavalAirErrorCode::PreconditionFailed` are unverified.
* **How to Fix**: Re-export `execute_attack_hex_fenced` under `#[cfg(test)]` in `crates/turn_engine/src/lib.rs` (instead of dropping `should_poison` in `execute_attack_hex_step`) so unit tests can inspect the returned write-fence boolean directly.
* **Tests to Add**: Add a unit test in `crates/turn_engine/src/unit_tests/attack_and_reconciliation.rs` that seeds a stale `CombatSupportInput` on a `compact_unit_test_world` with `victor = Some(PlayableSide::Allies)` (or a capitulated active power) so `precheck_attack_hex_inputs` passes and `resolve_ground_attack_support` returns `Err(NavalAirError { code: PreconditionFailed, .. })`; assert `execute_attack_hex_fenced` returns `Err((FowError { code: FowErrorCode::SimCoreError, .. }, false))` and clears `world.turn_meta().combat_support` to `None`.

### [🟡 Major] CODE-003: Untested `TurnEngineErrorCode::IntegerOverflow` Mapping in `map_sim_error`
* **Location**: `crates/turn_engine/src/error.rs:91-95` (`map_sim_error`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  pub(crate) const fn map_sim_error(error: SimError) -> TurnEngineError {
      let code = match error.code {
          SimErrorCode::IntegerOverflow => TurnEngineErrorCode::IntegerOverflow,
          _ => TurnEngineErrorCode::SimCoreError,
      };
  ```
* **What's Wrong**: No test in `TargetTestFiles` exercises the `SimErrorCode::IntegerOverflow => TurnEngineErrorCode::IntegerOverflow` conversion branch in `map_sim_error` (invoked by `TurnEngine::from_scenario` and `TurnEngine::from_static_scenario`), leaving one of the six public `TurnEngineErrorCode` variants in `design.md` §2.2.1 and §2.4 unverified. Existing initialization error tests only exercise `SimCoreError` (`max_rounds == 0` in `tests/init_and_conformance.rs`) and `TurnEngineErrorCode::Fow(FowErrorCode::IntegerOverflow)` (Turn-1 `SpawnUnit` closure overflow in `tests/replay_and_soak.rs`).
* **How to Fix**: Keep the mapping intact and add direct integration test coverage verifying that `SimErrorCode::IntegerOverflow` surfaces as `TurnEngineErrorCode::IntegerOverflow` during initialization.
* **Tests to Add**: Add an integration test in `crates/turn_engine/tests/init_and_conformance.rs` constructing a canonical `ScenarioBundle` whose OOB contains a unit with ID `dyn_u_18446744073709551615` (`u64::MAX`, causing `StaticScenario::from_bundle` / `WorldState::from_scenario` to return `SimErrorCode::IntegerOverflow`), call `TurnEngine::from_scenario`, and assert `TurnEngineErrorCode::IntegerOverflow`.

### [🟡 Major] CODE-004: Repeated Capitulation, Reconciliation, and Victory Block in `lifecycle.rs`
* **Location**: `crates/turn_engine/src/lifecycle.rs:100-109, 224-233` (`run_round_start_campaign_events`, `run_end_turn_phase_a`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  let units_before = world.entities().ground_units.len();
  let capitulation_report = evaluate_capitulations(world).map_err(FowError::from)?;
  events.extend(reconcile_campaign_pass(
      world,
      &capitulation_report.events,
      units_before,
      true,
  )?);
  let victory_outcome = evaluate_victory(world, false).map_err(FowError::from)?;
  events.extend(annotate_campaign_events(&victory_outcome.events));
  ```
* **What's Wrong**: Breaches `AGENTS.md`'s Layout rule ("Do not repeat a block of logic. Factor it into one function."). This exact 10-line sequence—including the `ground_units.len()` pre-snapshot needed so `SpawnUnit` triggers supply recomputation, facility/capitulation reconciliation, and non-end-of-round `evaluate_victory(world, false)`—is duplicated between `run_round_start_campaign_events` and `run_end_turn_phase_a`, allowing future changes to either pass to silently drift and stretching `run_end_turn_phase_a` to 62 lines.
* **How to Fix**: Extract a single private helper (e.g., `evaluate_capitulations_and_victory(world: &mut WorldState, events: &mut Vec<AnnotatedDomainEvent>) -> Result<(), FowError>`) and call it from both `run_round_start_campaign_events` and `run_end_turn_phase_a`.

### [🟡 Major] CODE-005: `TurnEngine` Public Docs Omit the Poisoned-Session Contract for `SimulationEngine` Methods
* **Location**: `crates/turn_engine/src/engine.rs:34-36` (`TurnEngine`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// Pure-Rust authoritative four-domain turn-phase orchestrator implementing [`SimulationEngine`].
  #[derive(Debug)]
  pub struct TurnEngine {
  ```
* **What's Wrong**: Breaches `AGENTS.md`'s Doc comments rule ("For a public class or function, the doc comment says what it does and what a caller must know: inputs, result, and errors raised."). Although `TurnEngine::world`, `TurnEngine::victory_points`, and `TurnEngine::is_poisoned` document poisoning, `TurnEngine`'s struct doc comment (and `impl SimulationEngine`) omits the caller contract for `SimulationEngine` methods on a poisoned engine: (1) fallible `SimulationEngine` methods return `FowErrorCode::SimCoreError` (wrapped in `ApplyActionError::Engine` for `apply_action`); (2) `validate_action` returns `ValidationErrorCode::RuleViolation` instead because its error type cannot carry `SimCoreError`, so callers must not use it as a liveness check; and (3) poisoning is terminal—callers must not rely on the infallible metadata/hash getters or call `replay_steps(engine, &[])` on a poisoned `TurnEngine`.
* **How to Fix**: Expand `TurnEngine`'s struct doc comment with a concise `# Poisoned Sessions` section documenting all three rules and linking to `TurnEngine::is_poisoned`.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| CODE-006 | `crates/turn_engine/src/lifecycle.rs:122-130, 269-282` (`run_turn_one_init`, `run_end_turn_phase_b`) | Unbounded `while` capitulated-power skip loops terminate today under upstream cursor contracts, but lack a local iteration ceiling or progress check against future upstream regressions. | Replace each `while` loop with a bounded `for _ in 0..=world.diplomacy_weather().major_powers.len()` (or a single advance plus fail-closed check), returning a `SimCoreError`-mapped `FowError` if no surviving power is reached. |
| CODE-007 | `crates/turn_engine/src/lifecycle.rs:246-250, 279-285` (`run_end_turn_phase_a`, `run_end_turn_phase_b`) | The 3-step side-half interdiction expiry, land turn transition, and entering-power mission expiry sequence is repeated between Phase A and Phase B's capitulated-power skip loop. | Extract a small shared helper (e.g., `advance_to_turn_cursor(world, previous_turn, previous_side, next_cursor)`) so the interdiction-before-supply-recompute ordering lives in one place. |
| CODE-008 | `crates/turn_engine/src/engine.rs:79-80, 95-99, 124-128` (`dispatch_action_in_closure`) | The `extract_domain_events` + `reconcile_captured_facilities` snippet is repeated across three action match arms (`Ground::AttackHex`, other `Ground` actions, and `NavalAir`) inside the 67-line function. | Factor `reconcile_annotated_facilities(world: &mut WorldState, events: &mut Vec<AnnotatedDomainEvent>) -> Result<(), FowError>` in `reconciliation.rs` and call it from each arm. |
| CODE-009 | `crates/turn_engine/src/reconciliation.rs:89-93` (`reconcile_campaign_pass`) | Internal parameter `run_supply_refresh: bool` is unconditionally passed as `true` at all five call sites (`engine.rs:117`, `lifecycle.rs:93, 98, 213, 231`), leaving the `false` branch permanently dead. | Remove `run_supply_refresh` from `reconcile_campaign_pass` and always evaluate `victor.is_none() && (triggered_by_event || spawned_ground_unit)` directly. |
| CODE-010 | `crates/turn_engine/src/engine.rs:38-39` (`TurnEngine::session`) | `#[cfg_attr(not(test), allow(dead_code))]` is redundant because `self.session` is actively read and mutated across non-test code in `engine.rs`, risking confusion that the field is test-only (`authenticity / contract_readability`). | Remove the `#[cfg_attr(not(test), allow(dead_code))]` attribute if builds remain warning-free without it. |

## 3. Recommended Action Plan

No Blocker fixes are required for approval, so the following prioritized cleanup items can be addressed directly before or during follow-up hardening:

1. **Fail-closed lookup consistency (`CODE-001`):** Replace `let Ok(...) = ... else { continue; }` on `world.hex_id(*hex)` and `world.static_scenario().static_hex(hex_id)` in `reconcile_captured_facilities` with explicit error propagation matching lines 70–80, plus a regression unit test.
2. **Close test-coverage gaps (`CODE-002`, `CODE-003`):** Expose `execute_attack_hex_fenced` under `#[cfg(test)]` to test `resolve_ground_attack_support` `PreconditionFailed` teardown and `should_poison == false`, and add an integration test asserting `TurnEngineErrorCode::IntegerOverflow` on `TurnEngine::from_scenario`.
3. **Deduplicate lifecycle & document poisoning (`CODE-004`, `CODE-005`):** Extract `evaluate_capitulations_and_victory` in `lifecycle.rs`, and add a `# Poisoned Sessions` section on `TurnEngine` documenting `SimulationEngine` poisoning semantics.
4. **Optional Nit polish (`CODE-006`–`CODE-010`):** Add iteration bounds to capitulated-power skip loops, factor `advance_to_turn_cursor` and `reconcile_annotated_facilities`, drop the unused `run_supply_refresh` flag, and remove the redundant `allow(dead_code)` attribute on `TurnEngine::session`.
