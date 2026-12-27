---
sdd_cut_archetype: module
sdd_spec_id: SPEC-ground_and_supply
sdd_level: COMPONENT
sdd_implements: ground_and_supply
sdd_impl_status: NOT_STARTED
---

# `ground_and_supply` Technical Design Specification

## 1. Overview, Problem Statement & Measurable Goals

### 1.1 Overview

`crates/ground_and_supply` is the pure-Rust land warfare, seasonal weather progression, and supply logistics simulation crate for Open-Hex, sitting directly above `crates/sim_core` (Cut 2) and `crates/fog_of_war` (Cut 3). It owns proleptic Gregorian calendar/season weather progression, full-map two-pass non-chaining Dijkstra supply calculation, read-only `ValidationView` ground action validation (`GroundActionValidator`), and forward-only execution for all five `GroundAction` variants including Fog of War (FoW)-blind contact resolution and seeded ground combat (`capture_land_hex`, `resolve_ground_combat`). It also exposes `GroundSliceEngine` (`fog_of_war::SimulationEngine`) with canonical `SimPhaseId` land tick cadence helpers reused verbatim by downstream Cut 5 (`tactical_executor`), Cut 10 (`naval_and_air_ops`), and Cut 11 (`turn_engine`).

### 1.2 Problem Statement

With `scenario_schema`, `sim_core`, and `fog_of_war` complete, Open-Hex can load scenarios, maintain `CINV-6` state, and project Fog-of-War views, but has no concrete simulation rules to advance a campaign turn, roll seasonal weather, compute hex supply, move land formations through Fog of War, or resolve combat. Building a playable land-only vertical slice early requires pinning exact, deterministic land mechanics, tick cadence, and `GroundSliceEngine` contracts now so downstream Cut 5 (`tactical_executor`), Cut 7 (`llm_orchestrator`), Cut 10 (`naval_and_air_ops`), and Cut 11 (`turn_engine`) integrate cleanly with zero cross-cut drift or hash divergence.

### 1.3 Measurable Goals

| Goal ID | Measurable Target |
| :--- | :--- |
| **G-1** | Deterministic proleptic Gregorian calendar date/season mapping and seeded round-start `zone.weather` transitions using `sim_core::SimRngKey` produce bit-identical results across native (`x86_64`) and `wasm32-unknown-unknown` targets. |
| **G-2** | Full-map two-pass non-chaining Dijkstra supply propagation deterministically computes `hex.supply_level` across all land hexes with canonical `(cost, prev_node_id, node_id)` tie-breaking, `MAX_SUPPLY_CAP - source_cap` capacity weights, pairwise `belligerent == true` sharing boundaries, weather/damage/interdiction penalties, Zone of Control (ZOC) cutoffs, and non-chaining Field HQ re-projection. |
| **G-3** | `GroundActionValidator` validates all five `GroundAction` variants strictly read-only over `ValidationView` and `StaticScenario`, rejecting structurally illegal orders (including terminal friendly-occupied hexes and pair-wise non-belligerent attacks or cross-power transit) with zero state mutation while permitting friendly-occupied intermediate transit and never leaking hidden enemy presence as a validation error or Movement Points (MP) / fuel oracle. |
| **G-4** | Single-function `MoveUnit` resolves FoW-blind `SurpriseEncounter` collisions (halting in the last unoccupied legal prior hex, preserving `CINV-6`, revealing the enemy hex via `apply_recon_sweep`, and resolving surprise ambush combat without pre-planned Close Air Support (CAS) or shore bombardment) and unseen `ZocContact` entries (halting inside the empty target hex, burning MP, revealing adjacent ZOC hexes, and emitting `ZocContact` without mandatory combat). |
| **G-5** | Deliberate `AttackHex` combat deterministically resolves seeded outcomes in basis points (`bps`, `10_000 = 100%`) using `EffectiveGroundStats` (`refit_tier`), terrain, weather, supply, entrenchment, fortifications, fixed Field HQ command bonus, `VeterancyXp`, and `CombatSupportInput`, handling destruction, deterministic retreat or encirclement attrition, advance-after-combat, `VeterancyXp` gain, capture `hex.infra_damage` (capture only), opposing `FieldHq`/attachment reconciliation, and `DomainEvent::HexCaptured` / `RawCombatReport` emission. |
| **G-6** | `GroundSliceEngine` implements `fog_of_war::SimulationEngine`, runs complete multi-power land-only turns using the canonical `ground_and_supply` tick cadence (reused identically by future `turn_engine`), passes `fog_of_war::testkit::run_simulation_engine_conformance_suite`, and compiles cleanly for `wasm32-unknown-unknown`. |

---

## 2. Architecture, Interface Schemas & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TD
    SC[sim_core: WorldState, StaticScenario, SimRngKey, CINV-6 Mutators]
    FOW[fog_of_war: FowSession, ValidationView, DomainActionValidator, apply_recon_sweep]

    subgraph GAS[crates/ground_and_supply]
        CAD[Calendar, Weather & Land Tick Cadence\nPHASE_WEATHER_ROLL / PHASE_SUPPLY_RECOMPUTE /\nPHASE_SIDE_HALF_TRANSIENT_CLEAR]
        SUP[Two-Pass Non-Chaining\nMulti-Source Dijkstra Supply Solver]
        VAL[GroundActionValidator\nimpl DomainActionValidator]
        EXE[Ground Action Executor\nMoveUnit, AttackHex, EntrenchUnit,\nMoveFieldHq, ReassignCommand]
        CMB[Seeded Ground Combat &\nHex Capture Reconciler]
        ENG[GroundSliceEngine\nimpl fog_of_war::SimulationEngine]
    end

    SC --> CAD
    SC --> SUP
    SC --> VAL
    SC --> EXE
    SC --> CMB
    FOW --> VAL
    FOW --> EXE
    FOW --> ENG

    CAD --> ENG
    SUP --> ENG
    VAL --> ENG
    EXE --> CMB
    EXE --> ENG
    SUP -. reused verbatim .-> TE[Cut 11: turn_engine]
    CAD -. reused verbatim .-> TE
    EXE -. reused verbatim .-> TE
    VAL -. mounted in CompositeActionValidator .-> TE
    VAL -. step cost parity .-> TAC[Cut 5: tactical_executor]
    CMB -. capture_land_hex / resolve_ground_combat .-> NAO[Cut 10: naval_and_air_ops]
    SUP -. supply reads .-> NAO
```

`crates/ground_and_supply` adds **zero** new external crates, **zero** wire DTOs to `crates/xtask` / `packages/protocol-types`, and **zero** modifications to `crates/scenario_schema`, `crates/sim_core`, or `crates/fog_of_war`. It is added to root `Cargo.toml` `[workspace] members` and `default-members` (`RSK-124`) and inherits workspace panic-free lints `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]` (`RSK-123`).

**Imported Contracts & Terminology Key:**
* **Core Invariants (`CINV-*`):** `CINV-1` (cross-platform bit-identical determinism), `CINV-2` (strict `ValidationView`-only FoW isolation with zero hidden-state rejection oracle), `CINV-4` (validate-before-mutate atomicity and `FowSession` epoch/stage integrity), and `CINV-6` (single-writer mutator integrity and one-primary-ground-unit-per-hex occupancy).
* **`fog_of_war` Turn Stages & Contracts:** `TurnStart` (initial stage on turn start), `Stage2Strategic` (frozen-view strategic command/reassignment window), and `LiveExecution` (sequential Fog-of-War action execution); imported `fog_of_war` types `CombatDomain`, `AnnotatedDomainEvent`, and `RawCombatReport`.
* **Imported `sim_core` Contracts:** `PlayableSide` (`Allies | Axis`), `MajorPowerId`, `NationId`, `HexId`, `WorldState`, `StaticScenario`, `TurnAction`, `GroundAction`, `SimPhaseId`, `SimRngKey`, `CombatSupportInput`, `CommandableEntityRef`, `PowerEconomyState`, `FixedAttachmentState`, and `MAX_VETERANCY_XP`. Risk register items are tagged `RSK-*`.

### 2.2 Public Rust API & Constants (`crates/ground_and_supply`)

#### 2.2.1 Reserved `SimPhaseId` Constants & Ruleset v1.0 Constants

All gameplay constants are fixed for `RULESET_VERSION = "1.0"` and exported at crate root:

| Constant | Type / Value | Role |
| :--- | :--- | :--- |
| `PHASE_WEATHER_ROLL` | `SimPhaseId = SimPhaseId(100)` | Round-start (`next_turn >= 2`) seasonal `zone.weather` roll (`RSK-067`). |
| `PHASE_SUPPLY_RECOMPUTE` | `SimPhaseId = SimPhaseId(110)` | Full-map two-pass non-chaining Dijkstra `hex.supply_level` recomputation. |
| `PHASE_GROUND_COMBAT` | `SimPhaseId = SimPhaseId(120)` | Seeded deliberate `GroundAction::AttackHex` combat resolution. |
| `PHASE_SURPRISE_AMBUSH` | `SimPhaseId = SimPhaseId(130)` | Seeded FoW-blind `SurpriseEncounter` ambush combat inside `MoveUnit`. |
| `PHASE_SIDE_HALF_TRANSIENT_CLEAR` | `SimPhaseId = SimPhaseId(190)` | End-of-`Side`-half `fog_of_war` transient recon/contact reveal clear marker. |
| `MAX_SUPPLY_CAP` | `u16 = 100` | Maximum `hex.supply_level` capacity scale (`0..=100`). |
| `MAX_INFRA_DAMAGE` | `u16 = 100` | Saturation ceiling for `hex.infra_damage` capture writes and effective supply/movement reads. |
| `MAX_AIR_INTERDICTION` | `u16 = 100` | Saturation ceiling for effective `hex.air_interdiction` supply/movement reads. |
| `MAX_ENTRENCHMENT` | `u8 = 4` | Maximum ground unit entrenchment level. |
| `FIELD_HQ_COMMAND_RANGE_HEXES` | `u8 = 5` | Maximum hex distance from an on-map `FieldHq` granting `FIELD_HQ_COMBAT_BONUS_BPS`. |
| `FIELD_HQ_COMBAT_BONUS_BPS` | `i32 = 1_500` | Fixed `ruleset_version` combat modifier (+15%) for units commanded by an in-range `FieldHq`. |
| `FIELD_HQ_SUPPLY_RANGE_HEXES` | `u8 = 5` | Maximum hex distance for Pass 2 non-chaining Field HQ supply re-projection. |
| `FIELD_HQ_SUPPLY_BONUS` | `u16 = 20` | Fixed `ruleset_version` Pass 2 supply boost added to an HQ's Pass 1 received supply (clamped to `MAX_SUPPLY_CAP`). |
| `FIELD_HQ_MOVE_RANGE_HEXES` | `u8 = 6` | Maximum per-action hex distance for `GroundAction::MoveFieldHq` (no per-turn cap in `sim_core` v1). |
| `CAPTURE_INFRA_DAMAGE_DELTA` | `u16 = 20` | Infrastructure damage written to a hostile infrastructure-bearing hex upon capture. |
| `BASE_EXCHANGE_LOSS_BPS` | `u16 = 2_000` | Base combat loss exchange scale in basis points (`20%`). |
| `MIN_COMBAT_LOSS_BPS` | `u16 = 200` | Minimum per-battle combat strength loss floor (`2%`, before strength clamp). |
| `MAX_COMBAT_LOSS_BPS` | `u16 = 8_000` | Maximum per-battle base combat strength loss ceiling (`80%`, before encirclement). |
| `ENCIRCLED_EXTRA_LOSS_BPS` | `u16 = 1_500` | Additional loss applied to a retreating defender with no valid retreat hex (`+15%`). |
| `RETREAT_TRIGGER_LOSS_BPS` | `u16 = 1_500` | Defender loss threshold (`15%`) that can trigger retreat. |
| `RETREAT_LOW_STRENGTH_BPS` | `u16 = 5_000` | Post-combat defender strength threshold (`< 50%`) that can trigger retreat. |
| `SURPRISE_AMBUSH_ATTACKER_PENALTY_BPS` | `i32 = -3_000` | Attacker modifier (`-30%`) on adjacent `SurpriseEncounter` ambush combat. |
| `SURPRISE_AMBUSH_DEFENDER_BONUS_BPS` | `i32 = 2_500` | Defender modifier (`+25%`) on adjacent `SurpriseEncounter` ambush combat. |

*(Note: `MAX_VETERANCY_XP = 10_000` is imported directly from `sim_core`.)*

#### 2.2.2 Public Types & Error Taxonomy

* **`CalendarDate`**: `#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)] pub struct CalendarDate { pub year: i32, pub month: u8, pub day: u8 }`.
* **`TurnCursor`**: `#[derive(Debug, Clone, PartialEq, Eq)] pub struct TurnCursor { pub turn: u32, pub active_side: PlayableSide, pub active_power: MajorPowerId }`.
* **`GroundActionOutcome`**: `#[derive(Debug, Clone, PartialEq, Eq, Default)] pub struct GroundActionOutcome { pub events: Vec<AnnotatedDomainEvent>, pub combat_reports: Vec<RawCombatReport> }`.
* **`HexCaptureOutcome`**: `#[derive(Debug, Clone, PartialEq, Eq, Default)] pub struct HexCaptureOutcome { pub captured: bool, pub infra_damage_delta: u16, pub removed_attachments: Vec<FixedAttachmentState>, pub events: Vec<AnnotatedDomainEvent> }`.
* **`GroundCombatRequest`**: `#[derive(Debug, Clone, PartialEq, Eq)]` with all fields `pub`: `pub domain: CombatDomain`, `pub phase_id: SimPhaseId`, `pub attacker_id: UnitId`, `pub attacker_hex: HexId`, `pub defender_id: UnitId`, `pub target_hex: HexId`, `pub allow_combat_support: bool`, `pub allow_retreat: bool`, `pub allow_advance_and_capture: bool`, `pub extra_attacker_bps: i32`, and `pub extra_defender_bps: i32` (supporting both `LandHex` and Cut 10 `Embarked` amphibious attackers).
* **`GroundErrorCode`**: Closed non-reflecting enum (`#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]`):
  * `InvalidTurn` — `turn == 0` or calendar date arithmetic overflow/invalid `CalendarSpec`.
  * `MaxRoundsReached` — round rollover would exceed `CalendarSpec::max_rounds`.
  * `NoActivePowers` — zero non-capitulated playable `MajorPower`s remain.
  * `IntegerOverflow` — checked integer or `action_seq` / `draw_idx` arithmetic overflow.
  * `SimCoreError` — underlying `sim_core` query or mutator failure.
  * `Fow(FowErrorCode)` — underlying `fog_of_war` operation failure, losslessly preserving its `FowErrorCode`.
  * `PreconditionFailed` — caller invoked an executor directly with an invalid/unvalidated ground action precondition.
* **`GroundError`**: `#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]` exposing `pub code: GroundErrorCode` and `pub message: &'static str` (strictly static non-reflecting templates, zero untrusted payload echo).
* **`GroundError` -> `FowError` Conversion:**

| `GroundErrorCode` | Mapped `FowErrorCode` |
| :--- | :--- |
| `MaxRoundsReached \| NoActivePowers` | `FowErrorCode::MatchEnded` |
| `IntegerOverflow` | `FowErrorCode::IntegerOverflow` |
| `Fow(code)` | `code` (preserved verbatim) |
| `InvalidTurn \| SimCoreError \| PreconditionFailed` | `FowErrorCode::SimCoreError` |

#### 2.2.3 Public Entry Points

* **Calendar & Weather:**
  * `pub fn calendar_date_for_turn(calendar: &CalendarSpec, turn: u32) -> Result<CalendarDate, GroundError>` — maps turn number to proleptic Gregorian date (§2.3.1).
  * `pub fn season_for_turn(calendar: &CalendarSpec, turn: u32) -> Result<Season, GroundError>` — maps turn number to seasonal weather bucket (§2.3.1).
  * `pub fn roll_round_weather(world: &mut WorldState) -> Result<(), GroundError>` — rolls round-start `zone.weather` at `PHASE_WEATHER_ROLL` (§2.3.1).
* **Supply Solver:**
  * `pub fn recompute_supply(world: &mut WorldState) -> Result<(), GroundError>` — executes full-map two-pass non-chaining Dijkstra at `PHASE_SUPPLY_RECOMPUTE` (§2.3.3).
* **Shared Land Turn Lifecycle (reused verbatim by Cut 11 `turn_engine`):**
  * `pub fn initialize_land_state(world: &mut WorldState) -> Result<(), GroundError>` — computes Turn-1 initial supply without rolling Turn-1 weather (§2.3.1, §2.3.3).
  * `pub fn compute_next_turn_cursor(world: &WorldState) -> Result<TurnCursor, GroundError>` — computes next `(turn, active_side, active_power)` or returns `MaxRoundsReached` / `NoActivePowers` (§2.3.2).
  * `pub fn run_land_turn_transition(world: &mut WorldState, next: &TurnCursor) -> Result<(), GroundError>` — validates and executes turn advance, readiness refresh, optional round weather roll (`next.turn > current.turn`), and supply recomputation (§2.3.2).
* **Validation, Execution & Shared Cut 5 / Cut 10 Hooks:**
  * `#[derive(Debug, Clone, Copy, Default)] pub struct GroundActionValidator;` implementing `fog_of_war::DomainActionValidator` (§2.3.4 #3).
  * `pub fn step_movement_cost_visible(view: &ValidationView<'_>, scenario: &StaticScenario, from: HexId, to: HexId) -> Result<u8, ValidationError>` — shared read-only `ValidationView`-safe step MP cost helper reused by Cut 5 `tactical_executor` (§2.3.4 #1).
  * `pub fn move_fuel_cost(fuel_use: u16, mp_spent: u8, max_mp: u8) -> i64` and `pub fn attack_fuel_cost(fuel_use: u16) -> i64` — deterministic fuel cost helpers (§2.3.4 #2).
  * `pub fn execute_ground_action(world: &mut WorldState, action: &GroundAction) -> Result<GroundActionOutcome, GroundError>` — two-phase pre-validate-then-commit entry point for any `GroundAction` reading pre-increment `world.turn_meta().action_seq` (§2.3.2, §2.3.4 #4).
  * `pub fn capture_land_hex(world: &mut WorldState, hex: HexId, capturing_nation: &NationId) -> Result<HexCaptureOutcome, GroundError>` — shared hex capture, supply reset, capture damage, and overrun HQ/attachment reconciliation hook reused by Cut 10 `naval_and_air_ops` (§2.3.5 #4).
  * `pub fn resolve_ground_combat(world: &mut WorldState, request: &GroundCombatRequest) -> Result<GroundActionOutcome, GroundError>` — shared seeded ground combat kernel reused by `AttackHex`, `SurpriseEncounter`, and Cut 10 `AmphibiousAssault` (§2.3.5 #1–#3).
* **`GroundSliceEngine`:**
  * `pub struct GroundSliceEngine` wrapping `FowSession` and `CompositeActionValidator::new().with_ground(GroundActionValidator)`, implementing `fog_of_war::SimulationEngine`:
    * `pub fn new(world: WorldState) -> Result<Self, GroundError>` (runs `initialize_land_state` then wraps `FowSession::new`)
    * `pub fn from_scenario(bundle: ScenarioBundle, match_seed: u64) -> Result<Self, GroundError>`
    * `pub fn from_static_scenario(scenario: Arc<StaticScenario>, match_seed: u64) -> Result<Self, GroundError>`
    * `pub fn from_world_unmodified(world: WorldState) -> Self` (wraps an existing or checkpoint-restored `WorldState` with zero mutation)
    * `pub fn session(&self) -> &FowSession`
    * `pub fn world(&self) -> &WorldState`

### 2.3 Detailed Behavioral Contracts & Deterministic Rules

#### 2.3.1 Calendar Date, Season & Weather Progression

1. **Proleptic Gregorian Date:** For `turn >= 1`, `elapsed_days = u64::from(turn - 1).checked_mul(u64::from(calendar.days_per_round))` is added to the exact integer civil-day ordinal of `(calendar.start_year, calendar.start_month, calendar.start_day)` via pure integer arithmetic (`i64`, zero floating-point, rejecting `turn == 0`, `days_per_round == 0`, invalid calendar inputs, or overflow with `GroundErrorCode::InvalidTurn` / `IntegerOverflow`).
2. **Season Mapping:** `month` maps strictly as: `3 | 4 | 5 => Spring`, `6 | 7 | 8 => Summer`, `9 | 10 | 11 => Autumn`, `12 | 1 | 2 => Winter`.
3. **Round-Start Weather Roll (`roll_round_weather`):**
   * Turn 1 retains authored `WeatherZoneDef::initial_weather` (`initialize_land_state` does NOT roll weather).
   * Enforces a strict two-phase pre-validate-then-commit boundary: Phase 1 validates `turn >= 1`, resolves `season = season_for_turn(&scenario.meta().calendar, turn)?`, verifies every zone in `scenario.weather().zones` (ascending `WeatherZoneId`) has a transition entry for `season` (`[w0, w1, w2, w3]` summing to `10_000` bps in order `[Clear, MudRain, SnowBlizzard, RoughSeasStorm]`), and pre-draws `sample = key.draw_bps(&mut draw_idx)?` (`draw_idx` starting at `0`, `SimRngKey { match_seed, turn, phase_id: PHASE_WEATHER_ROLL, domain_id: SimDomainId::Ground, entity_key: EntityRngKey::WeatherZone(zone_id.clone()), action_seq: 0 }`, selecting the first weather state where `sample < cumulative_weight` via strict `<` cumulative bucket comparison so zero-weight entries `w_i == 0` are never selected) into a local target-weather buffer before Phase 2 commits every `world.set_weather_zone_state(zone_id, state)?`.
   * Fixing `action_seq: 0` guarantees round weather is immune to prior-turn action-count drift and identical between `GroundSliceEngine` and `turn_engine`.

#### 2.3.2 Land Turn Cadence, `action_seq` Convention & End-of-Side-Half Transient Reveal Clearing (`RSK-073`)

1. **Sequential Major Power Order:** Active (non-capitulated) playable Major Powers execute in ascending `MajorPowerId` order on `PlayableSide::Allies`, followed by ascending `MajorPowerId` order on `PlayableSide::Axis`, followed by round rollover (`turn + 1`).
2. **Engine-Shell `apply_action` & `action_seq` Convention (Reused Verbatim by Cut 11 `turn_engine`):**
   * Every committed `TurnAction` across `TurnStart`, `Stage2Strategic`, and `LiveExecution` pre-checks `world.turn_meta().action_seq.checked_add(1)` (failing closed with `FowErrorCode::IntegerOverflow` on `u64::MAX` before any mutation).
   * Inside `FowSession::execute_action`, the engine shell invokes `execute_ground_action(world, action)` reading the pre-increment `world.turn_meta().action_seq` (`0` for the 1st action, `1` for the 2nd, etc.) for action-scoped `SimRngKey` streams, and commits `world.advance_action_seq()?` strictly after `Ok(...)`. Rejected actions never mutate `WorldState` or advance `action_seq`.
3. **Two-Phase `run_land_turn_transition(world, next)`:**
   * **Phase 1 (Read-Only Pre-Validate & Pre-Compute):** Verify `next.turn >= 1`, `next.turn <= calendar.max_rounds`, valid active playable `next.active_power`, and compute `is_round_rollover = next.turn > world.turn_meta().turn`. If `is_round_rollover`, validate `season_for_turn(..., next.turn)` and all weather zone transition tables and pre-draw the rolled `WeatherState` map using `turn: next.turn`. Pre-compute full-map `final_supply` read-only over the target turn's weather map (`rolled_weather` when `is_round_rollover`, else current weather).
   * **Phase 2 (Infallible Forward-Only Commit):** Commit `world.advance_turn`, `world.refresh_power_turn_readiness(&next.active_power)`, rolled `set_weather_zone_state` entries (if `is_round_rollover`), and `set_hex_supply_level` writes.
4. **`GroundSliceEngine::end_turn()` Execution Sequence & Cut 11 `MaxRoundsReached` Handoff:** Delegates to `FowSession::complete_turn`, which executes:
   * Pre-check `MatchEnded` (`victor.is_some()`), `StageViolation` (`Stage2Strategic`), and epoch/revision overflow.
   * Inside `advance_turn`: compute `next = compute_next_turn_cursor(world)?` and run `run_land_turn_transition(world, &next)?`. `GroundSliceEngine` maps `GroundErrorCode::MaxRoundsReached` and `NoActivePowers` directly to `FowErrorCode::MatchEnded` with zero mutation. By contrast, Cut 11 `turn_engine` intercepts `GroundErrorCode::MaxRoundsReached` inside `FowSession::complete_turn`'s closure to run Cut 9 round-limit victory resolution (`world.set_victor(...)` + `VictoryTriggered` event) and return `Ok((victory_events, Vec::new()))` so final-turn logs and transient reveal clears complete cleanly.
   * Eagerly snapshot `completed_side_id`'s filtered `TurnEventLog` and `CombatReportLog` while `completed_side_id`'s transient reveals are still intact.
   * Execute `PHASE_SIDE_HALF_TRANSIENT_CLEAR`: whenever `fog_of_war::is_last_active_power_on_side(world, &completed_power)?` is `true` (accounting for capitulated later powers on the same side), `FowSession::complete_turn` clears `completed_side_id`'s `transient_reveals` and resets `completed_side_id`'s turn log buffers (`transient_reveals_cleared == true`).
5. **Cut 11 `turn_engine` Reuse Contract:** `turn_engine` MUST invoke `initialize_land_state`, `compute_next_turn_cursor`, `run_land_turn_transition` (or `roll_round_weather` / `recompute_supply`), the `apply_action` `action_seq` convention, and `FowSession::complete_turn`'s end-of-`Side`-half clear at these exact phase points so land-only scenarios produce bit-identical per-turn `WorldStateHash` across `GroundSliceEngine` and `turn_engine`.

#### 2.3.3 Two-Pass Non-Chaining Multi-Source Dijkstra Supply Solver (`RSK-044`)

Every supply tick runs exact full-map two-pass non-chaining Dijkstra over flat dense `Vec` buffers in two phases (computing `final_supply` read-only in Phase 1 before committing `world.set_hex_supply_level` in Phase 2):

1. **Disjoint Diplomatic `SupplyGroup` Partition (`RSK-121`):** Every land hex `h` maps to `Option<SupplyGroup>` from its `HexDynamicState::owner`:
   * Unowned (`None`), unspawned minor, or capitulated nation -> `None` (receives `supply_level = 0`, never hosts sources or transits supply).
   * Spawned non-capitulated belligerent nation on playable `SideId S` -> `Some(SupplyGroup::BelligerentSide(S))`.
   * Spawned non-capitulated non-belligerent `MajorPower P` or its aligned non-capitulated minor -> `Some(SupplyGroup::PreWarPower(P))` (blocks belligerent allies and other pre-war powers on the same `SideId` from sharing supply).
   * Spawned non-capitulated unaligned `MinorNation M` -> `Some(SupplyGroup::UnalignedMinor(M))`.
   * Two nations share a `SupplyGroup` if and only if `sim_core::can_share_friendly_access` is mutually `true`. Supply traversal across an adjacent land edge `(u, v)` requires `group(u) == group(v) && group(u).is_some()`.
2. **Hostile ZOC Cutoffs:** A land hex `h` in group `G` is in hostile ZOC iff `scenario.is_in_enemy_zoc(h, |neighbor| hostile_ground_unit_at(neighbor, G))` is `true`, where a ground unit at `neighbor` is hostile to `G` iff `G` is `BelligerentSide(S)` and the occupant belongs to a spawned, non-capitulated, belligerent nation on a distinct `SideId` (consistent with `can_attack_or_raid`; non-belligerent pre-war or neutral groups have no hostile ZOC).
   * A hex `h` in hostile ZOC not occupied by a ground unit of group `G` blocks **all incoming and all outgoing** supply edges unconditionally (including besieged primary sources and Pass 2 `FieldHq`s, which retain only their own local Pass 1 / Pass 2 source supply and cannot propagate outward into any neighbor).
   * A hex `h` in hostile ZOC that **is** occupied by a ground unit belonging to group `G` can receive supply from adjacent group `G` hexes and propagate supply normally (holding the supply corridor open).
3. **Pass 1 — Primary Supply Sources & Capacity Weights:**
   * For every land hex `h` with `group(h).is_some()`, compute raw base capacity `base_cap(h)` as the maximum of:
     * `100` if `h` is the `capital_hex` of its owning active `MajorPower` or spawned active `MinorNation`;
     * `80` if `scenario.city_name(h).is_some() || static_hex.victory_points > 0`;
     * `min(100, 40 + 15 * u16::from(static_hex.port_level))` if `static_hex.port_level > 0`;
     * `min(100, 50 + 15 * u16::from(static_hex.depot_level))` if `static_hex.depot_level > 0`;
     * `0` otherwise.
   * When `base_cap(h) > 0`, compute effective source capacity penalizing `eff_infra = hex.infra_damage.min(MAX_INFRA_DAMAGE)` and `eff_interdiction = hex.air_interdiction.min(MAX_AIR_INTERDICTION)`:
     `source_cap(h) = base_cap(h).saturating_sub(eff_infra / 2).saturating_sub(eff_interdiction / 3)`.
   * Seed the min-heap with every primary source having `source_cap(h) > 0` at initial cost `u32::from(MAX_SUPPLY_CAP - source_cap(h))` and canonical key `(cost, prev_node_id = h.0, node_id = h.0)`.
   * **Edge Cost `supply_edge_cost(u, v, dir)` (`u32`, always `>= 1`):**
     * Transport base: `3` if both `u` and `v` have `rail`; else `8` if both `u` and `v` have `(rail || road)`; else `15 + terrain_supply_penalty(v.terrain)` where `Plains | Urban = 0`, `Forest | Hills | Tundra | Desert = 5`, `Marsh | Mountain = 10`.
     * River or strait crossing on `(u, dir)`: `+2` if both `u` and `v` have `(rail || road)`, else `+5`.
     * Destination weather (`zone.weather` of `v`): `Clear = +0`, `RoughSeasStorm = +2`, `MudRain = +6`, `SnowBlizzard = +8`.
     * Destination damage & interdiction: `+(u32::from(eff_infra_v) / 10) + (u32::from(eff_interdiction_v) / 10)`.
   * **Canonical Dijkstra Order (`RSK-017`):** Min-heap pops smallest `(cost, prev_node_id, node_id)`. Relax edge `u -> v` iff `new_cost <= u32::from(MAX_SUPPLY_CAP)` and `(new_cost, u.0) < (best_cost[v], best_prev[v])`. Pass 1 yields `pass1_supply[h] = MAX_SUPPLY_CAP.saturating_sub(best_cost[h] as u16)` (or `0` if unreachable).
4. **Pass 2 — Non-Chaining Field HQ Re-Projection (`RSK-098`):**
   * Initialize `final_supply = pass1_supply`.
   * Iterate all active `CommandNodeKind::FieldHq { hex: hq_coord }` nodes in ascending `CommandNodeId` order whose owning `MajorPower` is non-capitulated.
   * Resolve `hq_hex_id` and require `group(hq_hex_id) == Some(power_supply_group(hq.major_power_id))` and `pass1_supply[hq_hex_id] > 0` (strictly reading immutable Pass 1 output — never Pass 2 output, making Field HQ chaining loops mathematically impossible).
   * Compute `hq_cap = pass1_supply[hq_hex_id].saturating_add(FIELD_HQ_SUPPLY_BONUS).min(MAX_SUPPLY_CAP)`.
   * Run a local bounded Dijkstra seeded solely at `hq_hex_id` with initial cost `u32::from(MAX_SUPPLY_CAP - hq_cap)`, restricted strictly to hexes `v` with `hex_distance(hq_coord, v_coord) <= u32::from(FIELD_HQ_SUPPLY_RANGE_HEXES)`, same `SupplyGroup`, same hostile-ZOC rules, and identical `supply_edge_cost` + `(cost, prev_node_id, node_id)` tie-breaking.
   * For every hex `v` reached by this HQ, update `final_supply[v] = final_supply[v].max(MAX_SUPPLY_CAP.saturating_sub(hq_dist[v] as u16))`.
5. **Commit:** Write `final_supply[h]` to every land hex via `world.set_hex_supply_level(h, final_supply[h])?`.

#### 2.3.4 Ground Movement, Validation & FoW-Blind Contact (`RSK-042`)

1. **Movement Step Cost (`step_movement_cost_visible` and Live Equivalent):**
   * Resolves `direction` internally from `(from, to)` via `odd_q_neighbors`.
   * Error mappings (`step_movement_cost_visible`): `OutOfBounds` when either hex is out of scenario bounds; `InvalidTarget` when `from` and `to` are not adjacent (`hex_distance != 1`); `InvalidTerrain` when either hex is sea; `RuleViolation` when the weather zone for `to` is missing.
   * Base terrain MP cost reads **`to`'s terrain**: `Plains | Desert | Urban = 1`, `Forest | Hills | Tundra = 2`, `Marsh | Mountain = 3`.
   * Infrastructure discount: if both `from` and `to` have `(rail || road)`, reduce base terrain cost by `1` (minimum `1`).
   * River or strait edge on `(from, dir)`: `+1` MP.
   * Destination `zone.weather`: `Clear | RoughSeasStorm = +0`, `MudRain = +1`, `SnowBlizzard = +1`.
   * Destination `hex.air_interdiction` (clamped to `MAX_AIR_INTERDICTION = 100`): `+1` MP when `air_interdiction >= 50` (`0` otherwise). In `ValidationView` (`step_movement_cost_visible`), `air_interdiction: None` (unseen hex) is treated as `0` so validation never leaks unseen air interdiction.
   * Every valid land step costs `>= 1` MP (`u8`, saturating arithmetic).
2. **Fuel Cost Formulas:**
   * `move_fuel_cost(fuel_use, mp_spent, max_mp)`: returns `0` when `fuel_use == 0 || mp_spent == 0`, returns `i64::from(fuel_use)` when `max_mp == 0`, else ceiling `((i64::from(fuel_use) * i64::from(mp_spent) + i64::from(max_mp) - 1) / i64::from(max_mp)).max(1)` (total and panic-free on `wasm32`; full `max_mp` move costs exactly `fuel_use`).
   * `attack_fuel_cost(fuel_use)`: `0` when `fuel_use == 0`, else `(i64::from(fuel_use) + 1) / 2`.
3. **`GroundActionValidator` Rules (Strictly `ValidationView`-Only):**
   * Non-`TurnAction::Ground` actions return `ValidationErrorCode::DomainNotSupported`.
   * Common actor check: `MoveUnit`, `AttackHex`, `EntrenchUnit`, and `MoveFieldHq` are non-Stage-2 actions permitted in both `TurnStart` and `LiveExecution` and rejected with `WrongTurnPhase` during `Stage2Strategic` (`fog_of_war::FowSession` / `is_stage2_permitted_action`). Entity must exist in `view` (`UnknownVisibleEntity`), be controlled by `view.active_power()` (`NotOwnedByActivePower`), and for `MoveUnit`/`AttackHex`/`EntrenchUnit` satisfy `!has_acted` (`AlreadyActed`) and `LandHex` location (`RuleViolation` if `Embarked`).
   * **Uniform Friendly-Occupant Definition (`RSK-121`):** Both `GroundActionValidator` and live execution define a "friendly occupant" strictly as an active ground unit satisfying `sim_core::can_share_friendly_access(..., active_power, &occupant.owner_nation) == Ok(true)`.
   * **`MoveUnit { unit_id, path }`:**
     * Non-empty simple path (reject empty, revisiting `start_coord`, or duplicate hexes with `InvalidTarget`); each step in bounds (`OutOfBounds`), adjacent (`hex_distance == 1`, `InvalidTarget`), and land (`InvalidTerrain`).
     * Diplomatic territory check on each step's public `view.hex_owner`: allowed iff `owner == None`, `can_share_friendly_access == true`, or `can_attack_or_raid == true`; otherwise reject capitulated/unspawned hex owners with `RuleViolation` first, before rejecting active non-belligerent actor/target pairs with `BelligerentRequired`.
     * Occupancy check: reject same-side non-belligerent occupants returned by `view.friendly_ground_unit_at` (failing `can_share_friendly_access`) on intermediate or terminal steps with `BelligerentRequired`; reject terminal friendly-access occupants or any occupant returned by `view.spotted_ground_unit_at` (spotted hostile, unaligned neutral, or cross-side non-belligerent) with `TargetOccupied`; permit friendly-access intermediate transit steps (`index < path.len() - 1`).
     * Spotted enemy ZOC check: reject any intermediate step (`index < path.len() - 1`) where `view.is_hex_in_spotted_enemy_zoc` is `true` with `InsufficientMovementPoints` (entering enemy ZOC ends movement).
     * Cumulative visible MP cost across `path` must be `<= unit.movement_points_remaining` (`InsufficientMovementPoints`).
     * Mechanized fuel check: `view.fuel(active_power) >= move_fuel_cost(stats.fuel_use, total_visible_mp, stats.movement_points)` (`InsufficientResources`).
   * **`AttackHex { attacker_id, target_hex }`:**
     * `target_hex` in bounds (`OutOfBounds`), land (`InvalidTerrain`), adjacent (`hex_distance == 1`, `InvalidTarget`), containing a spotted non-friendly land unit (`InvalidTarget` if absent), with `can_attack_or_raid(view, active_power, &defender.owner_nation) == true` (`BelligerentRequired` otherwise), and `view.fuel(active_power) >= attack_fuel_cost(stats.fuel_use)` (`InsufficientResources`).
   * **`EntrenchUnit { unit_id }`:**
     * Requires `unit.entrenchment < MAX_ENTRENCHMENT` (`RuleViolation`) and `unit.movement_points_remaining > 0` (`InsufficientMovementPoints`).
   * **`MoveFieldHq { command_node_id, target_hex }`:**
     * `command_node_id` must be an active `FieldHq` owned by `view.active_power()` (`UnknownVisibleEntity` / `InvalidCommandNode` / `NotOwnedByActivePower`), `target_hex` in bounds (`OutOfBounds`), land (`InvalidTerrain`), `target_hex != current_hex` (`InvalidTarget`), `hex_distance(current_hex, target_hex) <= FIELD_HQ_MOVE_RANGE_HEXES` (`InsufficientMovementPoints`; note `sim_core::CommandNodeState` carries no `has_acted` flag in v1, so `FIELD_HQ_MOVE_RANGE_HEXES` bounds per-action relocation distance only, with Cut 5/13 AI planners relocating each HQ at most once per turn), owned by a nation with `can_share_friendly_access == true` (`InvalidTarget` if unowned, `RuleViolation` if the owner is capitulated, unspawned, or hostile (`can_attack_or_raid == true`), and `BelligerentRequired` if the owner is an active non-belligerent nation failing `can_share_friendly_access`), unoccupied by a non-friendly unit per the Uniform Friendly-Occupant Definition (reject same-side non-belligerent occupants returned by `view.friendly_ground_unit_at` failing `can_share_friendly_access` with `BelligerentRequired`, and reject any occupant returned by `view.spotted_ground_unit_at` — spotted hostile, unaligned neutral, or cross-side non-belligerent — with `TargetOccupied`), and not in spotted enemy ZOC (`RuleViolation`).
   * **`ReassignCommand { target, new_command_node_id }`:**
     * Permitted across `TurnStart`, `Stage2Strategic`, and `LiveExecution`. Target entity must be friendly and controlled by `view.active_power()` (`UnknownVisibleEntity` / `NotOwnedByActivePower`); `new_command_node_id` must be an operational (`TheaterBranchCommand | FieldHq`) node owned by `view.active_power()` (`InvalidCommandNode`).
4. **Live Execution Contracts (Two-Phase Pre-Validate-Then-Commit, All Five Variants):**
   * **Phase 1 / Phase 2 Boundary (`CINV-4`):** Every invocation of `execute_ground_action` (and `GroundSliceEngine::apply_action`) runs Phase 1 read-only precondition checks (`victor.is_none()`, `world.turn_meta().action_seq < u64::MAX`, active non-capitulated `active_power`, active (`spawned && !capitulated`) `owner_nation` for entity-targeting actions matching `ValidationView`, and every non-hidden structural precondition defined in §2.3.4 #3, using `Own + spotted` `air_interdiction` visibility for visible MP/fuel checks) plus read-only step simulation and all fallible `SimRngKey` PRNG draws (`PHASE_SURPRISE_AMBUSH` / `PHASE_GROUND_COMBAT`), returning `GroundErrorCode::PreconditionFailed` / `IntegerOverflow` / `SimCoreError` with zero mutation before entering Phase 2 infallible forward-only `WorldState` commits. Hidden-state outcomes (unseen enemies, unseen ZOC, unseen `air_interdiction`) never return errors.
   * **`PowerEconomyState` Frame-Condition:** Every mechanized movement or attack fuel deduction clones `world.economy().stockpiles[&active_power]`, subtracts strictly `fuel` via checked non-negative arithmetic, and preserves `materials`, `manpower`, `available_ic`, and `last_ic_headroom_bps` verbatim.
   * **`MoveUnit` (Unified Two-Phase Read-Then-Commit Contract, One Undivided Function):**
     * **Phase 1 (Read-Only Simulation):** Precompute `active_side_visibility = fog_of_war::derive_side_visibility(world, &active_side_id)?`. Track `last_unoccupied_hex = start_hex`, `remaining_mp = unit.movement_points_remaining`, `mp_spent_total = 0`, `mp_spent_at_halting_hex = 0`, `capturable_steps = []`, and exit disposition. **Common pre-entry halt anchor:** unless updated by an entered unoccupied step, any early halt sets `halting_hex = last_unoccupied_hex`, anchors `mp_spent_at_halting_hex` to total MP spent up to `last_unoccupied_hex`, sets `final_remaining_mp = 0`, and stops stepping. Step through `path` (`step_index`, `step_hex_id`):
       * **If `world.ground_unit_at(step_hex_id)` is `Some(occupant)` (Occupant check):**
         * **Hostile (`can_attack_or_raid == true`) — `SurpriseEncounter`:** Pre-entry halt with `final_has_acted = true`, `recon_hexes = [step_hex_id]`, `spotted_enemy_hex = step_coord`, `spotted_enemy_unit_id = E`. If `hex_distance(halting_hex, step_coord) == 1`, pre-draw `PHASE_SURPRISE_AMBUSH` combat rolls in Phase 1.
         * **Non-hostile, non-friendly (`!can_share_friendly_access && !can_attack_or_raid`) — Defensive Non-Hostile Halt:** Pre-entry halt with `final_has_acted = true`, `recon_hexes = [step_hex_id]`, zero combat.
         * **Friendly (`can_share_friendly_access == true`):** Compute live step MP cost (including live `air_interdiction`). If `live_cost >= remaining_mp` (Option A friendly-transit exhaustion), pre-entry halt with `final_has_acted = false` before checking hostile ZOC on `step_hex_id`. When `live_cost < remaining_mp`, deduct `live_cost` from `remaining_mp`, add `live_cost` to `mp_spent_total` WITHOUT updating `last_unoccupied_hex` or recording `step_hex_id` for capture, and run the live hostile-ZOC check on `step_hex_id`: if in live hostile ZOC, pre-entry halt with unseen `ZocContact` (`final_has_acted = true`, `recon_hexes = contact_hex_ids`, `halted_hex = last_unoccupied_coord`); otherwise advance to the next step without updating `last_unoccupied_hex`.
       * **Else (Unoccupied step entry, strictly mutually exclusive with Occupant check):**
         * Compute live step MP cost (including live `air_interdiction`), then consume `paid = live_cost.min(remaining_mp)` (covering both normal entry `live_cost <= remaining_mp` and unseen `air_interdiction` surge `0 < remaining_mp < live_cost`): `remaining_mp -= paid`, `mp_spent_total += paid`, `mp_spent_at_halting_hex = mp_spent_total`, `last_unoccupied_hex = step_hex_id`, and record `step_hex_id` in `capturable_steps`.
         * **Step 3 Hostile-ZOC check (on entered `step_hex_id`):** Collect all adjacent non-strait land hexes holding a hostile ground unit (`can_attack_or_raid == true`) in ascending `HexId` order, matching `scenario.is_in_enemy_zoc`'s exact adjacency rules (`contact_hex_ids`). If non-empty: set `remaining_mp = 0`; if ANY contact hex was `Unseen` in `active_side_visibility` OR `step_index < path.len() - 1`, record unseen `ZocContact` (`halting_hex = step_hex_id`, `final_remaining_mp = 0`, `final_has_acted = true`, `recon_hexes = contact_hex_ids`, `halted_hex = step_coord`) and stop stepping; else (all spotted AND terminal step), record already-spotted terminal ZOC (`halting_hex = step_hex_id`, `final_remaining_mp = 0`, `final_has_acted = false`) and stop stepping.
       * **Step-end termination:** If `remaining_mp == 0` after the step, pre-entry halt with `final_has_acted = false` (never advancing onto a subsequent step at `0` MP).
       * On normal completion (loop finishes without early halt): `halting_hex = last_unoccupied_hex`, `final_remaining_mp = remaining_mp`, `final_has_acted = false`.
     * **Phase 2 (Unified 5-Step Commit Order across EVERY Exit Path):**
       1. Commit unit position and readiness (`world.move_ground_unit` + `entrenchment = 0` iff `halting_hex != start_hex`, else `world.set_ground_unit_mp_and_acted` at `start_hex`) with `final_remaining_mp` and `final_has_acted`.
       2. If `halting_hex != start_hex`, reconcile every recorded unoccupied non-friendly step in `capturable_steps` strictly up through `halting_hex` in two atomic sub-passes (matching `resolve_ground_combat`'s advance-then-capture order so overrun opposing `FieldHq`s exclude `halting_hex` and evaluate `in_hostile_zoc` against the unit's actual post-move hex, while preserving `capture_land_hex` unchanged for single-hex callers):
          * **Sub-pass A (path order):** For each `step_hex` where `old_owner.is_none() || !can_share_friendly_access(world, capturing_controller, old_owner)?`, apply §2.3.5 #4 ownership transfer (`world.set_hex_owner`), reset `supply_level` to `0`, apply `CAPTURE_INFRA_DAMAGE_DELTA` where applicable, emit `DomainEvent::HexCaptured`, remove non-friendly `FixedAttachmentState`s in ascending `AttachmentId` order, and record overrun non-friendly `FieldHq`s with their original overrun hexes.
          * **Sub-pass B (after the entire captured path has switched ownership):** Evacuate or reparent-and-remove each collected `FieldHq` strictly once in ascending `CommandNodeId` order using its original overrun hex per §2.3.5 #4's evacuation/reparenting rules.
       3. Deduct clamped fuel: `actual_fuel = move_fuel_cost(stats.fuel_use, mp_spent_at_halting_hex, stats.movement_points).min(current_fuel)` (guaranteeing `new_fuel >= 0` with zero `CINV-2` rejection oracle under unseen `air_interdiction`, preserving non-fuel `PowerEconomyState` fields).
       4. When `recon_hexes` is non-empty, call `fog_of_war::apply_recon_sweep(world, &active_side_id, &recon_hexes)?` (`RSK-057`, revealing `contact_hex_ids` on `ZocContact` or `[step_hex_id]` on `SurpriseEncounter`/non-hostile halt).
       5. On `ZocContact`, emit `DomainEvent::ZocContact { moving_unit_id, halted_hex, contact_hexes }` without combat. On `SurpriseEncounter`, emit `DomainEvent::SurpriseEncounter { moving_unit_id, halting_hex, spotted_enemy_hex, spotted_enemy_unit_id }`: iff `hex_distance(halting_hex, spotted_enemy_hex) == 1`, resolve surprise ambush combat via `resolve_ground_combat` (`PHASE_SURPRISE_AMBUSH`, `CombatDomain::SurpriseAmbush`, `allow_combat_support = false`, `allow_retreat = false`, `allow_advance_and_capture = false`) using pre-drawn rolls after Step 2 captures/evacuations; if `hex_distance(halting_hex, spotted_enemy_hex) > 1` (forced back behind friendly transit hexes), halt non-combatively at `halting_hex` with zero `RawCombatReport`.
   * **`AttackHex` Live Execution:** Pre-draws `PHASE_GROUND_COMBAT` PRNG rolls in Phase 1; executes combat via `resolve_ground_combat` (`CombatDomain::Ground`, `allow_combat_support = true`, `allow_retreat = true`, `allow_advance_and_capture = true`, which sets `movement_points_remaining = 0` and `has_acted = true` on every surviving attacker and resets `entrenchment = 0` only when advancing into `target_hex`); unconditionally deducts `attack_fuel_cost(stats.fuel_use)` (even if attacker is destroyed or fails to advance, preserving non-fuel `PowerEconomyState` fields).
   * **`EntrenchUnit` Live Execution:** Increments `entrenchment` by `+1` (up to `MAX_ENTRENCHMENT = 4`) via `world.entrench_ground_unit` and sets `movement_points_remaining = 0` and `has_acted = true` via `world.set_ground_unit_mp_and_acted` with zero fuel deduction and empty events/reports.
   * **`MoveFieldHq` Live Execution:** Does **not** trigger mid-turn `recompute_supply` and **never** re-checks hidden `world.is_in_enemy_zoc` (preventing any `CINV-2` rejection oracle). On an unoccupied or friendly-occupied (`can_share_friendly_access == true`) `target_hex`, commits `world.move_field_hq(command_node_id, target_hex_id)` forward-only so post-action FoW refresh reveals adjacent enemies via `fog_of_war::FIELD_HQ_SENSOR_RANGE = 1`. Defensively, if an unseen non-friendly ground unit occupies `target_hex` in an edge state, halts as a legal no-move without error and reveals `target_hex` via `fog_of_war::apply_recon_sweep` with empty combat reports.
   * **`ReassignCommand` Live Execution:** Legal across `TurnStart`, `Stage2Strategic`, and `LiveExecution`; delegates directly to `world.reassign_command` with zero MP, fuel, entrenchment, or `has_acted` mutation and empty events/reports.

#### 2.3.5 Seeded Ground Combat, Retreat, `VeterancyXp`, Reporting & Hex Capture

Shared combat kernel `resolve_ground_combat(world, request: &GroundCombatRequest)` executes two-phase read-then-commit resolution for deliberate `AttackHex` (`CombatDomain::Ground`), `SurpriseEncounter` ambushes (`CombatDomain::SurpriseAmbush`), and Cut 10 `AmphibiousAssault` (`CombatDomain::Amphibious`, supporting both `LandHex` and `Embarked` attackers). **Phase 1 Read-Only Preconditions** (failing closed with `GroundErrorCode::PreconditionFailed` / `IntegerOverflow` / `SimCoreError` before any Phase 2 mutation): `world.turn_meta().victor.is_none()`, `request.attacker_id != request.defender_id`, live `attacker` at `LandHex { hex: request.attacker_hex }` (in-bounds land hex, requiring `request.domain` in `CombatDomain::Ground | CombatDomain::SurpriseAmbush`) or `Embarked { task_force_id }` matching `task_force.sea_hex == request.attacker_hex` (requiring `request.domain == CombatDomain::Amphibious`, rejecting non-ground domains `Naval | Air | StrategicBombing` and location/domain mismatches), live `defender` at `LandHex { hex: request.target_hex }` (in-bounds land hex), `hex_distance(request.attacker_hex, request.target_hex) == 1`, active (`spawned && !capitulated`) `attacker.owner_nation` and `defender.owner_nation` plus active non-capitulated controlling `MajorPower`s for both units, `can_attack_or_raid == true`, and pre-drawn PRNG combat rolls.

1. **Deterministic Combat Modifiers (Fixed `RULESET_VERSION = "1.0"` Basis Points):**
   * **Non-Truncating `u128` Effective Ratings:**
     * `h = def.hardness_bps.min(10_000)`
     * `base_atk_x10k = (u128::from(atk.soft_attack) * u128::from(10_000 - h) + u128::from(atk.hard_attack) * u128::from(h)).max(10_000)` (`atk` from `EffectiveGroundStats` at `attacker.refit_tier`)
     * `base_def_x10k = u128::from(def.defense).max(1) * 10_000` (`def` from `EffectiveGroundStats` at `defender.refit_tier`)
     * `eff_atk = (base_atk_x10k * u128::from(attacker.strength_bps) * atk_mult_bps * atk_var_bps).max(1)`
     * `eff_def = (base_def_x10k * u128::from(defender.strength_bps) * def_mult_bps * def_var_bps).max(1)`
     * All factors multiply as one un-divided `u128` product prior to exchange division.
   * **Direct `FieldHq` Definition:** A unit receives `FIELD_HQ_COMBAT_BONUS_BPS` (`+1_500`) iff it is located at `LandHex` (`Embarked` attackers receive `0` bps) and `unit.command_node_id` resolves directly to an active on-map `CommandNodeKind::FieldHq { hex: hq_coord }` owned by the unit's controlling `MajorPower` with `hex_distance(unit_coord, hq_coord) <= u32::from(FIELD_HQ_COMMAND_RANGE_HEXES)`.
   * **`SurpriseEncounter` Role Mapping:** `attacker = moving_unit` at `halting_hex` taking `SURPRISE_AMBUSH_ATTACKER_PENALTY_BPS` (`-3_000`); `defender = stationary_enemy_unit` at `spotted_enemy_hex` taking `SURPRISE_AMBUSH_DEFENDER_BONUS_BPS` (`+2_500`) plus terrain, entrenchment, fortifications, Direct `FieldHq`, and `VeterancyXp`.
   * **Additive Attacker Modifiers (summed in `i64`, `atk_mult_bps = (10_000_i64 + sum_bps).clamp(1_000, 100_000) as u128`):**
     * Supply penalty: `0` bps for `Embarked` attackers (exempt from sea-hex `supply_level == 0`); for `LandHex` attackers (`attacker_hex.supply_level`), `0` if `>= 50`, `-50 * i64::from(50 - supply)` for `1..=49`, `-5_000` if `0`.
     * Weather (`target_hex` weather zone): `Clear = 0`, `RoughSeasStorm = -1_000`, `MudRain = -2_000`, `SnowBlizzard = -2_500`.
     * River/strait crossing (strictly when `request.domain == CombatDomain::Ground` and both `attacker_hex` and `target_hex` are land hexes): river `-2_000`, strait `-3_500`.
     * Direct `FieldHq` within `FIELD_HQ_COMMAND_RANGE_HEXES = 5` (`LandHex` only; `0` if `Embarked`): `+1_500`.
     * `VeterancyXp::tier()`: `Green = 0`, `Regular = +500`, `Seasoned = +1_000`, `Veteran = +1_500`, `Elite = +2_000`.
     * When `allow_combat_support == true` (`CombatSupportInput` matching `target_hex` and `CombatSupportInput::attacker_side` matching the attacker's `PlayableSide`): `+i64::from(cas_attack_bonus_bps.clamp(-5_000, 10_000)) + i64::from(shore_bombardment_attack_bonus_bps.clamp(-5_000, 10_000))`.
     * Request `extra_attacker_bps` (`SURPRISE_AMBUSH_ATTACKER_PENALTY_BPS = -3_000` on `SurpriseEncounter`, amphibious penalty from Cut 10, or `0` on `AttackHex`).
   * **Additive Defender Modifiers (summed in `i64`, `def_mult_bps = (10_000_i64 + sum_bps).clamp(1_000, 100_000) as u128`):**
     * Terrain (`target_hex`): `Plains | Desert = 0`, `Tundra = +1_000`, `Forest = +2_000`, `Hills = +2_500`, `Marsh = +3_000`, `Urban = +4_000`, `Mountain = +5_000`.
     * Supply penalty (`target_hex.supply_level`): same curve as `LandHex` attacker.
     * Weather (`target_hex` weather zone): `SnowBlizzard = +1_000`, others `0`.
     * Entrenchment: `+1_000 * i64::from(defender.entrenchment)`.
     * Fortifications (`target_hex.fort_level` + sum of `FixedAttachmentState::fort_bonus` over active attachments on `target_hex` whose `NationId::Major { id: attachment.owner_power }` satisfies `can_share_friendly_access(world, defender_controller, ...) == Ok(true)`): `min(6_000, 1_000 * total_fort)`.
     * Direct `FieldHq` within `FIELD_HQ_COMMAND_RANGE_HEXES = 5`: `+1_500`.
     * `VeterancyXp::tier()`: same `0 / +500 / +1_000 / +1_500 / +2_000` curve.
     * When `allow_combat_support == true`: `-i64::from(cas_defense_penalty_bps.clamp(0, 8_000)) - i64::from(shore_bombardment_defense_penalty_bps.clamp(0, 8_000))`.
     * Request `extra_defender_bps` (`SURPRISE_AMBUSH_DEFENDER_BONUS_BPS = +2_500` on `SurpriseEncounter`, or `0` on `AttackHex`).
2. **Seeded PRNG Variance & Casualty Exchange (`RSK-122`):**
   * Key: `SimRngKey { match_seed, turn, phase_id: request.phase_id, domain_id: SimDomainId::Ground, entity_key: EntityRngKey::GroundCombat { attacker, defender }, action_seq }` (reading pre-increment `world.turn_meta().action_seq`).
   * `draw_idx` starts at `0` and advances via rejection sampling in `key.draw_bps(&mut draw_idx)?`: `atk_roll` draws starting at `draw_idx = 0` and `def_roll` draws at `draw_idx >= 1`. Each `roll` in `0..=9_999` produces `var_bps(roll) = 8_500 + (u128::from(roll) * 3_000) / 10_000` in exact integer range `[8_500, 11_499]`.
   * Exchange losses (`BASE_EXCHANGE_LOSS_BPS = 2_000`, clamped per battle to `[MIN_COMBAT_LOSS_BPS, MAX_COMBAT_LOSS_BPS]` = `[200, 8_000]` before clamping to unit `strength_bps`):
     * `raw_def_loss = clamp((BASE_EXCHANGE_LOSS_BPS * eff_atk) / eff_def, MIN_COMBAT_LOSS_BPS, MAX_COMBAT_LOSS_BPS)`
     * `raw_atk_loss = clamp((BASE_EXCHANGE_LOSS_BPS * eff_def) / eff_atk, MIN_COMBAT_LOSS_BPS, MAX_COMBAT_LOSS_BPS)`
     * Final losses clamp to each unit's pre-combat `strength_bps`.
3. **Retreat, Encirclement, Advance-After-Combat & `VeterancyXp` (`RSK-024`):**
   * Retreat triggers only when `allow_retreat == true`, attacker survives (`attacker.strength_bps > atk_loss`), defender survives (`defender.strength_bps > def_loss`), `def_loss > atk_loss`, and (`def_loss >= RETREAT_TRIGGER_LOSS_BPS || (defender.strength_bps - def_loss) < RETREAT_LOW_STRENGTH_BPS`). (Because attacker survives, land `attacker_hex` remains occupied and naturally excluded from retreat candidates.)
   * Candidate retreat hexes: adjacent land hexes of `target_hex` (naturally excluding sea hexes and occupied land `attacker_hex`), unoccupied by any ground unit, whose `owner` is `None` or satisfies `can_share_friendly_access(world, defender_controller, owner)`.
   * Choose the best candidate maximizing `(not_in_hostile_zoc: bool, supply_level: u16)` with lowest `HexId` tie-breaker.
   * If a retreat hex exists: move defender there (`remaining_mp = 0`, keep `has_acted`), reset defender `entrenchment = 0`; if the retreat hex is unowned (`owner == None`), invoke `capture_land_hex(world, retreat_hex, &defender.owner_nation)?` (claiming ownership, emitting `HexCaptured`, `supply_level = 0`, `infra_damage_delta = 0`).
   * If no retreat hex exists (encircled): add `ENCIRCLED_EXTRA_LOSS_BPS = 1_500` to defender loss (clamped to pre-combat `strength_bps`, destroying defender if remaining strength hits `0`).
   * Destroyed units (`remaining_strength == 0`) are removed via `world.destroy_ground_unit`.
   * Surviving units gain `VeterancyXp`: `xp_delta = 250 + (enemy_loss_bps / 20)` applied via `VeterancyXp::gain` (saturating at `MAX_VETERANCY_XP`; defender's `enemy_loss_bps` for attacker XP includes `ENCIRCLED_EXTRA_LOSS_BPS`).
   * When `allow_advance_and_capture == true`, if attacker survives and `target_hex` is now unoccupied (defender destroyed or retreated), branch advance-after-combat on attacker location: `LandHex` commits via `world.move_ground_unit` (`remaining_mp = 0`, `has_acted = true`) + `world.entrench_ground_unit(attacker_id, 0, true)?`; `Embarked` commits via `world.disembark_ground_unit(attacker_id, target_hex)?` (plus `world.entrench_ground_unit(attacker_id, 0, true)?` if `entrenchment > 0`, and `remaining_mp = 0`, `has_acted = true`); followed in both cases by `capture_land_hex(world, target_hex, &attacker.owner_nation)?`.
   * For any surviving attacker that does **not** advance (whether `allow_advance_and_capture == false`, attacker stayed on `LandHex` or `Embarked` after failing to clear `target_hex`), `resolve_ground_combat` pins readiness uniformly via `world.set_ground_unit_mp_and_acted(attacker_id, 0, true)` (never calling `entrench_ground_unit` on non-advancing or `Embarked` units).
4. **Hex Capture & Overrun Reconciliation (`capture_land_hex`, `RSK-011`, `RSK-048`):**
   * **Phase 1 Read-Only Preconditions:** Validate `world.turn_meta().victor.is_none()`, `hex` is an in-bounds land hex, and `capturing_nation` is an active (spawned, non-capitulated) nation with an active non-capitulated controlling `MajorPower` (`capturing_controller`); fail closed with `GroundErrorCode::PreconditionFailed` / `SimCoreError` before any mutation.
   * `capturing_nation` for combat/movement captures is defined unambiguously as the advancing/occupying ground unit's `unit.owner_nation`.
   * Guard capture strictly on `old_owner.is_none() || !can_share_friendly_access(world, capturing_controller, old_owner)?`. If `old_owner` already shares friendly access, return `HexCaptureOutcome { captured: false, ..Default }` with zero mutations.
   * Transfers ownership via `world.set_hex_owner(hex, Some(capturing_nation))?` and immediately resets `world.set_hex_supply_level(hex, 0)?` (explicitly NOT running mid-turn enemy-ZOC Dijkstra so no hidden enemy supply leaks via `FowView` under `CINV-2` and no mid-turn ZOC radar is introduced).
   * Emits `DomainEvent::HexCaptured { hex, old_owner, new_owner, has_port, has_airfield }`.
   * If `old_owner.is_some()` and hex has infrastructure (`rail || road || port_level > 0 || airfield_level > 0 || depot_level > 0 || civilian_factories > 0 || military_factories > 0 || mine_developed`), increases `hex.infra_damage` by `CAPTURE_INFRA_DAMAGE_DELTA = 20` up to `MAX_INFRA_DAMAGE = 100` (preserving any pre-existing damage already `>= 100`, reporting exact `infra_damage_delta` in `HexCaptureOutcome` and `RawCombatReport`; repair remains strictly in Cut 8 `economy_and_production`).
   * Removes any `FixedAttachmentState` on the captured hex where `!can_share_friendly_access(world, capturing_controller, &NationId::Major { id: attachment.owner_power })?` in ascending `AttachmentId` order via `world.remove_fixed_attachment` (recorded in `HexCaptureOutcome::removed_attachments`).
   * Displaces any `FieldHq` on the captured hex where `!can_share_friendly_access(world, capturing_controller, &NationId::Major { id: hq.major_power_id })?` (in ascending `CommandNodeId` order) to the best friendly-access land hex for `hq.major_power_id`, **excluding** any hex occupied by a non-friendly ground unit (`!can_share_friendly_access(world, &hq.major_power_id, &occupant.owner_nation)`), minimizing the single total-order tuple `(in_hostile_zoc: bool, is_occupied_by_ground_unit: bool, hex_distance: u32, hex_id: HexId)`. If zero candidates exist, reparents all direct subordinates onto `hq.parent` (`TheaterBranchCommand`) via `world.reassign_command` in canonical entity order across all four `CommandableEntityRef` classes (`GroundUnit` including `Embarked` ascending `UnitId`, `PortShip` ascending `ShipId`, `TaskForce` ascending `TaskForceId`, `AirWing` ascending `AirWingId`) before removing the `FieldHq` via `world.remove_field_hq`.
5. **`RawCombatReport` & `EventAttribution` Population Contract:**

| Field / Event | Population & `CINV-2` Redaction Rule |
| :--- | :--- |
| `RawCombatReport::hex` | `target_coord` (`target_hex` on deliberate `AttackHex` / amphibious assault; `spotted_enemy_hex` on `SurpriseEncounter`, emitted strictly when `hex_distance == 1`). |
| `attacker_participants` & `attacker_destroyed` | `attacker_participants` includes the ground attacker at pre-advance `attacker_hex` (or `halting_hex` on `SurpriseEncounter`); plus, when `allow_combat_support == true` with matching active `CombatSupportInput`, each supporting `AirWingId` at its live `airfield_hex` and each supporting `TaskForceId` at its live `sea_hex` (never `target_hex`, preserving `CINV-2` redaction). `attacker_destroyed` contains the ground attacker entry at pre-advance `attacker_hex`/`halting_hex` if destroyed in combat. |
| `defender_participants` & `defender_destroyed` | `defender_participants` includes the defending ground unit at `target_coord` plus every active friendly-access `FixedAttachmentState` on `target_hex` with `fort_bonus > 0` at `target_coord`; `defender_destroyed` includes combat-destroyed ground defenders plus any non-friendly `FixedAttachmentState` removed upon `target_hex` capture (including `fort_bonus == 0` attachments). |
| `attacker_nations` & `defender_nations` | `BTreeSet<NationId>` union of participating and destroyed `owner_nation`s on each side (mapping `FixedAttachmentState`s via `NationId::Major { id: attachment.owner_power }`). |
| `hex_captured` & `infra_damage_delta` | Reflect strictly `target_hex`'s capture (never an unowned `retreat_hex` capture). |
| `cas_applied`, `shore_bombardment_applied`, `own_combat_support_summary` | Strictly `(false, false, None)` when `allow_combat_support == false` (`SurpriseEncounter`). When `allow_combat_support == true` with matching `CombatSupportInput`: `cas_applied = cas_attack_bonus_bps != 0 \|\| cas_defense_penalty_bps != 0 \|\| !supporting_air_wings.is_empty()`, `shore_bombardment_applied = shore_bombardment_attack_bonus_bps != 0 \|\| shore_bombardment_defense_penalty_bps != 0 \|\| !supporting_task_forces.is_empty()`, and `own_combat_support_summary` mirrors the matching `CombatSupportInput`. |
| `defender_losses_bps` | Total defender loss including `ENCIRCLED_EXTRA_LOSS_BPS` (matching attacker `VeterancyXp` gain). |
| `DomainEvent::HexCaptured` attribution | All-`None` `fog_of_war::EventAttribution` (`former_facility_owner_side: None, moving_entity_side: None, contacted_entity_side: None`); `fog_of_war` broadcasts `DomainEvent::HexCaptured` publicly to all active viewing sides because `hex.owner` is public (`former_facility_owner_side` is reserved for Cut 10/11 `FacilityReconciled`). |
| `DomainEvent::SurpriseEncounter` attribution | `ground_and_supply` always writes `EventAttribution { moving_entity_side: Some(active_side_id), contacted_entity_side: Some(defender_side_id), former_facility_owner_side: None }`; frozen `fog_of_war`'s emission-time `TurnEventLog` filter delivers the event to both attributed sides and automatically redacts `FilteredDomainEvent::SurpriseEncounter::halting_hex` to `None` for the contacted defender's side whenever `halting_hex` is not visible to that side at emission time (such as moving units forced back `>= 2` hexes away outside defender vision). |
| `DomainEvent::ZocContact` attribution | Attributes `moving_entity_side` (active side only, preventing `CINV-2` leak to contacted side), with `halted_hex` and `contact_hexes`. |

### 2.4 System Invariants

| Invariant ID | Upholds | Rule & Enforcement |
| :--- | :--- | :--- |
| **INV-1** | `CINV-1` | **Cross-Platform Determinism:** All calendar, weather, supply, movement, combat, and `VeterancyXp` calculations use strictly deterministic integer/checked/saturating math, `BTreeMap`/`BTreeSet` ordering, and keyed `SimRngKey` streams to produce bit-identical `WorldStateHash` outputs across `x86_64` and `wasm32-unknown-unknown` (`RSK-070`, `RSK-078`). |
| **INV-2** | `CINV-2` | **Fog-of-War & Zero Rejection Oracle:** `GroundActionValidator` inspects strictly `ValidationView` and `StaticScenario`, and Phase 2 execution never rejects or leaks unseen enemies, unseen ZOC, unseen `air_interdiction`, or pre-capture enemy `hex.supply_level` (`RSK-057`, `RSK-069`). |
| **INV-3** | `CINV-4` | **Two-Phase Validate-Then-Commit Atomicity:** Every mutating entry point completes all read-only validation, simulation, and PRNG draws in Phase 1 before Phase 2 commits, ensuring zero partial `WorldState` mutation or `FowSession` split-brain state on any error. |
| **INV-4** | `CINV-6` | **State & Occupancy Integrity:** All mutations flow exclusively through `sim_core` `CINV-6` mutators, keeping one primary ground unit per hex and evacuating/reparenting overrun `FieldHq`s and attachments so `WorldState::verify_cinv6()` holds after every action and turn transition. |
| **INV-5** | `CINV-1`, `CINV-2` | **Non-Chaining Supply & Single-Writer Boundaries:** Full-map two-pass supply enforces strict Pass 1 -> Pass 2 isolation and `SupplyGroup` boundaries; `ground_and_supply` writes strictly `zone.weather`, `hex.supply_level`, `economy.stockpiles[*].fuel`, and capture-only `hex.infra_damage`, while reading (never clearing) `CombatSupportInput` (`RSK-069`). |
| **INV-6** | `CINV-1`, `CINV-4` | **Unified Land Engine Conformance:** `GroundSliceEngine` implements `fog_of_war::SimulationEngine`, passes `fog_of_war::testkit::run_simulation_engine_conformance_suite`, and shares its exact `SimPhaseId` land tick cadence and `action_seq` convention with Cut 11 `turn_engine` (`RSK-071`, `RSK-079`). |
| **INV-7** | Brownfield | **Upstream Crate Preservation:** Existing Cut 1–3 crates (`scenario_schema`, `sim_core`, `fog_of_war`, `xtask`) and `packages/protocol-types` undergo zero regressions (`cargo run -p xtask -- check` remains green). |

### 2.5 External Versions

No external HTTP/RPC APIs, third-party model SDKs, or net-new Cargo dependencies are introduced in Cut 4. The workspace runs on `rust-toolchain.toml` (`1.100.1`) and a `Node 22 LTS` wasm test runner baseline (tracked at the workspace level for a Node 24/26 LTS upgrade ahead of Node 22 EOL on April 30, 2027). `crates/ground_and_supply` `[dependencies]` uses strictly workspace-pinned `thiserror = "2.0.21"`, `sim_core`, and `fog_of_war` (omitting unused `serde` and `serde_json` from production dependencies); `[dev-dependencies]` uses workspace-pinned `serde_json = "1.0.154"` (for JSON test fixtures if needed), `scenario_schema`, and `fog_of_war` (`features = ["testkit"]`); and `[target.'cfg(target_arch = "wasm32")'.dev-dependencies]` uses `wasm-bindgen = { workspace = true }` (`=0.2.130`) and `wasm-bindgen-test = { workspace = true }` (`0.3.80`) matching upstream workspace crates.

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* `crates/ground_and_supply` library crate added to root workspace `members` and `default-members` (`RSK-124`), implementing the APIs and contracts specified in §§2.2–2.3.

### 3.2 Explicit Non-Goals

* **No economy/production/repair/refit (`RSK-032`):** Unit production, reinforcement (`VeterancyXp` dilution), paid in-supply hardware refits, and `hex.infra_damage` repair live strictly in Cut 8 `economy_and_production`.
* **No diplomacy/events/victory/capitulation (`RSK-040`, `RSK-075`):** War declarations, minor alignment/spawning, morale/capitulation triggers, and campaign victory rules live strictly in Cut 9 `campaign_and_events`.
* **No naval/air ops or facility ship/wing reconciliation (`RSK-074`):** Setting/clearing `CombatSupportInput`, air interdiction decay, amphibious landings, and `reconcile_captured_facility` for port ships/air wings live strictly in Cut 10 `naval_and_air_ops` orchestrated by Cut 11 `turn_engine`.
* **No partial-radius supply toggle:** Dropped permanently in favor of fast exact full-map two-pass Dijkstra.

### 3.3 Deferred Options

| Option | Decision | Rationale / Revisit Path |
| :--- | :--- | :--- |
| Per-turn `FieldHq` move cooldown (`CommandNodeState::has_acted` or `WorldState::moved_field_hqs`) | Deferred post-v1 | Preserves zero modifications to `sim_core`, `fog_of_war`, and `packages/protocol-types` in v1 (per §§2.2.1, 2.3.4 #3); additive `sim_core`/`fog_of_war` tracking can enforce `AlreadyActed` in a future schema bump. |
| Exact dynamic shortest-path-tree invalidation for mid-turn supply updates | Deferred post-v1 | Full-map two-pass Dijkstra over flat `Vec` arrays executes once per power turn in single-digit milliseconds with zero stale-tree drift; can optimize transparently behind `recompute_supply` if benchmarks on 1M-hex maps demand it. |
| Sea-lane / overseas port-to-port supply bridging | Deferred to Cut 10/11 | Coastal ports act as local primary supply sources (`40 + 15 * port_level`) in v1 land supply; naval blockade / convoy interdiction gating of overseas ports layers cleanly on top in `naval_and_air_ops` / `turn_engine`. |
| Pre-planned CAS / shore bombardment on `SurpriseEncounter` ambushes | Rejected in v1 | Deliberate `AttackHex` consumes `CombatSupportInput`; ambushes intentionally resolve without pre-planned air/naval fire support so `MoveUnit` stays one undivided function. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `Cargo.toml` workspace membership for `crates/ground_and_supply` | unit, linter |
| [ ] | `crates/ground_and_supply` calendar, seasonal weather progression & `SimPhaseId` land tick cadence | unit, linter |
| [ ] | `crates/ground_and_supply` two-pass non-chaining multi-source Dijkstra supply solver | unit, linter |
| [ ] | `crates/ground_and_supply` `GroundActionValidator` (`DomainActionValidator`) & visible movement/fuel cost helpers | unit, linter |
| [ ] | `crates/ground_and_supply` forward-only `execute_ground_action` (`MoveUnit`, `SurpriseEncounter`, `ZocContact`, `AttackHex`, `EntrenchUnit`, `MoveFieldHq`, `ReassignCommand`) | unit, linter |
| [ ] | `crates/ground_and_supply` seeded ground combat (`resolve_ground_combat`), retreat, `VeterancyXp` gain, `capture_land_hex` supply reset/damage & overrun HQ/attachment reconciliation | unit, linter |
| [ ] | `crates/ground_and_supply` `GroundSliceEngine` (`SimulationEngine` + `testkit` conformance) | unit, linter |

### 4.2 Invariant & Requirement Coverage Table

| ID | Primary Verification Tier | Grading / Verification Policy |
| :--- | :--- | :--- |
| **G-1** | `unit` | Deterministic Assertion |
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
| **INV-7** | `linter` | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **Native Unit & Integration Tests (`ground_and_supply`):**
   * `cargo test -p ground_and_supply` — covers calendar/leap-year/season mapping, round-start weather roll determinism & Turn-1 preservation, full-map two-pass non-chaining Dijkstra supply (capacity weights, tie-breaking, non-chaining HQ loop immunity, pairwise `belligerent == true` supply isolation, weather/damage/interdiction/ZOC cutoffs), all five `GroundAction` validator & executor rules (terminal friendly rejection vs. friendly transit, pairwise belligerency gating, `SurpriseEncounter` prior-unoccupied halt across friendly transit without CAS/shore bombardment, unseen `ZocContact` halt/reveal vs. spotted terminal ZOC move-then-attack, tight-fuel mechanized movement through unseen interdicted hexes across normal completion and `SurpriseEncounter` asserting zero errors and non-negative fuel, `[unseen interdicted hex, friendly-occupied hex, unoccupied hex]` exhausting MP exactly on the friendly transit hex with `live_cost == remaining_mp` asserting zero error, clean halt at `last_unoccupied_hex`, and `WorldState::verify_cinv6()`, 4-hex `MoveUnit` overrun-`FieldHq` regression test asserting single-pass evacuation from original overrun hex after full-path capture, capitulated-minor zero-mutation `PreconditionFailed` unit tests across `resolve_ground_combat` (`LandHex` and `Embarked`) and `execute_ground_action`, deliberate `AttackHex` combat with tech tiers/terrain/weather/supply/entrenchment/forts/Field HQ/`CombatSupportInput`/retreat/encirclement/advance/capture `infra_damage`/overrun HQ & attachment reconciliation/`VeterancyXp`, `Embarked` `resolve_ground_combat` covering both advancing disembark-and-capture and repulsed non-advancing outcomes, `WorldState::verify_cinv6()`), and `GroundSliceEngine` passing `fog_of_war::testkit::run_simulation_engine_conformance_suite` plus full multi-power multi-round land-only playthroughs and end-of-`Side`-half transient reveal clearing.
2. **WebAssembly Parity & Dependency Isolation:**
   * `cargo check --target wasm32-unknown-unknown -p ground_and_supply`
   * `cargo test --target wasm32-unknown-unknown -p ground_and_supply --test wasm_parity` — asserts bit-identical `WorldStateHash`, weather rolls, supply maps, combat outcomes, and multi-turn `GroundSliceEngine` playthrough hashes between native and `wasm32-unknown-unknown` on Node 22 LTS.
   * `cargo tree --target wasm32-unknown-unknown -e normal -f "{p} {f}" -p ground_and_supply` — asserts zero `schemars`, `ts-rs`, `clap`, or `fog_of_war/testkit` leakage into `wasm32` production dependencies.
3. **Formatting, Lint & Upstream Preservation:**
   * `cargo fmt --all -- --check`
   * `cargo clippy -p ground_and_supply --all-targets -- -D warnings`
   * `cargo clippy --target wasm32-unknown-unknown -p ground_and_supply -- -D warnings`
   * `cargo test` (workspace `default-members`), `cargo test -p scenario_schema --features cli`, `cargo test -p xtask`, and `cargo run -p xtask -- check`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
