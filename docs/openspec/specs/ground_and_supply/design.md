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

`crates/ground_and_supply` is the pure-Rust land warfare, seasonal weather progression, and supply logistics simulation crate for Open-Hex. Sitting directly above `crates/sim_core` (Cut 2) and `crates/fog_of_war` (Cut 3), it owns:

1. **Seasonal calendar weather progression and land tick cadence:** Proleptic Gregorian date/season calculation, round-start keyed-PRNG `zone.weather` transitions, per-power-turn supply recomputation, and the canonical `SimPhaseId` schedule (including `fog_of_war`'s end-of-`Side`-half transient recon/contact reveal clear phase) reused verbatim by Cut 11 `turn_engine`.
2. **Two-pass non-chaining multi-source Dijkstra supply propagation:** Deterministic full-map supply calculation over rail, road, port, city, capital, depot, and Field HQ networks with capacity weights, diplomatic supply-sharing isolation, weather/infrastructure/air-interdiction penalties, and hostile ZOC cutoffs.
3. **`FowView`-only ground action validation (`GroundActionValidator`):** A `fog_of_war::DomainActionValidator` implementation validating all five `sim_core::GroundAction` variants (`MoveUnit`, `AttackHex`, `EntrenchUnit`, `MoveFieldHq`, `ReassignCommand`) strictly against `ValidationView` and `StaticScenario` with zero Fog-of-War rejection oracle.
4. **Forward-only ground execution, FoW-blind contact resolution, and seeded ground combat:** Single-function `MoveUnit` resolution handling friendly-occupied hex transit, blind `SurpriseEncounter` ambushes (without pre-planned CAS or coastal shore bombardment), and unseen `ZocContact` halts; deliberate `AttackHex` combat consuming tech-adjusted stats, terrain, weather, supply, entrenchment, fortifications, Field HQ command bonuses, `VeterancyXp`, and optional `CombatSupportInput`; retreat, advance-after-combat, and hex capture (writing capture `hex.infra_damage`, reconciling overrun opposing `FieldHq`s and `FixedAttachmentState`s, and emitting `DomainEvent::HexCaptured`).
5. **`GroundSliceEngine`:** A thin `fog_of_war::SimulationEngine` mounting `GroundActionValidator` over `FowSession`, executing complete playable land-only turns across Cuts 4–7 and passing `fog_of_war::testkit::run_simulation_engine_conformance_suite`.

### 1.2 Problem Statement

With `scenario_schema`, `sim_core`, and `fog_of_war` complete, Open-Hex can load scenarios, maintain `CINV-6` state, and project Fog-of-War views, but has no concrete simulation rules to advance a campaign turn, roll seasonal weather, compute hex supply, move land formations through Fog of War, or resolve combat. Building a playable land-only vertical slice early requires pinning exact, deterministic land mechanics, tick cadence, and `GroundSliceEngine` contracts now so downstream Cut 5 (`tactical_executor`), Cut 7 (`llm_orchestrator`), Cut 10 (`naval_and_air_ops`), and Cut 11 (`turn_engine`) integrate cleanly with zero cross-cut drift or hash divergence.

### 1.3 Measurable Goals

| Goal ID | Measurable Target |
| :--- | :--- |
| **G-1** | Deterministic proleptic Gregorian calendar date/season mapping and seeded round-start `zone.weather` transitions using `sim_core::SimRngKey` produce bit-identical results across native (`x86_64`) and `wasm32-unknown-unknown` targets. |
| **G-2** | Full-map two-pass non-chaining Dijkstra supply propagation deterministically computes `hex.supply_level` across all land hexes with canonical `(cost, prev_node_id, node_id)` tie-breaking, `MAX_SUPPLY_CAP - source_cap` capacity weights, pairwise `belligerent == true` sharing boundaries, weather/damage/interdiction penalties, ZOC cutoffs, and non-chaining Field HQ re-projection. |
| **G-3** | `GroundActionValidator` validates all five `GroundAction` variants strictly read-only over `ValidationView` and `StaticScenario`, rejecting structurally illegal orders (including terminal friendly-occupied hexes and pair-wise non-belligerent attacks or cross-power transit) with zero state mutation while permitting friendly-occupied intermediate transit and never leaking hidden enemy presence as a validation error. |
| **G-4** | Single-function `MoveUnit` resolves FoW-blind `SurpriseEncounter` collisions (halting in the last unoccupied legal prior hex, preserving `CINV-6`, revealing the enemy hex via `apply_recon_sweep`, and resolving surprise ambush combat without pre-planned CAS or shore bombardment) and unseen `ZocContact` entries (halting inside the empty target hex, burning MP, revealing adjacent ZOC hexes, and emitting `ZocContact` without mandatory combat). |
| **G-5** | Deliberate `AttackHex` combat deterministically resolves seeded outcomes using `EffectiveGroundStats` (`refit_tier`), terrain, weather, supply, entrenchment, fortifications, fixed Field HQ command bonus, `VeterancyXp`, and `CombatSupportInput`, handling destruction, deterministic retreat or encirclement attrition, advance-after-combat, `VeterancyXp` gain, capture `hex.infra_damage` (capture only), opposing `FieldHq`/attachment reconciliation, and `DomainEvent::HexCaptured` / `RawCombatReport` emission. |
| **G-6** | `GroundSliceEngine` implements `fog_of_war::SimulationEngine`, runs complete multi-power land-only turns using the canonical `ground_and_supply` tick cadence (reused identically by future `turn_engine`), passes `fog_of_war::testkit::run_simulation_engine_conformance_suite`, and compiles cleanly for `wasm32-unknown-unknown` with zero `codegen` or native-only crates. |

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
```

`crates/ground_and_supply` adds **zero** new external crates, **zero** wire DTOs to `crates/xtask` / `packages/protocol-types`, and **zero** modifications to `crates/scenario_schema`, `crates/sim_core`, or `crates/fog_of_war`. It is added to root `Cargo.toml` `[workspace] members` and `default-members` (`RSK-124`) and inherits workspace panic-free lints `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]` (`RSK-123`).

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
| `FIELD_HQ_MOVE_RANGE_HEXES` | `u8 = 6` | Maximum hex distance per `GroundAction::MoveFieldHq` relocation. |
| `CAPTURE_INFRA_DAMAGE_DELTA` | `u16 = 20` | Infrastructure damage written to a hostile infrastructure-bearing hex upon capture. |

#### 2.2.2 Public Types & Error Taxonomy

* **`CalendarDate`**: `#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)] pub struct CalendarDate { pub year: i32, pub month: u8, pub day: u8 }`.
* **`TurnCursor`**: `#[derive(Debug, Clone, PartialEq, Eq)] pub struct TurnCursor { pub turn: u32, pub active_side: PlayableSide, pub active_power: MajorPowerId }`.
* **`GroundActionOutcome`**: `#[derive(Debug, Clone, PartialEq, Eq, Default)] pub struct GroundActionOutcome { pub events: Vec<AnnotatedDomainEvent>, pub combat_reports: Vec<RawCombatReport> }`.
* **`GroundErrorCode`**: Closed non-reflecting enum (`#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]`):
  * `InvalidTurn` — `turn == 0` or calendar date arithmetic overflow/invalid `CalendarSpec`.
  * `MaxRoundsReached` — round rollover would exceed `CalendarSpec::max_rounds`.
  * `NoActivePowers` — zero non-capitulated playable `MajorPower`s remain.
  * `IntegerOverflow` — checked integer or `action_seq` / `draw_idx` arithmetic overflow.
  * `SimCoreError` — underlying `sim_core` query or mutator failure.
  * `FowError` — underlying `fog_of_war` operation failure.
  * `PreconditionFailed` — caller invoked an executor directly with an invalid/unvalidated ground action precondition.
* **`GroundError`**: `#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]` exposing `pub code: GroundErrorCode` and `pub message: &'static str` (strictly static non-reflecting templates, zero untrusted payload echo).

#### 2.2.3 Public Entry Points

* **Calendar & Weather:**
  * `pub fn calendar_date_for_turn(calendar: &CalendarSpec, turn: u32) -> Result<CalendarDate, GroundError>`
  * `pub fn season_for_turn(calendar: &CalendarSpec, turn: u32) -> Result<Season, GroundError>`
  * `pub fn roll_round_weather(world: &mut WorldState) -> Result<(), GroundError>` — rolls `zone.weather` across all declared weather zones in ascending `WeatherZoneId` order using `PHASE_WEATHER_ROLL`.
* **Supply Solver:**
  * `pub fn recompute_supply(world: &mut WorldState) -> Result<(), GroundError>` — runs full-map two-pass non-chaining Dijkstra (`PHASE_SUPPLY_RECOMPUTE`) updating `hex.supply_level` on every land hex via `WorldState::set_hex_supply_level`.
* **Shared Land Turn Lifecycle (reused verbatim by Cut 11 `turn_engine`):**
  * `pub fn initialize_land_state(world: &mut WorldState) -> Result<(), GroundError>` — runs Turn-1 initial `recompute_supply(world)` without rolling Turn-1 weather (preserving scenario-authored `initial_weather`).
  * `pub fn compute_next_turn_cursor(world: &WorldState) -> Result<TurnCursor, GroundError>` — computes canonical next `(turn, active_side, active_power)` across non-capitulated playable powers (`Allies` ascending `MajorPowerId`, then `Axis` ascending `MajorPowerId`, then `turn + 1` rejecting `next_turn > max_rounds` with `GroundErrorCode::MaxRoundsReached`).
  * `pub fn run_land_turn_transition(world: &mut WorldState, next: &TurnCursor, is_round_rollover: bool) -> Result<(), GroundError>` — invokes `world.advance_turn`, `world.refresh_power_turn_readiness(&next.active_power)`, optional `roll_round_weather(world)` when `is_round_rollover` is `true`, and `recompute_supply(world)` in exact deterministic order.
* **Validation & Execution:**
  * `#[derive(Debug, Clone, Copy, Default)] pub struct GroundActionValidator;` implementing `fog_of_war::DomainActionValidator`.
  * `pub fn step_movement_cost_visible(view: &ValidationView<'_>, scenario: &StaticScenario, from: HexId, to: HexId, direction: HexDir, moving_power: &MajorPowerId) -> Result<u8, ValidationError>` — shared read-only `ValidationView`-safe step MP cost helper (also reusable by Cut 5 `tactical_executor` for exact path cost parity!).
  * `pub fn move_fuel_cost(fuel_use: u16, mp_spent: u8, max_mp: u8) -> i64` and `pub fn attack_fuel_cost(fuel_use: u16) -> i64` — deterministic fuel cost helpers.
  * `pub fn execute_ground_action(world: &mut WorldState, action: &GroundAction, action_seq: u64) -> Result<GroundActionOutcome, GroundError>` — single forward-only entry point executing any validated `GroundAction` (`MoveUnit` stays one undivided function inside `ground_and_supply` with zero cross-cut split per `RSK-120`; engine shell owns `world.advance_action_seq()`).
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
   * On every round rollover (`next_turn > completed_turn`, i.e., `next_turn >= 2`), after `world.advance_turn` updates `turn_meta.turn = next_turn`, iterate all `(zone_id, zone_def)` in `scenario.weather().zones` in ascending `WeatherZoneId` order.
   * Resolve `season = season_for_turn(&scenario.meta().calendar, next_turn)?` and `weights = zone_def.transitions[&season]` (`[w0, w1, w2, w3]` summing to `10_000` bps in order `[Clear, MudRain, SnowBlizzard, RoughSeasStorm]`).
   * Construct `SimRngKey { match_seed, turn: next_turn, phase_id: PHASE_WEATHER_ROLL, domain_id: SimDomainId::Ground, entity_key: EntityRngKey::WeatherZone(zone_id.clone()), action_seq: 0 }` and draw `sample = key.draw_bps(&mut draw_idx)?` (`draw_idx` starting at `0`, result in `0..10_000`).
   * Select the first index `i` where `sample < sum_{j <= i} weights[j]` and commit via `world.set_weather_zone_state(zone_id, state)?`.
   * Fixing `action_seq: 0` guarantees round weather is immune to prior-turn action-count drift and identical between `GroundSliceEngine` and `turn_engine`.

#### 2.3.2 Land Turn Cadence & End-of-Side-Half Transient Reveal Clearing (`RSK-073`)

1. **Sequential Major Power Order:** Active (non-capitulated) playable Major Powers execute in ascending `MajorPowerId` order on `PlayableSide::Allies`, followed by ascending `MajorPowerId` order on `PlayableSide::Axis`, followed by round rollover (`turn + 1`).
2. **`GroundSliceEngine::end_turn()` Execution Sequence:** Delegates to `FowSession::complete_turn`, which executes:
   * Pre-check `MatchEnded` (`victor.is_some()`), `StageViolation` (`Stage2Strategic`), and epoch/revision overflow.
   * Inside `advance_turn`: compute `next = compute_next_turn_cursor(world)?` (failing with `FowErrorCode::MatchEnded` on `MaxRoundsReached` or `NoActivePowers` with zero mutation); run `run_land_turn_transition(world, &next, next.turn > completed_turn)?` (`advance_turn` -> `refresh_power_turn_readiness` -> if round rollover `roll_round_weather` at `PHASE_WEATHER_ROLL` -> `recompute_supply` at `PHASE_SUPPLY_RECOMPUTE`).
   * Eagerly snapshot `completed_side_id`'s filtered `TurnEventLog` and `CombatReportLog` while `completed_side_id`'s transient reveals are still intact.
   * Execute `PHASE_SIDE_HALF_TRANSIENT_CLEAR`: whenever `fog_of_war::is_last_active_power_on_side(world, &completed_power)?` is `true` (accounting for capitulated later powers on the same side), `FowSession::complete_turn` clears `completed_side_id`'s `transient_reveals` and resets `completed_side_id`'s turn log buffers (`transient_reveals_cleared == true`).
3. **Cut 11 `turn_engine` Reuse Contract:** `turn_engine` MUST invoke `initialize_land_state`, `compute_next_turn_cursor`, `roll_round_weather`, `recompute_supply`, and `FowSession::complete_turn`'s end-of-`Side`-half clear at these exact phase points so land-only scenarios produce bit-identical per-turn `WorldStateHash` across `GroundSliceEngine` and `turn_engine`.

#### 2.3.3 Two-Pass Non-Chaining Multi-Source Dijkstra Supply Solver (`RSK-044`)

Optional partial-radius dirty-region supply propagation is explicitly removed; every supply tick runs exact full-map two-pass non-chaining Dijkstra over flat dense `Vec` buffers:

1. **Disjoint Diplomatic `SupplyGroup` Partition (`RSK-121`):** Every land hex `h` maps to `Option<SupplyGroup>` from its `HexDynamicState::owner`:
   * Unowned (`None`), unspawned minor, or capitulated nation -> `None` (receives `supply_level = 0`, never hosts sources or transits supply).
   * Spawned non-capitulated belligerent nation on playable `SideId S` -> `Some(SupplyGroup::BelligerentSide(S))`.
   * Spawned non-capitulated non-belligerent `MajorPower P` or its aligned non-capitulated minor -> `Some(SupplyGroup::PreWarPower(P))` (blocks belligerent allies and other pre-war powers on the same `SideId` from sharing supply).
   * Spawned non-capitulated unaligned `MinorNation M` -> `Some(SupplyGroup::UnalignedMinor(M))`.
   * Two nations share a `SupplyGroup` if and only if `sim_core::can_share_friendly_access` is mutually `true`. Supply traversal across an adjacent land edge `(u, v)` requires `group(u) == group(v) && group(u).is_some()`.
2. **Hostile ZOC Cutoffs:** A land hex `h` in group `G` is in hostile ZOC iff `scenario.is_in_enemy_zoc(h, |neighbor| hostile_ground_unit_at(neighbor, G))` is `true`, where a ground unit at `neighbor` is hostile to `G` iff `G` is `BelligerentSide(S)` and the occupant belongs to a spawned, non-capitulated, belligerent nation on a distinct `SideId` (consistent with `can_attack_or_raid`; non-belligerent pre-war or neutral groups have no hostile ZOC).
   * A hex `h` in hostile ZOC that is **not** occupied by a ground unit belonging to group `G` blocks incoming supply edges and blocks outgoing supply propagation (a besieged primary source hex in hostile ZOC retains its own local source supply only, without propagating outward across empty ZOC hexes).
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
   * Base terrain MP cost: `Plains | Desert | Urban = 1`, `Forest | Hills | Tundra = 2`, `Marsh | Mountain = 3`.
   * Infrastructure discount: if both `from` and `to` have `rail` OR both have `road` (or rail-to-road), reduce base terrain cost by `1` (minimum `1`).
   * River or strait edge on `(from, dir)`: `+1` MP.
   * Destination `zone.weather`: `Clear | RoughSeasStorm = +0`, `MudRain = +1`, `SnowBlizzard = +1`.
   * Destination `hex.air_interdiction` (clamped to `MAX_AIR_INTERDICTION = 100`): `+1` MP when `air_interdiction >= 50` (`0` otherwise). In `ValidationView` (`step_movement_cost_visible`), `air_interdiction: None` (unseen hex) is treated as `0` so validation never leaks unseen air interdiction.
   * Every valid land step costs `>= 1` MP (`u8`, saturating arithmetic).
2. **Fuel Cost Formulas:**
   * `move_fuel_cost(fuel_use, mp_spent, max_mp)`: `0` when `fuel_use == 0 || mp_spent == 0`, else `((i64::from(fuel_use) * i64::from(mp_spent) + i64::from(max_mp) - 1) / i64::from(max_mp)).max(1)` (integer ceiling; full `max_mp` move costs exactly `fuel_use`).
   * `attack_fuel_cost(fuel_use)`: `0` when `fuel_use == 0`, else `(i64::from(fuel_use) + 1) / 2`.
3. **`GroundActionValidator` Rules (Strictly `ValidationView`-Only):**
   * Non-`TurnAction::Ground` actions return `ValidationErrorCode::DomainNotSupported`.
   * Common actor check: entity must exist in `view` (`UnknownVisibleEntity`), be controlled by `view.active_power()` (`NotOwnedByActivePower`), and for `MoveUnit`/`AttackHex`/`EntrenchUnit` satisfy `!has_acted` (`AlreadyActed`) and `LandHex` location (`RuleViolation` if `Embarked`).
   * **`MoveUnit { unit_id, path }`:**
     * Non-empty simple path (reject empty, revisiting `start_coord`, or duplicate hexes with `InvalidTarget`); each step in bounds (`OutOfBounds`), adjacent (`hex_distance == 1`, `InvalidTarget`), and land (`InvalidTerrain`).
     * Diplomatic territory check on each step's public `view.hex_owner`: allowed iff `owner == None`, `can_share_friendly_access == true`, or `can_attack_or_raid == true`; otherwise reject with `BelligerentRequired` (when either actor or target is non-belligerent and active) or `RuleViolation` (capitulated/unspawned owner).
     * Occupancy check: reject terminal friendly-occupied hex or any spotted non-friendly-occupied hex with `TargetOccupied`; permit friendly-occupied intermediate transit steps (`index < path.len() - 1`).
     * Spotted enemy ZOC check: reject any intermediate step (`index < path.len() - 1`) where `view.is_hex_in_spotted_enemy_zoc` is `true` with `InsufficientMovementPoints` (entering enemy ZOC ends movement).
     * Cumulative visible MP cost across `path` must be `<= unit.movement_points_remaining` (`InsufficientMovementPoints`).
     * Mechanized fuel check: `view.fuel(active_power) >= move_fuel_cost(stats.fuel_use, total_visible_mp, stats.movement_points)` (`InsufficientResources`).
   * **`AttackHex { attacker_id, target_hex }`:**
     * `target_hex` in bounds (`OutOfBounds`), land (`InvalidTerrain`), adjacent (`hex_distance == 1`, `InvalidTarget`), containing a spotted non-friendly land unit (`InvalidTarget` if absent), with `can_attack_or_raid(view, active_power, &defender.owner_nation) == true` (`BelligerentRequired` otherwise), and `view.fuel(active_power) >= attack_fuel_cost(stats.fuel_use)` (`InsufficientResources`).
   * **`EntrenchUnit { unit_id }`:**
     * Requires `unit.entrenchment < MAX_ENTRENCHMENT` (`RuleViolation`) and `unit.movement_points_remaining > 0` (`InsufficientMovementPoints`).
   * **`MoveFieldHq { command_node_id, target_hex }`:**
     * `command_node_id` must be an active `FieldHq` owned by `view.active_power()` (`UnknownVisibleEntity` / `InvalidCommandNode` / `NotOwnedByActivePower`), `target_hex` in bounds (`OutOfBounds`), land (`InvalidTerrain`), `target_hex != current_hex` (`InvalidTarget`), `hex_distance(current_hex, target_hex) <= FIELD_HQ_MOVE_RANGE_HEXES` (`InsufficientMovementPoints`), owned by a nation with `can_share_friendly_access == true` (`InvalidTarget` if unowned, `BelligerentRequired`/`RuleViolation` otherwise), unoccupied by a spotted non-friendly unit (`TargetOccupied`), and not in spotted enemy ZOC (`RuleViolation`).
   * **`ReassignCommand { target, new_command_node_id }`:**
     * Permitted in both `Stage2Strategic` and `LiveExecution`. Target entity must be friendly and controlled by `view.active_power()` (`UnknownVisibleEntity` / `NotOwnedByActivePower`); `new_command_node_id` must be an operational (`TheaterBranchCommand | FieldHq`) node owned by `view.active_power()` (`InvalidCommandNode`).
4. **Live `MoveUnit` Execution (Single Undivided Function):**
   * Precompute `active_side_visibility = fog_of_war::derive_side_visibility(world, &active_side_id)?` BEFORE stepping (used solely to distinguish already-spotted vs. unseen ZOC contacts).
   * Track `last_unoccupied_hex = start_hex`, `remaining_mp = unit.movement_points_remaining`, `mp_spent_total = 0`, `mp_spent_at_last_unoccupied = 0`, and `entered_unoccupied_steps`.
   * Step through `path` one hex at a time:
     1. **Unseen occupant check:** Inspect `world.ground_unit_at(step_hex_id)`:
        * If occupied by a **hostile** unit `E` (`can_attack_or_raid == true`): **Surprise Encounter!**
          * Halt unit at `halting_hex = last_unoccupied_hex` (`remaining_mp = 0`, `has_acted = true`, resetting `entrenchment = 0` if `halting_hex != start_hex`), deduct `move_fuel_cost(stats.fuel_use, mp_spent_at_last_unoccupied, stats.movement_points)` (always `<= planned_fuel`), and commit hex captures for any unoccupied hostile/unowned steps strictly up through `halting_hex`.
          * Call `fog_of_war::apply_recon_sweep(world, &active_side_id, &[step_hex_id])?` to transiently reveal the ambushing enemy hex (`RSK-057`).
          * Emit `AnnotatedDomainEvent` (`DomainEvent::SurpriseEncounter { moving_unit_id, halting_hex, spotted_enemy_hex: step_coord, spotted_enemy_unit_id: E }`, attributing `moving_entity_side` and `contacted_entity_side`).
          * Resolve surprise ambush combat directly inside `MoveUnit` at `PHASE_SURPRISE_AMBUSH` (`CombatDomain::SurpriseAmbush`) **without** pre-planned CAS or coastal shore bombardment (`CombatSupportInput` strictly ignored; zero retreat or advance-after-combat on ambush; surviving units earn `VeterancyXp`; destroyed units removed via `world.destroy_ground_unit`), emitting `RawCombatReport`. Stop stepping.
        * If occupied by a **non-hostile non-friendly** unit (defensive non-belligerent guard): halt at `last_unoccupied_hex` (`remaining_mp = 0`, `has_acted = true`), reveal `step_hex_id` via `apply_recon_sweep`, deduct fuel spent up to `last_unoccupied_hex`, zero combat. Stop stepping.
        * If occupied by a **friendly** unit: intermediate friendly transit! Compute live step MP cost (including live `air_interdiction`); if `live_cost > remaining_mp` (possible only from unseen `air_interdiction`), halt at `last_unoccupied_hex` with `remaining_mp = 0` and stop stepping; otherwise deduct `live_cost` from `remaining_mp`, add to `mp_spent_total`, and continue WITHOUT updating `last_unoccupied_hex`.
     2. **Unoccupied step entry:** Compute live step MP cost (including live `air_interdiction`). If `live_cost > remaining_mp` (unseen `air_interdiction` surge), consume all `remaining_mp` (setting `remaining_mp = 0`), update `last_unoccupied_hex = step_hex_id`, capture if hostile/unowned, and halt cleanly (`has_acted = false`) without erroring. Otherwise deduct `live_cost`, update `last_unoccupied_hex = step_hex_id` and `mp_spent_at_last_unoccupied = mp_spent_total`, and capture if hostile/unowned.
     3. **Hostile ZOC check on empty entered `step_hex_id`:** Find all adjacent (non-strait, land) hexes holding a hostile ground unit (`can_attack_or_raid == true`) in ascending `HexId` order:
        * If non-empty: burn remaining MP (`remaining_mp = 0`). Check whether ANY adjacent hostile ZOC hex was `Unseen` in `active_side_visibility` OR `step_index < path.len() - 1`:
          * If **unseen ZOC contact**: call `fog_of_war::apply_recon_sweep(world, &active_side_id, &contact_hex_ids)?`, set `has_acted = true`, emit `DomainEvent::ZocContact { moving_unit_id, halted_hex: step_coord, contact_hexes }` (attributing `moving_entity_side`), and stop stepping without mandatory combat.
          * If **already-spotted terminal ZOC**: halt cleanly at `step_hex_id` with `remaining_mp = 0`, `has_acted = false` (permitting a deliberate `AttackHex` after moving adjacent to a spotted enemy!).
   * On normal completion (no ambush / unseen ZOC), move unit to `last_unoccupied_hex` with updated `remaining_mp` and `has_acted = false`, reset `entrenchment = 0` (since `last_unoccupied_hex != start_hex`), deduct `move_fuel_cost(stats.fuel_use, mp_spent_at_last_unoccupied, stats.movement_points)`, and commit all captured unoccupied hostile/unowned hexes along the traversed path.

#### 2.3.5 Seeded Ground Combat, Retreat, `VeterancyXp` & Hex Capture

1. **Deterministic Combat Modifiers (Fixed `RULESET_VERSION = "1.0"` Basis Points):**
   * **Base Attack Power (`attacker`):** `EffectiveGroundStats` at `attacker.refit_tier`; blend against defender hardness: `base_atk = (u128::from(atk.soft_attack) * u128::from(10_000 - def.hardness_bps) + u128::from(atk.hard_attack) * u128::from(def.hardness_bps)) / 10_000`, floor `>= 1`.
   * **Base Defense Power (`defender`):** `u128::from(def.defense).max(1)`.
   * **Strength Scaling:** Scale both by `strength_bps / 10_000`.
   * **Additive Attacker Modifiers (summed in `i32`, final multiplier `max(1_000, 10_000 + sum_bps)`):**
     * Supply penalty (`attacker_hex.supply_level`): `0` if `>= 50`; `-50 * i32::from(50 - supply)` for `1..=49`; `-5_000` if `0`.
     * Weather (`target_hex` weather zone): `Clear = 0`, `RoughSeasStorm = -1_000`, `MudRain = -2_000`, `SnowBlizzard = -2_500`.
     * River/strait crossing (deliberate adjacent `AttackHex` only): river `-2_000`, strait `-3_500`.
     * Direct `FieldHq` within `FIELD_HQ_COMMAND_RANGE_HEXES = 5`: `+1_500`.
     * `VeterancyXp::tier()`: `Green = 0`, `Regular = +500`, `Seasoned = +1_000`, `Veteran = +1_500`, `Elite = +2_000`.
     * Deliberate `AttackHex` `CombatSupportInput` (matching `target_hex` & `active_side`; strictly `0` on `SurpriseEncounter`): `+cas_attack_bonus_bps.clamp(-5_000, 10_000) + shore_bombardment_attack_bonus_bps.clamp(-5_000, 10_000)`.
     * Surprise Ambush (`SurpriseEncounter` only): `-3_000`.
   * **Additive Defender Modifiers (summed in `i32`, final multiplier `max(1_000, 10_000 + sum_bps)`):**
     * Terrain (`target_hex`): `Plains | Desert = 0`, `Tundra = +1_000`, `Forest = +2_000`, `Hills = +2_500`, `Marsh = +3_000`, `Urban = +4_000`, `Mountain = +5_000`.
     * Supply penalty (`target_hex.supply_level`): same curve as attacker (`0` at `>= 50`, `-50 * (50 - supply)` for `1..=49`, `-5_000` at `0`).
     * Weather (`target_hex` weather zone): `SnowBlizzard = +1_000`, others `0`.
     * Entrenchment: `+1_000 * i32::from(defender.entrenchment)`.
     * Fortifications (`target_hex.fort_level` + sum of defending-side `FixedAttachmentState::fort_bonus` on `target_hex`): `min(6_000, 1_000 * total_fort)`.
     * Direct `FieldHq` within `FIELD_HQ_COMMAND_RANGE_HEXES = 5`: `+1_500`.
     * `VeterancyXp::tier()`: same `0 / +500 / +1_000 / +1_500 / +2_000` curve.
     * Deliberate `AttackHex` `CombatSupportInput` (strictly `0` on `SurpriseEncounter`): `-cas_defense_penalty_bps.clamp(0, 8_000) - shore_bombardment_defense_penalty_bps.clamp(0, 8_000)`.
     * Surprise Ambush (`SurpriseEncounter` only): `+2_500`.
2. **Seeded PRNG Variance & Casualty Exchange (`RSK-122`):**
   * Key: `SimRngKey { match_seed, turn, phase_id: PHASE_GROUND_COMBAT | PHASE_SURPRISE_AMBUSH, domain_id: SimDomainId::Ground, entity_key: EntityRngKey::GroundCombat { attacker, defender }, action_seq }`.
   * Draw `atk_roll = key.draw_bps(&mut draw_idx)?` (`draw_idx = 0`) and `def_roll = key.draw_bps(&mut draw_idx)?` (`draw_idx = 1`), producing variance multipliers `var_bps(roll) = 8_500 + (u128::from(roll) * 3_000) / 10_000` in `[8_500, 11_500]`.
   * Compute widened `u128` effective ratings `eff_atk` and `eff_def` (each `>= 1`), and exchange losses (`BASE_EXCHANGE_LOSS_BPS = 2_000`, clamped per battle to `[200, 8_000]` before clamping to unit `strength_bps`):
     * `raw_def_loss = clamp((2_000 * eff_atk) / eff_def, 200, 8_000)`
     * `raw_atk_loss = clamp((2_000 * eff_def) / eff_atk, 200, 8_000)`
     * Final losses clamp to each unit's pre-combat `strength_bps`.
3. **Retreat, Encirclement, Advance-After-Combat & `VeterancyXp` (`RSK-024`):**
   * On deliberate `AttackHex` when defender survives (`defender.strength_bps > def_loss`) AND `def_loss > atk_loss` AND (`def_loss >= 1_500 || (defender.strength_bps - def_loss) < 5_000`):
     * Candidate retreat hexes: adjacent land hexes of `target_hex` (excluding `attacker_hex`), unoccupied by any ground unit, whose `owner` is `None` or satisfies `can_share_friendly_access(world, defender_controller, owner)`.
     * Choose the best candidate maximizing `(not_in_hostile_zoc: bool, supply_level: u16)` with lowest `HexId` tie-breaker.
     * If a retreat hex exists: move defender there (`remaining_mp = 0`, keep `has_acted`), reset defender `entrenchment = 0`.
     * If no retreat hex exists (encircled): apply `+1_500` additional `ENCIRCLED_EXTRA_LOSS_BPS` to defender (clamped to pre-combat `strength_bps`, destroying defender if remaining strength hits `0`).
   * Surviving units gain `VeterancyXp`: `xp_delta = 250 + (enemy_loss_bps / 20)` applied via `VeterancyXp::gain` (saturating at `MAX_VETERANCY_XP = 10_000`).
   * Destroyed units (`remaining_strength == 0`) are removed via `world.destroy_ground_unit`.
   * On deliberate `AttackHex`, if attacker survives and `target_hex` is now unoccupied (defender destroyed or retreated), attacker advances into `target_hex` (`remaining_mp = 0`, `has_acted = true`, `entrenchment = 0`) and triggers hex capture.
4. **Hex Capture & Overrun Reconciliation (`RSK-011`, `RSK-048`):**
   * Transfers ownership via `world.set_hex_owner(hex, Some(capturing_nation))?` and emits `DomainEvent::HexCaptured { hex, old_owner, new_owner, has_port, has_airfield }`.
   * If `old_owner.is_some()` and hex has infrastructure (`rail || road || port_level > 0 || airfield_level > 0 || depot_level > 0 || civilian_factories > 0 || military_factories > 0 || mine_developed`), increases `hex.infra_damage` by `CAPTURE_INFRA_DAMAGE_DELTA = 20` up to `MAX_INFRA_DAMAGE = 100` (preserving any pre-existing damage already `>= 100`, reporting exact `infra_damage_delta` in `RawCombatReport`; repair remains strictly in Cut 8 `economy_and_production`).
   * Removes any opposing-side `FixedAttachmentState` on the captured hex in ascending `AttachmentId` order via `world.remove_fixed_attachment`.
   * Displaces any opposing-side `FieldHq` on the captured hex (in ascending `CommandNodeId` order) to the nearest friendly-access land hex for `hq.major_power_id` (minimizing `(in_hostile_zoc: bool, hex_distance, hex_id)`, preferring unoccupied hexes); if zero friendly-access land hexes exist, reparents all direct subordinates to its parent `TheaterBranchCommand` via `world.reassign_command` (in canonical entity order) and removes the `FieldHq` via `world.remove_field_hq`.

### 2.4 System Invariants

| Invariant ID | Upholds | Rule & Enforcement |
| :--- | :--- | :--- |
| **INV-1** | `CINV-1` | **Cross-Platform Determinism:** Zero floating-point arithmetic, zero `HashMap`/`HashSet`, zero `usize`-width-dependent math, and strictly keyed `SimRngKey` streams (`PHASE_WEATHER_ROLL`, `PHASE_GROUND_COMBAT`, `PHASE_SURPRISE_AMBUSH`) with `u128`/`i128`/checked/saturating math yield bit-identical `WorldStateHash`, weather, supply, combat, and `VeterancyXp` outputs across native (`x86_64`) and `wasm32-unknown-unknown` (`RSK-070`, `RSK-078`). |
| **INV-2** | `CINV-2` | **Fog-of-War & Zero Rejection Oracle:** `GroundActionValidator` inspects strictly `ValidationView` and `StaticScenario` (never `WorldState`); structurally legal moves into unseen enemies, unseen enemy ZOC, or unseen `air_interdiction` never fail validation or live execution with hidden-state errors, instead resolving forward-only as `SurpriseEncounter`, `ZocContact`, or capped MP exhaustion with transient `apply_recon_sweep` reveals cleared at `PHASE_SIDE_HALF_TRANSIENT_CLEAR`. |
| **INV-3** | `CINV-4` | **Strict Validation Gate & Forward-Only Execution:** All structurally illegal ground actions (including terminal friendly-occupied targets, out-of-range/unowned/ZOC `FieldHq` moves, non-belligerent attacks/cross-power transit, and insufficient MP/fuel) fail closed in `validate_action` / `apply_action` with typed non-reflecting `ValidationError` and unchanged `WorldStateHash`; valid Stage 2 `ReassignCommand` preserves frozen Stage 2 views while Stage 3 executes forward-only with zero rollback. |
| **INV-4** | `CINV-6` | **State & Occupancy Integrity:** Every land mutation flows exclusively through `sim_core` `CINV-6` mutators; `SurpriseEncounter` always halts in the last unoccupied legal prior hex preserving one-primary-ground-unit-per-hex even after friendly-occupied hex transit, and overrun opposing `FieldHq`s and `FixedAttachmentState`s are cleanly evacuated/removed so `WorldState::verify_cinv6()` holds after every action and turn transition. |
| **INV-5** | `CINV-1`, `CINV-2` | **Non-Chaining Capacity-Weighted Supply & Single-Writer Boundaries:** Full-map Dijkstra supply uses `MAX_SUPPLY_CAP - source_cap` weights, canonical `(cost, prev_node_id, node_id)` tie-breaking, disjoint `SupplyGroup` diplomatic boundaries, and strict Pass 1 -> Pass 2 Field HQ isolation (zero HQ-to-HQ chaining); `ground_and_supply` writes `zone.weather`, `hex.supply_level`, and capture `hex.infra_damage` only, strictly reading (never clearing) `CombatSupportInput` on deliberate `AttackHex` only (`RSK-069`). |
| **INV-6** | `CINV-1`, `CINV-4` | **Unified Land Engine Conformance & Workspace Isolation:** `GroundSliceEngine` implements `fog_of_war::SimulationEngine`, passes `fog_of_war::testkit::run_simulation_engine_conformance_suite`, shares its exact `SimPhaseId` land tick cadence with future Cut 11 `turn_engine`, and pulls zero `codegen` (`schemars`/`ts-rs`) or native-only crates into `wasm32-unknown-unknown` builds (`RSK-071`, `RSK-079`). |
| **INV-7** | Brownfield | **Upstream Crate Preservation:** Existing Cut 1–3 crates (`scenario_schema`, `sim_core`, `fog_of_war`, `xtask`) and `packages/protocol-types` undergo zero behavioral regressions; `cargo run -p xtask -- check` and all prior test suites remain green. |

### 2.5 External Versions

No external HTTP/RPC APIs, third-party model SDKs, or net-new Cargo dependencies are introduced in Cut 4. `crates/ground_and_supply` reuses strictly existing workspace-pinned crates from root `Cargo.toml` (`serde = 1.0.229`, `serde_json = 1.0.154`, `thiserror = 2.0.21`; `wasm32` dev-dependencies `wasm-bindgen = "=0.2.130"`, `wasm-bindgen-test = "0.3.80"`, plus workspace path crates `sim_core`, `fog_of_war`, and dev-only `scenario_schema` + `fog_of_war` with `features = ["testkit"]`).

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* `crates/ground_and_supply` library crate added to root workspace `members` and `default-members`.
* Calendar/season calculation, round-start weather roll, full-map two-pass non-chaining Dijkstra supply solver, `GroundActionValidator`, single-function `MoveUnit` with `SurpriseEncounter`/`ZocContact`, deliberate `AttackHex` combat/retreat/advance/capture/`VeterancyXp`/capture `infra_damage`/HQ-and-attachment capture reconciliation, `EntrenchUnit`, `MoveFieldHq`, `ReassignCommand`, shared land turn transition helpers, and `GroundSliceEngine`.

### 3.2 Explicit Non-Goals

* **No economy/production/repair/refit (`RSK-032`):** Unit production, reinforcement (`VeterancyXp` dilution), paid in-supply hardware refits, and `hex.infra_damage` repair live strictly in Cut 8 `economy_and_production`.
* **No diplomacy/events/victory/capitulation (`RSK-040`, `RSK-075`):** War declarations, minor alignment/spawning, morale/capitulation triggers, and campaign victory rules live strictly in Cut 9 `campaign_and_events`.
* **No naval/air ops or facility ship/wing reconciliation (`RSK-074`):** Setting/clearing `CombatSupportInput`, air interdiction decay, amphibious landings, and `reconcile_captured_facility` for port ships/air wings live strictly in Cut 10 `naval_and_air_ops` orchestrated by Cut 11 `turn_engine`.
* **No `xtask` / `packages/protocol-types` wire DTO additions:** `ground_and_supply` introduces zero new cross-language wire DTOs.
* **No partial-radius supply toggle:** Dropped permanently in favor of fast exact full-map two-pass Dijkstra.

### 3.3 Deferred Options

| Option | Decision | Rationale / Revisit Path |
| :--- | :--- | :--- |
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
| [ ] | `crates/ground_and_supply` seeded ground combat, retreat, `VeterancyXp` gain, capture damage & overrun HQ/attachment reconciliation | unit, linter |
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
   * `cargo test -p ground_and_supply` — covers calendar/leap-year/season mapping, round-start weather roll determinism & Turn-1 preservation, full-map two-pass non-chaining Dijkstra supply (capacity weights, tie-breaking, non-chaining HQ loop immunity, pairwise `belligerent == true` supply isolation, weather/damage/interdiction/ZOC cutoffs), all five `GroundAction` validator & executor rules (terminal friendly rejection vs. friendly transit, pairwise belligerency gating, `SurpriseEncounter` prior-unoccupied halt across friendly transit without CAS/shore bombardment, unseen `ZocContact` halt/reveal vs. spotted terminal ZOC move-then-attack, unseen `air_interdiction` cap, deliberate `AttackHex` combat with tech tiers/terrain/weather/supply/entrenchment/forts/Field HQ/`CombatSupportInput`/retreat/encirclement/advance/capture `infra_damage`/overrun HQ & attachment reconciliation/`VeterancyXp`, `WorldState::verify_cinv6()`), and `GroundSliceEngine` passing `fog_of_war::testkit::run_simulation_engine_conformance_suite` plus full multi-power multi-round land-only playthroughs and end-of-`Side`-half transient reveal clearing.
2. **WebAssembly Parity & Dependency Isolation:**
   * `cargo check --target wasm32-unknown-unknown -p ground_and_supply`
   * `cargo test --target wasm32-unknown-unknown -p ground_and_supply --test wasm_parity` — asserts bit-identical `WorldStateHash`, weather rolls, supply maps, combat outcomes, and multi-turn `GroundSliceEngine` playthrough hashes between native and `wasm32-unknown-unknown` on Node 22 LTS.
   * `cargo tree --target wasm32-unknown-unknown -p ground_and_supply` — asserts zero `schemars`, `ts-rs`, `clap`, or `fog_of_war/testkit` leakage into `wasm32` production dependencies.
3. **Formatting, Lint & Upstream Preservation:**
   * `cargo fmt --all -- --check`
   * `cargo clippy -p ground_and_supply --all-targets -- -D warnings`
   * `cargo clippy --target wasm32-unknown-unknown -p ground_and_supply -- -D warnings`
   * `cargo test` (workspace `default-members`), `cargo test -p scenario_schema --features cli`, `cargo test -p xtask`, and `cargo run -p xtask -- check`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
