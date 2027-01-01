---
sdd_cut_archetype: module
sdd_spec_id: SPEC-turn_engine
sdd_level: COMPONENT
sdd_implements: turn_engine
sdd_impl_status: VERIFIED
---

# Design Specification: `turn_engine`

## 1. Problem Statement & Goals

### 1.1 Overview

`crates/turn_engine` is the pure-Rust, rule-free authoritative turn-phase orchestrator for `open-hex`. It composes `sim_core`, `fog_of_war`, and the four simulation domain crates (`ground_and_supply`, `economy_and_production`, `campaign_and_events`, and `naval_and_air_ops`) into a single `TurnEngine` implementing `fog_of_war::SimulationEngine`, plus an action-only replay runner consumed by `match_protocol`, `standard_ai`, and `wasm_bridge`.

`turn_engine` owns no gameplay formulas, Fog-of-War projection filters, validation rules, or WebAssembly (`WASM`) bindings (see §2.1 for packaging constraints). It delegates validation and projection to `fog_of_war` while orchestrating the deterministic turn lifecycle, cross-domain `sim_core::DomainEvent` obligations, and strict action-only replay across the four domain crates.

### 1.2 Problem Statement

All four simulation domain crates implement isolated, independently tested rulesets, and `ground_and_supply::GroundSliceEngine` only executes land-only vertical-slice turns. Without a unified orchestrator:

1. No `SimulationEngine` mounts all four domain validators under `FowSession`'s Stage 2 map freeze and live execution guarantees.
2. Cross-domain event obligations across ground, economy, campaign, and naval/air domains have no single authoritative owner.
3. Multi-power turn scheduling, round-boundary transitions, victory short-circuiting, and capitulated-power skipping are uncoordinated across domain crates.
4. `match_protocol` and `standard_ai` lack a pure-Rust full-game engine and action-only replay runner verified for cross-target hash determinism, `GroundSliceEngine` parity, and `fog_of_war::testkit` conformance.

### 1.3 Measurable Goals

| Goal ID | Measurable Objective |
| :--- | :--- |
| **G-1** | Deliver `TurnEngine` implementing `fog_of_war::SimulationEngine` with all four domain validators mounted, zero duplicate Fog-of-War or validation logic, and full pass of `fog_of_war::testkit::run_simulation_engine_conformance_suite`. |
| **G-2** | Execute the deterministic sequential Major Power turn lifecycle (Turn-1 initialization, per-power start/end phases, round-end convoy/victory phases, round-start events/weather, side-half interdiction and transient-reveal expiry, and capitulated-power skipping) with exact victory short-circuiting. |
| **G-3** | Enforce every cross-domain routing obligation atomically inside its enclosing `FowSession` closure: deliberate `AttackHex` combat-support wrapping (excluding `SurpriseEncounter`), `HexCaptured` port/airfield reconciliation reading live post-step hex ownership, `NationCapitulated` queue pruning and defensive major-power mission expiry (with transferred-minor missions expiring at `new_controller`'s turn start / Phase B Step 9b), campaign-change supply recomputation, and headline-event log prioritization ahead of bulk `HexCaptured`. |
| **G-4** | Preserve bit-identical per-turn `sim_core::WorldStateHash` parity with `ground_and_supply::GroundSliceEngine` on land-only scenarios where non-land domains are inert, across identical action sequences and turn transitions. |
| **G-5** | Provide a fail-closed, pure-Rust action-only replay runner (`ReplayStep`, `replay_steps`, `replay_from_static_scenario`) that reconstructs exact state hashes without invoking AI or tactical controllers and reports exact failing step indices. |
| **G-6** | Verify cross-target bit-identical `WorldStateHash` determinism across native Rust and `wasm32-unknown-unknown`, plus deterministic multi-domain soak execution exercising `tactical_executor` strictly as a `[dev-dependency]`. |
| **G-7** | Enforce a closed, strictly non-reflecting error taxonomy (`TurnEngineError`, `TurnEngineErrorCode`, `ReplayError`) with fail-closed session poisoning on post-write closure faults and zero-mutation rejection on all invalid actions, stage violations, post-victory calls, and pre-checked sequence overflows. |

### 1.4 References & Terminology

* **Architecture Brief:** All `CINV-*` core invariant IDs and `RSK-*` risk traceability IDs cited in this specification resolve to `docs/openspec/architecture_brief.md` (`DEC-088` records surviving-minor transfer emitting `sim_core::DomainEvent::MinorAligned` during capitulation):
  * `CINV-1`: Bit-identical deterministic `sim_core::WorldStateHash` across native, `wasm32`, and action-only replay (pure integer/fixed-point math, canonical ordering, stateless PRNG).
  * `CINV-2`: Strict Fog-of-War isolation; zero unspotted enemy ground truth or `sim_core::TurnMetaState::action_seq` (`world.turn_meta().action_seq`) exposure in player views, logs, or pre-victory observers.
  * `CINV-3`: Zero credentials, tokens, or personally identifiable information persisted or reflected across simulation artifacts.
  * `CINV-4`: Zero-mutation rejection of illegal/out-of-stage actions, map-frozen `Stage2Strategic` validation, and forward-only execution without rollback.
  * `CINV-6`: Single-owner acyclic command trees, one primary ground unit per hex, and exact conservation of ships across ports and Task Forces.
  * `CINV-8`: Viewport-bounded `RenderSlice` projection independent of total map size.
* **Turn Execution Stages:** `fog_of_war::TurnExecutionStage` progresses from initial read-only `TurnStart`, optionally through a map-frozen `Stage2Strategic` bracket delimited by `begin_stage2`/`finish_stage2`, to forward-only `LiveExecution`.
* **Acronyms:** `ABI` (application binary interface), `CAS` (close air support), `LRU` (least-recently-used), `O(H)` (linear in total map hex count `H`), `PBEM` (play-by-email), `PRNG` (pseudorandom number generator), `R&D` (research and development), `VP` (victory point), `WASM` (WebAssembly).
* **Upstream Crate Boundaries:** Existing frozen workspace crates are `scenario_schema`, `sim_core`, `fog_of_war`, `ground_and_supply`, `tactical_executor`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops`, and `xtask`; planned downstream consumers are `match_protocol`, `standard_ai`, and `wasm_bridge`.

---

## 2. Architecture, Interfaces & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TD
    caller["Callers: match_protocol, standard_ai, wasm_bridge"]
    engine["TurnEngine (SimulationEngine) & Replay Runner"]
    session["fog_of_war::FowSession & CompositeActionValidator"]
    ground["ground_and_supply (Weather, Supply, Ground Ops)"]
    economy["economy_and_production (Industry, R&D, Queue, Convoys)"]
    campaign["campaign_and_events (Diplomacy, Events, Capitulation, Victory)"]
    naval["naval_and_air_ops (Naval, Air, Support, Convoy Ops, Reconcile)"]
    core["sim_core (WorldState, CINV-6 Mutators, Canonical Hash)"]

    caller --> engine
    engine --> session
    engine --> ground
    engine --> economy
    engine --> campaign
    engine --> naval
    session --> core
    ground --> core
    economy --> core
    campaign --> core
    naval --> core
```

**Crate Placement & Dependencies:**
* Workspace crate path: `crates/turn_engine` (added to root `Cargo.toml` `members` and `default-members`).
* Production dependencies: `sim_core`, `fog_of_war`, `ground_and_supply`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops`, `thiserror`. Zero WASM bindings, zero codegen features (`schemars`/`ts-rs`), zero `HashMap`/`HashSet`, zero floating-point math, and zero edits to existing frozen upstream crates (§1.4) or `packages/**`.
* Development-only dependencies: `fog_of_war` (with `features = ["testkit"]`), `tactical_executor` (strictly under `[dev-dependencies]` per `RSK-070`, `RSK-095`), and `wasm-bindgen-test` under `wasm32-unknown-unknown` dev-dependencies.

### 2.2 Public Interface Contracts

#### 2.2.1 `TurnEngine` Construction & Accessors

`TurnEngine` wraps `fog_of_war::FowSession`, a `fog_of_war::CompositeActionValidator` configured with `GroundActionValidator`, `EconomyActionValidator`, `CampaignActionValidator`, and `NavalAirActionValidator`, and a fail-closed `poisoned: bool` fault latch (§2.3.2, §2.3.3). See §2.7 for trust boundaries and caller authorization covering privileged ground-truth accessors.

| Entry Point | Signature | Observable Behavior & Error Contract |
| :--- | :--- | :--- |
| `TurnEngine::from_scenario` | `(bundle: sim_core::ScenarioBundle, match_seed: u64) -> Result<Self, TurnEngineError>` | Validates `bundle` via `sim_core::WorldState::from_scenario` (mapping failures to `SimCoreError` or `IntegerOverflow`) and initializes Turn 1 via `TurnEngine::new`. |
| `TurnEngine::from_static_scenario` | `(scenario: Arc<sim_core::StaticScenario>, match_seed: u64) -> Result<Self, TurnEngineError>` | Seeds `sim_core::WorldState::from_static_scenario` (mapping failures to `SimCoreError` or `IntegerOverflow`) and initializes Turn 1 via `TurnEngine::new`. |
| `TurnEngine::new` | `(world: sim_core::WorldState) -> Result<Self, TurnEngineError>` | Wraps `world` in `FowSession::new` and runs Turn-1 initialization (§2.3.1) inside one `FowSession::mutate_world` closure so Turn-1 events populate per-side logs. Checks `MatchEnded` first if `world.turn_meta().victor.is_some()`; otherwise fails with `PreconditionFailed` unless `turn == 1`, `action_seq == 0`, `active_side == PlayableSide::Allies`, `active_power` is the lexicographically smallest (`MajorPowerId` `Ord`) non-capitulated `Allies` major power, and `world.static_scenario().meta().calendar.max_rounds >= 1`, or `Fow(FowErrorCode)` if `FowSession::mutate_world` fails (domain errors map per §2.4; failed sessions are discarded). Checkpoints and mid-round worlds must use `TurnEngine::from_world_unmodified`. |
| `TurnEngine::from_world_unmodified` | `(world: sim_core::WorldState) -> Self` | Wraps an existing or checkpoint-restored `WorldState` with zero mutation (for checkpoint resume, replay keyframes, and test fixtures). Skips Turn-1 initialization and `MatchEnded`/`PreconditionFailed` checks, initializes empty per-side turn log buffers, and always resets `TurnExecutionStage` to `TurnStart` (because stage is not stored in `WorldState` or `WorldStateHash`). Hosts (such as `match_protocol`) must take checkpoints/keyframes strictly at power-turn boundaries (`TurnExecutionStage::TurnStart`, right after `TurnEngine::new` or `end_turn`) — never mid-turn — so replayed `BeginStage2`/`FinishStage2` logs cannot collide with `StageViolation`. |
| `TurnEngine::is_poisoned` | `(&self) -> bool` | Infallibly returns `true` iff a prior post-write closure fault latched the fail-closed poison bit (terminal once `true`; see §2.2.2). |
| `TurnEngine::world` | `(&self) -> Result<&sim_core::WorldState, TurnEngineError>` | Privileged read-only borrow of the authoritative `sim_core::WorldState` (§2.7). Fails closed with `TurnEngineErrorCode::SessionPoisoned` when `self.is_poisoned()`. Never exposes `&mut WorldState`. |
| `TurnEngine::victory_points` | `(&self) -> Result<(i64, i64), TurnEngineError>` | Public-scoreboard query (`CINV-2`-safe, §2.7) returning `(allies_vp, axis_vp)` from `campaign_and_events::victory_points`; fails closed in order with `SessionPoisoned` when poisoned, `Fow(FowErrorCode::StageViolation)` during `TurnExecutionStage::Stage2Strategic` (preserving the frozen Stage 2 view, `CINV-4`), or `SimCoreError` on an owner-slot lookup failure. |

#### 2.2.2 `fog_of_war::SimulationEngine` Forwarding Contract

`TurnEngine` implements every method of `fog_of_war::SimulationEngine` strictly by forwarding read, projection, Stage 2 lifecycle, validation, and hashing calls to `FowSession` (`RSK-068`):

* **Direct forwards (zero added logic):**
  * Infallible metadata and hash queries: `static_scenario`, `role_topology`, `turn`, `active_side`, `active_side_id`, `active_power`, `victor`, `stage`, and `state_hash`.
  * Fallible view and log queries (returning `Result<_, fog_of_war::FowError>`): `active_fow_view`, `fow_view`, `theater_fow_slice`, `render_slice`, `stage2_validation_view`, `observer_view`, `observer_render_slice`, `turn_event_log`, and `combat_reports`.
  * Lifecycle and validation forwards: `begin_stage2(&mut self) -> Result<(), fog_of_war::FowError>`, `finish_stage2(&mut self) -> Result<fog_of_war::FowView, fog_of_war::FowError>`, and `validate_action(&self, action: &sim_core::TurnAction) -> Result<(), fog_of_war::ValidationError>` (passing the mounted 4-domain `CompositeActionValidator`).
* **Observer gating (`RSK-134`):** `observer_view` and `observer_render_slice` succeed strictly after `victor().is_some()` and return `FowErrorCode::ObserverNotAllowed` pre-victory. `TurnEngine` never constructs or exposes `fog_of_war::ReplayObserverSession`; pre-terminal replay observer handles belong exclusively to `match_protocol`.
* **Stateful orchestration methods:** `apply_action(&mut self, action: &sim_core::TurnAction) -> Result<fog_of_war::ApplyActionResult, fog_of_war::ApplyActionError>` (§2.3.2; `ApplyActionError` splits into `Validation(fog_of_war::ValidationError)` and `Engine(fog_of_war::FowError)`) and `end_turn(&mut self) -> Result<fog_of_war::EndTurnResult, fog_of_war::FowError>` (§2.3.3).
* **Poisoned-session guard:** When `self.is_poisoned()` is `true`, every fallible `SimulationEngine` method fails closed immediately with a static non-reflecting error (`FowErrorCode::SimCoreError` per §2.4, wrapped in `ApplyActionError::Engine` for `apply_action`; or `ValidationError` with `ValidationErrorCode::RuleViolation` for `validate_action`). Because `validate_action`'s return type cannot carry `FowErrorCode::SimCoreError`, it returns `ValidationErrorCode::RuleViolation` when poisoned; Tier 1 callers must not treat `validate_action` as a liveness check and must abort permanently on `FowErrorCode::SimCoreError` from other fallible `SimulationEngine` methods. `&dyn SimulationEngine` callers treat `FowErrorCode::SimCoreError` as fatal, while the concrete `TurnEngine` host owner checks `TurnEngine::is_poisoned()` to distinguish poisoning from ordinary failures. A poisoned `TurnEngine` is terminal: callers must never invoke the 9 infallible `SimulationEngine` metadata/hash getters, checkpoint, or call `replay_steps(engine, &[])` on it (recover solely from a clean checkpoint or action-only replay).

#### 2.2.3 Action-Only Replay Interface (`RSK-034`, `RSK-133`)

| Symbol | Contract |
| :--- | :--- |
| `ReplayStep` | Pure-Rust enum (`Debug, Clone, PartialEq, Eq`) with four variants: `BeginStage2`, `FinishStage2`, `Action(sim_core::TurnAction)`, and `EndTurn`. |
| `ReplayOutcome` | Pure-Rust struct (`Debug, Clone, PartialEq, Eq`) reporting `steps_applied: usize`, `final_turn: u32`, `final_active_side: sim_core::PlayableSide`, `final_active_power: sim_core::MajorPowerId`, `victor: Option<sim_core::PlayableSide>`, and `final_state_hash: sim_core::WorldStateHash`. |
| `replay_steps` | `pub fn replay_steps<E: SimulationEngine>(engine: &mut E, steps: &[ReplayStep]) -> Result<ReplayOutcome, ReplayError>` — applies each step in slice order strictly through `SimulationEngine` methods (`begin_stage2`, `finish_stage2`, `apply_action`, `end_turn`), never invoking AI or tactical planners. Maps step failures to `ReplayStepError` per §2.4. Stops immediately on the first error, returning `ReplayError { step_index, cause }`. **Forward-only frame condition:** steps `0..step_index` remain committed in `engine`, while failing step `step_index` leaves `engine` unchanged unless `E` latched a post-write fault state (such as `TurnEngine`'s `SessionPoisoned`). Do not invoke `replay_steps(engine, &[])` on an already-poisoned `TurnEngine` (§2.2.2). |
| `replay_from_static_scenario` | `(scenario: Arc<sim_core::StaticScenario>, match_seed: u64, steps: &[ReplayStep]) -> Result<(TurnEngine, ReplayOutcome), ReplayError>` — initializes a fresh `TurnEngine::from_static_scenario`, executes `replay_steps`, and returns both the resulting `TurnEngine` (allowing callers such as `match_protocol` to inspect `engine.world()` or mint keyframes) and its `ReplayOutcome`. An initialization failure reports `step_index: 0` with `ReplayStepError::Initialization`. |

### 2.3 Authoritative Turn-Phase Schedule & Event Routing

Across `TurnEngine::new`, `apply_action`, and `end_turn` (Phases A and B), every raw `Vec<sim_core::DomainEvent>` returned by `campaign_and_events` wraps via the infallible `campaign_and_events::annotate_campaign_events` adapter (attaching empty `fog_of_war::EventAttribution` metadata for eager per-side filtering inside `FowSession`).

#### 2.3.1 Turn-1 Initialization (`TurnEngine::new`)

Executed inside a single `FowSession::mutate_world` closure on a fresh Turn-1 world validated per §2.2.1:

1. **Initial Land Supply:** Call `ground_and_supply::initialize_land_state(world)` (computes Turn-1 supply without rolling Turn-1 authored weather, preserving `GroundSliceEngine` parity).
2. **Round-1 Campaign Events & Reconciliation *(shared round-start helper reused by §2.3.3 Phase B Step 8)*:** Call `campaign_and_events::evaluate_campaign_events(world)`. Run §2.3.4 reconciliation (reconciling any `HexCaptured` emitted before `sim_core::EventEffect::TriggerVictory`). **Iff `world.turn_meta().victor.is_none()`**, call `campaign_and_events::evaluate_capitulations(world)`, run §2.3.4 reconciliation if triggered, and call `campaign_and_events::evaluate_victory(world, is_end_of_round)` with `is_end_of_round = false`.
3. **Opening Power Activation:**
   * If `victor.is_some()`, skip activation and proceed straight to Step 4.
   * **While** `active_power` is capitulated and `victor.is_none()` (possible when Step 2 capitulated the opening power while another `Allies` major power and an `Axis` major power survive), advance cleanly to the next surviving Turn-1 power via `ground_and_supply::compute_next_turn_cursor(world)` -> `ground_and_supply::run_land_turn_transition(world, &next_cursor)` (same turn, so Turn-1 weather is not rolled) -> `naval_and_air_ops::expire_power_missions(world, &next_cursor.active_power)`. (`expire_air_interdiction` is skipped on Turn 1 because Turn 1 starts with zero prior air interdiction and remains on `PlayableSide::Allies`.)
   * Call `economy_and_production::start_power_economy_turn(world, &active_power)` for the surviving opening `active_power`.
4. **Headline Prioritization:** Order emitted events per §2.3.5 and return `((), events, Vec::new())` to `FowSession::mutate_world`.

#### 2.3.2 Single Action Execution (`SimulationEngine::apply_action`)

Executed inside `FowSession::execute_action(&self.validator, action, |world| ...)`:

1. **Sequence Headroom Pre-Check:** Verify `world.turn_meta().action_seq < u64::MAX`; otherwise fail with `FowErrorCode::IntegerOverflow` (zero mutation, `poisoned == false`).
2. **Domain Dispatch:**
   * **`TurnAction::Ground`:**
     * For deliberate `sim_core::GroundAction::AttackHex { attacker_id, target_hex }` only: perform read-only pre-checks not already covered by `GroundActionValidator` so invalid attacks reject with zero mutation and `poisoned == false` (all four surface as `FowErrorCode::SimCoreError`; `From<GroundError> for FowError` converts `GroundErrorCode::PreconditionFailed` to `FowErrorCode::SimCoreError`): (a) `world.hex_id(target_hex)` yielding `target_hex_id`, (b) live attacker (`world.entities().ground_units.get(&attacker_id)`) and defender (`world.ground_unit_at(target_hex_id)` -> `world.entities().ground_units.get(defender_id)`) `strength_bps > 0`, (c) `world.static_scenario().effective_ground_stats(&unit.unit_type_id, unit.refit_tier)` for both attacker and defender, and (d) `world.static_scenario().weather_zone_for_slot(target_static.weather_zone)` (where `target_static` is `world.static_scenario().static_hex(target_hex_id)`) present in `world.diplomacy_weather().weather_zones`. Only after pre-checks pass, call `naval_and_air_ops::resolve_ground_attack_support(world, target_hex_id)` (recording support events and combat reports first), execute `ground_and_supply::execute_ground_action`, and **unconditionally** call infallible `naval_and_air_ops::clear_ground_attack_support(world)` even if either call returns `Err` (`RSK-074`, `RSK-120`), dropping partial support events/reports on `Err`.
     * For all other `GroundAction` variants (`MoveUnit` including `SurpriseEncounter` ambushes, `EntrenchUnit`, `MoveFieldHq`, `ReassignCommand`): execute `ground_and_supply::execute_ground_action` directly with zero combat support (`RSK-120`).
   * **`TurnAction::Economy`:** Execute `economy_and_production::execute_economy_action`.
   * **`TurnAction::Campaign`:** Execute `campaign_and_events::execute_campaign_action` and wrap its raw `Vec<DomainEvent>` per §2.3.
   * **`TurnAction::NavalAir`:** Execute `naval_and_air_ops::execute_naval_air_action` (`AmphibiousAssault` manages its own support internally).
3. **Same-Closure Post-Action Routing:**
   * **Facility Reconciliation (`RSK-011`):** Delegate all `HexCaptured` events emitted by `Ground`, `Campaign`, or `NavalAir` actions to §2.3.4 Item 1 (multiple effects flipping the same hex inside one `RespondDecision` reconcile once against the final live owner).
   * **Campaign Supply Refresh:** Apply §2.3.4 Item 3 for `TurnAction::Campaign` only (`Ground` and `NavalAir` actions never recompute supply mid-turn per §3.3).
   * **`NationCapitulated` Absence on `RespondDecision`:** Verified directly against `crates/campaign_and_events/src/events.rs` (`apply_single_event_effect`) and `actions.rs` (`execute_respond_decision_action`): all 11 `sim_core::EventEffect` variants (`SetBelligerent`, `DeclareWar`, `AlignMinor`, `SpawnMinorNation`, `TransferHexes`, `SpawnUnit`, `AdjustMorale`, `AdjustMobilization`, `SetDecisionFlag`, `GrantResources`, `TriggerVictory`) lack any capitulation effect, so `CampaignAction::RespondDecision` cannot emit `DomainEvent::NationCapitulated` mid-action; capitulation runs strictly via `evaluate_capitulations` at turn boundaries.
4. **Sequence Increment & Headline Ordering:** Advance `world.advance_action_seq()` once on success, prioritize headline events (§2.3.5), and return `(events, combat_reports)`.

**Write-Fence & Poison Latch (`apply_action`):** `poisoned` remains `false` strictly for pre-closure guards (including `CompositeActionValidator` returning `ApplyActionError::Validation`), Step 1's `action_seq < u64::MAX` check, `AttackHex`'s four read-only pre-checks, and `NavalAirErrorCode::PreconditionFailed` strictly from `resolve_ground_attack_support` (its entry checks and strictly read-only `Sortie::fly` execute before `commit_air_support`, the sole `WorldState` write path inside `resolve_ground_attack_support`). Unconditionally latch `poisoned = true` on any non-`PreconditionFailed` error from `resolve_ground_attack_support`, any `Err` from `execute_ground_action`, `execute_economy_action`, `execute_campaign_action`, or `execute_naval_air_action`, any Step 3–4 error (`reconcile_captured_facility`, `recompute_supply`, `world.advance_action_seq`), and any post-closure `FowSession::execute_action` error returned after the closure returned `Ok`.

*(`sim_core::EventEffect::TriggerVictory` inside `RespondDecision` declares victory immediately and causes `FowSession` to auto-exit `TurnExecutionStage::Stage2Strategic` to `TurnExecutionStage::LiveExecution`.)*

#### 2.3.3 Turn Completion Lifecycle (`SimulationEngine::end_turn`)

Enforce pre-entry guard precedence in exact order before calling `FowSession::complete_turn` (mapping codes to `FowErrorCode` per §2.4): (1) `self.is_poisoned()` → `FowErrorCode::SimCoreError`, (2) `self.session.victor().is_some()` → `FowErrorCode::MatchEnded`, (3) `self.session.stage() == TurnExecutionStage::Stage2Strategic` → `FowErrorCode::StageViolation`, (4) `self.session.world_epoch().checked_add(2).is_none()` → `FowErrorCode::IntegerOverflow` (zero mutation, `poisoned == false`), where `world_epoch` is `FowSession`'s unhashed monotonic mutating-closure counter outside `WorldStateHash` (`0` initially, `+1` per closure). Checking `+2` guarantees round rollover holds epoch headroom for both phases even if Step 1 or Step 3 capitulates remaining powers in the round.

**Write-Fence & Poison Latch (`end_turn`):** `poisoned` remains `false` strictly for pre-entry guards (2)–(4) and pre-closure `FowSession::complete_turn` rejections. Unconditionally latch `poisoned = true` on any `Err` from Phase A Steps 1–10 (including `resolve_expired_pending_decisions`), any post-closure `FowSession::complete_turn` error returned after the closure returned `Ok`, and any Phase B error (since Phase A already committed Turn `T+1`). Any early-victory exit via Step 11 runs §2.3.5 headline-event prioritization and returns immediately.

**Phase A — Turn `T` Completion (`FowSession::complete_turn`):** Runs strictly for Turn `T` (Steps 1–7, plus Step 10 iff same-round) while `completed_side_id: SideId`'s (`completed_side: PlayableSide`'s scenario identifier) transient reveals remain active. `FowSession::complete_turn` enforces `victor.is_none()` and `stage != Stage2Strategic`, ingests Turn `T` events/combat reports, snapshots `completed_side_id`'s logs stamped with `completed_turn`, and computes `is_last_active_power_on_side` internally to clear `completed_side_id`'s transient reveals and log buffer afterward (matching `GroundSliceEngine`'s `ground_and_supply::PHASE_SIDE_HALF_TRANSIENT_CLEAR` boundary per `RSK-067`, `RSK-073`, `RSK-121`):

| Step | Phase / Trigger Condition | Authoritative Calls & Short-Circuit Rules |
| :-: | :--- | :--- |
| **1** | End of `completed_power`'s turn (`victor.is_none()` and `completed_power` active — defensive guard for checkpoint/fixture worlds) | Call `campaign_and_events::resolve_expired_pending_decisions(world, &completed_power)`, then run §2.3.4 reconciliation. **If `victor.is_some()`, exit via Step 11.** |
| **2** | Precondition: `victor.is_none()`; `completed_power` active (same defensive guard as Step 1; Step 1 decision expiry cannot capitulate `completed_power` per §2.3.2 Step 3) | Call `economy_and_production::advance_power_production_queue(world, &completed_power)`. |
| **3** | Precondition: `victor.is_none()` | Call `campaign_and_events::evaluate_capitulations(world)`, run §2.3.4 reconciliation, and call `campaign_and_events::evaluate_victory(world, false)`. **If `victor.is_some()`, exit via Step 11** (skipping convoys and `advance_turn`). |
| **4** | Cursor probe & end-of-round trigger (precondition: `victor.is_none()`) | Call `ground_and_supply::compute_next_turn_cursor(world)` once. If `Ok(cursor)` with `cursor.turn == completed_turn`, skip convoys and pass `next_cursor = cursor` to Step 5. If `Ok(cursor)` with `cursor.turn > completed_turn` **or** `Err(GroundErrorCode::MaxRoundsReached)` (including `max_rounds == u32::MAX`), run strictly in order: (a) `naval_and_air_ops::resolve_convoy_operations(world)` (forwarding both `outcome.events` and `outcome.combat_reports`), (b) `economy_and_production::resolve_convoy_routes(world)` (emits no `DomainEvent`s or combat reports to forward; discards telemetry per §3.3), (c) `campaign_and_events::evaluate_victory(world, true)` while `world.turn_meta().turn` is still `completed_turn` (evaluating `max_rounds` `VP` tiebreak before Step 6's `run_land_turn_transition` invokes `WorldState::advance_turn`). **If `victor.is_some()`, exit via Step 11** (`MaxRoundsReached` always triggers victory here). For the unreachable `Err(MaxRoundsReached)` + `victor.is_none()` exhaustive match arm, return a fatal `FowErrorCode::SimCoreError` directly per §2.4 (do **not** forward `MaxRoundsReached` through `From<GroundError> for FowError`, which maps to `FowErrorCode::MatchEnded`). Otherwise pass `next_cursor = cursor` to Step 5. |
| **5** | Side-half interdiction expiry (precondition: `victor.is_none()`) | If `next_cursor.active_side != completed_side` or `next_cursor.turn > completed_turn` (start of a new side half), call `naval_and_air_ops::expire_air_interdiction(world, next_cursor.active_side)` **before** Step 6 recomputes supply. |
| **6** | Canonical land transition (`RSK-067`; precondition: `victor.is_none()`) | Call `ground_and_supply::run_land_turn_transition(world, &next_cursor)` (calls `WorldState::advance_turn`, clears `sim_core::CombatSupportInput` via `clear_combat_support`, refreshes `next_cursor.active_power` readiness, rolls round-start weather iff `next_cursor.turn > completed_turn`, and recomputes full-map supply). |
| **7** | Entering power mission expiry (precondition: `victor.is_none()`) | Call `naval_and_air_ops::expire_power_missions(world, &next_cursor.active_power)`. |
| **10 (same-round)** | Iff `next_cursor.turn == completed_turn` (precondition: `victor.is_none()`) | Call `economy_and_production::start_power_economy_turn(world, &next_cursor.active_power)`. *(Deferred to Phase B on round rollover so Round `T+1` Step 8 runs first.)* |
| **11** | Turn `T` closure exit (also entered by every early victory short-circuit in Steps 1, 3, and 4) | Prioritize Turn `T` emitted events per §2.3.5 and return `(events, combat_reports)`. |

**Phase B — Round `T+1` Start (`FowSession::mutate_world`):** Immediately after Phase A returns, **iff `result.next_turn > result.completed_turn && self.session.victor().is_none()`**, invoke Round `T+1` Steps 8–11 inside `self.session.mutate_world` (so expired Round `T` transient reveals are already cleared and Round `T+1` events populate `Allies`, `Axis`, and active neutral Turn `T+1` logs—isolated non-belligerent neutral `MinorNation` `SideId`s holding allocated `FowSession` log buffers, distinct from pre-war `belligerent == false` `MajorPower`s sharing `Allies` or `Axis` logs—instead of being misattributed or wiped by `complete_turn`):

| Step | Phase / Trigger Condition | Authoritative Calls & Short-Circuit Rules |
| :-: | :--- | :--- |
| **8** | Round-start campaign events (strictly once per round per §3.3) | Reuse §2.3.1 Step 2 only (`evaluate_campaign_events`, §2.3.4 reconciliation, and gated `evaluate_capitulations` + §2.3.4 + `evaluate_victory(world, false)` iff `victor.is_none()`). **If `victor.is_some()`, exit via Step 11.** |
| **9** | Capitulated-power skip loop (precondition: `victor.is_none()`, only reachable if Step 8 capitulated the entering power) | Initialize `(cursor_turn, cursor_side)` from the **post-Step-6** cursor values (never `completed_turn`/`completed_side`). While `world.turn_meta().active_power` is capitulated and `victor.is_none()`, compute `next_cursor = compute_next_turn_cursor(world)`, re-run Step 5's `expire_air_interdiction` check against `(cursor_turn, cursor_side)`, run Step 6 `run_land_turn_transition(world, &next_cursor)`, update `(cursor_turn, cursor_side)` from `next_cursor`, and run Step 7 `expire_power_missions(world, &next_cursor.active_power)`. Because `victor.is_none()` guarantees at least one surviving power per side, this loop strictly terminates within Round `T+1` without re-rolling weather or re-running Step 8. |
| **9b** | Transferred-minor refresh (precondition: `victor.is_none()`, Step 8 emitted any `sim_core::DomainEvent::MinorAligned` targeting the current `active_power`, and Step 9 did **not** run `run_land_turn_transition` for `active_power`) | Call `world.refresh_power_turn_readiness(&active_power)` and `naval_and_air_ops::expire_power_missions(world, &active_power)` so minors transferred from a power capitulated in Step 8 do not enter Round `T+1` spent or with stale Round `T` directives/convoy missions. |
| **10 (rollover)** | Entering power economy & `R&D` tick (precondition: `victor.is_none()`) | Call `economy_and_production::start_power_economy_turn(world, &active_power)`. |
| **11** | Round `T+1` closure exit (also entered by Step 8 early victory short-circuit) | Prioritize Round `T+1` emitted events per §2.3.5 and return `((), events, Vec::new())`. |

**Post-Phase-B `fog_of_war::EndTurnResult` Fields (all 9):** The 6 Turn `T` snapshot fields (`completed_turn`, `completed_power`, `completed_side_id`, `transient_reveals_cleared`, `turn_event_log`, `combat_reports`) remain Round `T` snapshots. The 3 next-turn cursor fields (`next_turn`, `next_active_side`, `next_active_power`) are refreshed from the post-Step-9 session cursor before returning `Ok(result)`. `EndTurnResult` carries no `victor`, `state_hash`, or `fow_view` fields; callers inspect `SimulationEngine::victor()`, `state_hash()`, and `active_fow_view()` for post-Phase-B state (including Step 8 victory).

**Campaign Event Cadence Rule:** `evaluate_campaign_events` runs strictly once per round (§2.3.1 / §2.3.3 Phase B Step 8), before any major power's `Stage2Strategic` phase (rationale in §3.3).

#### 2.3.4 Cross-Domain Reconciliation Sequence (`RSK-011`, `RSK-133`)

Whenever a campaign event pass, decision timeout, or capitulation pass completes inside a closure:

1. **Facility Reconciliation (`HexCaptured`):** Collect distinct captured `HexId`s with `port_level > 0` or `airfield_level > 0` in ascending `HexId` order. For each hex whose live `WorldState` owner is `Some(live_owner)` (skipping `owner.is_none()`), call `naval_and_air_ops::reconcile_captured_facility(world, hex_id, &live_owner)` (note: the realized `naval_and_air_ops` signature drops `old_owner` compared to `architecture_brief.md`'s conceptual `(hex, old_owner, new_owner)` sketch) and append its attributed `FacilityReconciled` events. *(Works after victory as well as before, preserving facility conservation even if an earlier effect declared victory.)*
2. **Capitulation Cleanup (`NationCapitulated`):** For each capitulated nation emitted in the step:
   * If `victor.is_none()`, call `economy_and_production::prune_capitulated_production_orders(world, &nation)`.
   * If the nation is a `NationId::Major { id }`, defensively call `naval_and_air_ops::expire_power_missions(world, &id)`.
   * *(Frozen `campaign_and_events::evaluate_capitulations` has already disbanded `id`'s forces—and capitulating minor nations' forces—and transferred surviving minors, with migrated production queues and existing missions intact, to `new_controller` via `sim_core::DomainEvent::MinorAligned` per `DEC-088` before emitting `NationCapitulated`. Transferred minors' missions therefore expire on `new_controller`'s next turn-start Step 7, or immediately in Phase B under Step 9b if transferred to the entering `active_power`.)*
3. **Supply Recomputation:** Always call `ground_and_supply::recompute_supply(world)` whenever `victor.is_none()` and either the step emitted any `HexCaptured`, `WarEntered`, `MinorAligned` (including surviving-minor transfer during capitulation), `MinorSpawned`, or `NationCapitulated` event, or a campaign-effect pass (`evaluate_campaign_events`, `resolve_expired_pending_decisions`, or `CampaignAction::RespondDecision`) increased `world.entities().ground_units.len()` (capturing `sim_core::EventEffect::SpawnUnit`, which emits zero `DomainEvent`s)—omitting it solely if a later phase in the same closure **unconditionally** runs `run_land_turn_transition` with zero intervening victory short-circuits (so `end_turn` Steps 1, 3, and 8 always recompute supply when triggered).

#### 2.3.5 Headline-Event Log Prioritization

`fog_of_war::FowSession` retains the first `MAX_TURN_EVENT_LOG_ENTRIES` (`4_096`) entries per side per turn in a cross-closure drop-newest `SideLogBuffer` (and likewise caps `CombatReportLog` at `MAX_COMBAT_REPORTS_PER_TURN`, `1_024`, per side per turn outside hashed checkpoints; `RSK-076`). Before returning `(events, combat_reports)` from **any** `FowSession` closure exit (`TurnEngine::new`, `apply_action`, and every normal or early-victory exit in `end_turn` Phase A and Phase B), `turn_engine` stably partitions the `Vec<fog_of_war::AnnotatedDomainEvent>` using the single negation predicate `!matches!(annotated.event, sim_core::DomainEvent::HexCaptured { .. })`, placing every non-`HexCaptured` headline event ahead of bulk `DomainEvent::HexCaptured` entries while preserving exact relative order within each group.

**Scope of guarantee:** Per-closure partitioning ensures headline events precede `HexCaptured` entries emitted *within the same closure* while `SideLogBuffer` headroom remains; it cannot override `FowSession`'s cross-closure drop-newest `4_096`-entry cap across a full side-half. Callers requiring guaranteed terminal or per-action event awareness must inspect `ApplyActionResult.events`, `SimulationEngine::victor()`, and `FowView` diplomacy state rather than relying solely on `TurnEventLog`.

### 2.4 Error Taxonomy

All errors are closed, strictly non-reflecting (static `&'static str` templates, never embedding entity IDs, coordinates, side IDs, or private strings). Synthesized `fog_of_war::FowError` values are constructed directly via `pub` fields (`FowError { code, message }`) with static templates.

| Type | Variants / Fields | Meaning |
| :--- | :--- | :--- |
| `TurnEngineErrorCode` | `MatchEnded`, `PreconditionFailed`, `IntegerOverflow`, `SessionPoisoned`, `SimCoreError`, `Fow(fog_of_war::FowErrorCode)` | Closed 6-variant domain-agnostic failure classification for `TurnEngine` constructors, read helpers, and `TurnEngine::world`/`victory_points` poisoned-session guards (for `SimulationEngine`, see §2.2.2). Errors from `ground_and_supply::GroundError`, `economy_and_production::EconomyError`, `campaign_and_events::CampaignError`, and `naval_and_air_ops::NavalAirError` inside `FowSession::mutate_world` convert via their respective `From<...> for FowError` implementations and surface under `Fow(FowErrorCode)`. |
| `TurnEngineError` | `{ code: TurnEngineErrorCode, message: &'static str }` | Error returned by `TurnEngine::new`, `from_scenario`, `from_static_scenario`, `world`, and `victory_points`. |
| `ReplayStepError` | `Initialization(TurnEngineError)`, `Validation(fog_of_war::ValidationError)`, `Engine(fog_of_war::FowError)` | Root cause of a failed step in action-only replay (`ApplyActionError::{Validation, Engine}` maps directly to `ReplayStepError::{Validation, Engine}`; `begin_stage2`/`finish_stage2`/`end_turn` map to `Engine`). |
| `ReplayError` | `{ step_index: usize, cause: ReplayStepError }` | Error returned by `replay_steps` and `replay_from_static_scenario`, identifying the 0-based failing step index. |

### 2.5 System Invariants

| Invariant ID | Rule & Core Invariant Traceability |
| :--- | :--- |
| **INV-1** | **Deterministic Hashing & Land-Only Parity (`CINV-1`):** Identical scenario + `match_seed` + `ReplayStep` sequences produce bit-identical `sim_core::WorldStateHash` values across native Rust, `wasm32-unknown-unknown`, and action-only replay without invoking AI or tactical controllers. On land-only scenarios with non-land domains inert (no mines, military factories, `VP`/mobilized manpower gain, active tech affinity/progress, production queues, convoy routes, campaign events, ships, or air wings, and no capitulation/victory trigger), `TurnEngine` and `ground_and_supply::GroundSliceEngine` produce bit-identical `WorldStateHash` values after initialization, every action, and every `end_turn` (`RSK-067`, `RSK-070`, `RSK-073`, `RSK-121`; `world_epoch` is unhashed). |
| **INV-2** | **Sole `FowSession` Projection, Observer Gating & Intra-Closure Log Priority (`CINV-2`):** Every player view, render slice, log, and terminal-only live observer query routes strictly through `FowSession` with zero duplicated filtering/validation, keeping turn logs turn-cleared outside hashed checkpoints and partitioning headline events ahead of bulk `HexCaptured` within each closure while `SideLogBuffer` headroom remains (§2.2.2, §2.3.5, §2.7). |
| **INV-3** | **4-Domain Validation, Stage 2 Freeze, Atomic Rejection & Poison Latch (`CINV-4`):** All four domain validators mount into `CompositeActionValidator` with zero-mutation pre-write rejection, single `action_seq` increment per committed `apply_action`, `Stage2Strategic` freeze compliance, and fail-closed `SessionPoisoned` latching per the §2.3.2–§2.3.3 write-fences (§2.2.1, §2.2.2, §2.3.2, §2.3.3). |
| **INV-4** | **Cross-Domain Ownership & Facility Conservation (`CINV-6`):** Every `HexCaptured` port or airfield reconciles via `reconcile_captured_facility` in ascending `HexId` order against live ownership in the same closure, every `NationCapitulated` completes cleanup and supply recomputation per §2.3.4, and ships never duplicate between ports and Task Forces. |
| **INV-5** | **Viewport-Bounded Rendering & Revision Passthrough (`CINV-8`):** `render_slice` and `observer_render_slice` forward directly to `FowSession` without full-map iteration, preserving per-side monotonic `state_revision` and dirty-chunk revision stamps (`RSK-046`). |
| **INV-6** | **Deliberate Combat Support & Surprise Isolation (`RSK-074`, `RSK-120`):** Only deliberate `AttackHex` resolves close air support and shore bombardment after fallible pre-checks, clearing `combat_support` unconditionally afterward, while `SurpriseEncounter` never invokes support and `AmphibiousAssault` manages its own (§2.3.2). |
| **INV-7** | **Phase Cadence, Victory Short-Circuiting & Non-Reflecting Errors:** Phase ordering, round-rollover closure splitting, `victor.is_none()` short-circuits (all routed through §2.3.5), `max_rounds` tiebreak prior to `advance_turn`, and static non-reflecting errors follow §2.3.1–§2.3.4 and §2.4 verbatim. |
| **INV-8** | **Pure-Rust Hygiene & Upstream Contract Preservation:** `crates/turn_engine` satisfies §2.1 packaging constraints, compiles warning-free (`-D warnings`) on native and `wasm32-unknown-unknown`, passes `cargo fmt --all -- --check` and `RUSTDOCFLAGS=-D warnings cargo doc`, forbids panics/unwraps/slicing in production code, and keeps `PROTOCOL_ABI_VERSION` (emitted by `crates/xtask` into `packages/protocol-types` and `crates/tactical_executor/src/protocol_abi.rs`), generated output under `cargo run -p xtask -- check`, upstream crates, and `packages/**` unchanged. |

### 2.6 External Versions

Pinned to the local workspace `rust-toolchain.toml` (`1.100.1`, Edition `2024`, including `wasm32-unknown-unknown`); zero external HTTP APIs, SDKs, or models (pure-Rust offline library crate).

### 2.7 Trust Boundaries & Caller Authorization

* **Untrusted Inputs:** `sim_core::ScenarioBundle`, `sim_core::TurnAction`, and `ReplayStep` inputs are treated as untrusted and validated fail-closed via `WorldState::from_scenario`, `fog_of_war::CompositeActionValidator`, and `FowSession` guards. Zero credentials, tokens, or personally identifiable information cross `turn_engine` (`CINV-3`).
* **Tier 1 — Gameplay, AI & Validation Consumers:** `tactical_executor` and `standard_ai`'s strategic planner operate strictly through `&dyn SimulationEngine` / `&mut dyn SimulationEngine`. Tier 1 callers must not treat `validate_action` as a liveness check and must abort permanently on `FowErrorCode::SimCoreError` from other fallible `SimulationEngine` methods (see §2.2.2).
* **Tier 2 — Match-Lifecycle Host Owners:** `wasm_bridge`'s live match handle owner, `standard_ai`'s native batch runner, and `match_protocol` access safe match-lifecycle APIs (`TurnEngine::from_scenario`, `TurnEngine::from_static_scenario`, `TurnEngine::is_poisoned`, public-scoreboard `CINV-2`-safe `TurnEngine::victory_points`, `replay_steps`, and `replay_from_static_scenario`), while routing all gameplay, view, and observer calls strictly through `SimulationEngine`. Poisoned-engine terminal rules and recovery apply per §2.2.2.
* **Tier 3 — Privileged Persistence & Test-Fixture APIs (`CINV-2`, `RSK-134`):** `TurnEngine::world()` (fallible, `SessionPoisoned`-gated—including inspecting ground truth on the `TurnEngine` returned by `replay_from_static_scenario()`), `TurnEngine::from_world_unmodified()`, and `TurnEngine::new()` expose or ingest unmasked ground-truth `WorldState` (including unspotted entities, hidden stockpiles/decisions, transient reveals, and `action_seq`) and are authorized strictly for `match_protocol` (checkpoints, resume, `ReplayObserverSession` minting) and test fixtures, with matching `CINV-2`/`RSK-134` rustdoc notices. (`TurnEngine::session()` is not part of the public API.)

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope
* `crates/turn_engine` implementation and workspace registration per §2.1–§2.4.
* Verification suites per §4.3.1.

### 3.2 Explicit Non-Goals
* **Save Containers, `PBEM` Bundles, `LRU` Keyframes & Replay Observer Minting:** Owned exclusively by `match_protocol`. `turn_engine` does not serialize save files, compute hash chains, cache keyframes, or mint `fog_of_war::ReplayObserverSession`.
* **Strategic AI / Fallback Policy & Multi-Core Batch Driver:** Owned exclusively by `standard_ai`.
* **Packaging, WebAssembly Exports & Upstream Crates:** Governed by §2.1 (`wasm_bridge` and `xtask` own `WASM`/codegen exports and `PROTOCOL_ABI_VERSION`).
* **New Gameplay Mechanics:** Zero new combat, supply, economic, diplomatic, or naval/air formulas; all rules delegate to `ground_and_supply`, `economy_and_production`, `campaign_and_events`, and `naval_and_air_ops`.

### 3.3 Deferred Options

| Option | Decision | Rationale |
| :--- | :--- | :--- |
| Running `evaluate_campaign_events` once per power turn vs. once per round | **Deferred / Rejected per-power-turn; adopted once per round** | Running once per round keeps `one_shot == false` recurring events independent of surviving major-power count and guarantees every newly registered pending decision stays open for its owning power's `Stage2Strategic` phase before `resolve_expired_pending_decisions` runs at end of turn. |
| Mid-turn `recompute_supply` after `GroundAction` / `NavalAirAction` captures | **Deferred / Rejected** | `GroundSliceEngine::apply_action` does not recompute supply mid-turn; matching that behavior preserves bit-exact `GroundSliceEngine` parity (`RSK-067`) and avoids `O(H)` supply passes on every unit move, while still refreshing supply on `CampaignAction` diplomatic/territory shifts and every turn transition. |
| Player-facing `DomainEvent` for surviving allied forces lost aboard a capitulating ally's Task Force | **Deferred post-v1** | Preserves frozen `sim_core::DomainEvent` and `PROTOCOL_ABI_VERSION`; `campaign_and_events` already enforces `CINV-6` disbandment cleanly. |
| Exposing per-phase telemetry getters (`economy_and_production::PowerEconomyTickReport`, `economy_and_production::ProductionQueueTickReport`, `economy_and_production::ConvoyPhaseReport`) on `TurnEngine` | **Deferred** | All authoritative state changes are already observable through `FowView`, `TurnEventLog`, `CombatReportLog`, and `WorldState`; adding transient non-`SimulationEngine` report buffers is speculative and unnecessary for v1. |
| Linking `CampaignAction::DeclareWar` orders to scenario decision flags | **Deferred / Out of scope for `turn_engine`** | `turn_engine` is strictly rule-free and delegates `DeclareWar` directly to `campaign_and_events::execute_campaign_action` followed by facility/supply reconciliation. Linking manual war declarations to authored decision flags (e.g., preventing a later prompt such as `german_eastern_decision`) belongs in `campaign_and_events` or scenario condition rules. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [x] | `crates/turn_engine/Cargo.toml` | unit, linter |
| [x] | `TurnEngine` | unit, linter |
| [x] | `SimulationEngine` implementation for `TurnEngine` | unit, linter |
| [x] | Action-only replay API (`ReplayStep`, `ReplayOutcome`, `replay_steps`, `replay_from_static_scenario`) | unit, linter |
| [x] | Error taxonomy (`TurnEngineError`, `TurnEngineErrorCode`, `ReplayError`, `ReplayStepError`) | unit, linter |
| [x] | Root `Cargo.toml` workspace registration | linter |

### 4.2 Invariant & Requirement Coverage Table

All requirements and invariants below are verified via deterministic assertions.

| Requirement / Invariant | Primary Verification Tier |
| :--- | :--- |
| **G-1** | `unit` |
| **G-2** | `unit` |
| **G-3** | `unit` |
| **G-4** | `unit` |
| **G-5** | `unit` |
| **G-6** | `unit` |
| **G-7** | `unit` |
| **INV-1** | `unit` |
| **INV-2** | `unit` |
| **INV-3** | `unit` |
| **INV-4** | `unit` |
| **INV-5** | `unit` |
| **INV-6** | `unit` |
| **INV-7** | `unit` |
| **INV-8** | `linter` |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **Native unit & integration tests:** `cargo test -p turn_engine` covering:
   * `fog_of_war::testkit::run_simulation_engine_conformance_suite` with `supports_economy = true`, `supports_campaign = true`, `supports_naval_air = true`;
   * `TurnEngine::new` fresh Turn-1 preconditions (rejecting `turn != 1`, `action_seq != 0`, non-`Allies` side, non-first active `Allies` power, and `max_rounds == 0` with `PreconditionFailed`) and `from_world_unmodified` empty-log checkpoint wrapping;
   * land-only multi-turn hash parity against `ground_and_supply::GroundSliceEngine` across initialization, actions, side-half transient-reveal clears, and round rollovers;
   * deliberate `AttackHex` `CAS`/shore-bombardment setup, support-before-combat report ordering, pre-checked invalid `AttackHex` zero-mutation rejection (`is_poisoned() == false`), unconditional `combat_support` clearing (including error paths), fail-closed `SessionPoisoned` latch covering `AttackHex`, post-write `PreconditionFailed` in `apply_action` (e.g., `MoveUnit` ambush or `RespondDecision`) and `end_turn` Step 1, and a non-`AttackHex` / Step 3 post-write fault (asserting `is_poisoned() == true` and `world()` returns `SessionPoisoned`), `SurpriseEncounter` support isolation, and `AmphibiousAssault` single-support resolution;
   * `HexCaptured` facility reconciliation across `GroundAction`, `CampaignAction::RespondDecision` (including double-flipped hex in one pass during `Stage2Strategic`), `AmphibiousAssault`, and `evaluate_capitulations` (verifying deduplicated ascending `HexId` order and `owner.is_none()` skip);
   * `NationCapitulated` queue pruning, defensive `expire_power_missions(world, &id)` call, surviving-minor `MinorAligned` transfer (verifying transferred minors retain existing missions until `new_controller`'s next turn-start Step 7, or expire immediately in Phase B under Step 9b when transferred to the entering `active_power`), Round `T+1` Step 8 capitulation transferring a spent minor with active directives to the entering `active_power`, supply recomputation, `sim_core::EventEffect::SpawnUnit` adjacent to an empty supply hex refreshing `hex.supply_level` in Turn-1 init, Phase B Step 8, and `RespondDecision`, capitulated-power turn skipping (including Turn-1 and round-start event capitulating the entering power), and `> 4_096`-hex capitulation (including early-victory Step 3 short-circuit) verifying non-`HexCaptured` headline events survive intra-closure partitioning while `SideLogBuffer` headroom remains;
   * round-rollover closure splitting (`complete_turn` + `mutate_world`): Round `T+1` start-of-round events survive in `Allies`, `Axis`, and isolated non-belligerent neutral `MinorNation` `SideId` Turn `T+1` `turn_event_log()`s, are absent from Turn `T`'s `EndTurnResult.turn_event_log`, do not observe expired Round `T` transient reveals, verify post-Phase-B `EndTurnResult` cursor/snapshot fields alongside `SimulationEngine::victor()`, `state_hash()`, and `active_fow_view()` when Step 8 triggers victory, and verify `world_epoch.checked_add(2)` exhaustion (`u64::MAX - 2` pass vs. `u64::MAX - 1` and `u64::MAX` reject) via unit tests on `turn_engine`'s pure epoch-headroom pre-check guard without modifying frozen `crates/fog_of_war`;
   * `sim_core::EventEffect::TriggerVictory` during Turn-1 initialization (`TurnEngine::new`) and Step 1 expired pending decisions (mid-round and end-of-round), plus `Stage2Strategic` `TriggerVictory` auto-exit to `TurnExecutionStage::LiveExecution`;
   * round-end convoy phase ordering (`resolve_convoy_operations` before `resolve_convoy_routes`), side-half `expire_air_interdiction` before supply recomputation, power-start `expire_power_missions`, round-start once-per-round `evaluate_campaign_events` vs. end-of-turn `resolve_expired_pending_decisions`, and `max_rounds` `VP` tiebreak (including `max_rounds == u32::MAX`) occurring while `turn == max_rounds` without calling `advance_turn`;
   * post-victory `observer_view` / `observer_render_slice` unlock (and pre-victory `ObserverNotAllowed`), `victory_points()` mid-campaign (outside `Stage2Strategic`), `Stage2Strategic` `StageViolation` rejection, `SessionPoisoned` rejection, and post-victory reads, `action_seq == u64::MAX` overflow guard, and non-reflecting error checks;
   * generic action-only replay (`replay_steps<E: SimulationEngine>`, `replay_from_static_scenario`) reproducing exact per-turn and final `WorldStateHash` across Stage-2-framed and direct turns (and `GroundSliceEngine`), verifying forward-only partial mutation and exact failing `step_index` on invalid steps;
   * multi-domain soak test driving `TurnEngine` with `tactical_executor` (`[dev-dependencies]` only) across ground, economy, campaign, naval, and air turns asserting `CINV-6` ship/entity conservation and deterministic replay parity.
2. **WebAssembly parity:** `cargo test --target wasm32-unknown-unknown -p turn_engine` asserting bit-identical canonical `WorldStateHash` against recorded native multi-domain replay output.
3. **Static lint, formatting & docs:** `cargo fmt --all -- --check`, `cargo clippy -p turn_engine --all-targets -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p turn_engine --lib -- -D warnings`, `RUSTDOCFLAGS=-D warnings cargo doc -p turn_engine --no-deps`.
4. **Workspace & contract preservation:** Full workspace `cargo test` across `default-members`, `cargo run -p xtask -- check` (unchanged `PROTOCOL_ABI_VERSION` and generated output), and zero edits to existing upstream crates (§2.1) or `packages/**`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
