---
sdd_cut_archetype: module
sdd_spec_id: SPEC-turn_engine
sdd_level: COMPONENT
sdd_implements: turn_engine
sdd_impl_status: NOT_STARTED
---

# Design Specification: `turn_engine`

## 1. Problem Statement & Goals

### 1.1 Overview

`crates/turn_engine` is the pure-Rust, rule-free authoritative turn-phase orchestrator for `open-hex`. It composes `sim_core`, `fog_of_war`, and the four simulation domain crates (`ground_and_supply`, `economy_and_production`, `campaign_and_events`, and `naval_and_air_ops`) into a single `TurnEngine` implementing `fog_of_war::SimulationEngine`, plus an action-only replay runner consumed by `match_protocol`, `standard_ai`, and `wasm_bridge`.

`turn_engine` owns no gameplay formulas, no Fog-of-War projection filters, no validation rules, and no WASM bindings. It strictly mounts the four domain action validators into `fog_of_war::CompositeActionValidator`, forwards all view/projection/hashing queries to `fog_of_war::FowSession` and `sim_core`, coordinates the deterministic sequential Major Power turn-phase schedule, routes cross-domain `DomainEvent` obligations (`HexCaptured`, `NationCapitulated`, combat support wrapping, supply recomputation, and headline-event log ordering), and executes strict action-only replay.

### 1.2 Problem Statement

All four simulation domain crates implement isolated, independently tested rulesets, and `ground_and_supply::GroundSliceEngine` only executes land-only vertical-slice turns. Without a unified orchestrator:

1. No `SimulationEngine` mounts all four domain validators and executes `Ground`, `Economy`, `Campaign`, and `NavalAir` actions together under `FowSession`'s Stage 2 map freeze and live execution guarantees.
2. Cross-domain obligations—wrapping deliberate `AttackHex` with close air support and shore bombardment, reconciling captured ports and airfields after any `HexCaptured`, pruning production queues and expiring missions after `NationCapitulated`, sequencing round-end convoy combat before convoy transfers, and clearing air interdiction before supply recomputation—have no single authoritative owner.
3. End-of-round `max_rounds` victory tiebreaks, mid-turn victory short-circuiting, start-of-round campaign event cadence, and capitulated-power turn skipping are uncoordinated across domain cuts.
4. `match_protocol` and `standard_ai` have no pure-Rust full-game engine or action-only replay runner verified for bit-identical native and `wasm32` hashes, `GroundSliceEngine` land-only parity, and `fog_of_war::testkit` conformance.

### 1.3 Measurable Goals

| Goal ID | Measurable Objective |
| :--- | :--- |
| **G-1** | Deliver `TurnEngine` implementing `fog_of_war::SimulationEngine` with all four domain validators mounted, zero duplicate Fog-of-War or validation logic, and full pass of `fog_of_war::testkit::run_simulation_engine_conformance_suite`. |
| **G-2** | Execute the deterministic sequential Major Power turn lifecycle (Turn-1 initialization, per-power start/end phases, round-end convoy/victory phases, round-start events/weather, side-half interdiction and transient-reveal expiry, and capitulated-power skipping) with exact victory short-circuiting. |
| **G-3** | Enforce every cross-domain routing obligation atomically inside its enclosing `FowSession` closure: deliberate `AttackHex` combat-support wrapping (excluding `SurpriseEncounter`), `HexCaptured` port/airfield reconciliation reading live post-step hex ownership, `NationCapitulated` queue pruning and mission expiry, campaign-change supply recomputation, and headline-event log prioritization ahead of bulk `HexCaptured`. |
| **G-4** | Preserve bit-identical per-turn `sim_core::WorldStateHash` parity with `ground_and_supply::GroundSliceEngine` on land-only scenarios where non-land domains are inert, across identical action sequences and turn transitions. |
| **G-5** | Provide a fail-closed, pure-Rust action-only replay runner (`ReplayStep`, `replay_steps`, `replay_from_static_scenario`) that reconstructs exact state hashes without invoking AI or tactical controllers and reports exact failing step indices. |
| **G-6** | Verify cross-target bit-identical `WorldStateHash` determinism across native Rust and `wasm32-unknown-unknown`, plus deterministic multi-domain soak execution exercising `tactical_executor` strictly as a `[dev-dependency]`. |
| **G-7** | Enforce a closed, strictly non-reflecting error taxonomy (`TurnEngineError`, `TurnEngineErrorCode`, `ReplayError`) and zero-mutation rejection on all invalid actions, stage violations, post-victory calls, and pre-checked sequence overflows. |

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
* Production dependencies: `sim_core`, `fog_of_war`, `ground_and_supply`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops`, `thiserror`. Zero WASM bindings, zero codegen features (`schemars`/`ts-rs`), zero `HashMap`/`HashSet`, zero floating-point math, and zero edits to Cuts 1–10 crates or `packages/**`.
* Development-only dependencies: `fog_of_war` (with `features = ["testkit"]`), `tactical_executor` (strictly under `[dev-dependencies]` per `RSK-070`, `RSK-095`), and `wasm-bindgen-test` under `wasm32-unknown-unknown` dev-dependencies.

### 2.2 Public Interface Contracts

#### 2.2.1 `TurnEngine` Construction & Accessors

`TurnEngine` wraps `fog_of_war::FowSession` and a `fog_of_war::CompositeActionValidator` configured with `GroundActionValidator`, `EconomyActionValidator`, `CampaignActionValidator`, and `NavalAirActionValidator`.

| Entry Point | Signature | Observable Behavior & Error Contract |
| :--- | :--- | :--- |
| `TurnEngine::from_scenario` | `(bundle: ScenarioBundle, match_seed: u64) -> Result<Self, TurnEngineError>` | Validates `bundle` via `WorldState::from_scenario` and initializes Turn 1 via `TurnEngine::new`. |
| `TurnEngine::from_static_scenario` | `(scenario: Arc<StaticScenario>, match_seed: u64) -> Result<Self, TurnEngineError>` | Seeds `WorldState::from_static_scenario` and initializes Turn 1 via `TurnEngine::new`. |
| `TurnEngine::new` | `(world: WorldState) -> Result<Self, TurnEngineError>` | Wraps `world` in `FowSession::new` and runs the Turn-1 initialization sequence (§2.3.1) inside one `FowSession::mutate_world` closure so Turn-1 events populate per-side logs. Fails with `TurnEngineErrorCode::MatchEnded` if `world` already has a victor, or `PreconditionFailed` if `world.turn_meta().turn == 0` or the active power is unknown or capitulated. |
| `TurnEngine::from_world_unmodified` | `(world: WorldState) -> Self` | Wraps an existing or checkpoint-restored `WorldState` with zero mutation (for checkpoint resume, replay keyframes, and test fixtures). |
| `TurnEngine::session` | `(&self) -> &FowSession` | Read-only borrow of the underlying `FowSession`. |
| `TurnEngine::world` | `(&self) -> &WorldState` | Read-only borrow of the authoritative `WorldState`. Never exposes `&mut WorldState`. |
| `TurnEngine::victory_points` | `(&self) -> Result<(i64, i64), TurnEngineError>` | Read-only `(allies_vp, axis_vp)` scoreboard query delegating directly to `campaign_and_events::victory_points`. Safe mid-campaign and after victory without mutating state. |

#### 2.2.2 `fog_of_war::SimulationEngine` Forwarding Contract

`TurnEngine` implements every method of `fog_of_war::SimulationEngine` strictly by forwarding read, projection, Stage 2 lifecycle, validation, and hashing calls to `FowSession` (`RSK-068`):

* **Direct forwards (zero added logic):** `static_scenario`, `role_topology`, `turn`, `active_side`, `active_side_id`, `active_power`, `victor`, `stage`, `state_hash`, `active_fow_view`, `fow_view`, `theater_fow_slice`, `render_slice`, `stage2_validation_view`, `observer_view`, `observer_render_slice`, `turn_event_log`, `combat_reports`, `begin_stage2`, `finish_stage2`, and `validate_action` (passing the mounted 4-domain `CompositeActionValidator`).
* **Observer gating (`RSK-134`):** `observer_view` and `observer_render_slice` succeed strictly after `victor().is_some()` and return `FowErrorCode::ObserverNotAllowed` pre-victory. `TurnEngine` never constructs or exposes `fog_of_war::ReplayObserverSession`; pre-terminal replay observer handles belong exclusively to `match_protocol`.
* **Stateful orchestration methods:** `apply_action` (§2.3.2) and `end_turn` (§2.3.3).

#### 2.2.3 Action-Only Replay Interface (`RSK-034`, `RSK-133`)

| Symbol | Contract |
| :--- | :--- |
| `ReplayStep` | Pure-Rust enum (`Debug, Clone, PartialEq, Eq`) with four variants: `BeginStage2`, `FinishStage2`, `Action(TurnAction)`, and `EndTurn`. |
| `ReplayOutcome` | Pure-Rust struct (`Debug, Clone, PartialEq, Eq`) reporting `steps_applied: usize`, `final_turn: u32`, `final_active_side: PlayableSide`, `final_active_power: MajorPowerId`, `victor: Option<PlayableSide>`, and `final_state_hash: WorldStateHash`. |
| `replay_steps` | `(engine: &mut TurnEngine, steps: &[ReplayStep]) -> Result<ReplayOutcome, ReplayError>` — applies each step in slice order strictly through `SimulationEngine` methods (`begin_stage2`, `finish_stage2`, `apply_action`, `end_turn`), never invoking AI or tactical planners. Stops immediately on the first error, returning `ReplayError { step_index, cause }`. |
| `replay_from_static_scenario` | `(scenario: Arc<StaticScenario>, match_seed: u64, steps: &[ReplayStep]) -> Result<(TurnEngine, ReplayOutcome), ReplayError>` — initializes a fresh `TurnEngine::from_static_scenario`, executes `replay_steps`, and returns both the resulting `TurnEngine` (allowing callers such as `match_protocol` to inspect `engine.world()` or mint keyframes) and its `ReplayOutcome`. An initialization failure reports `step_index: 0` with `ReplayStepError::Initialization`. |

### 2.3 Authoritative Turn-Phase Schedule & Event Routing

#### 2.3.1 Turn-1 Initialization (`TurnEngine::new`)

Executed inside a single `FowSession::mutate_world` closure on a fresh Turn-1 world (where `turn == 1`, `victor.is_none()`, and `active_power` is active):

1. **Initial Land Supply:** Call `ground_and_supply::initialize_land_state` (computes Turn-1 supply without rolling Turn-1 authored weather, preserving `GroundSliceEngine` parity).
2. **Round-1 Campaign Events & Reconciliation:** Call `campaign_and_events::evaluate_campaign_events`. Run the post-event routing sequence (§2.3.4): reconcile captured facilities on `HexCaptured`, prune queues and expire missions on `NationCapitulated`, recompute supply if any ownership, diplomatic, or capitulation event fired, run `evaluate_capitulations` (plus routing/supply if any nation capitulated), and run `evaluate_victory(world, false)`.
3. **Opening Power Activation:**
   * If `victor.is_some()`, stop immediately and return prioritized events.
   * If the opening `active_power` capitulated during Step 2 (while another major power on the same side and an opposing major power survive), advance cleanly to the next surviving power in Turn 1 via `compute_next_turn_cursor` -> `run_land_turn_transition` (same turn, so Turn-1 weather is not rolled) -> `expire_power_missions`.
   * Call `economy_and_production::start_power_economy_turn` for the surviving opening `active_power`.
4. **Headline Prioritization:** Order emitted events per §2.3.5 before returning to `FowSession::mutate_world`.

#### 2.3.2 Single Action Execution (`SimulationEngine::apply_action`)

Executed inside `FowSession::execute_action(&self.validator, action, |world| ...)`:

1. **Sequence Headroom Pre-Check:** Verify `world.turn_meta().action_seq < u64::MAX`; otherwise fail with `FowErrorCode::IntegerOverflow` and zero mutation.
2. **Domain Dispatch:**
   * **`TurnAction::Ground`:**
     * For deliberate `GroundAction::AttackHex { target_hex, .. }` only: resolve `target_hex_id`, call `naval_and_air_ops::resolve_ground_attack_support(world, target_hex_id)` (recording support events and combat reports first), execute `ground_and_supply::execute_ground_action`, and **unconditionally** call `naval_and_air_ops::clear_ground_attack_support(world)` whether ground execution succeeded or returned an error (`RSK-074`, `RSK-120`).
     * For all other `GroundAction` variants (`MoveUnit` including `SurpriseEncounter` ambushes, `EntrenchUnit`, `MoveFieldHq`, `ReassignCommand`): execute `ground_and_supply::execute_ground_action` directly with zero combat support (`RSK-120`).
   * **`TurnAction::Economy`:** Execute `economy_and_production::execute_economy_action`.
   * **`TurnAction::Campaign`:** Execute `campaign_and_events::execute_campaign_action` and annotate returned events via `campaign_and_events::annotate_campaign_events`.
   * **`TurnAction::NavalAir`:** Execute `naval_and_air_ops::execute_naval_air_action` (`AmphibiousAssault` manages its own support internally).
3. **Same-Closure Post-Action Routing:**
   * **Facility Reconciliation (`RSK-011`):** For every distinct `HexCaptured` event emitted by `Ground`, `Campaign`, or `NavalAir` actions whose hex has a port or airfield, read the hex's live post-step owner and call `naval_and_air_ops::reconcile_captured_facility(world, hex_id, &live_owner)`, appending its already-attributed `FacilityReconciled` events. (If multiple effects inside one `RespondDecision` flip the same hex, reconciling once against the final live owner handles double-flips cleanly.)
   * **Campaign Supply Refresh:** Only when a `TurnAction::Campaign` emitted at least one `HexCaptured`, `WarEntered`, `MinorAligned`, or `MinorSpawned` event and `victor.is_none()`, call `ground_and_supply::recompute_supply(world)` inside the same closure so newly allied, spawned, or transferred territory has up-to-date supply immediately. `Ground` and `NavalAir` actions do not recompute supply mid-turn, preserving `GroundSliceEngine` parity.
4. **Sequence Increment & Headline Ordering:** Advance `world.advance_action_seq()` once on success, prioritize headline events (§2.3.5), and return `(events, combat_reports)`.

*(Note: Capitulation evaluation runs at turn boundaries rather than mid-action so Stage 2 map freezing is never violated by mid-Stage-2 disbandments and `GroundSliceEngine` parity holds on mid-turn captures; `EventEffect::TriggerVictory` inside `RespondDecision` already declares victory immediately and causes `FowSession` to auto-exit `Stage2Strategic`.)*

#### 2.3.3 Turn Completion Lifecycle (`SimulationEngine::end_turn`)

Executed inside `FowSession::complete_turn(|world| ...)` (which guarantees `victor.is_none()` and `stage != Stage2Strategic` before entry, ingests returned events and combat reports while `completed_side_id`'s transient reveals are still active, snapshots `completed_side_id`'s logs, and clears `completed_side_id`'s transient reveals and log buffer iff `is_last_active_power_on_side` holds after the closure returns, matching `GroundSliceEngine`'s exact `PHASE_SIDE_HALF_TRANSIENT_CLEAR` boundary per `RSK-067`, `RSK-073`, `RSK-121`):

| Step | Phase / Trigger Condition | Authoritative Calls & Short-Circuit Rules |
| :-: | :--- | :--- |
| **1** | End of `completed_power`'s turn (`victor.is_none()` and `completed_power` active) | Call `campaign_and_events::resolve_expired_pending_decisions(world, &completed_power)`. Route any `HexCaptured` facility reconciliations (reading live post-step owners) and `NationCapitulated` cleanup (§2.3.4). |
| **2** | End of `completed_power`'s turn (`victor.is_none()` and `completed_power` active) | Call `economy_and_production::advance_power_production_queue(world, &completed_power)`. |
| **3** | End of `completed_power`'s turn (`victor.is_none()`) | Call `campaign_and_events::evaluate_capitulations(world)`. Run §2.3.4 cleanup (`reconcile_captured_facility` for every captured port/airfield, `prune_capitulated_production_orders` for every capitulated nation, and `expire_power_missions` for every capitulated major power). Then call `campaign_and_events::evaluate_victory(world, false)`. **If `victor.is_some()`, return immediately** (skipping convoys and `advance_turn`). |
| **4** | End of round (no surviving non-capitulated playable major power ranks after `(completed_side, completed_power)` in the current round) | Strictly in order: (a) `naval_and_air_ops::resolve_convoy_operations(world)` (appending naval convoy combat reports), (b) `economy_and_production::resolve_convoy_routes(world)`, (c) `campaign_and_events::evaluate_victory(world, true)` while `world.turn_meta().turn` is still `completed_turn` (evaluating `max_rounds` VP tiebreak before any `advance_turn`). **If `victor.is_some()`, return immediately** (skipping `advance_turn` and next-round weather). |
| **5** | Turn cursor & side-half interdiction expiry | Call `ground_and_supply::compute_next_turn_cursor(world)` -> `next_cursor`. If `next_cursor.active_side != current_side` or `next_cursor.turn > current_turn` (start of a new side half), call `naval_and_air_ops::expire_air_interdiction(world, next_cursor.active_side)` **before** `run_land_turn_transition` recomputes supply. |
| **6** | Canonical land transition (`RSK-067`) | Call `ground_and_supply::run_land_turn_transition(world, &next_cursor)` (advances `(turn, active_side, active_power)`, clears `combat_support`, refreshes `next_cursor.active_power` readiness, rolls round-start weather iff `next_cursor.turn > current_turn`, and recomputes full-map supply). |
| **7** | Entering power mission expiry | Call `naval_and_air_ops::expire_power_missions(world, &next_cursor.active_power)`. |
| **8** | Round-start campaign events (strictly once per round: iff `next_cursor.turn > current_turn`) | Call `campaign_and_events::evaluate_campaign_events(world)`. Run §2.3.4 routing (facility reconciliation, capitulation pruning/mission expiry, supply recomputation if ownership/diplomacy/capitulation changed), then if `victor.is_none()` run `evaluate_capitulations` (plus §2.3.4 routing and supply recomputation if triggered) and `evaluate_victory(world, false)`. **If `victor.is_some()`, return immediately.** |
| **9** | Capitulated-power skip check (only possible if Step 8 capitulated `next_cursor.active_power` without ending the match) | While `next_cursor.active_power` is capitulated and `victor.is_none()`, advance to the next surviving active power in the same round via Steps 5–7 (same `turn`, so weather and Step 8 do not re-run). Because `victor.is_none()` guarantees at least one surviving power on each side, this loop strictly terminates within the same round. |
| **10** | Entering power economy & R&D tick | Call `economy_and_production::start_power_economy_turn(world, &active_power)`. |
| **11** | Finalize closure output | Prioritize headline events ahead of bulk `HexCaptured` (§2.3.5) and return `(events, combat_reports)`. |

**Campaign Event Cadence Rule:** `evaluate_campaign_events` runs **strictly once per round**—during Turn-1 initialization (§2.3.1) and on round rollover (§2.3.3 Step 8), before any major power takes its turn in that round. Consequently, `one_shot == false` recurring events fire exactly once per round independent of surviving major-power count, and every newly registered pending decision is guaranteed to remain open for its owning power's `Stage2Strategic` phase before `resolve_expired_pending_decisions` runs at the end of that power's turn.

#### 2.3.4 Cross-Domain Reconciliation Sequence (`RSK-011`, `RSK-133`)

Whenever a campaign event pass, decision timeout, or capitulation pass completes inside a closure:

1. **Facility Reconciliation (`HexCaptured`):** Collect distinct captured `HexId`s with `port_level > 0` or `airfield_level > 0` in ascending `HexId` order. For each hex that currently has an owner in live `WorldState`, call `naval_and_air_ops::reconcile_captured_facility(world, hex_id, &live_owner)` and append its attributed `FacilityReconciled` events. (Because `reconcile_captured_facility` works after victory as well as before, facility conservation holds even if an earlier effect declared victory.)
2. **Capitulation Cleanup (`NationCapitulated`):** For each capitulated nation emitted in the step:
   * If `victor.is_none()`, call `economy_and_production::prune_capitulated_production_orders(world, nation)`.
   * If the nation is a `NationId::Major { id }`, call `naval_and_air_ops::expire_power_missions(world, id)` (clearing directives and convoy missions of the major power and any surviving controlled minor nations).
   * *(At-sea Task Forces, port ships, ground units, air wings, `FieldHq`s, and attachments of capitulating nations are removed by `campaign_and_events::evaluate_capitulations` prior to emitting `NationCapitulated`.)*
3. **Supply Recomputation:** If `victor.is_none()` and the step emitted any `HexCaptured`, `WarEntered`, `MinorAligned`, `MinorSpawned`, or `NationCapitulated` event, call `ground_and_supply::recompute_supply(world)` before returning control or running subsequent phases (skipped only if a later phase in the same closure immediately runs `run_land_turn_transition`).

#### 2.3.5 Headline-Event Log Prioritization

`fog_of_war::FowSession` retains the first `MAX_TURN_EVENT_LOG_ENTRIES` (`4_096`) entries per side per turn and drops excess entries (`RSK-076`). Before returning `(events, combat_reports)` from any `FowSession` closure (`TurnEngine::new`, `apply_action`, `end_turn`), `turn_engine` stably partitions the emitted event vector so all non-`HexCaptured` headline events (`VictoryTriggered`, `NationCapitulated`, `FacilityReconciled`, `WarEntered`, `MinorAligned`, `MinorSpawned`, `SurpriseEncounter`, `ZocContact`, `NonCombatSeaContact`) appear ahead of bulk `DomainEvent::HexCaptured` entries, preserving exact relative order within each group. Massive territorial collapses therefore never crowd out `NationCapitulated`, `FacilityReconciled`, or `VictoryTriggered` from player event logs.

### 2.4 Error Taxonomy

All errors are closed, strictly non-reflecting (static `&'static str` templates, never embedding entity IDs, coordinates, side IDs, or private strings):

| Type | Variants / Fields | Meaning |
| :--- | :--- | :--- |
| `TurnEngineErrorCode` | `MatchEnded`, `StageViolation`, `PreconditionFailed`, `IntegerOverflow`, `SimCoreError`, `Fow(FowErrorCode)`, `Ground(GroundErrorCode)`, `Economy(EconomyErrorCode)`, `Campaign(CampaignErrorCode)`, `NavalAir(NavalAirErrorCode)` | Machine-readable failure classification for `TurnEngine` constructors and read helpers. |
| `TurnEngineError` | `{ code: TurnEngineErrorCode, message: &'static str }` | Error returned by `TurnEngine::new`, `from_scenario`, `from_static_scenario`, and `victory_points`. |
| `ReplayStepError` | `Initialization(TurnEngineError)`, `Validation(ValidationError)`, `Engine(FowError)` | Root cause of a failed step in action-only replay. |
| `ReplayError` | `{ step_index: usize, cause: ReplayStepError }` | Error returned by `replay_steps` and `replay_from_static_scenario`, identifying the 0-based failing step index. |

### 2.5 System Invariants

| Invariant ID | Rule & Core Invariant Traceability |
| :--- | :--- |
| **INV-1** | **Deterministic Hashing & Land-Only Parity (`CINV-1`):** Identical scenario + `match_seed` + `ReplayStep` sequences produce bit-identical `sim_core::WorldStateHash` values across native Rust, `wasm32-unknown-unknown`, and action-only replay without invoking AI or tactical controllers. On land-only scenarios with non-land domains inert (no mines, military factories, VP/mobilized manpower gain, active tech affinity/progress, production queues, convoy routes, campaign events, ships, or air wings, and no capitulation/victory trigger), `TurnEngine` and `ground_and_supply::GroundSliceEngine` produce bit-identical `WorldStateHash` values after initialization, every action, and every `end_turn` (`RSK-067`, `RSK-070`, `RSK-073`, `RSK-121`). |
| **INV-2** | **Sole `FowSession` Projection, Observer Gating & Bounded Logs (`CINV-2`):** `turn_engine` contains zero duplicate `FowView` projection, Fog-of-War filtering, or validation logic (`RSK-068`); every view, `RenderSlice`, `TheaterFowSlice`, `TurnEventLog`, `CombatReportLog`, and terminal-only live `ObserverView` routes strictly through `FowSession` (`RSK-134`); turn logs remain turn-cleared outside hashed `WorldState` checkpoints (`RSK-076`); and headline events (`NationCapitulated`, `VictoryTriggered`, `FacilityReconciled`, diplomatic/contact events) always precede bulk `HexCaptured` entries in emitted closure logs. |
| **INV-3** | **4-Domain Validation, Stage 2 Freeze & Atomic Rejection (`CINV-4`):** All four domain validators are mounted into `CompositeActionValidator`; illegal, out-of-stage, post-victory, or sequence-overflowing actions fail with zero `WorldState` mutation; `action_seq` advances strictly once per committed `apply_action` and never during `end_turn` or rejected calls; `Stage2Strategic` map freeze and single refresh on `finish_stage2` pass `fog_of_war::testkit::run_simulation_engine_conformance_suite` with all three optional capabilities enabled. |
| **INV-4** | **Cross-Domain Ownership & Facility Conservation (`CINV-6`):** Every `HexCaptured` port or airfield emitted by `Ground`, `Campaign`, or `NavalAir` actions or turn phases reconciles docked ships and air wings via `reconcile_captured_facility` in the same closure using live post-step ownership (`RSK-011`); every `NationCapitulated` prunes production orders and (for major powers) clears missions of the power and its controlled minors (`RSK-133`), followed by supply recomputation; ships never duplicate between ports and Task Forces across multi-turn play. |
| **INV-5** | **Viewport-Bounded Rendering & Revision Passthrough (`CINV-8`):** `render_slice` and `observer_render_slice` forward directly to `FowSession` without full-map iteration, preserving per-side monotonic `state_revision` and dirty-chunk revision stamps (`RSK-046`). |
| **INV-6** | **Deliberate Combat Support & Surprise Isolation (`RSK-074`, `RSK-120`):** Every deliberate `GroundAction::AttackHex` resolves CAS and shore bombardment before ground combat and unconditionally clears `combat_support` afterward (on success or error), emitting support events/reports before combat events/reports; `SurpriseEncounter` ambushes from `GroundAction::MoveUnit` never invoke combat support; `AmphibiousAssault` manages its own support without double-invocation. |
| **INV-7** | **Phase Cadence, Victory Short-Circuiting & Non-Reflecting Errors:** Convoy naval/air operations run strictly before convoy economic transfers once per round; `expire_air_interdiction` runs strictly before `run_land_turn_transition` at each side-half start; `expire_power_missions` runs at each power's turn start and on major capitulation; `evaluate_campaign_events` runs strictly once per round before any power's `Stage2Strategic`, and `resolve_expired_pending_decisions` runs at end of each power's turn; `evaluate_victory(world, true)` runs while `turn` is still the finished round and `advance_turn` is skipped once `victor.is_some()`; all error messages are static non-reflecting templates. |
| **INV-8** | **Pure-Rust Hygiene & Upstream Contract Preservation:** `crates/turn_engine` compiles cleanly with `-D warnings` across native all-targets and `wasm32-unknown-unknown`, passes `cargo fmt --all -- --check` and `RUSTDOCFLAGS=-D warnings cargo doc`, forbids panics/unwraps/slicing in production code, introduces zero WASM/codegen exports, keeps `xtask check` (`PROTOCOL_ABI_VERSION` and 151 generated protocol files) up to date, and leaves Cuts 1–10 crates and `packages/**` unmodified. |

### 2.6 External Versions

| Dependency / Platform | Version | Source |
| :--- | :--- | :--- |
| Rust Toolchain & `wasm32-unknown-unknown` | Pinned in workspace `rust-toolchain.toml` (`1.100.1`, Edition `2024`) | Local workspace `rust-toolchain.toml` |
| External HTTP APIs / SDKs / Models | None (pure-Rust offline library crate) | N/A |

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope
* `crates/turn_engine` implementing `TurnEngine` (`SimulationEngine`), Turn-1 initialization, 4-domain action dispatch with deliberate `AttackHex` combat-support wrapping, full sequential Major Power turn-phase orchestration, cross-domain `HexCaptured`/`NationCapitulated` reconciliation, headline-event log prioritization, action-only replay (`ReplayStep`, `replay_steps`, `replay_from_static_scenario`), and closed non-reflecting error types.
* Workspace `Cargo.toml` registration (`members` and `default-members`) for `crates/turn_engine`.
* Native and `wasm32-unknown-unknown` determinism parity tests, `fog_of_war::testkit` conformance suite, `GroundSliceEngine` parity tests, and `[dev-dependencies]` multi-domain soak tests with `tactical_executor`.

### 3.2 Explicit Non-Goals
* **Save Containers, PBEM Bundles, LRU Keyframes & Replay Observer Minting:** Owned exclusively by Cut 12 (`match_protocol`). `turn_engine` does not serialize save files, compute hash chains, cache keyframes, or mint `fog_of_war::ReplayObserverSession`.
* **Strategic AI / Fallback Policy & Multi-Core Batch Driver:** Owned exclusively by Cut 13 (`standard_ai`).
* **WebAssembly / JS Bindings & Codegen:** Owned exclusively by Cut 14 (`wasm_bridge`) and `crates/xtask`. `turn_engine` adds zero `wasm-bindgen`, `ts-rs`, or `schemars` exports and keeps `PROTOCOL_ABI_VERSION` unchanged.
* **Upstream Crate Mutations:** Zero changes to Cuts 1–10 crates or `packages/**`.
* **New Gameplay Mechanics:** Zero new combat, supply, economic, diplomatic, or naval/air formulas; all rules delegate to Cuts 4, 8, 9, and 10.

### 3.3 Deferred Options

| Option | Decision | Rationale |
| :--- | :--- | :--- |
| Running `evaluate_campaign_events` once per power turn vs. once per round | **Deferred / Rejected per-power-turn; adopted once per round** | Running once per round keeps `one_shot == false` recurring events independent of surviving major-power count and guarantees every power sees newly registered decisions in `Stage2Strategic` before its end-of-turn timeout. |
| Mid-turn `recompute_supply` after `GroundAction` / `NavalAirAction` captures | **Deferred / Rejected** | `GroundSliceEngine::apply_action` does not recompute supply mid-turn; matching that behavior preserves bit-exact `GroundSliceEngine` parity (`RSK-067`) and avoids `O(H)` supply passes on every unit move, while still refreshing supply on `CampaignAction` diplomatic/territory shifts and every turn transition. |
| Player-facing `DomainEvent` for surviving allied forces lost aboard a capitulating ally's Task Force | **Deferred post-v1** | Preserves frozen `sim_core::DomainEvent` and `PROTOCOL_ABI_VERSION`; Cut 9 already enforces `CINV-6` disbandment cleanly. |
| Exposing per-phase telemetry getters (`PowerEconomyTickReport`, `ProductionQueueTickReport`, `ConvoyPhaseReport`) on `TurnEngine` | **Deferred** | All authoritative state changes are already observable through `FowView`, `TurnEventLog`, `CombatReportLog`, and `WorldState`; adding transient non-`SimulationEngine` report buffers is speculative YAGNI in v1. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `crates/turn_engine/Cargo.toml` | unit, linter |
| [ ] | `TurnEngine` | unit, linter |
| [ ] | `SimulationEngine` implementation for `TurnEngine` | unit, linter |
| [ ] | Action-only replay API (`ReplayStep`, `ReplayOutcome`, `replay_steps`, `replay_from_static_scenario`) | unit, linter |
| [ ] | Error taxonomy (`TurnEngineError`, `TurnEngineErrorCode`, `ReplayError`, `ReplayStepError`) | unit, linter |
| [ ] | Root `Cargo.toml` workspace registration | linter |

### 4.2 Invariant & Requirement Coverage Table

| Requirement / Invariant | Primary Verification Tier | Grading / Verification Policy |
| :--- | :--- | :--- |
| **G-1** (4-domain `TurnEngine` & `testkit` conformance) | `unit` | Deterministic Assertion |
| **G-2** (Sequential turn lifecycle & victory short-circuiting) | `unit` | Deterministic Assertion |
| **G-3** (Cross-domain routing, support wrapping, reconciliation, headline priority) | `unit` | Deterministic Assertion |
| **G-4** (`GroundSliceEngine` land-only hash parity) | `unit` | Deterministic Assertion |
| **G-5** (Action-only replay & failing step diagnostics) | `unit` | Deterministic Assertion |
| **G-6** (Native/`wasm32` parity & multi-domain `tactical_executor` soak) | `unit` | Deterministic Assertion |
| **G-7** (Non-reflecting errors & zero-mutation rejection) | `unit` | Deterministic Assertion |
| **INV-1** (`CINV-1` determinism, replay & `GroundSliceEngine` parity) | `unit` | Deterministic Assertion |
| **INV-2** (`CINV-2` `FowSession` forwarding, observer gating, headline log priority) | `unit` | Deterministic Assertion |
| **INV-3** (`CINV-4` 4-domain validation, Stage 2 freeze, `action_seq` bounds) | `unit` | Deterministic Assertion |
| **INV-4** (`CINV-6` facility capture reconciliation & capitulation cleanup) | `unit` | Deterministic Assertion |
| **INV-5** (`CINV-8` viewport `RenderSlice` & revision passthrough) | `unit` | Deterministic Assertion |
| **INV-6** (Deliberate `AttackHex` support wrapping & `SurpriseEncounter` isolation) | `unit` | Deterministic Assertion |
| **INV-7** (Phase cadence, `max_rounds` tiebreak before `advance_turn`, non-reflection) | `unit` | Deterministic Assertion |
| **INV-8** (Pure-Rust hygiene, `wasm32` lint/doc clean, unchanged `xtask` ABI & upstream crates) | `linter` | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **Native unit & integration tests:** `cargo test -p turn_engine` covering:
   * `fog_of_war::testkit::run_simulation_engine_conformance_suite` with `supports_economy = true`, `supports_campaign = true`, `supports_naval_air = true`;
   * land-only multi-turn hash parity against `ground_and_supply::GroundSliceEngine` across initialization, actions, side-half transient-reveal clears, and round rollovers;
   * deliberate `AttackHex` CAS/shore-bombardment setup, support-before-combat report ordering, unconditional `combat_support` clearing (including error paths), `SurpriseEncounter` support isolation, and `AmphibiousAssault` single-support resolution;
   * `HexCaptured` facility reconciliation across `GroundAction`, `CampaignAction::RespondDecision` (including double-flipped hex in one pass during `Stage2Strategic`), `AmphibiousAssault`, and `evaluate_capitulations`;
   * `NationCapitulated` queue pruning, major-power + controlled-minor mission expiry, supply recomputation, capitulated-power turn skipping (including round-start event capitulating the entering power), and massive `> 4_096`-hex capitulation verifying headline events (`NationCapitulated`, `FacilityReconciled`, `VictoryTriggered`) survive log truncation;
   * round-end convoy phase ordering (`resolve_convoy_operations` before `resolve_convoy_routes`), side-half `expire_air_interdiction` before supply recomputation, power-start `expire_power_missions`, round-start once-per-round `evaluate_campaign_events` vs. end-of-turn `resolve_expired_pending_decisions`, and `max_rounds` VP tiebreak occurring while `turn == max_rounds` without calling `advance_turn`;
   * `Stage2Strategic` `TriggerVictory` auto-exit, post-victory `observer_view` / `observer_render_slice` unlock (and pre-victory `ObserverNotAllowed`), `victory_points()` mid-campaign and post-victory reads, `action_seq == u64::MAX` overflow guard, and non-reflecting error checks;
   * action-only replay (`replay_steps`, `replay_from_static_scenario`) reproducing exact per-turn and final `WorldStateHash` across Stage-2-framed and direct turns and reporting exact failing `step_index` on invalid steps;
   * multi-domain soak test driving `TurnEngine` with `tactical_executor` (`[dev-dependencies]` only) across ground, economy, campaign, naval, and air turns asserting `CINV-6` ship/entity conservation and deterministic replay parity.
2. **WebAssembly parity:** `cargo test --target wasm32-unknown-unknown -p turn_engine` asserting bit-identical canonical `WorldStateHash` against recorded native multi-domain replay output.
3. **Static lint, formatting & docs:** `cargo fmt --all -- --check`, `cargo clippy -p turn_engine --all-targets -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p turn_engine --lib -- -D warnings`, `RUSTDOCFLAGS=-D warnings cargo doc -p turn_engine --no-deps`.
4. **Workspace & contract preservation:** Full workspace `cargo test` across `default-members`, `cargo run -p xtask -- check` (unchanged `PROTOCOL_ABI_VERSION` and 151 generated files), and zero edits to Cuts 1–10 crates or `packages/**`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
