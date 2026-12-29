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

`crates/campaign_and_events` is **Cut 9** of the Open-Hex simulation architecture, depending strictly on `scenario_schema` (Cut 1, strictly for `scenario_schema::is_valid_key_string`), `sim_core` (Cut 2), and `fog_of_war` (Cut 3). It implements the pure-Rust deterministic diplomacy state machine (`DeclareWar`, `InfluenceMinor`, `RespondDecision`), pair-wise `belligerent == true` war-entry propagation on immutable historical `MajorPower` `Side`s, unaligned neutral and `spawnable_midgame` `MinorNation` alignment/spawning with dormant Order of Battle (OOB) `OobSpec::minor_mobilization_forces` activation, declarative boolean-AST campaign event evaluation, pending decision lifecycle and timeout resolution, capitulation cleanup, and victory-condition evaluation. `CINV-*` and `RSK-*` identifiers throughout this document reference `docs/openspec/architecture_brief.md` Sections 1 and 4.

### 1.2 Problem Statement

Cuts 1–8 established scenario loading, `WorldState` storage/mutators, Fog-of-War projection/validation, land warfare, tactical execution, LLM orchestration, and industrial economy, but Open-Hex still lacks Cut 9's campaign-layer state machine: Fog-of-War-safe diplomacy actions, declarative boolean-AST events with pending decision lifecycles, runtime minor alignment/breakaway mobilization, and deterministic capitulation and victory resolution.

### 1.3 Measurable Goals

| ID | Measurable Goal |
| :--- | :--- |
| **G-1** | `crates/campaign_and_events` compiles cleanly for native `x86_64` and `wasm32-unknown-unknown` with `scenario_schema` (direct runtime dependency strictly for `scenario_schema::is_valid_key_string`; zero new transitive crates since `sim_core` already depends on it), `sim_core`, `fog_of_war`, and workspace `thiserror` only, under non-test panic-free clippy denies (§2.2.1), with zero edits to Cuts 1–8 crates or `packages/**`. |
| **G-2** | `CampaignActionValidator` (mounted via `fog_of_war::CompositeActionValidator::with_campaign`) and `execute_campaign_action` achieve 1:1 validation/execution parity across all 3 `CampaignAction` variants (`DeclareWar`, `InfluenceMinor`, `RespondDecision`) with zero hidden-state leaks (`CINV-2`) and strictly zero `WorldState` mutation on rejection (`CINV-4`). |
| **G-3** | War declarations and diplomatic alignment enforce immutable historical `MajorPower` `Side`s (`RSK-040`, `RSK-075`), one-way `belligerent: false -> true` propagation to aligned active minors, and runtime `MinorNation` alignment/spawning (`minor_theater_<slug>` creation under `MAX_THEATERS_PER_POWER` with deterministic fallback and `OobSpec::minor_mobilization_forces` deployment under `CINV-6`). |
| **G-4** | `evaluate_campaign_events` and `resolve_expired_pending_decisions` deterministically evaluate all 10 `ConditionExpr` variants (including proleptic Gregorian `DateAtLeast`), apply all 11 `EventEffect` variants in canonical order, guarantee `one_shot` events never re-fire, and resolve timed-out pending decisions via `default_option_id`. |
| **G-5** | `evaluate_capitulations` uses a two-phase snapshot and cascade batch to deterministically capitulate eligible nations (capital occupied by opposing `PlayableSide` with `morale_bps` in basis points (bps) `<= capitulation_threshold_bps`, or belligerent collapse at `morale_bps == 0`), cascade controlling-major capitulation to active aligned minors, disband entities/attachments/`FieldHq`s (including sinking capitulated-minor `ShipRecord`s inside surviving task forces via `sink_ships_in_task_force`), transfer remaining hexes when a surviving conqueror power exists emitting `DomainEvent::HexCaptured` and `DomainEvent::NationCapitulated`, and preserve `WorldState::verify_cinv6()`. |
| **G-6** | `evaluate_victory` deterministically declares a permanent one-way campaign `PlayableSide` victor on total opposing major-power capitulation or end-of-round `turn >= max_rounds` victory points (VP) comparison, emitting `DomainEvent::VictoryTriggered`, with bit-identical canonical `WorldStateHash` across native `x86_64` and `wasm32-unknown-unknown` (`CINV-1`). |

---

## 2. System Architecture, Interface Schemas & Invariants

### 2.1 High-Level Architecture

`crates/campaign_and_events` exposes composable pure-Rust validation, action execution, and turn-phase entrypoints orchestrated by `turn_engine` (Cut 11). It never invokes `WorldState::advance_action_seq()` (owned by `turn_engine` / `FowSession::execute_action`), never reverses the DAG into `ground_and_supply`, `economy_and_production`, or `naval_and_air_ops`, and emits `sim_core::DomainEvent` vectors that `turn_engine` and session callers wrap via `annotate_campaign_events` (`§2.2.3`) when returning events from closures passed to `FowSession::{execute_action, mutate_world, complete_turn}` (so `fog_of_war` performs eager per-side redaction, including `MinorAligned`/`MinorSpawned.command_node_id`, and refreshes persistent visibility from `WorldState`). This is the canonical cross-cut routing contract: `turn_engine` routes `HexCaptured` -> `naval_and_air_ops::reconcile_captured_facility`, `NationCapitulated` -> `economy_and_production::prune_capitulated_production_orders`, and triggers `ground_and_supply::recompute_supply` (`RSK-011`, `RSK-071`, `RSK-133`).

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
  * `[dependencies]`: `scenario_schema = { path = "../scenario_schema" }` (strictly for `scenario_schema::is_valid_key_string` and `ScenarioBundle` test fixtures; already a transitive dependency of `sim_core`, zero new transitive crates), `sim_core = { path = "../sim_core" }`, `fog_of_war = { path = "../fog_of_war" }`, `thiserror = { workspace = true }`. (`FowSession`, `CompositeActionValidator`, `validate_stage2_action`, and `validate_live_action` are unconditionally exported by the runtime `fog_of_war` dependency.)
  * `[target.'cfg(target_arch = "wasm32")'.dev-dependencies]`: `wasm-bindgen = { workspace = true }`, `wasm-bindgen-test = { workspace = true }` (version pins in `§2.5`).
* Crate root enforces `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]`.

#### 2.2.2 Reserved `SimPhaseId`s & Fixed `ruleset_version: "1.0"` Constants

`sim_core` reserves `SimPhaseId(300..400)` for `campaign_and_events`:

| Constant | Value | Role |
| :--- | :--- | :--- |
| `PHASE_CAMPAIGN_EVENTS` | `SimPhaseId(300)` | Declarative campaign event condition evaluation and effect execution. |
| `PHASE_PENDING_DECISION_TIMEOUT` | `SimPhaseId(310)` | End-of-power-turn auto-resolution of unanswered pending decisions via `default_option_id`. |
| `PHASE_CAPITULATION_CHECK` | `SimPhaseId(320)` | Nation capitulation evaluation and entity/territory cleanup. |
| `PHASE_VICTORY_CHECK` | `SimPhaseId(330)` | Campaign victory condition check (total capitulation and `max_rounds` VP tiebreak). |
| `INFLUENCE_BPS_PER_IC` | `50_u16` | Alignment shift (`0.5%` / `50` bps) per Industrial Capacity (IC) spent in `CampaignAction::InfluenceMinor`. |
| `MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS` | `10_000_u16` | Alignment magnitude (`100%`) at which `InfluenceMinor` immediately aligns an unaligned minor under `active_power`. |
| `MAX_CONDITION_DEPTH` | `8_usize` | Defensive maximum 1-based nesting depth enforced when evaluating `ConditionExpr` trees (root/leaf depth `= 1`, matching `scenario_schema::MAX_EVENT_CONDITION_DEPTH = 8`; `depth > MAX_CONDITION_DEPTH` fails closed with `PreconditionFailed`). |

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
  * `CampaignError::new(code: CampaignErrorCode, message: &'static str) -> Self` constructs errors strictly from static non-reflecting templates (`CINV-2`). `InactivePower` covers both a capitulated `active_power` in `execute_campaign_action` and a capitulated target `power` in `resolve_expired_pending_decisions`.
  * Infallible `From<CampaignError> for FowError` constructs `FowError { code, message }` directly (`MatchEnded -> MatchEnded`, `InactivePower -> InactiveSide`, `IntegerOverflow -> IntegerOverflow`, `PreconditionFailed | InvalidCalendar | SimCoreError -> SimCoreError`).
* **Untrusted-Action Entrypoints:**
  * `pub struct CampaignActionValidator;` implementing `fog_of_war::DomainActionValidator` over `ValidationView<'_>` (unifying `&'a FowView` [including `Stage2ValidationView::as_fow_view()` for Stage 2 strategic allocation] and live `(&WorldState, &SideVisibility)` for Stage 3 operational execution per `architecture_brief.md` Section 1) and `&StaticScenario`.
  * `pub fn execute_campaign_action(world: &mut WorldState, action: &CampaignAction) -> Result<CampaignActionOutcome, CampaignError>` — atomic two-phase executor for `world.turn_meta().active_power`; does **not** increment `world.advance_action_seq()`.
* **Public Event-Annotation Adapter & Condition/Calendar Helpers:**
  * `pub fn annotate_campaign_events(events: &[DomainEvent]) -> Vec<fog_of_war::AnnotatedDomainEvent>` — wraps emitted `DomainEvent`s with empty `fog_of_war::EventAttribution { former_facility_owner_side: None, moving_entity_side: None, contacted_entity_side: None }`. `turn_engine` and session callers return these annotated vectors from closures passed to `FowSession::{execute_action, mutate_world, complete_turn}` so `fog_of_war` performs eager per-side redaction (including `MinorAligned`/`MinorSpawned.command_node_id`; `CINV-2`).
  * `pub(crate) fn campaign_date_for_turn(calendar: &CalendarSpec, turn: u32) -> Result<CampaignCalendarDate, CampaignError>` — crate-internal proleptic Gregorian checked-integer calendar mapping strictly for `ConditionExpr::DateAtLeast` (kept `pub(crate)` to avoid duplicating Cut 4 `ground_and_supply`'s public calendar API; Cut 9 implements it internally because it cannot depend on Cut 4 in the acyclic DAG; `InvalidCalendar` and `IntegerOverflow` triggers in `§2.3.3`).
  * `pub fn evaluate_condition(world: &WorldState, condition: &ConditionExpr) -> Result<bool, CampaignError>` — pure read-only, uniformly fail-closed evaluator over all 10 `ConditionExpr` variants (`§2.3.3`).
* **Trusted-Host Turn-Phase Entrypoints (Invoked by `turn_engine`):**
  * `pub fn evaluate_campaign_events(world: &mut WorldState) -> Result<CampaignEventsReport, CampaignError>` (`PHASE_CAMPAIGN_EVENTS`)
  * `pub fn resolve_expired_pending_decisions(world: &mut WorldState, power: &MajorPowerId) -> Result<CampaignEventsReport, CampaignError>` (`PHASE_PENDING_DECISION_TIMEOUT`; always returns empty `triggered_events` and `registered_decisions`)
  * `pub fn evaluate_capitulations(world: &mut WorldState) -> Result<CapitulationReport, CampaignError>` (`PHASE_CAPITULATION_CHECK`)
  * `pub fn evaluate_victory(world: &mut WorldState, is_end_of_round: bool) -> Result<VictoryOutcome, CampaignError>` (`PHASE_VICTORY_CHECK`)

All four trusted-host phase entrypoints do **not** require a matching `world.turn_meta().active_power`. `evaluate_campaign_events`, `resolve_expired_pending_decisions`, and `evaluate_capitulations` fail closed with `MatchEnded` when `world.turn_meta().victor.is_some()`, whereas `evaluate_victory` is idempotent (returning `Ok(VictoryOutcome { winner: existing, events: Vec::new(), .. })` when a victor is already set) and checks total-side capitulation counts and optional `max_rounds` VP rather than invoking `evaluate_capitulations`. `resolve_expired_pending_decisions` additionally checks its target `power` argument, returning `PreconditionFailed` if unknown and `InactivePower` if capitulated.

* **Public Host-Only Non-Hashed Telemetry Types:** All diagnostic structs below are authoritative host-only, non-hashed outputs (`RSK-076`), never persisted in checkpoints or forwarded unfiltered across sides (`CampaignEventsReport` metadata stays strictly host-only, while `events` slices pass through `annotate_campaign_events` into `FowSession::{execute_action, mutate_world, complete_turn}` per `CINV-2`). `CampaignCalendarDate` is `pub(crate)` strictly for `campaign_date_for_turn`.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CampaignCalendarDate {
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

All arithmetic uses checked integer / `i128` operations with zero floats and zero panics (`INV-1` (§2.4)). Persisted `PowerEconomyState` values remain strictly within `0..=sim_core::MAX_JS_SAFE_INT` (`2^53 - 1`): explicit player actions (`InfluenceMinor`) fail closed on invalid IC bounds, whereas passive `EventEffect::GrantResources` accumulations saturate deterministically at `sim_core::MAX_JS_SAFE_INT` via checked `i128` clamping. Single-argument entrypoints access immutable scenario definitions via `world.static_scenario()`.

#### 2.3.1 Shared Diplomatic Lifecycle & Minor Mobilization Rules (`RSK-040`, `RSK-075`, `RSK-121`)

* **Friendly Access Predicate (`sim_core::can_share_friendly_access`):** `sim_core::can_share_friendly_access(&impl DiplomaticStatusView, actor: &MajorPowerId, territory_owner: &NationId) -> Result<bool, SimError>` returns `true` for `actor`'s own major power and active aligned minors (even when `belligerent == false`), `true` for same-side allied powers/minors iff both are `belligerent == true` (`RSK-121`), and `false` for unaligned neutrals, opposing sides, unspawned, or capitulated nations.
* **Immutable `MajorPower` `Side`s:** `MajorPowerState::side_id` is never mutated. Every playable side lookup maps `SideDef::Playable { side }` to `PlayableSide::Allies` or `PlayableSide::Axis`, with `opposing_side(Allies) = Axis` and `opposing_side(Axis) = Allies`.
* **One-Way War Entry Propagation:** Transitioning a non-belligerent, non-capitulated `MajorPower` to `belligerent = true` via `world.set_nation_belligerent_true(&NationId::Major { id })?` atomically flips all of that power's active (spawned, non-capitulated) aligned minors to `belligerent = true` inside `sim_core`. Record `DomainEvent::WarEntered { nation, side_id }` for the major power followed by every aligned minor whose `belligerent` flag actually transitioned `false -> true` in ascending `MinorNationId` order.
* **Runtime Minor Alignment / Spawn & Command-Node Binding (`align_or_spawn_minor`):**
  1. When aligning an unaligned non-spawnable minor (`AlignMinor`, `DeclareWar` on neutral minor, `InfluenceMinor` reaching `MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS`) or spawning a `spawnable_midgame` minor (`SpawnMinorNation`) under non-capitulated `controlling_major_power`:
     * Count existing `CommandNodeKind::TheaterBranchCommand` nodes owned by `controlling_major_power`.
     * `world.align_or_spawn_minor_nation(minor_id, controlling_major_power, target_command_node)?` automatically inherits `controlling_major_power.belligerent`.
     * If `count < sim_core::MAX_THEATERS_PER_POWER`: pass `target_command_node = None`, which creates a dedicated `minor_theater_<slug>` `TheaterBranchCommand` and `minor_role_<slug>` role binding and updates `role_topology`.
     * If `count >= sim_core::MAX_THEATERS_PER_POWER`: pass `Some(lowest_theater_node_id)` (lowest `CommandNodeId` active `TheaterBranchCommand` owned by `controlling_major_power`; failing closed with `PreconditionFailed` if none exists) so theater caps never deadlock war declarations or scripted breakaways.
  2. Emit `DomainEvent::MinorAligned { minor_nation_id, controlling_major_power, command_node_id }` (for non-spawnable alignment) or `DomainEvent::MinorSpawned { minor_nation_id, controlling_major_power, command_node_id }` (for `spawnable_midgame` spawns). If the controlling major power is already `belligerent == true`, also emit `DomainEvent::WarEntered { nation: NationId::Minor { id }, side_id }`.
  3. **Dormant Roster Mobilization (`OobSpec::minor_mobilization_forces`):** Iterate `world.static_scenario().minor_mobilization_forces().get(minor_id)` (already canonically sorted by `(y, x, unit_type_id)` by `scenario_schema`) and spawn each `MobilizationUnitDef { unit_type_id, hex }` owned by `NationId::Minor { id: minor_id }` attached to the returned `command_node_id` using the unit-spawn placement rule below. For `SpawnMinorNation`, `apply_event_effects` queues mobilization and flushes it after contiguous following `TransferHexes` effects targeting `Minor(minor_id)` per `§2.3.3 #4`.
* **Deterministic Unit Spawn Placement & Conservative O(1) `next_entity_seq` Headroom Check (`spawn_mobilized_or_event_unit`):**
  * Resolve `unit_type_id` across `world.static_scenario().unit_types().{ground, naval, air}` and resolve `deployed_tier = world.unlocked_tech_tier(controller, track)?` (`0` if `tech_track.is_none()`).
  * **Hex Resolution (2-Tier):** Prefer the declared `unit.hex` if it is a land hex satisfying `sim_core::can_share_friendly_access(world.diplomacy_weather(), controller, hex_owner)?` (unowned hexes fail friendly access), domain facility (`port_level > 0` naval, `airfield_level > 0` air), and unoccupied for ground (`world.ground_unit_at(hex_id).is_none()`). Otherwise fall back to the nearest candidate hex satisfying the same eligibility predicate minimized lexicographically by `(sim_core::hex_distance(target_coord, candidate_coord), candidate_hex_id)`. If zero legal hexes exist, skip that unit gracefully without error.
  * **Pre-Commit O(1) `next_entity_seq` Headroom Check (Zero Clone, `RSK-045`):** Before mutating `WorldState` in an action or event slice (`execute_campaign_action`, `evaluate_campaign_events`, `resolve_expired_pending_decisions`), compute `existing_entities = ground_units.len() + port_ships.len() + sum(task_forces.ships.len()) + air_wings.len()` and `max_new_spawns` across all declared mobilization rosters and `SpawnUnit` effects in that action/slice (conservative upper bound independent of pre-alignment access or runtime skips). Require `u128::from(world.turn_meta().next_entity_seq) + u128::from(existing_entities) + u128::from(max_new_spawns) < u128::from(u64::MAX)`, returning `CampaignErrorCode::IntegerOverflow` pre-mutation if violated (avoiding any private `sim_core` entity-ID prefix mirroring or `world.clone()`).
  * **Initial Spawned Entity State:** Full strength/HP (`sim_core::BPS_SCALE` = `10_000`), `VeterancyXp::ZERO`, `refit_tier: deployed_tier`; ground units with `movement_points_remaining: world.static_scenario().effective_ground_stats(&unit_type_id, deployed_tier)?.movement_points`, `entrenchment: 0`, `has_acted: false`; air wings with `directive: None`, `has_acted: false`; port ships initialized with `hp_bps: sim_core::BPS_SCALE`, `veterancy: VeterancyXp::ZERO`, `refit_tier: deployed_tier` via `add_port_ship`.

#### 2.3.2 `CampaignActionValidator` & `execute_campaign_action` Rules (All 3 Actions)

`CampaignActionValidator::validate` rejects non-`TurnAction::Campaign` actions with `ValidationErrorCode::DomainNotSupported`, and directly enforces `view.victor().is_some() -> ValidationErrorCode::MatchEnded` and `view.major_power_view(view.active_power()).is_some_and(|p| !p.capitulated && &p.side_id == view.viewing_side()) -> ValidationErrorCode::NotActivePower` at the start of `validate` so direct trait callers cannot bypass outer `fog_of_war` guards, matching `execute_campaign_action`'s `MatchEnded` and `InactivePower` guards (`INV-2`). `execute_campaign_action` executes a complete read-only Phase-1 pre-validation barrier across all action preconditions (including all effects of `RespondDecision` before clearing `pending_decisions`, plus `§2.3.1`'s O(1) `next_entity_seq` headroom check) strictly before any mutation. All remaining domain precondition rejections in `execute_campaign_action` (outside `MatchEnded`, `InactivePower`, `IntegerOverflow`, and `SimCoreError`) return `CampaignErrorCode::PreconditionFailed`.

| `CampaignAction` Variant | Variant-Specific Validation Preconditions | Atomic State Mutation (`execute_campaign_action`) |
| :--- | :--- | :--- |
| `DeclareWar { target }` | `target` exists in `major_powers` or `minor_nations` (`InvalidTarget` if unknown); `target` is on a different `SideId` from `active_power` (`InvalidTarget` if same side); `target` is `spawned == true`, `!capitulated`, and (if an aligned minor) `!target_controller.capitulated` (`RuleViolation`); if `target` is on the opposing `PlayableSide`, `!(active_power.belligerent && target.belligerent)` (`RuleViolation` if already mutually at war); if `target` is an unaligned neutral minor (`controlling_major_power == None`), at least one non-capitulated `MajorPower` exists on `opposing_side(active_side)` (`RuleViolation` otherwise). | Phase 1 validates all preconditions including `!target_controller.capitulated` (`PreconditionFailed`), opposing controller selection (`min_by_key(|(id, p)| (if p.belligerent { 0 } else { 1 }, id))` for neutral minors), command-node binding, and `§2.3.1`'s O(1) `next_entity_seq` headroom check for any dormant mobilization forces. Flip `active_power` to `belligerent = true` if `!active_power.belligerent`; if `target` is opposing-side major or aligned minor whose controller is `!belligerent`, flip target's major power to `belligerent = true` (or target minor if controller already belligerent); if `target` is an unaligned neutral minor, flip chosen `opposing_controller` to `belligerent = true` (if not yet), align neutral minor under `opposing_controller` via `§2.3.1`, and mobilize its dormant forces. Emit `WarEntered` and (if neutral) `MinorAligned` events; `ic_spent = 0`. |
| `InfluenceMinor { minor_nation_id, ic_spend }` | `minor_nation_id` exists in `minor_nations` (`InvalidTarget`); target minor is `spawned == true`, `!capitulated`, `!minor_def.spawnable_midgame`, and `controlling_major_power.is_none()` (`RuleViolation`); `ic_spend.get() >= 1` (`RuleViolation` if `<= 0`; `sim_core::SafeI64` spans `-MAX_JS_SAFE_INT..=MAX_JS_SAFE_INT`, permitting `<= 0` so `>= 1` must be checked explicitly); `available_ic >= ic_spend.get()` (`InsufficientResources`). | Compute signed current alignment on `-10_000..=+10_000` (`Allies = +bps`, `Axis = -bps`, `None = 0`), checked-`i128` shift `(ic_spend * INFLUENCE_BPS_PER_IC).min(20_000)` (`20_000` bps spans `-10_000 -> +10_000`; excess IC spent past `±10_000` is consumed without refund), clamp `updated_signed = (current + dir * shift).clamp(-10_000, 10_000)` (`dir = +1` Allies, `-1` Axis). If reaching `±10_000` toward `active_side` (`MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS`), pre-validate minor command-node binding and `§2.3.1`'s O(1) `next_entity_seq` headroom check for `minor_mobilization_forces` before mutating. Deduct `ic_spend` from `active_power`'s `available_ic` via `set_power_economy`; then either align & mobilize via `§2.3.1` (when threshold reached) or call `world.set_minor_alignment(&minor_nation_id, updated_alignment)?` (normalizing `0` to `None`). Record `ic_spent = ic_spend.get()`. |
| `RespondDecision { event_id, option_id }` | `event_id` exists in `world.static_scenario().events().events` with `decision_prompt.is_some()` (`InvalidTarget`); `option_id` exists in `decision_prompt.options` (`InvalidTarget`); inspect `view.pending_decision_owner(&event_id)` (`None` -> `RuleViolation`; `Some(owner) != active_power` -> `NotOwnedByActivePower`). `ValidationView` masks opposing-side `pending_decisions`, so enemy prompts return `RuleViolation` (matching `execute_campaign_action`'s `PreconditionFailed` without creating a `CINV-2` oracle). | Phase 1 validates every effect in `option.effects` upfront before calling `clear_pending_decision` (`SetBelligerent { belligerent: true }`, known nation/power/minor/unit/command-node IDs, land-hex bounds, `scenario_schema::is_valid_key_string` flag key hygiene, non-negative `GrantResources`, and `§2.3.1`'s O(1) `next_entity_seq` headroom check). Clear `event_id` via `world.clear_pending_decision(&event_id)?` and execute `option.effects` in authored order via `§2.3.3` (halting early if `TriggerVictory` sets `victor`). Record `ic_spent = 0` and return emitted `DomainEvent`s. |

* **Deterministic `ValidationErrorCode` Evaluation Order (1:1):** `MatchEnded` -> `NotActivePower` -> `InvalidTarget` -> `RuleViolation` -> `NotOwnedByActivePower` -> `InsufficientResources` (per-variant preconditions live strictly in the table above; `RespondDecision` inspects `view.pending_decision_owner(&event_id)` strictly after `InvalidTarget` as `None -> RuleViolation`, `Some(owner) != active_power -> NotOwnedByActivePower`, and `InfluenceMinor` checks `available_ic < ic_spend` strictly after minor eligibility and `ic_spend >= 1`).
* **Frame Condition:** `execute_campaign_action` never mutates `world.turn_meta().action_seq`, never modifies unrelated nations' `morale_bps`/`mobilization_bps`/`belligerent`/`alignment`, preserves `PowerEconomyState` fields (`materials`, `fuel`, `manpower`, `last_ic_headroom_bps`) on `InfluenceMinor`, and mutates zero `WorldState` fields on any error.

#### 2.3.3 Declarative Campaign Event Engine (`evaluate_campaign_events` & `resolve_expired_pending_decisions`)

* **Calendar Evaluation (`pub(crate) fn campaign_date_for_turn`):** Uses the exact proleptic Gregorian day-ordinal arithmetic anchored at `0000-03-01` (matching `ground_and_supply::calendar_date_for_turn` bit-for-bit): `elapsed_days = (u64::from(turn - 1)) * u64::from(calendar.days_per_round)`, returning `(year, month, day)` via checked `i64` arithmetic. This is the canonical specification of calendar errors: `turn == 0`, `days_per_round == 0`, or invalid start date returns `CampaignErrorCode::InvalidCalendar`; ordinal overflow or `i32` year narrowing overflow returns `CampaignErrorCode::IntegerOverflow`.
* **Condition Evaluation (`evaluate_condition`):** Pure read-only evaluation starting at root `depth = 1` (leaf depth `= 1`, matching `scenario_schema::MAX_EVENT_CONDITION_DEPTH = 8`) and rejecting `depth > MAX_CONDITION_DEPTH` with `CampaignErrorCode::PreconditionFailed`. **Full-AST Pre-Validation:** Validates the entire depth-bounded `ConditionExpr` AST across all 10 variants before short-circuit boolean evaluation so malformed trailing branches under `All`/`Any`/`Not` can never fail open; rejects unknown nation/minor/side IDs, `TurnAtLeast { turn: 0 }`, invalid flag keys (`!scenario_schema::is_valid_key_string`), and `threshold_bps > sim_core::BPS_SCALE` with `CampaignErrorCode::PreconditionFailed`, and invalid Gregorian `DateAtLeast` target dates with `CampaignErrorCode::InvalidCalendar`.
  * `All { conditions }` / `Any { conditions }` / `Not { condition }`: standard short-circuiting boolean logic after full-AST validation (`PreconditionFailed` if `conditions` is empty).
  * `TurnAtLeast { turn }`: `world.turn_meta().turn >= turn` (`PreconditionFailed` if `turn == 0`).
  * `DateAtLeast { year, month, day }`: `InvalidCalendar` if target `(year, month, day)` is not a valid proleptic Gregorian date; else `let date = campaign_date_for_turn(&world.static_scenario().meta().calendar, world.turn_meta().turn)?; (date.year, date.month, date.day) >= (year, month, day)`.
  * `HexControlledBy { hex, side }`: resolve `hex_id = world.static_scenario().hex_id(hex)?` and verify `side` is declared (`PreconditionFailed` otherwise); inspect `world.hex_dynamic(hex_id)?.owner`; `true` iff `Some(owner_slot)` resolves to a spawned, non-capitulated nation whose current `side_id == *side`.
  * `NationBelligerent { nation }`: `PreconditionFailed` if `nation` is unknown; else `true` iff `status.spawned && status.belligerent`.
  * `NationCapitulated { nation }`: `PreconditionFailed` if `nation` is unknown; else `true` iff `status.spawned && status.capitulated`.
  * `DecisionFlagSet { flag }`: `PreconditionFailed` if `!scenario_schema::is_valid_key_string(flag)`; else `world.diplomacy_weather().decision_flags.get(flag).copied().unwrap_or(false)`.
  * `AlignmentAtLeast { minor_nation, side, threshold_bps }`: `PreconditionFailed` if `minor_nation` is unknown or `threshold_bps > sim_core::BPS_SCALE`; if `!minor.spawned || minor.capitulated` -> `false`; if `minor.controlling_major_power.is_some()` -> `true` iff `minor.side_id` maps to `SideDef::Playable { side: s }` with `s == *side` (aligned equals `10_000` bps toward its side); if unaligned -> `threshold_bps == 0 || minor.alignment.is_some_and(|a| a.side == *side && a.bps >= threshold_bps)`.
* **Effect Execution (`apply_event_effects` — All 11 `EventEffect` Variants):**
  * **Phase-1 Blanket Pre-Validation:** Before executing any mutation in an effect slice, fail closed with `CampaignErrorCode::PreconditionFailed` on unknown nation/power/minor/unit/command-node IDs across all 11 variants, `SetBelligerent { belligerent: false }`, out-of-bounds or non-land (sea) hexes in `TransferHexes`, invalid flag keys (`!scenario_schema::is_valid_key_string`) in `SetDecisionFlag`, and negative `materials`/`fuel`/`manpower` in `GrantResources`, and enforce `§2.3.1`'s O(1) `next_entity_seq` headroom check (`IntegerOverflow` if violated).
  * Executes effects in authored slice order, halting immediately if `world.turn_meta().victor.is_some()`:
  1. `SetBelligerent { nation, belligerent }`: Phase 1 rejects `!belligerent` (`PreconditionFailed`); graceful no-op if `nation` is unspawned, capitulated, already belligerent, an unaligned minor, or an aligned minor whose `controlling_major_power` is capitulated; otherwise transition to `belligerent = true` (if targeting an aligned minor whose controlling major power is `!belligerent`, flip the controlling major power first, which atomically flips the minor and its active siblings) and emit `DomainEvent::WarEntered` for every nation flipped `false -> true`.
  2. `DeclareWar { aggressor, target }`: graceful no-op if `aggressor` or `target` is capitulated, unspawned, an aligned minor whose `controlling_major_power` is capitulated, on the same `SideId`, already mutually belligerent, or (for neutral minor targets) zero active opposing major powers exist; otherwise executes the identical war-entry / neutral-alignment / mobilization transition as `CampaignAction::DeclareWar`.
  3. `AlignMinor { minor_nation, controlling_major_power }`: graceful no-op if `minor_nation` is already aligned, `spawnable_midgame`, or capitulated, or `controlling_major_power` is capitulated; otherwise aligns and mobilizes via `§2.3.1`.
  4. `SpawnMinorNation { minor_nation, controlling_major_power }`: graceful no-op if `minor_nation` is already spawned, not `spawnable_midgame`, or capitulated, or `controlling_major_power` is capitulated; otherwise spawns, binds command node, and emits `DomainEvent::MinorSpawned` (+ `WarEntered` if controller is belligerent) immediately so `spawned == true`, and queues `(minor_id, controller, command_node_id)` for dormant mobilization. Flush queued `minor_mobilization_forces` immediately after any contiguous following `TransferHexes` effects targeting `Minor(minor_id)` (and before any non-`TransferHexes` effect, `TriggerVictory`, or end of slice, skipping if `world.turn_meta().victor.is_some()`).
  5. `TransferHexes { hexes, new_owner }`: Phase 1 fails closed with `CampaignErrorCode::PreconditionFailed` on out-of-bounds or non-land (sea) hexes. Graceful no-op at runtime if `new_owner` is unspawned or capitulated. Otherwise execute a **two-sub-pass batch flow**:
     * **Sub-pass A (Collect, Clean Attachments/Supply, Commit Ownership & Emit):** For each unique `coord` in authored order whose owner differs from `Some(new_owner)` (resolving `hex_id = world.static_scenario().hex_id(coord)?`):
       * Collect any displaced non-friendly ground unit (owner `!= new_owner` and either unaligned neutral or failing `sim_core::can_share_friendly_access(world.diplomacy_weather(), unit_controller, new_owner)?`) and **all** co-located non-friendly `FieldHq`s (failing `sim_core::can_share_friendly_access(world.diplomacy_weather(), hq_power, new_owner)?`) with their pre-transfer coordinates (supporting multiple `FieldHq`s on one hex).
       * Remove every `FixedAttachmentState` on `hex_id` failing `sim_core::can_share_friendly_access(world.diplomacy_weather(), &attachment.owner_power, new_owner)?` in ascending `AttachmentId` order via `world.remove_fixed_attachment`.
       * Call `world.set_hex_supply_level(hex_id, 0)?` whenever `old_owner` does not share friendly access with `new_owner` (i.e., `old_owner` is `None`, `new_owner` is an unaligned neutral, `old_owner` is an unaligned neutral, or `old_owner`'s controlling major power fails `sim_core::can_share_friendly_access(world.diplomacy_weather(), old_controller, new_owner)?`).
       * Commit `world.set_hex_owner(hex_id, Some(new_owner.clone()))?` and emit `DomainEvent::HexCaptured { hex: coord, old_owner, new_owner: new_owner.clone(), has_port: static_hex.port_level > 0, has_airfield: static_hex.airfield_level > 0 }` (ground-unit/`FieldHq` displacement emits no extra `DomainEvent` beyond `HexCaptured`).
     * **Sub-pass B (Post-Transfer Evacuation):** Once against post-transfer ownership:
       * Evacuate every collected ground unit in ascending `UnitId` order via `world.move_ground_unit` (leaving `movement_points_remaining` and `has_acted` unchanged) to the nearest unoccupied land hex satisfying `sim_core::can_share_friendly_access` minimized by `(sim_core::hex_distance(orig_coord, candidate_coord), candidate_hex_id)`, or destroy it via `world.destroy_ground_unit` if zero legal hexes exist.
       * Evacuate every collected `FieldHq` in ascending `CommandNodeId` order via `world.move_field_hq` to the nearest land hex excluding `orig_hex` and hexes occupied by non-friendly ground units, satisfying `sim_core::can_share_friendly_access`, minimized lexicographically by `(has_field_hq [false < true], sim_core::hex_distance(orig_coord, candidate_coord), candidate_hex_id)`, or if none exists, reparent all on-map and embarked subordinates across all four `CommandableEntityRef` kinds (`GroundUnit`, `PortShip`, `TaskForce`, `AirWing`) to the `FieldHq`'s parent `TheaterBranchCommand` via `world.reassign_command` and call `world.remove_field_hq`. (Captured port/airfield facility reconciliation is routed by `turn_engine` per `§2.1`.)
  6. `SpawnUnit { unit, owner_nation, command_node_id }`: graceful no-op if `owner_nation` is unspawned, unaligned, or capitulated (or its controlling major power is capitulated); resolve an operational `command_node_id` (must exist, be owned by `controller`, and be `TheaterBranchCommand` or `FieldHq` — never `NationalHighCommand`): use supplied `Some(id)` if operational and owned by `controller`, else owner's `default_command_node_id`, else lowest `TheaterBranchCommand`, else lowest `FieldHq`. If zero operational command nodes exist for `controller`, skip gracefully without error; otherwise spawn via `§2.3.1`.
  7. `AdjustMorale { nation, delta_bps }`: graceful no-op if `nation` is unspawned or capitulated; clamp `i32::from(current) + i32::from(delta_bps)` to `0..=sim_core::BPS_SCALE` and call `world.set_nation_morale_bps(nation, clamped)?`.
  8. `AdjustMobilization { nation, delta_bps }`: graceful no-op if `nation` is unspawned or capitulated; clamp `i32::from(current) + i32::from(delta_bps)` to `0..=sim_core::BPS_SCALE` and call `world.set_nation_mobilization_bps(nation, clamped)?`.
  9. `SetDecisionFlag { flag, value }`: call `world.set_decision_flag(flag, value)?`.
  10. `GrantResources { major_power, materials, fuel, manpower }`: Phase 1 rejects negative `materials`/`fuel`/`manpower` (`PreconditionFailed`). Graceful no-op if `major_power` is capitulated; saturating-add non-negative `materials` (stripping zero entries), `fuel`, and `manpower` clamped to `0..=sim_core::MAX_JS_SAFE_INT` via checked `i128`, preserving `available_ic`, `last_ic_headroom_bps`, and unreferenced `MaterialId` keys, and commit via `world.set_power_economy`.
  11. `TriggerVictory { winner }`: if `world.turn_meta().victor.is_none()`, call `world.set_victor(winner)?` and emit `DomainEvent::VictoryTriggered { winner }`.
* **`evaluate_campaign_events` Pass Semantics:** Enforces `§2.2.3`'s `MatchEnded` guard, then pre-validates calendar (`campaign_date_for_turn`), candidate event conditions/effects, and `§2.3.1`'s O(1) `next_entity_seq` headroom upfront before mutating `WorldState`. Iterates `world.static_scenario().events().events` in ascending `EventId` order. Skips events already in `fired_one_shot_events`, already in `pending_decisions`, or halted by `victor.is_some()`. When `evaluate_condition == true`, records `event_id` in `triggered_events`, calls `mark_one_shot_event_fired` if `event_def.one_shot`, applies `event_def.effects`, and (if `victor.is_none()` and `decision_prompt` targets a non-capitulated `MajorPower`) registers `world.set_pending_decision` and appends `event_id` to `registered_decisions`.
* **`resolve_expired_pending_decisions(world, power)` Pass Semantics:** Enforces `§2.2.3`'s `MatchEnded` and `power` guards (`PreconditionFailed` / `InactivePower`), collects all `event_id`s in `world.diplomacy_weather().pending_decisions` targeting `power` in ascending `EventId` order, pre-validates calendar, every default-option effect, and `§2.3.1`'s O(1) `next_entity_seq` headroom upfront, and for each (while `victor.is_none()`): clears via `clear_pending_decision`, appends to `resolved_decisions`, and applies `prompt.options[&prompt.default_option_id].effects`. Always returns empty `triggered_events` and `registered_decisions`.
* **Frame Condition:** Untriggered events, `fired_one_shot_events` of other events, unrelated pending decisions, and `turn_meta.action_seq` remain unmodified.

#### 2.3.4 Nation Capitulation (`evaluate_capitulations`)

`evaluate_capitulations(world)` (`PHASE_CAPITULATION_CHECK`) rejects `victor.is_some()` (`MatchEnded`) and runs in two phases:
* **Phase 1 (Read-Only Eligibility Snapshot & Cascade):** Evaluate all spawned, non-capitulated nations against the pre-pass `WorldState` snapshot. A nation `N` is eligible to capitulate if and only if:
  * **(a) Capital Occupation + Morale Threshold:** `world.hex_dynamic(N.capital_hex)?.owner` is `Some(occupier)` belonging to a spawned, non-capitulated nation on a `PlayableSide` `victor_side` distinct from `N.side_id`, AND `N.morale_bps <= def.capitulation_threshold_bps`; OR
  * **(b) Belligerent Morale Collapse:** `N.belligerent == true` AND `N.morale_bps == 0` (setting `victor_side = opposing_side(N_playable_side)`).
  * Expand controlling-major cascades into one deduplicated canonical batch: for every eligible `MajorPower` `M`, add all of `M`'s remaining spawned, non-capitulated aligned minors. Order the final batch with `MinorNation`s in ascending `MinorNationId` order followed by `MajorPower`s in ascending `MajorPowerId` order.
* **Phase 2 (Deterministic Cleanup Commit):** Define *surviving* major powers as those neither previously capitulated nor in the Phase-1 capitulation batch.
  * **Conqueror Power Selection:** For each capitulating nation `C` (with `victor_side`), pick `conqueror_power: Option<MajorPowerId>` strictly from surviving major powers: (i) the controlling `MajorPowerId` of `C.capital_hex`'s occupier if that controller is a surviving major on `victor_side`, else (ii) the lowest surviving opposing major on `victor_side` (preferring belligerent powers first), else (iii) the lowest surviving allied major on `C`'s own side (neither previously capitulated nor in the batch), else (iv) `None` when both sides are extinct (zero surviving major powers on either side).
  * **Per-Nation Dynamic Cleanup:** For every capitulating nation `C` in the batch, query entity IDs to destroy dynamically at the moment `C` is cleaned up (never pre-collected across the entire batch, preventing `UnknownEntity` when an earlier nation's `destroy_task_force` removes a later nation's embarked ground unit):
    1. Destroy all `ground_units` owned by `C` (`destroy_ground_unit` in ascending `UnitId` order, covering both `LandHex` and `Embarked`).
    2. Destroy all `task_forces` owned by `C` (`destroy_task_force` in ascending `TaskForceId` order — atomically clearing any cross-power embarked ground units aboard `C`'s ships so `sim_core::capitulate_nation` always satisfies `ensure_no_cross_power_embarked_units`). Then scan all remaining surviving task forces in ascending `TaskForceId` order for `ShipRecord`s with `ship.owner_nation == C` and remove them in ascending `ShipId` order via `world.sink_ships_in_task_force` (which atomically enforces amphibious lift conservation and removes empty task forces).
    3. Remove all `port_ships` owned by `C` (`remove_port_ship` in ascending `ShipId` order) and destroy all `air_wings` owned by `C` (`destroy_air_wing` in ascending `AirWingId` order).
    4. If `C` is a `MajorPower`: remove all `fixed_attachments` owned by `C` (`remove_fixed_attachment` in ascending `AttachmentId` order), remove all `FieldHq` nodes owned by `C` (`remove_field_hq` in ascending `CommandNodeId` order — zero subordinates remain), and clear all `pending_decisions` owned by `C` (`clear_pending_decision` in ascending `EventId` order).
    5. If `let Some(conqueror_power) = conqueror_power`: transfer every remaining land hex with `hex.owner == Some(C)` in ascending `HexId` order to `Some(NationId::Major { id: conqueror_power })` using `§2.3.3 #5`'s two-sub-pass batch flow (Sub-pass A removes non-friendly `FixedAttachmentState`s, resets `hex.supply_level = 0` on non-friendly transfers, commits all `set_hex_owner` writes, and emits `DomainEvent::HexCaptured`; Sub-pass B evacuates displaced ground units and all co-located `FieldHq`s while excluding previously capitulated nations and all Phase-1 batch nations from friendly-access candidates). If `conqueror_power` is `None` (both sides extinct), skip hex transfer so `C`'s hexes remain owned by `C`.
    6. Call `world.capitulate_nation(&C)?`, record `C` in `capitulated_nations`, and emit `DomainEvent::NationCapitulated { nation: C, victor_side }`.
  * Note: Cut 9 atomically handles `task_forces` destruction during `evaluate_capitulations` (superseding `RSK-133` for `task_forces` as required by `sim_core::ensure_no_cross_power_embarked_units`), leaving active `production_queue` pruning to `turn_engine` per `§2.1` (`RSK-133`).
* **Frame Condition:** Unrelated entities, stockpiles, unrelated hexes, and `turn_meta.action_seq` remain unmodified; bounded collateral effects are strictly limited to cross-power embarked ground units aboard `C`'s destroyed task forces, `C`-owned ships sunk from surviving task forces (and any over-capacity embarked units cleared by `sink_ships_in_task_force`), and non-friendly units/`FieldHq`s/attachments relocated or removed on `C`'s transferred hexes. `world.verify_cinv6()` holds after every call.

#### 2.3.5 Victory Condition Evaluation (`evaluate_victory`)

`evaluate_victory(world, is_end_of_round)` (`PHASE_VICTORY_CHECK`):
1. Compute total controlled land-hex `victory_points` for `PlayableSide::Allies` (`allies_vp`) and `PlayableSide::Axis` (`axis_vp`) by summing `static_hex.victory_points` (`i128` checked, clamped to `0..=sim_core::MAX_JS_SAFE_INT`) across all land hexes owned by spawned, non-capitulated nations on each playable side.
2. If `world.turn_meta().victor` is already `Some(existing)`, return `Ok(VictoryOutcome { winner: Some(existing), allies_vp, axis_vp, events: Vec::new() })` with zero mutation.
3. **Rule 1 (Total Side Capitulation):** Count active (`!capitulated`) `MajorPower`s on `Allies` (`active_allies`) and `Axis` (`active_axis`):
   * `active_axis == 0 && active_allies > 0` -> `winner = Some(PlayableSide::Allies)`.
   * `active_allies == 0 && active_axis > 0` -> `winner = Some(PlayableSide::Axis)`.
   * `active_allies == 0 && active_axis == 0` -> award `winner = Some(PlayableSide::Allies)` directly as the defending-coalition tiebreaker (without claiming a VP tiebreak over Step 1's zeroed active-nation VP sums).
4. **Rule 2 (`max_rounds` Time-Limit VP Tiebreak):** If `winner.is_none() && is_end_of_round && world.turn_meta().turn >= world.static_scenario().meta().calendar.max_rounds`:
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
| `scenario_schema` | `path = "../scenario_schema"` | Direct runtime dependency (strictly `scenario_schema::is_valid_key_string`) and `ScenarioBundle` test fixtures | `crates/scenario_schema/Cargo.toml` |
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
* **No macro turn-loop orchestration or cross-cut cleanup calls:** Owned by `turn_engine` (Cut 11), which consumes Cut 9's emitted `DomainEvent`s per `§2.1`.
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
| [ ] | Ruleset Constants, Reserved `SimPhaseId`s, Error Taxonomy, Event Annotation & Internal Calendar/Condition Helpers (`campaign_and_events`) | unit, linter |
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
     * Crate-internal proleptic Gregorian `campaign_date_for_turn` unit tests (leap years, century boundaries, invalid turn/calendar rejection, `i32` year narrowing overflow), `From<CampaignError> for FowError`, `annotate_campaign_events` integration through `FowSession::{execute_action, mutate_world, complete_turn}` (confirming eager redaction including `MinorAligned`/`MinorSpawned.command_node_id`), and all 10 `ConditionExpr` variants (including `DateAtLeast` via `evaluate_condition`, full-AST pre-validation of malformed trailing branches under `All`/`Any`/`Not`, unknown nation/minor/side IDs, `TurnAtLeast { turn: 0 }`, invalid flag keys via `scenario_schema::is_valid_key_string`, `threshold_bps > sim_core::BPS_SCALE`, invalid Gregorian `DateAtLeast` target dates, and 1-based depth ceiling `MAX_CONDITION_DEPTH = 8`) (`G-1`, `G-4`, `INV-1`, `INV-2`).
     * Full `CampaignActionValidator` (mounted in `CompositeActionValidator::with_campaign` under `validate_stage2_action`, `FowSession::validate_action`, and `validate_live_action`, plus direct trait calls verifying `MatchEnded` and `viewing_side` guards) and `execute_campaign_action` 1:1 parity across `DeclareWar`, `InfluenceMinor`, and `RespondDecision`: exact `ValidationErrorCode` precedence (`MatchEnded`, `NotActivePower`, `InvalidTarget`, `RuleViolation`, `NotOwnedByActivePower`, `InsufficientResources`), `ValidationView` enemy-prompt masking (`RuleViolation`), aligned-minor capitulated-controller rejection, `RespondDecision` Phase-1 pre-validation barrier, zero `WorldState` mutation on error, zero `action_seq` mutation, neutral-minor war alignment & mobilization, IC alignment shift + threshold join (`MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS`), `MAX_THEATERS_PER_POWER` theater fallback, and conservative O(1) `next_entity_seq` headroom abort near `u64::MAX` (`G-2`, `G-3`, `INV-2`, `INV-3`, `INV-4`).
     * Declarative `evaluate_campaign_events` and `resolve_expired_pending_decisions` across all 11 `EventEffect` variants (`SetBelligerent` one-way guard, `DeclareWar`, `AlignMinor`, `SpawnMinorNation` + `[SpawnMinorNation, TransferHexes]` deferred mobilization, two-sub-pass `TransferHexes` with multi-hex batches, co-located `FieldHq`s, last-hex `FieldHq` removal reparenting all four `CommandableEntityRef` kinds, non-friendly `FixedAttachmentState` removal, `supply_level == 0` verified in both `Stage2ValidationView` and `FowView` immediately after `RespondDecision`/`TransferHexes`, sea-hex rejection, and `HexCaptured` emission, `SpawnUnit` with 2-tier hex fallback and zero-operational-command-node graceful skip, `AdjustMorale`, `AdjustMobilization`, `SetDecisionFlag`, `GrantResources` with negative-input rejection and `MAX_JS_SAFE_INT` saturation, `TriggerVictory` halting remaining events/effects), `one_shot` non-refiring, pending decision non-duplication and timeout auto-resolution via `default_option_id`, and `CINV-2` `FowSession` visibility-refresh canaries across war entry, breakaway spawn, and `TransferHexes` attachment cleanup (`G-3`, `G-4`, `INV-2`, `INV-4`, `INV-5`).
     * `evaluate_capitulations` across two-phase simultaneous-collapse snapshot evaluation, capital occupation + morale threshold, belligerent collapse at `morale_bps == 0`, controlling-major cascade to active aligned minors, surviving-allied fallback and double-extinction skip-transfer, multi-nation batch cross-power embarked ground units aboard capitulating task forces (dynamic per-`C` collection avoiding `UnknownEntity`, `ensure_no_cross_power_embarked_units`), surviving task-force `ShipRecord` sinking via `sink_ships_in_task_force` on aligned-minor capitulation, `FieldHq`/`fixed_attachments`/`pending_decisions` cleanup, two-sub-pass hex transfer (`supply_level == 0` in `Stage2ValidationView`/`FowView` and `CINV-2` visibility-canary check on aligned-minor/allied capitulation), `HexCaptured` + `NationCapitulated` emission, post-op `verify_cinv6()`, and `FowSession` `CINV-2` canary verification (`G-5`, `INV-2`, `INV-4`).
     * `evaluate_victory` across total opposing major-power capitulation, double-extinction awarding `PlayableSide::Allies` directly, end-of-round `turn >= max_rounds` VP comparison (Allies win, Axis win, exact tie -> Allies), non-end-of-round non-triggering, idempotency once `victor` is set, and `DomainEvent::VictoryTriggered` emission (`G-6`, `INV-6`).
2. **WebAssembly Determinism & Cross-Cut Drift Checks:**
   * `cargo clippy -j 8 --target wasm32-unknown-unknown -p campaign_and_events --lib -- -D warnings` verifying non-test `wasm32` panic-free clippy denies (`G-1`).
   * `cargo test -j 8 --target wasm32-unknown-unknown -p campaign_and_events` asserting bit-identical canonical `WorldStateHash` vectors across native and `wasm32` (`G-1`, `G-6`, `INV-1`).
   * `cargo test -j 8` across workspace `default-members` and `cargo run -j 8 -p xtask -- check` verifying zero upstream drift across Cuts 1–8.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
