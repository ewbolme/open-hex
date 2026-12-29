---
sdd_cut_archetype: module
sdd_spec_id: SPEC-campaign_and_events
sdd_level: COMPONENT
sdd_implements: campaign_and_events
sdd_impl_status: NOT_STARTED
---

# `campaign_and_events` Technical Design Specification

## 1. Overview, Problem Statement & Measurable Goals

### 1.1 Overview

`crates/campaign_and_events` is **Cut 9** of the Open-Hex simulation architecture, depending strictly on `sim_core` (Cut 2) and `fog_of_war` (Cut 3). It implements the pure-Rust deterministic diplomacy state machine (`DeclareWar`, `InfluenceMinor`, `RespondDecision`), pair-wise `belligerent == true` war-entry propagation on immutable historical `MajorPower` `Side`s, unaligned neutral and `spawnable_midgame` `MinorNation` alignment/spawning with dormant `OobSpec::minor_mobilization_forces` activation, declarative boolean-AST campaign event evaluation, pending decision lifecycle and timeout resolution, capitulation cleanup, and victory-condition evaluation. `CINV-*` and `RSK-*` identifiers throughout this document reference `docs/openspec/architecture_brief.md` Sections 1 and 4.

### 1.2 Problem Statement

Cuts 1–8 established scenario loading, authoritative `WorldState` storage and mutators, allowlist Fog-of-War projection and action validation (`fog_of_war`), land warfare, tactical execution, LLM orchestration, and industrial economy, but Open-Hex currently lacks:
1. A Fog-of-War-safe validator and atomic executor for all three `sim_core::CampaignAction` variants (`DeclareWar`, `InfluenceMinor`, `RespondDecision`) honoring immutable `MajorPower` `Side`s and pair-wise `belligerent == true` rules.
2. A deterministic declarative event evaluator covering all 10 `ConditionExpr` boolean-AST variants, all 11 `EventEffect` mutations, one-shot fire-once semantics, and interactive `DecisionSpec` prompt registration and timeout auto-resolution.
3. Runtime `MinorNation` alignment and `spawnable_midgame` breakaway activation creating minor `TheaterBranchCommand` bindings and mobilizing dormant `OobSpec::minor_mobilization_forces` under `CINV-6`.
4. Deterministic nation capitulation (including unit/fleet/Field HQ/territory cleanup and `DomainEvent` emission) and campaign victory evaluation (total side capitulation and `max_rounds` VP tiebreak).

### 1.3 Measurable Goals

| ID | Measurable Goal |
| :--- | :--- |
| **G-1** | `crates/campaign_and_events` compiles cleanly for native `x86_64` and `wasm32-unknown-unknown` with `sim_core`, `fog_of_war`, and workspace `thiserror` only, under non-test panic-free clippy denies (§2.2.1), with zero edits to Cuts 1–8 crates or `packages/**`. |
| **G-2** | `CampaignActionValidator` (mounted via `fog_of_war::CompositeActionValidator::with_campaign`) and `execute_campaign_action` achieve 1:1 validation/execution parity across all 3 `CampaignAction` variants (`DeclareWar`, `InfluenceMinor`, `RespondDecision`) with zero hidden-state leaks (`CINV-2`) and strictly zero `WorldState` mutation on rejection (`CINV-4`). |
| **G-3** | War declarations and diplomatic alignment enforce immutable historical `MajorPower` `Side`s (`RSK-040`, `RSK-075`), one-way `belligerent: false -> true` propagation to aligned active minors, and runtime `MinorNation` alignment/spawning (`minor_theater_<slug>` creation under `MAX_THEATERS_PER_POWER` with deterministic fallback and `OobSpec::minor_mobilization_forces` deployment under `CINV-6`). |
| **G-4** | `evaluate_campaign_events` and `resolve_expired_pending_decisions` deterministically evaluate all 10 `ConditionExpr` variants (including proleptic Gregorian `DateAtLeast`), apply all 11 `EventEffect` variants in canonical order, guarantee `one_shot` events never re-fire, and resolve timed-out pending decisions via `default_option_id`. |
| **G-5** | `evaluate_capitulations` deterministically capitulates eligible nations (capital occupied by opposing `PlayableSide` with `morale_bps <= capitulation_threshold_bps`, or belligerent collapse at `morale_bps == 0`), cleanly cascades controlling-major capitulation to active aligned minors, disbands entities/attachments/Field HQs, transfers remaining hexes emitting `DomainEvent::HexCaptured` and `DomainEvent::NationCapitulated`, and preserves `WorldState::verify_cinv6()`. |
| **G-6** | `evaluate_victory` deterministically declares a permanent one-way campaign `PlayableSide` victor on total opposing major-power capitulation or end-of-round `turn >= max_rounds` VP comparison, emitting `DomainEvent::VictoryTriggered`, with bit-identical canonical `WorldStateHash` across native `x86_64` and `wasm32-unknown-unknown` (`CINV-1`). |

---

## 2. System Architecture, Interface Schemas & Invariants

### 2.1 High-Level Architecture

`crates/campaign_and_events` exposes composable pure-Rust validation, action execution, and turn-phase entrypoints orchestrated by `turn_engine` (Cut 11). It never invokes `WorldState::advance_action_seq()` (owned by `turn_engine` / `FowSession::execute_action`), never reverses the DAG into `ground_and_supply`, `economy_and_production`, or `naval_and_air_ops`, and emits `sim_core::DomainEvent` vectors so `turn_engine` routes cross-cut reconciliation (`naval_and_air_ops::reconcile_captured_facility` on `HexCaptured`, `economy_and_production::prune_capitulated_production_orders` on `NationCapitulated`, and `ground_and_supply::recompute_supply`, while `fog_of_war` refreshes persistent visibility from `WorldState`; `RSK-011`, `RSK-071`, `RSK-133`).

```mermaid
flowchart LR
    Fow["fog_of_war<br/>ValidationView / FowSession"] --> Val["CampaignActionValidator<br/>(read-only, 3 actions)"]
    Sim["sim_core<br/>WorldState + CINV-6 Mutators"] --> Exec["execute_campaign_action"]
    Sim --> Ev["evaluate_campaign_events<br/>resolve_expired_pending_decisions"]
    Sim --> Cap["evaluate_capitulations"]
    Sim --> Vic["evaluate_victory"]
    Exec --> Events["Vec&lt;DomainEvent&gt;<br/>(WarEntered, MinorAligned,<br/>MinorSpawned, HexCaptured,<br/>NationCapitulated, VictoryTriggered)"]
    Ev --> Events
    Cap --> Events
    Vic --> Events
```

### 2.2 Crate Layout, Constants & Public Interface Schemas

#### 2.2.1 Workspace & Manifest Wiring

* Register `"crates/campaign_and_events"` in root `Cargo.toml` under both `[workspace] members` and `[workspace] default-members`.
* `crates/campaign_and_events/Cargo.toml`:
  * `[dependencies]`: `sim_core = { path = "../sim_core" }`, `fog_of_war = { path = "../fog_of_war" }`, `thiserror = { workspace = true }`.
  * `[dev-dependencies]`: `scenario_schema = { path = "../scenario_schema" }` (for constructing `ScenarioBundle` fixtures; `FowSession`, `CompositeActionValidator`, `validate_stage2_action`, and `validate_live_action` are unconditionally exported by the runtime `fog_of_war` dependency).
  * `[target.'cfg(target_arch = "wasm32")'.dev-dependencies]`: `wasm-bindgen = { workspace = true }` (`=0.2.130`), `wasm-bindgen-test = { workspace = true }` (`0.3.80`).
* Crate root enforces `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]`.

#### 2.2.2 Reserved `SimPhaseId`s & Fixed `ruleset_version: "1.0"` Constants

`sim_core` reserves `SimPhaseId(300..400)` for `campaign_and_events`:

| Constant | Value | Role |
| :--- | :--- | :--- |
| `PHASE_CAMPAIGN_EVENTS` | `SimPhaseId(300)` | Declarative campaign event condition evaluation and effect execution. |
| `PHASE_PENDING_DECISION_TIMEOUT` | `SimPhaseId(310)` | End-of-power-turn auto-resolution of unanswered pending decisions via `default_option_id`. |
| `PHASE_CAPITULATION_CHECK` | `SimPhaseId(320)` | Nation capitulation evaluation and entity/territory cleanup. |
| `PHASE_VICTORY_CHECK` | `SimPhaseId(330)` | Campaign victory condition check (total capitulation and `max_rounds` VP tiebreak). |
| `INFLUENCE_BPS_PER_IC` | `50_u16` | Alignment shift (`0.5%` / `50` bps) per IC spent in `CampaignAction::InfluenceMinor`. |
| `MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS` | `10_000_u16` | Alignment magnitude (`100%`) at which `InfluenceMinor` immediately aligns an unaligned minor under `active_power`. |
| `MAX_CONDITION_DEPTH` | `8_usize` | Defensive maximum recursion depth enforced when evaluating `ConditionExpr` trees (matching `scenario_schema`). |

#### 2.2.3 Error Taxonomy, Entrypoints & Host-Only Diagnostic Types

* **Closed Non-Reflecting Error Taxonomy:**
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
  pub enum CampaignErrorCode {
      MatchEnded,
      InactivePower,
      PreconditionFailed,
      InvalidCalendar,
      IntegerOverflow,
      SimCoreError,
  }

  #[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
  #[error("[{code:?}] {message}")]
  pub struct CampaignError {
      pub code: CampaignErrorCode,
      pub message: &'static str,
  }
  ```
  * `CampaignError::new(code: CampaignErrorCode, message: &'static str) -> Self` constructs errors strictly from static non-reflecting templates (`CINV-2`).
  * Infallible `From<CampaignError> for FowError` constructs `FowError { code, message }` directly (`MatchEnded -> MatchEnded`, `InactivePower -> InactiveSide`, `IntegerOverflow -> IntegerOverflow`, `PreconditionFailed | InvalidCalendar | SimCoreError -> SimCoreError`).
* **Untrusted-Action Entrypoints:**
  * `pub struct CampaignActionValidator;` implementing `fog_of_war::DomainActionValidator` over `ValidationView<'_>` (unifying `&'a FowView` [including `Stage2ValidationView::as_fow_view()` for Stage 2 strategic allocation] and live `(&WorldState, &SideVisibility)` for Stage 3 operational execution per `architecture_brief.md` Section 1) and `&StaticScenario`.
  * `pub fn execute_campaign_action(world: &mut WorldState, action: &CampaignAction) -> Result<CampaignActionOutcome, CampaignError>` — atomic two-phase executor for `world.turn_meta().active_power`; does **not** increment `world.advance_action_seq()`.
* **Pure Calendar & Condition Helpers (Shared by Event Evaluator & Downstream Callers):**
  * `pub fn campaign_date_for_turn(calendar: &CalendarSpec, turn: u32) -> Result<CampaignCalendarDate, CampaignError>` — exact proleptic Gregorian checked-integer calendar mapping matching `ground_and_supply` (`turn == 0`, `days_per_round == 0`, or invalid start date returns `Err(InvalidCalendar)`).
  * `pub fn evaluate_condition(world: &WorldState, condition: &ConditionExpr) -> Result<bool, CampaignError>` — pure read-only evaluator over all 10 `ConditionExpr` variants.
* **Trusted-Host Turn-Phase Entrypoints (Invoked by `turn_engine`):**
  * `pub fn evaluate_campaign_events(world: &mut WorldState) -> Result<CampaignEventsReport, CampaignError>` (`PHASE_CAMPAIGN_EVENTS`)
  * `pub fn resolve_expired_pending_decisions(world: &mut WorldState, power: &MajorPowerId) -> Result<CampaignEventsReport, CampaignError>` (`PHASE_PENDING_DECISION_TIMEOUT`)
  * `pub fn evaluate_capitulations(world: &mut WorldState) -> Result<CapitulationReport, CampaignError>` (`PHASE_CAPITULATION_CHECK`)
  * `pub fn evaluate_victory(world: &mut WorldState, is_end_of_round: bool) -> Result<VictoryOutcome, CampaignError>` (`PHASE_VICTORY_CHECK`)

All four trusted-host phase entrypoints do **not** require a matching `world.turn_meta().active_power`; `evaluate_campaign_events`, `resolve_expired_pending_decisions`, and `evaluate_capitulations` fail closed with `MatchEnded` when `world.turn_meta().victor.is_some()`, whereas `evaluate_victory` is idempotent and returns `Ok(VictoryOutcome { winner: existing, events: Vec::new(), .. })` when a victor is already set:

| Phase Entrypoint | Unknown `power` | Active `power` | Capitulated `power` |
| :--- | :--- | :--- | :--- |
| `evaluate_campaign_events` | N/A | Evaluates all events in `EventId` order | N/A |
| `resolve_expired_pending_decisions` | `PreconditionFailed` | Resolves pending decisions owned by `power` | `InactivePower` |
| `evaluate_capitulations` | N/A | Evaluates all spawned non-capitulated nations | N/A |
| `evaluate_victory` | N/A | Checks capitulation & optional `max_rounds` VP | N/A |

* **Public Host-Only Non-Hashed Telemetry Types:** All structs below use `MaterialMap` (`sim_core`'s canonical `BTreeMap<MaterialId, i64>`). All diagnostic structs are authoritative host-only, non-hashed outputs (`RSK-076`), never persisted in checkpoints or forwarded unfiltered across sides (`DomainEvent` slices are filtered per `Side` by `fog_of_war::FowSession::record_events`).

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CampaignCalendarDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignActionOutcome {
    pub ic_spent: i64,
    pub events: Vec<DomainEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignEventsReport {
    pub triggered_events: Vec<EventId>,
    pub registered_decisions: Vec<EventId>,
    pub resolved_decisions: Vec<EventId>,
    pub events: Vec<DomainEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapitulationReport {
    pub capitulated_nations: Vec<NationId>,
    pub events: Vec<DomainEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VictoryOutcome {
    pub winner: Option<PlayableSide>,
    pub allies_vp: i64,
    pub axis_vp: i64,
    pub events: Vec<DomainEvent>,
}
```

### 2.3 Detailed Behavioral Contracts

All arithmetic uses checked integer / `i128` operations with zero floats and zero panics (`INV-1`). Persisted `PowerEconomyState` values remain strictly within `0..=sim_core::MAX_JS_SAFE_INT` (`2^53 - 1`): explicit player actions (`InfluenceMinor`) fail closed on invalid IC bounds, whereas passive `EventEffect::GrantResources` accumulations saturate deterministically at `sim_core::MAX_JS_SAFE_INT` via checked `i128` clamping.

#### 2.3.1 Shared Diplomatic Lifecycle & Minor Mobilization Rules (`RSK-040`, `RSK-075`, `RSK-121`)

* **Immutable `MajorPower` `Side`s:** `MajorPowerState::side_id` is never mutated. Every playable side lookup maps `SideDef::Playable { side }` to `PlayableSide::Allies` or `PlayableSide::Axis`, with `opposing_side(Allies) = Axis` and `opposing_side(Axis) = Allies`.
* **One-Way War Entry Propagation:** Transitioning a non-belligerent, non-capitulated `MajorPower` to `belligerent = true` via `world.set_nation_belligerent_true(&NationId::Major { id })?` atomically flips all of that power's active (spawned, non-capitulated) aligned minors to `belligerent = true` inside `sim_core`. Record `DomainEvent::WarEntered { nation, side_id }` for the major power followed by every aligned minor whose `belligerent` flag actually transitioned `false -> true` in ascending `MinorNationId` order.
* **Runtime Minor Alignment / Spawn & Command-Node Binding (`align_or_spawn_minor`):**
  1. When aligning an unaligned non-spawnable minor (`AlignMinor`, `DeclareWar` on neutral minor, `InfluenceMinor` reaching `MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS`) or spawning a `spawnable_midgame` minor (`SpawnMinorNation`) under non-capitulated `controlling_major_power`:
     * Count existing `CommandNodeKind::TheaterBranchCommand` nodes owned by `controlling_major_power`.
     * If `count < sim_core::MAX_THEATERS_PER_POWER`: pass `target_command_node = None` to `world.align_or_spawn_minor_nation(minor_id, controlling_major_power, None)?`, which creates a dedicated `minor_theater_<slug>` `TheaterBranchCommand` and `minor_role_<slug>` role binding and updates `role_topology`.
     * If `count >= sim_core::MAX_THEATERS_PER_POWER`: pass `Some(lowest_theater_node_id)` (lowest `CommandNodeId` active `TheaterBranchCommand` owned by `controlling_major_power`; failing closed with `PreconditionFailed` if none exists) so theater caps never deadlock war declarations or scripted breakaways.
  2. Emit `DomainEvent::MinorAligned { minor_nation_id, controlling_major_power, command_node_id }` (for non-spawnable alignment) or `DomainEvent::MinorSpawned { minor_nation_id, controlling_major_power, command_node_id }` (for `spawnable_midgame` spawns). If the controlling major power is already `belligerent == true`, also emit `DomainEvent::WarEntered { nation: NationId::Minor { id }, side_id }`.
  3. **Dormant Roster Mobilization (`OobSpec::minor_mobilization_forces`):** Iterate `scenario.minor_mobilization_forces().get(minor_id)` in canonical order (`(y, x, unit_type_id)`) and spawn each `MobilizationUnitDef { unit_type_id, hex }` owned by `NationId::Minor { id: minor_id }` attached to the returned `command_node_id` using §2.3.1's unit-spawn placement rule below.
* **Deterministic Unit Spawn Placement & Local Allocation Probe (`spawn_mobilized_or_event_unit`):**
  * Resolve `unit_type_id` across `scenario.unit_types().{ground, naval, air}` and resolve `deployed_tier = world.unlocked_tech_tier(controller, track)?` (`0` if `tech_track.is_none()`).
  * **Hex Resolution (2-Tier):** Prefer the declared `unit.hex` if it is a land hex satisfying `can_share_friendly_access(world, controller, hex_owner)` (for owned hexes; unowned hexes fail friendly access), domain facility (`port_level > 0` naval, `airfield_level > 0` air), and unoccupied for ground (`world.ground_unit_at(hex_id).is_none()`). Otherwise fall back to the nearest legal land hex satisfying `can_share_friendly_access(world, controller, hex_owner)` + domain facility + ground non-occupancy minimized lexicographically by `(hex_distance(target_coord, candidate_coord), candidate_hex_id)`. If zero legal hexes exist, skip that unit gracefully without error.
  * **Pre-Commit Allocation Probe:** Before mutating `WorldState` in an atomic action (`DeclareWar`, `InfluenceMinor`, `RespondDecision`), dry-run a local probing helper mirroring `sim_core`'s crate-private `probe_next_entity_id` algorithm across all planned spawns (shared `next_entity_seq` cursor across `UnitId`/`ShipId`/`AirWingId`, checking `ground_units`, `port_ships` + `task_forces[*].ships`, `air_wings`, earlier planned batch IDs, and evaluating `cursor.checked_add(1)` before occupancy so `u64::MAX` returns `CampaignErrorCode::IntegerOverflow` pre-mutation).
  * **Initial Spawned Entity State:** Full strength/HP (`BPS_SCALE`), `VeterancyXp::ZERO`, `refit_tier: deployed_tier`; ground units with `movement_points_remaining: scenario.effective_ground_stats(&unit_type_id, deployed_tier)?.movement_points`, `entrenchment: 0`, `has_acted: false`; air wings with `directive: None`, `has_acted: false`; port ships via `add_port_ship`.

#### 2.3.2 `CampaignActionValidator` & `execute_campaign_action` Rules (All 3 Actions)

`CampaignActionValidator::validate` rejects non-`TurnAction::Campaign` actions with `ValidationErrorCode::DomainNotSupported`, relies on `fog_of_war`'s guard precedence (`MatchEnded -> NotActivePower -> WrongTurnPhase -> domain`), and explicitly enforces `!active_power.capitulated` (via `view.major_power_view(view.active_power()).is_some_and(|p| !p.capitulated)`) uniformly across all 3 `CampaignAction` variants at the start of domain validation (`ValidationErrorCode::NotActivePower`), matching `execute_campaign_action`'s `MatchEnded` and `InactivePower` guards (`INV-2`). All remaining domain precondition rejections in `execute_campaign_action` (outside `MatchEnded`, `InactivePower`, `IntegerOverflow`, and `SimCoreError`) return `CampaignErrorCode::PreconditionFailed`.

| `CampaignAction` Variant | Variant-Specific Validation Preconditions | Atomic State Mutation (`execute_campaign_action`) |
| :--- | :--- | :--- |
| `DeclareWar { target }` | `target` exists in `major_powers` or `minor_nations` (`InvalidTarget` if unknown); `target` is on a different `SideId` from `active_power` (`InvalidTarget` if same side); `target` is `spawned == true` and `!capitulated` (`RuleViolation`); if `target` is on the opposing `PlayableSide`, `!(active_power.belligerent && target.belligerent)` (`RuleViolation` if already mutually at war); if `target` is an unaligned neutral minor (`controlling_major_power == None`), at least one non-capitulated `MajorPower` exists on `opposing_side(active_side)` (`RuleViolation` otherwise). | Pre-validate opposing controller selection (`min_by_key(|(id, p)| (if p.belligerent { 0 } else { 1 }, id))` for neutral minors), command-node binding, and `AllocationProbe` for any dormant mobilization forces. Flip `active_power` to `belligerent = true` if `!active_power.belligerent`; if `target` is opposing-side major or aligned minor whose controller is `!belligerent`, flip target's major power to `belligerent = true` (or target minor if controller already belligerent); if `target` is an unaligned neutral minor, flip chosen `opposing_controller` to `belligerent = true` (if not yet), align neutral minor under `opposing_controller` via §2.3.1, and mobilize its dormant forces. Emit `WarEntered` and (if neutral) `MinorAligned` events; `ic_spent = 0`. |
| `InfluenceMinor { minor_nation_id, ic_spend }` | `minor_nation_id` exists in `minor_nations` (`InvalidTarget`); target minor is `spawned == true`, `!capitulated`, `!minor_def.spawnable_midgame`, and `controlling_major_power.is_none()` (`RuleViolation`); `ic_spend.get() >= 1` (`RuleViolation` if `<= 0`; `SafeI64` guarantees `<= MAX_JS_SAFE_INT`); `available_ic >= ic_spend.get()` (`InsufficientResources`). | Compute signed current alignment on `-10_000..=+10_000` (`Allies = +bps`, `Axis = -bps`, `None = 0`), checked-`i128` shift `(ic_spend * INFLUENCE_BPS_PER_IC).min(20_000)`, clamp `updated_signed = (current + dir * shift).clamp(-10_000, 10_000)` (`dir = +1` Allies, `-1` Axis). If reaching `±10_000` toward `active_side` (`MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS`), pre-validate minor command-node binding and `AllocationProbe` for `minor_mobilization_forces` before mutating. Deduct `ic_spend` from `active_power`'s `available_ic` via `set_power_economy`; then either align & mobilize via §2.3.1 (when threshold reached) or call `world.set_minor_alignment(&minor_nation_id, updated_alignment)?` (normalizing `0` to `None`). Record `ic_spent = ic_spend.get()`. |
| `RespondDecision { event_id, option_id }` | `event_id` exists in `scenario.events().events` with `decision_prompt.is_some()` (`InvalidTarget`); `option_id` exists in `decision_prompt.options` (`InvalidTarget`); `event_id` is currently in `pending_decisions` (`RuleViolation` if absent); `pending_decisions[event_id] == active_power` (`NotOwnedByActivePower` if owned by another own-side power). | Pre-validate any entity-ID allocation headroom needed by `option.effects` via `AllocationProbe`. Clear `event_id` via `world.clear_pending_decision(&event_id)?` and execute `option.effects` in authored order via §2.3.3 (halting early if `TriggerVictory` sets `victor`). Record `ic_spent = 0` and return emitted `DomainEvent`s. |

* **Deterministic `ValidationErrorCode` Evaluation Order (1:1):** `NotActivePower` (capitulated `active_power`, checked first in domain validation across all 3 variants) -> `InvalidTarget` (unknown `target`, same-side `target` on `DeclareWar`, unknown `minor_nation_id`, unknown `event_id`, event without `decision_prompt`, unknown `option_id`) -> `NotOwnedByActivePower` (`pending_decisions[event_id]` owned by a different own-side major power on `RespondDecision`) -> `RuleViolation` (unspawned, capitulated, already-at-war, or no-opposing-controller on `DeclareWar`; non-pending `event_id` on `RespondDecision`; unspawned, capitulated, `spawnable_midgame`, or already-aligned minor, or `ic_spend <= 0` on `InfluenceMinor`) -> `InsufficientResources` (`available_ic < ic_spend` on `InfluenceMinor`, evaluated strictly after minor eligibility and `ic_spend >= 1`).
* **Frame Condition:** `execute_campaign_action` never mutates `world.turn_meta().action_seq`, never modifies unrelated nations' `morale_bps`/`mobilization_bps`/`belligerent`/`alignment`, preserves `PowerEconomyState` fields (`materials`, `fuel`, `manpower`, `last_ic_headroom_bps`) on `InfluenceMinor`, and mutates zero `WorldState` fields on any error.

#### 2.3.3 Declarative Campaign Event Engine (`evaluate_campaign_events` & `resolve_expired_pending_decisions`)

* **Calendar Evaluation (`campaign_date_for_turn`):** Uses the exact proleptic Gregorian day-ordinal arithmetic anchored at `0000-03-01` (matching `ground_and_supply::calendar_date_for_turn` bit-for-bit): `elapsed_days = (u64::from(turn - 1)) * u64::from(calendar.days_per_round)`, returning `(year, month, day)` via checked `i64` arithmetic (`InvalidCalendar` on `turn == 0`, `days_per_round == 0`, or invalid start date; `IntegerOverflow` on ordinal/year overflow).
* **Condition Evaluation (`evaluate_condition`):** Pure read-only evaluation enforcing `depth <= MAX_CONDITION_DEPTH` (`PreconditionFailed` if exceeded):
  * `All { conditions }` / `Any { conditions }` / `Not { condition }`: standard short-circuiting boolean logic (`PreconditionFailed` if `conditions` is empty).
  * `TurnAtLeast { turn }`: `world.turn_meta().turn >= turn`.
  * `DateAtLeast { year, month, day }`: `let date = campaign_date_for_turn(&scenario.meta().calendar, world.turn_meta().turn)?; (date.year, date.month, date.day) >= (year, month, day)`.
  * `HexControlledBy { hex, side }`: resolve `hex_id = scenario.hex_id(hex)?`, inspect `world.hex_dynamic(hex_id)?.owner`; `true` iff `Some(owner_slot)` resolves to a spawned, non-capitulated nation whose current `side_id == *side`.
  * `NationBelligerent { nation }`: `true` iff `world.diplomacy_weather().nation_diplomatic_status(nation)` is `Some(status)` with `status.spawned && status.belligerent`.
  * `NationCapitulated { nation }`: `true` iff `Some(status)` has `status.spawned && status.capitulated`.
  * `DecisionFlagSet { flag }`: `world.diplomacy_weather().decision_flags.get(flag).copied().unwrap_or(false)`.
  * `AlignmentAtLeast { minor_nation, side, threshold_bps }`: inspect `world.diplomacy_weather().minor_nations.get(minor_nation)` (`PreconditionFailed` if unknown); if `!minor.spawned || minor.capitulated` -> `false`; if `minor.controlling_major_power.is_some()` -> `true` iff `minor.side_id` maps to `SideDef::Playable { side: s }` with `s == *side` (aligned equals `10_000` bps toward its side); if unaligned -> `threshold_bps == 0 || minor.alignment.is_some_and(|a| a.side == *side && a.bps >= threshold_bps)`.
* **Effect Execution (`apply_event_effects` — All 11 `EventEffect` Variants):** Executes effects in authored slice order, halting immediately if `world.turn_meta().victor.is_some()`:
  1. `SetBelligerent { nation, belligerent }`: fail closed with `PreconditionFailed` if `!belligerent`; graceful no-op if `nation` is unspawned, capitulated, already belligerent, or an unaligned minor; otherwise transition to `belligerent = true` (if targeting an aligned minor whose controlling major power is `!belligerent`, flip the controlling major power first, which atomically flips the minor and its active siblings) and emit `DomainEvent::WarEntered` for every nation flipped `false -> true`.
  2. `DeclareWar { aggressor, target }`: graceful no-op if `aggressor` or `target` is capitulated, unspawned, on the same `SideId`, already mutually belligerent, or (for neutral minor targets) zero active opposing major powers exist; otherwise executes the identical war-entry / neutral-alignment / mobilization transition as `CampaignAction::DeclareWar`.
  3. `AlignMinor { minor_nation, controlling_major_power }`: graceful no-op if `minor_nation` is already aligned, `spawnable_midgame`, or capitulated, or `controlling_major_power` is capitulated; otherwise aligns and mobilizes via §2.3.1.
  4. `SpawnMinorNation { minor_nation, controlling_major_power }`: graceful no-op if `minor_nation` is already spawned, not `spawnable_midgame`, or capitulated, or `controlling_major_power` is capitulated; otherwise spawns, binds command node, emits `DomainEvent::MinorSpawned` (+ `WarEntered` if controller belligerent), and mobilizes `minor_mobilization_forces` via §2.3.1.
  5. `TransferHexes { hexes, new_owner }`: graceful no-op if `new_owner` is unspawned or capitulated; otherwise for each `coord` in authored order (resolving `hex_id = scenario.hex_id(coord)?`), skip if already owned by `Some(new_owner)`. Before writing `set_hex_owner`:
     * If a ground unit occupies `hex_id` and `!can_share_friendly_access(world, unit_controller, new_owner)?`, relocate it via `world.move_ground_unit` (which leaves `movement_points_remaining` and `has_acted` unchanged) to the nearest unoccupied land hex satisfying `can_share_friendly_access(world, unit_controller, candidate_owner)` minimized by `(hex_distance(coord, candidate), candidate_hex_id)`, or destroy it via `world.destroy_ground_unit` if zero legal hexes exist.
     * If a `FieldHq` occupies `hex_id` and `!can_share_friendly_access(world, hq_power, new_owner)?`, relocate it via `world.move_field_hq` to the nearest land hex satisfying `can_share_friendly_access(world, hq_power, candidate_owner)` (preferring `FieldHq`-free hexes, minimized by `(hex_distance, candidate_hex_id)`), or if none exists, reassign any attached subordinates to the `FieldHq`'s parent `TheaterBranchCommand` via `world.reassign_command` and call `world.remove_field_hq`.
     * Commit `world.set_hex_owner(hex_id, Some(new_owner.clone()))?` and emit `DomainEvent::HexCaptured { hex: coord, old_owner, new_owner: new_owner.clone(), has_port: static_hex.port_level > 0, has_airfield: static_hex.airfield_level > 0 }`. (Port ships and air wings on captured facilities are reconciled by `turn_engine` via `naval_and_air_ops::reconcile_captured_facility`; `RSK-011`.)
  6. `SpawnUnit { unit, owner_nation, command_node_id }`: graceful no-op if `owner_nation` is unspawned, unaligned, or capitulated (or its controlling major power is capitulated); resolve operational `command_node_id` (using supplied `Some(id)` if operational and owned by `controller`, else owner's `default_command_node_id`, else lowest `TheaterBranchCommand`, else lowest `FieldHq`) and spawn via §2.3.1.
  7. `AdjustMorale { nation, delta_bps }`: graceful no-op if `nation` is unspawned or capitulated; clamp `i32::from(current) + i32::from(delta_bps)` to `0..=BPS_SCALE` and call `world.set_nation_morale_bps(nation, clamped)?`.
  8. `AdjustMobilization { nation, delta_bps }`: graceful no-op if `nation` is unspawned or capitulated; clamp `i32::from(current) + i32::from(delta_bps)` to `0..=BPS_SCALE` and call `world.set_nation_mobilization_bps(nation, clamped)?`.
  9. `SetDecisionFlag { flag, value }`: call `world.set_decision_flag(flag, value)?`.
  10. `GrantResources { major_power, materials, fuel, manpower }`: graceful no-op if `major_power` is capitulated; saturating-add non-negative `materials` (stripping zero entries), `fuel`, and `manpower` clamped to `0..=sim_core::MAX_JS_SAFE_INT` via checked `i128`, preserving `available_ic`, `last_ic_headroom_bps`, and unreferenced `MaterialId` keys, and commit via `world.set_power_economy`.
  11. `TriggerVictory { winner }`: if `world.turn_meta().victor.is_none()`, call `world.set_victor(winner)?` and emit `DomainEvent::VictoryTriggered { winner }`.
* **`evaluate_campaign_events` Pass Semantics:** Iterates `scenario.events().events` in ascending `EventId` order. Skips events already in `fired_one_shot_events`, already in `pending_decisions`, or halted by `victor.is_some()`. When `evaluate_condition == true`, records `event_id` in `triggered_events`, calls `mark_one_shot_event_fired` if `event_def.one_shot`, applies `event_def.effects`, and (if `victor.is_none()` and `decision_prompt` targets a non-capitulated `MajorPower`) registers `world.set_pending_decision` and appends `event_id` to `registered_decisions`.
* **`resolve_expired_pending_decisions(world, power)` Pass Semantics:** Validates `victor.is_none()` (`MatchEnded`) and active non-capitulated `power` (`PreconditionFailed` / `InactivePower`), collects all `event_id`s in `world.diplomacy_weather().pending_decisions` targeting `power` in ascending `EventId` order, and for each (while `victor.is_none()`): clears via `clear_pending_decision`, appends to `resolved_decisions`, and applies `prompt.options[&prompt.default_option_id].effects`.
* **Frame Condition:** Untriggered events, `fired_one_shot_events` of other events, unrelated pending decisions, and `turn_meta.action_seq` remain unmodified.

#### 2.3.4 Nation Capitulation (`evaluate_capitulations`)

`evaluate_capitulations(world)` (`PHASE_CAPITULATION_CHECK`) rejects `victor.is_some()` (`MatchEnded`) and evaluates all spawned, non-capitulated nations in canonical deterministic order (aligned & unaligned `MinorNation`s in ascending `MinorNationId` order, followed by `MajorPower`s in ascending `MajorPowerId` order):
1. **Eligibility Predicate:** A spawned, non-capitulated nation `N` is eligible to capitulate if and only if:
   * **(a) Capital Occupation + Morale Threshold:** `world.hex_dynamic(N.capital_hex)?.owner` is `Some(occupier)` belonging to a spawned, non-capitulated nation on a `PlayableSide` `victor_side` distinct from `N.side_id`, AND `N.morale_bps <= def.capitulation_threshold_bps`; OR
   * **(b) Belligerent Morale Collapse:** `N.belligerent == true` AND `N.morale_bps == 0` (setting `victor_side = opposing_side(N_playable_side)`).
2. **Conqueror Power Selection:** For eligible `N` capitulating to `victor_side`, pick `conqueror_power: MajorPowerId` deterministically as: (i) the controlling `MajorPowerId` of `N.capital_hex`'s occupier if that occupier is on `victor_side` and its controlling major power is `!capitulated`, else (ii) the lowest active (`!capitulated`) `MajorPowerId` on `victor_side` (preferring belligerent powers first), else (iii) the lowest declared `MajorPowerId` on `victor_side`.
3. **Controlling-Major Cascade & Atomic Cleanup:**
   * If `N` is a `MajorPower`, first expand the capitulation batch to include all of `N`'s remaining spawned, non-capitulated aligned minors in ascending `MinorNationId` order (followed by `N` itself) so no active aligned minor is ever orphaned under a capitulated controller or blocks `sim_core::ensure_no_cross_power_embarked_units`.
   * For every capitulating nation `C` in the batch:
     1. Destroy all `ground_units` owned by `C` (`destroy_ground_unit` in ascending `UnitId` order, covering both `LandHex` and `Embarked`).
     2. Destroy all `task_forces` owned by `C` (`destroy_task_force` in ascending `TaskForceId` order — atomically clearing any cross-power embarked ground units aboard `C`'s ships so `sim_core::capitulate_nation` always satisfies `ensure_no_cross_power_embarked_units`).
     3. Remove all `port_ships` owned by `C` (`remove_port_ship` in ascending `ShipId` order) and destroy all `air_wings` owned by `C` (`destroy_air_wing` in ascending `AirWingId` order).
     4. If `C` is a `MajorPower`: remove all `fixed_attachments` owned by `C` (`remove_fixed_attachment` in ascending `AttachmentId` order), remove all `FieldHq` nodes owned by `C` (`remove_field_hq` in ascending `CommandNodeId` order — zero subordinates remain), and clear all `pending_decisions` owned by `C` (`clear_pending_decision` in ascending `EventId` order).
     5. Transfer every remaining land hex with `hex.owner == Some(C)` in ascending `HexId` order to `Some(NationId::Major { id: conqueror_power })` via `set_hex_owner` (relocating/removing any non-friendly ground units or `FieldHq`s on transferred hexes using §2.3.3's `TransferHexes` rule), emitting `DomainEvent::HexCaptured` for each transferred hex.
     6. Call `world.capitulate_nation(&C)?`, record `C` in `capitulated_nations`, and emit `DomainEvent::NationCapitulated { nation: C, victor_side }`.
   * Note: Active `production_queue` pruning for `C` is invoked by `turn_engine` via `economy_and_production::prune_capitulated_production_orders` upon receiving `DomainEvent::NationCapitulated` (`RSK-133`), preserving zero coupling from Cut 9 to Cut 8.
* **Frame Condition:** Non-capitulating nations' entities, stockpiles, hexes, and `turn_meta.action_seq` remain unmodified, and `world.verify_cinv6()` holds after every call.

#### 2.3.5 Victory Condition Evaluation (`evaluate_victory`)

`evaluate_victory(world, is_end_of_round)` (`PHASE_VICTORY_CHECK`):
1. Compute total controlled land-hex `victory_points` for `PlayableSide::Allies` (`allies_vp`) and `PlayableSide::Axis` (`axis_vp`) by summing `static_hex.victory_points` (`i128` checked, clamped to `0..=sim_core::MAX_JS_SAFE_INT`) across all land hexes owned by spawned, non-capitulated nations on each playable side.
2. If `world.turn_meta().victor` is already `Some(existing)`, return `Ok(VictoryOutcome { winner: Some(existing), allies_vp, axis_vp, events: Vec::new() })` with zero mutation.
3. **Rule 1 (Total Side Capitulation):** Count active (`!capitulated`) `MajorPower`s on `Allies` (`active_allies`) and `Axis` (`active_axis`):
   * `active_axis == 0 && active_allies > 0` -> `winner = Some(PlayableSide::Allies)`.
   * `active_allies == 0 && active_axis > 0` -> `winner = Some(PlayableSide::Axis)`.
   * `active_allies == 0 && active_axis == 0` -> break tie via VP (`if axis_vp > allies_vp { Axis } else { Allies }`).
4. **Rule 2 (`max_rounds` Time-Limit VP Tiebreak):** If `winner.is_none() && is_end_of_round && world.turn_meta().turn >= scenario.meta().calendar.max_rounds`:
   * `winner = Some(if axis_vp > allies_vp { PlayableSide::Axis } else { PlayableSide::Allies })` (Allies win exact VP ties as defending coalition, eliminating draw-state ambiguity under `Option<PlayableSide>`).
5. If `let Some(resolved_winner) = winner`: call `world.set_victor(resolved_winner)?` and emit `DomainEvent::VictoryTriggered { winner: resolved_winner }`.
* **Frame Condition:** When `winner.is_none()` (or already set), `WorldState` is completely unmodified.

### 2.4 System Invariants

| ID | Core Link | Normative Invariant |
| :--- | :--- | :--- |
| **INV-1** | `CINV-1` | All proleptic Gregorian calendar calculations, `ConditionExpr` evaluations, alignment shifts, morale/mobilization clamps, VP tallies, entity spawns, and capitulation/event orderings use pure checked integer / `i128` arithmetic and canonical `BTreeMap`/`HexId`/`EventId`/`NationId` ordering, producing bit-identical canonical `WorldStateHash` values across native `x86_64` and `wasm32-unknown-unknown`. |
| **INV-2** | `CINV-2` | `CampaignActionValidator` reads strictly `ValidationView` and `StaticScenario` (zero hidden enemy ground truth or `action_seq` exposure); `MajorPower` `Side`s remain immutable for the entire match (`RSK-040`, `RSK-075`); unaligned neutral minors remain isolated on `SideDef::Neutral` until aligned/war-entered; `FowSession` refreshes persistent visibility cleanly across war entry, minor alignment/spawning, hex transfer, and capitulation without unspotted enemy leaks or orphaned neutral visibility; and all error messages are static non-reflecting templates. |
| **INV-3** | `CINV-4` | Every illegal `CampaignAction` (wrong domain, post-victory, capitulated active power, same-side war target, already at war, non-pending or foreign decision, insufficient IC) fails closed with exact 1:1 `CampaignActionValidator` / `execute_campaign_action` parity and strictly zero `WorldState` mutation. |
| **INV-4** | `CINV-6` | Every minor alignment, mid-game breakaway spawn, unit mobilization, `TransferHexes` relocation, and capitulation cleanup mutates solely via `sim_core` `CINV-6` mutators and upholds `WorldState::verify_cinv6() == Ok(())` (valid 3-tier command hierarchy, single ground unit per land hex, ship conservation, zero cross-power embarked leftovers on capitulated nations, and valid `RoleTopology`). |
| **INV-5** | Scope | `EventEffect::SetBelligerent` and war entry are strictly one-way (`false -> true`), `one_shot` campaign events fire at most once (`fired_one_shot_events`), `pending_decisions` never double-register or linger for capitulated powers, and `GrantResources` saturates safely within `0..=sim_core::MAX_JS_SAFE_INT`. |
| **INV-6** | Scope | Campaign victory (`WorldState::turn_meta().victor`) is permanent and one-way (`None -> Some(PlayableSide)`), triggered deterministically by `EventEffect::TriggerVictory`, total opposing major-power capitulation, or end-of-round `turn >= max_rounds` VP comparison. |

### 2.5 External Versions & Dependencies

| Dependency / Platform | Pinned Version | Role | Source / Anchor |
| :--- | :--- | :--- | :--- |
| Rust Toolchain | `1.100.1` (`edition = "2024"`, target `wasm32-unknown-unknown`) | Native `x86_64` & `wasm32` compilation and unit tests | `rust-toolchain.toml` |
| `sim_core` | `path = "../sim_core"` | Authoritative `WorldState`, `CampaignAction`, `DomainEvent`, `CINV-6` mutators | `crates/sim_core/Cargo.toml` |
| `fog_of_war` | `path = "../fog_of_war"` | `ValidationView`, `DomainActionValidator`, `ValidationError`, `FowError`, `FowSession` | `crates/fog_of_war/Cargo.toml` |
| `thiserror` | `2.0.21` (workspace) | Non-reflecting `CampaignError` derivation | Root `Cargo.toml` |
| `wasm-bindgen` | `=0.2.130` (workspace, `wasm32` dev-dep only) | Exact-pinned `wasm-bindgen-cli` lockstep (`RSK-078`) | Root `Cargo.toml` |
| `wasm-bindgen-test` | `0.3.80` (workspace, `wasm32` dev-dep only) | `wasm32-unknown-unknown` hash-parity verification | Root `Cargo.toml` |
| Node.js | `22 LTS` | `wasm32-unknown-unknown` test execution runtime | CI / local toolchain |

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* Pure-Rust `crates/campaign_and_events` workspace crate (manifest wiring in §2.2.1).
* Native unit tests, `FowSession` / `CompositeActionValidator` / `CINV-2` visibility-canary integration tests, and `wasm32-unknown-unknown` canonical hash-parity tests.

### 3.2 Explicit Non-Goals

* **No edits to Cuts 1–8 crates or TypeScript packages** (`scenario_schema`, `sim_core`, `fog_of_war`, `ground_and_supply`, `tactical_executor`, `economy_and_production`, `xtask`, `packages/**`).
* **No `MajorPower` side-switching or `> 2` playable sides** (`RSK-040`, `RSK-075`; deferred to v2).
* **No macro turn-loop orchestration or cross-cut cleanup calls:** Owned by `turn_engine` (Cut 11), which consumes Cut 9's emitted `DomainEvent`s (`HexCaptured` -> `naval_and_air_ops::reconcile_captured_facility`, `NationCapitulated` -> `economy_and_production::prune_capitulated_production_orders`, plus `ground_and_supply::recompute_supply`).
* **No seasonal weather rolling or Hardware Tech R&D:** Already implemented in `ground_and_supply` (Cut 4) and `economy_and_production` (Cut 8).

### 3.3 Deferred Options

| Option | Decision | Rationale / Revisit Path |
| :--- | :--- | :--- |
| Multi-turn diplomatic influence decay or diminishing returns | Deferred | Fixed linear `INFLUENCE_BPS_PER_IC = 50` keeps `InfluenceMinor` transparent and deterministic for human players, Standard AI, and LLM advisors; revisit under a future `ruleset_version` bump. |
| Draw / stalemate campaign outcome on exact `max_rounds` VP tie | Deferred / Avoided | Frozen `sim_core::TurnMeta::victor` is `Option<PlayableSide>`; awarding exact VP ties to `PlayableSide::Allies` guarantees a decisive terminal outcome without breaking `PROTOCOL_ABI_VERSION`. |
| Event-triggered stochastic PRNG branching | Deferred | `scenario_schema::DeclarativeEventDef` encodes deterministic boolean AST conditions and ordered effect lists without probability weights; `EntityRngKey::Event` remains reserved in `sim_core` for future `schema_version` extensions. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `crates/campaign_and_events/Cargo.toml` | linter |
| [ ] | Workspace `Cargo.toml` registration (`members` and `default-members`) | linter |
| [ ] | Ruleset Constants, Reserved `SimPhaseId`s, Error Taxonomy & Calendar/Condition Helpers (`campaign_and_events`) | unit, linter |
| [ ] | Read-Only `CampaignActionValidator` & Atomic Two-Phase `execute_campaign_action` (`DeclareWar`, `InfluenceMinor`, `RespondDecision`) | unit |
| [ ] | Runtime `MinorNation` Alignment, `spawnable_midgame` Spawning & Dormant `minor_mobilization_forces` Activation | unit |
| [ ] | Declarative Campaign Event Evaluator & Pending Decision Timeout Engine (`evaluate_campaign_events`, `resolve_expired_pending_decisions`) | unit |
| [ ] | Nation Capitulation Engine & Entity/Territory Cleanup (`evaluate_capitulations`) | unit |
| [ ] | Campaign Victory Evaluator (`evaluate_victory`) | unit |
| [ ] | `wasm32-unknown-unknown` Canonical Hash-Parity Verification | unit |

### 4.2 Invariant & Requirement Coverage Table

| ID | Primary Verification Tier | Grading / Verification Policy |
| :--- | :--- | :--- |
| **G-1** | `linter` | Deterministic Assertion |
| **G-2** | `unit` | Deterministic Assertion |
| **G-3** | `unit` | Deterministic Assertion |
| **G-4** | `unit` | Deterministic Assertion |
| **G-5** | `unit` | Deterministic Assertion |
| **G-6** | `unit` | Deterministic Assertion |
| **INV-1** | `unit` | Deterministic Assertion |
| **INV-2** | `unit` | Deterministic Assertion |
| **INV-3** | `unit` | Deterministic Assertion |
| **INV-4** | `unit` | Deterministic Assertion |
| **INV-5** | `unit` | Deterministic Assertion |
| **INV-6** | `unit` | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **Native Build, Lint & Unit/Integration Tests (`CI=true`, `CARGO_BUILD_JOBS=8`):**
   * `cargo clippy -j 8 -p campaign_and_events --all-targets -- -D warnings` (`G-1`)
   * `cargo test -j 8 -p campaign_and_events` verifying:
     * Proleptic Gregorian `campaign_date_for_turn` (including leap years, century boundaries, invalid turn/calendar rejection), `From<CampaignError> for FowError`, and all 10 `ConditionExpr` variants (`All`, `Any`, `Not`, `TurnAtLeast`, `DateAtLeast`, `HexControlledBy`, `NationBelligerent`, `NationCapitulated`, `DecisionFlagSet`, `AlignmentAtLeast`, plus depth ceiling `MAX_CONDITION_DEPTH`) (`G-1`, `G-4`, `INV-1`).
     * Full `CampaignActionValidator` (mounted in `CompositeActionValidator::with_campaign` under `validate_stage2_action`, `FowSession::validate_action`, and `validate_live_action`) and `execute_campaign_action` 1:1 parity across `DeclareWar`, `InfluenceMinor`, and `RespondDecision`: exact `ValidationErrorCode` precedence (`NotActivePower`, `InvalidTarget`, `NotOwnedByActivePower`, `InsufficientResources`, `RuleViolation`), zero `WorldState` mutation on error, zero `action_seq` mutation, neutral-minor war alignment & mobilization, IC alignment shift + threshold join (`MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS`), `MAX_THEATERS_PER_POWER` theater fallback, and `AllocationProbe` overflow abort near `u64::MAX` (`G-2`, `G-3`, `INV-2`, `INV-3`, `INV-4`).
     * Declarative `evaluate_campaign_events` and `resolve_expired_pending_decisions` across all 11 `EventEffect` variants (`SetBelligerent` one-way guard, `DeclareWar`, `AlignMinor`, `SpawnMinorNation`, `TransferHexes` with hostile ground-unit & `FieldHq` relocation/removal and `HexCaptured` emission, `SpawnUnit` with 2-tier hex fallback, `AdjustMorale`, `AdjustMobilization`, `SetDecisionFlag`, `GrantResources` with `MAX_JS_SAFE_INT` saturation, `TriggerVictory` halting remaining events/effects), `one_shot` non-refiring, pending decision non-duplication and timeout auto-resolution via `default_option_id`, and `CINV-2` `FowSession` visibility-refresh canaries across war entry, breakaway spawn, and hex transfers (`G-3`, `G-4`, `INV-2`, `INV-4`, `INV-5`).
     * `evaluate_capitulations` across capital occupation + morale threshold, belligerent collapse at `morale_bps == 0`, controlling-major cascade to active aligned minors, cross-power embarked ground units aboard capitulating task forces (`ensure_no_cross_power_embarked_units`), `FieldHq`/`fixed_attachments`/`pending_decisions` cleanup, hex transfer + `HexCaptured` + `NationCapitulated` emission, post-op `verify_cinv6()`, and `FowSession` `CINV-2` canary verification (`G-5`, `INV-2`, `INV-4`).
     * `evaluate_victory` across total opposing major-power capitulation, end-of-round `turn >= max_rounds` VP comparison (Allies win, Axis win, exact tie -> Allies), non-end-of-round non-triggering, idempotency once `victor` is set, and `DomainEvent::VictoryTriggered` emission (`G-6`, `INV-6`).
2. **WebAssembly Determinism & Cross-Cut Drift Checks:**
   * `cargo clippy -j 8 --target wasm32-unknown-unknown -p campaign_and_events --lib -- -D warnings` verifying non-test `wasm32` panic-free clippy denies (`G-1`).
   * `cargo test -j 8 --target wasm32-unknown-unknown -p campaign_and_events` asserting bit-identical canonical `WorldStateHash` vectors across native and `wasm32` (`G-1`, `G-6`, `INV-1`).
   * `cargo test -j 8` across workspace `default-members` and `cargo run -j 8 -p xtask -- check` verifying zero upstream drift across Cuts 1–8.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
