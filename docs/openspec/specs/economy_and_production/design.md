---
sdd_cut_archetype: module
sdd_spec_id: SPEC-economy_and_production
sdd_level: COMPONENT
sdd_implements: economy_and_production
sdd_impl_status: NOT_STARTED
---

# `economy_and_production` Technical Design Specification

## 1. Overview, Problem Statement & Measurable Goals

### 1.1 Overview

`crates/economy_and_production` is **Cut 8** of the Open-Hex simulation architecture, depending strictly on `sim_core` (Cut 2) and `fog_of_war` (Cut 3). It implements the pure-Rust deterministic four-input industrial economy (`BTreeMap<MaterialId, i64>` Raw Materials, Fuel/Oil, Manpower, and derived fungible Military IC), remainder-conserving pure national-aggregate factory scaling with headroom telemetry, developed resource deposit extraction, Military IC-funded `hex.infra_damage` repair, monotonic Hardware Tech R&D (`unlocked_tech_tier`) with keyed-PRNG variance, unified ground/naval/air production queues and deployment, proportional `VeterancyXp`-diluting reinforcement and port repair, paid in-supply hardware refits, and sea convoy route transfers.

### 1.2 Problem Statement

Cuts 1–5 established declarative scenario loading (`scenario_schema`), authoritative `WorldState` storage and forward-only mutators (`sim_core`), allowlist Fog-of-War projection and the pluggable `DomainActionValidator` harness (`fog_of_war`), and land warfare (`ground_and_supply`), but Open-Hex currently lacks:
1. A deterministic industrial turn processor turning developed deposits, city victory points, mobilization, convoys, and military factories into per-turn stockpiles and fungible Military IC without negative balances or cross-platform drift.
2. A monotonic Hardware Tech R&D engine combining national research affinities, optional IC acceleration, and keyed-PRNG variance without advancing uninvested zero-affinity tracks.
3. A `FowView`-safe `EconomyActionValidator` and atomic two-phase executor covering all 10 `sim_core::EconomyAction` variants alongside unified FIFO production queue funding, unit/ship/air-wing deployment, proportional `VeterancyXp` dilution, and paid in-supply refits.

### 1.3 Measurable Goals

| Goal ID | Measurable Target |
| :--- | :--- |
| **G-1** | Deliver `crates/economy_and_production` as a pure-Rust workspace member (`sim_core` and `fog_of_war` runtime deps only, zero WASM/JS bindings or C `-sys` crates, compiling cleanly for native `x86_64` and `wasm32-unknown-unknown` with non-test panic/unwrap/index-slicing denies) exporting `ruleset_version` (`"1.0"`) constants, reserved `SimPhaseId` values (`200..300`), and closed non-reflecting `EconomyError` / `EconomyErrorCode`. |
| **G-2** | Deliver deterministic per-power start-of-turn resource extraction from developed deposits (scaled by `hex.infra_damage`), city-VP × mobilization manpower replenishment, and pure national-aggregate Military Factory scaling for fungible Military IC over `BTreeMap<MaterialId, i64>` (`MaterialMap`) emitting `last_ic_headroom_bps` (`0..=10_000`) with zero negative stockpiles. |
| **G-3** | Deliver deterministic sea convoy route resolution (`resolve_convoy_routes`) in canonical `ConvoyRouteId` order consuming `zone.weather`, port `hex.infra_damage`, `can_share_friendly_access`, and `route.current_interdiction_bps` with zero negative sender stockpiles and structured `ConvoyPhaseReport` output. |
| **G-4** | Deliver monotonic Hardware Tech R&D (`unlocked_tech_tier`) combining affinity-driven passive progression, `InvestResearch` IC acceleration, strict zero progression when affinity and IC investment are both zero, and ±10% keyed-PRNG threshold variance encoding `(major_power_id, tech_track_id)`. |
| **G-5** | Deliver read-only `EconomyActionValidator` implementing `fog_of_war::DomainActionValidator` strictly over `(&ValidationView<'_>, &StaticScenario, &TurnAction)` and atomic two-phase pre-validate-then-commit `execute_economy_action` for all 10 `sim_core::EconomyAction` variants (including `hex.infra_damage` repair, proportional `VeterancyXp` dilution, and `MIN_SUPPLY_LEVEL_FOR_REFIT` in-supply enforcement). |
| **G-6** | Deliver FIFO production queue advancement and deployment (`advance_power_production_queue`) applying unspent `available_ic` (capped per item per turn), spawning completed ground units, port ships, and air wings at current `unlocked_tech_tier` via `sim_core` `CINV-6` mutators and deterministic `dyn_*` IDs, deferring occupied/inaccessible target deployments safely without losing units, and pruning capitulated minor-nation orders. |

---

## 2. High-Level Architecture, Interfaces, Rules & Invariants

### 2.1 High-Level Architecture

`crates/economy_and_production` plugs horizontally into `sim_core` and `fog_of_war` with zero reverse dependencies and zero coupling to `ground_and_supply`, `campaign_and_events`, `naval_and_air_ops`, or `turn_engine`. Upstream `turn_engine` (Cut 11) mounts `EconomyActionValidator` inside `fog_of_war::CompositeActionValidator::with_economy(...)` and invokes Cut 8's composable phase functions at named turn phases while `fog_of_war` refreshes persistent visibility directly from `WorldState`.

```mermaid
flowchart LR
    sim_core["sim_core\n(WorldState, EconomyAction,\nCINV-6 Mutators, SimRngKey)"]
    fog_of_war["fog_of_war\n(ValidationView, DomainActionValidator,\nFowSession)"]
    econ["economy_and_production\n(Validator, Executor, Convoys,\nEconomy/R&D Tick, Queue Deploy)"]
    turn_engine["turn_engine (Cut 11)\n(Phase Scheduler & Composite Validator)"]

    sim_core --> econ
    fog_of_war --> econ
    econ --> turn_engine
```

### 2.2 Crate Manifest, Constants, Phase IDs & Error Taxonomy

#### 2.2.1 Workspace Wiring & Crate Policy

* Register `crates/economy_and_production` in root `Cargo.toml` under both `[workspace] members` and `[workspace] default-members`.
* Package metadata: `name = "economy_and_production"`, `version.workspace = true`, `edition.workspace = true`, `license.workspace = true`.
* Runtime dependencies strictly limited to `sim_core`, `fog_of_war`, and `thiserror.workspace = true` (zero `serde`/`schemars`/`ts-rs` wire codegen, zero WASM/JS crates, zero C `-sys` dependencies). Dev-dependencies include `wasm-bindgen-test.workspace = true` under `[target.'cfg(target_arch = "wasm32")'.dev-dependencies]` and `fog_of_war` with `features = ["testkit"]` for `FowSession` integration checks.
* Enforce `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]` at crate root.

#### 2.2.2 Reserved `SimPhaseId` & `ruleset_version` (`"1.0"`) Constants

| Constant | Type | Value | Meaning |
| :--- | :--- | :--- | :--- |
| `PHASE_CONVOY_TRANSFERS` | `SimPhaseId` | `SimPhaseId(200)` | Sea convoy route transfer phase in `economy_and_production`'s reserved `200..300` range. |
| `PHASE_EXTRACTION_AND_MANPOWER` | `SimPhaseId` | `SimPhaseId(210)` | Developed deposit extraction and city-VP × mobilization manpower replenishment phase. |
| `PHASE_INDUSTRIAL_PRODUCTION` | `SimPhaseId` | `SimPhaseId(220)` | Pure national-aggregate Military Factory scaling and `available_ic` computation phase. |
| `PHASE_RESEARCH_TICK` | `SimPhaseId` | `SimPhaseId(230)` | Hardware Tech R&D passive progress and keyed-PRNG breakthrough evaluation phase. |
| `PHASE_PRODUCTION_QUEUE_TICK` | `SimPhaseId` | `SimPhaseId(240)` | End-of-power-turn FIFO production queue funding and unit/ship/air-wing deployment phase. |
| `MAX_INFRA_DAMAGE` | `u16` | `100` | Saturation ceiling for `hex.infra_damage` efficiency scaling (`0` = 100%, `100` = 0%; `RSK-048`, `RSK-069`). |
| `INFRA_REPAIR_STEP_POINTS` | `u16` | `10` | Infrastructure damage points repaired per `factory_rules.infra_repair_ic_cost` unit of IC spent. |
| `MANPOWER_PER_VP_FULL_MOBILIZATION` | `i64` | `100` | Per-turn manpower gained per owned city victory point at `10_000` bps (`100%`) mobilization. |
| `BASE_PASSIVE_TECH_PROGRESS_BPS` | `u16` | `500` | Baseline passive R&D progress per turn (`5%` of next tier IC cost at `10_000` bps affinity). |
| `TECH_VARIANCE_MAX_BPS` | `i32` | `1_000` | Symmetric seeded R&D breakthrough threshold variance bound (`±10%`). |
| `MAX_PRODUCTION_QUEUE_LEN` | `usize` | `64` | Maximum concurrent queued production orders per `MajorPower`. |
| `MAX_PRODUCTION_IC_PER_ITEM_PER_TURN` | `i64` | `50` | Maximum IC applied to a single queued production item per power turn. |
| `REINFORCE_STEP_BPS` | `u16` | `2_500` | Maximum strength/HP basis points (`25%`) restored per `Reinforce*` / `RepairPortShip` action. |
| `REFIT_IC_COST` | `i64` | `20` | Fixed Military IC cost per `RefitEntity` hardware upgrade alongside `refit_material_costs`. |
| `MIN_SUPPLY_LEVEL_FOR_REFIT` | `u16` | `50` | Minimum `hex.supply_level` required on the entity's hex for paid reinforcement, port repair, or refit. |
| `CONVOY_WEATHER_CLEAR_BPS` | `u16` | `10_000` | Convoy throughput weather factor for `WeatherState::Clear` (`100%`). |
| `CONVOY_WEATHER_MUD_RAIN_BPS` | `u16` | `9_000` | Convoy throughput weather factor for `WeatherState::MudRain` (`90%`). |
| `CONVOY_WEATHER_SNOW_BLIZZARD_BPS` | `u16` | `7_500` | Convoy throughput weather factor for `WeatherState::SnowBlizzard` (`75%`). |
| `CONVOY_WEATHER_STORM_BPS` | `u16` | `5_000` | Convoy throughput weather factor for `WeatherState::RoughSeasStorm` (`50%`). |

#### 2.2.3 Public API Signatures & Telemetry Structs

* **Validator (`fog_of_war::DomainActionValidator`):**
  * `pub struct EconomyActionValidator;` (`Debug, Clone, Copy, Default`) implementing `DomainActionValidator` strictly over `(&ValidationView<'_>, &StaticScenario, &TurnAction) -> Result<(), ValidationError>`.
* **Action Executor:**
  * `pub fn execute_economy_action(world: &mut WorldState, action: &EconomyAction) -> Result<EconomyActionOutcome, EconomyError>`
  * Validates all preconditions against `world` (mirroring `EconomyActionValidator` exactly and verifying active non-capitulated `active_power` and `victor.is_none()`) before calling any `WorldState` mutator; never increments `world.turn_meta().action_seq` (owned by `FowSession::execute_action` / `turn_engine`).
* **Composable Turn-Phase Functions (Invoked by `turn_engine`):**
  * `pub fn resolve_convoy_routes(world: &mut WorldState) -> Result<ConvoyPhaseReport, EconomyError>` — processes all declared convoy routes in ascending `ConvoyRouteId` order (`PHASE_CONVOY_TRANSFERS`).
  * `pub fn start_power_economy_turn(world: &mut WorldState, power: &MajorPowerId) -> Result<PowerEconomyTickReport, EconomyError>` — executes developed deposit extraction, manpower replenishment (`PHASE_EXTRACTION_AND_MANPOWER`), pure national-aggregate Military Factory scaling (`PHASE_INDUSTRIAL_PRODUCTION`), and Hardware Tech R&D evaluation (`PHASE_RESEARCH_TICK`) in canonical order for a non-capitulated `power`.
  * `pub fn advance_power_production_queue(world: &mut WorldState, power: &MajorPowerId) -> Result<ProductionQueueTickReport, EconomyError>` — allocates remaining `available_ic` to `power`'s `production_queue` in FIFO order (`PHASE_PRODUCTION_QUEUE_TICK`), deploys newly completed units/ships/air wings via `sim_core` `CINV-6` mutators, defers blocked deployments cleanly, and prunes items owned by capitulated minor nations.
* **Pure Cost / Projection Helpers (Shared by Validator, Executor & Downstream AI):**
  * `pub fn compute_reinforce_cost(ic_cost: i64, manpower_cost: i64, refit_material_costs: &MaterialMap, current_bps: u16) -> Result<ReinforceCostQuote, EconomyError>` — returns `added_bps`, `ic_cost`, `manpower_cost`, and `material_costs`.
  * `pub fn compute_infra_repair_points(ic_spend: i64, infra_repair_ic_cost: i64) -> Result<u16, EconomyError>` — returns clamped damage reduction points (`0` when `ic_spend <= 0` or below 1 repair point).
* **Structured Non-Hashed Telemetry Return Types (`Debug, Clone, PartialEq, Eq`):**
  * `EconomyActionOutcome`: records applied action summary (`ic_spent: i64`, `manpower_spent: i64`, `materials_spent: MaterialMap`, `infra_repaired: u16`, `restored_bps: u16`, `new_refit_tier: Option<u8>`).
  * `ConvoyRouteOutcome` & `ConvoyPhaseReport`: per-route `route_id`, `active: bool`, `capacity_bps: u16`, `interdiction_bps: u16`, `shipped_materials: MaterialMap`, `delivered_materials: MaterialMap`, `lost_materials: MaterialMap`, `shipped_fuel: i64`, `delivered_fuel: i64`, `lost_fuel: i64` in ascending `ConvoyRouteId` order.
  * `TechBreakthrough`: `track_id: TechTrackId`, `previous_tier: u8`, `new_tier: u8`, `remaining_progress_ic: i64`.
  * `PowerEconomyTickReport`: `power_id`, `extracted_materials: MaterialMap`, `extracted_fuel: i64`, `manpower_gained: i64`, `nominal_ic: i64`, `produced_ic: i64`, `consumed_materials: MaterialMap`, `ic_headroom_bps: u16`, `breakthroughs: Vec<TechBreakthrough>`.
  * `DeployedEntityRef` (`GroundUnit(UnitId) | PortShip(ShipId) | AirWing(AirWingId)`) & `ProductionQueueTickReport`: `power_id`, `ic_spent: i64`, `deployed: Vec<DeployedEntityRef>`, `deferred_count: usize`, `pruned_capitulated_count: usize`.
* **Closed Non-Reflecting Error Taxonomy (`EconomyError` / `EconomyErrorCode`):**
  * `EconomyErrorCode`: `MatchEnded`, `InactivePower`, `PreconditionFailed`, `IntegerOverflow`, `SimCoreError`, `Fow(FowErrorCode)`.
  * `EconomyError { pub code: EconomyErrorCode, pub message: &'static str }` implementing `thiserror::Error` and lossless `From<EconomyError> for FowError` (mapping `MatchEnded` -> `FowErrorCode::MatchEnded`, `IntegerOverflow` -> `FowErrorCode::IntegerOverflow`, `Fow(code)` -> `code`, and other variants -> `FowErrorCode::SimCoreError`, zero untrusted input reflection).

### 2.3 Normative Domain Rules & Fixed-Point Formulas

All intermediate multiplication/division uses checked `i128` / `u128` arithmetic converted back via `try_from` (returning `EconomyErrorCode::IntegerOverflow` on overflow, never wrapping or panicking). Absent `MaterialId` keys across stockpiles, deposit yields, factory recipes, convoy payloads, and unit/refit costs deterministically default to `0` (`RSK-051`), and zero-valued map entries are stripped canonically via `sim_core::checked_add_materials` / `checked_sub_materials` / `normalize_material_map`.

#### 2.3.1 Infrastructure Efficiency, Deposit Extraction & Manpower Replenishment

* **Hex Infrastructure Efficiency (`hex_efficiency_bps`):** For any land hex, `clamped_damage = hex.infra_damage.min(MAX_INFRA_DAMAGE)` and `hex_efficiency_bps = (MAX_INFRA_DAMAGE - clamped_damage) * 100` (`0..=10_000` bps).
* **Nation Control Scope for National Economy:** A land hex contributes to `power`'s deposits, factories, and manpower iff its current dynamic `owner` is either `NationId::Major { id: power }` or an active (`spawned && !capitulated`) `MinorNation` whose `controlling_major_power == Some(power)`.
* **Developed Deposit Extraction:** Iterating `scenario.deposit_hexes()` in ascending `HexId` order, for each hex controlled by `power` with `hex.mine_developed == true`:
  * For each `(material_id, &base_yield)` in `deposit.yield_per_turn`: `extracted = (i128::from(base_yield) * i128::from(hex_efficiency_bps)) / 10_000`.
  * `extracted_fuel = (i128::from(deposit.fuel_yield) * i128::from(hex_efficiency_bps)) / 10_000`.
  * Accumulate non-zero extracted materials and fuel into `power`'s stockpile before factory scaling so newly mined resources are usable on the same turn.
* **Manpower Replenishment:** Iterating all land hexes in ascending `HexId` order, sum `static_hex.victory_points` separately for `power` and for each active non-capitulated aligned minor controlled by `power`. For each contributing nation `n` (major or aligned minor) with `nation_vp_sum` and `nation_mobilization_bps`:
  * `nation_manpower = (i128::from(nation_vp_sum) * i128::from(MANPOWER_PER_VP_FULL_MOBILIZATION) * i128::from(nation_mobilization_bps)) / 10_000`.
  * Add summed `manpower_gained` into `power.manpower` using checked `i64` addition.

#### 2.3.2 Pure National-Aggregate Factory Scaling (`RSK-017`, `RSK-058`, `RSK-137`)

Factory scaling is locked strictly to **pure national-aggregate scaling for fungible Military IC** (zero per-factory `i128` Leontief allocation or deficit-capping loops):
1. **Effective National Military Factory Capacity:** Sum `i128::from(hex.military_factories) * i128::from(hex_efficiency_bps)` across all land hexes controlled by `power` (yielding `total_effective_factory_bps`, where 1 undamaged military factory equals `10_000`).
2. **Nominal Full-Capacity Military IC:**
   * Resolve `tech_ic_bonus_bps = scenario.effective_ic_efficiency_bps(unlocked_tiers_for_power)?`.
   * `tech_multiplier_bps = (10_000_i128 + i128::from(tech_ic_bonus_bps)).max(0)`.
   * `nominal_ic = (total_effective_factory_bps * i128::from(factory_rules.ic_per_military_factory) * tech_multiplier_bps) / (10_000_i128 * 10_000_i128)`.
3. **National-Aggregate Raw-Material Scaling & Headroom Telemetry:**
   * If `total_effective_factory_bps == 0 || nominal_ic == 0`: set `produced_ic = 0`, `last_ic_headroom_bps = 0`, and consume zero raw materials.
   * Otherwise, for each `(material_id, &recipe_per_factory)` in `factory_rules.input_recipe` where `recipe_per_factory > 0`:
     * Compute ceiling full-capacity national demand `full_demand = (total_effective_factory_bps * i128::from(recipe_per_factory) + 9_999) / 10_000` (exact product for undamaged factories; prevents free IC under fractional damage).
     * Read `available = i128::from(material_amount(&stockpile.materials, material_id))`.
     * Compute `ratio_bps = if available >= full_demand { 10_000 } else { (available * 10_000) / full_demand }` (`0..=10_000`).
   * `scale_bps = min(ratio_bps)` across all positive recipe entries (defaulting to `10_000` when `input_recipe` has no positive entries).
   * `produced_ic = (nominal_ic * scale_bps) / 10_000`.
   * For each positive recipe entry, consume `consumed = ((full_demand * scale_bps) / 10_000).min(available)` via `checked_sub_materials` (strictly `0 <= consumed <= available`, remainder-conserving, zero negative stockpiles).
   * Set `stockpile.available_ic = produced_ic` (per-turn industrial capacity flow; prior unspent IC resets cleanly on the next turn's start) and `stockpile.last_ic_headroom_bps = scale_bps as u16`.

#### 2.3.3 Sea Convoy Route Transfers (`RSK-121`)

`resolve_convoy_routes(world)` evaluates all routes in `scenario.convoy_routes()` in ascending `ConvoyRouteId` order (failing closed if `world.turn_meta().victor.is_some()`):
1. **Route Eligibility:** A route is active iff:
   * Neither `route.sender` nor `route.receiver` has capitulated, and `world.can_share_friendly_access(&route.sender, &NationId::Major { id: route.receiver.clone() })? == true` (enforcing pair-wise `belligerent == true` for cross-power allied convoy transfers);
   * Both `route.origin_port` and `route.dest_port` have dynamic owners satisfying `can_share_friendly_access(&route.sender, origin_owner)` and `can_share_friendly_access(&route.receiver, dest_owner)` respectively.
   * Inactive routes emit zero transfers (`active: false`) without mutating stockpiles.
2. **Port Damage & Sea-Zone Weather Factor:**
   * `port_factor_bps = min(hex_efficiency_bps(origin_port), hex_efficiency_bps(dest_port))`.
   * Determine the worst (minimum multiplier) `WeatherState` across `origin_port`'s weather zone, `dest_port`'s weather zone, and every sea hex whose `sea_zone` appears in `route.sea_zone_path` (pre-indexing `SeaZoneSlot -> min_weather_bps` in one linear pass over `static_hexes()` per call).
   * `capacity_bps = (i128::from(port_factor_bps) * i128::from(weather_factor_bps)) / 10_000`.
3. **Stockpile-Bounded Shipment & Interdiction Loss:**
   * Read `interdiction_bps = world.economy().convoy_interdiction_bps.get(route_id).copied().unwrap_or(0).min(10_000)`.
   * For each `(material_id, &route_amount)` in `route.materials` (`route_amount > 0`):
     * `planned_ship = (i128::from(route_amount) * capacity_bps) / 10_000`.
     * `actual_shipped = planned_ship.min(i128::from(sender_available))` (never negative).
     * `delivered = (actual_shipped * i128::from(10_000 - interdiction_bps)) / 10_000`.
     * `lost = actual_shipped - delivered`.
   * Apply the identical formula to `route.fuel`.
   * Deduct `actual_shipped` from `route.sender` and add `delivered` to `route.receiver` via `set_power_economy` (preserving `available_ic`, `manpower`, and `last_ic_headroom_bps`).

#### 2.3.4 Monotonic Hardware Tech R&D (`RSK-058`, `RSK-069`)

Inside `start_power_economy_turn(world, power)`, after factory production, iterate `scenario.tech().tracks` in ascending `TechTrackId` order:
1. Read `current_tier = world.unlocked_tech_tier(power, track_id)?`. If `current_tier >= track.max_tier`, skip.
2. Read `next_tier_cost = track.tier_costs_ic[usize::from(current_tier)]` (`> 0`), `affinity_bps = scenario.tech().national_affinities[power][track_id]` (default `0`), and `existing_progress = world.economy().tech_progress_ic[power][track_id]` (default `0`).
3. Compute passive affinity increment:
   * If `affinity_bps == 0`: `passive_ic = 0`.
   * If `affinity_bps > 0`: `passive_ic = ((i128::from(next_tier_cost) * i128::from(BASE_PASSIVE_TECH_PROGRESS_BPS) * i128::from(affinity_bps)) / (10_000_i128 * 10_000_i128)).max(1)`.
4. `updated_progress = existing_progress.checked_add(passive_ic)?`.
5. **Zero-Progress Invariant:** If `updated_progress == 0` (i.e., zero affinity and zero IC investment), draw zero PRNG values and leave the track untouched.
6. **Keyed-PRNG Variance & Monotonic Breakthrough:** When `updated_progress > 0`:
   * Construct `SimRngKey { match_seed: world.turn_meta().match_seed, turn: world.turn_meta().turn, phase_id: PHASE_RESEARCH_TICK, domain_id: SimDomainId::Economy, entity_key: EntityRngKey::TechResearch { major_power: power.clone(), tech_track: track_id.clone() }, action_seq: world.turn_meta().action_seq }`.
   * Draw `roll_bps = rng_key.draw_bps(&mut draw_idx)?` (`0..10_000`) and map linearly to `variance_bps = ((i64::from(roll_bps) * 2_001) / 10_000) - 1_000` (`-1_000..=+1_000`, `±10%`).
   * Compute `effective_threshold = ((i128::from(next_tier_cost) * (10_000_i128 + i128::from(variance_bps))) / 10_000_i128).max(1)`.
   * If `updated_progress >= effective_threshold`: advance tier by `+1` via `world.advance_unlocked_tech_tier(power, track_id, current_tier + 1)?`, set remaining progress to `if current_tier + 1 < track.max_tier { updated_progress.saturating_sub(next_tier_cost) } else { 0 }` via `world.set_tech_progress_ic`, and record a `TechBreakthrough`.
   * Otherwise persist `updated_progress` via `world.set_tech_progress_ic`.

#### 2.3.5 `EconomyActionValidator` & `execute_economy_action` Rules (All 10 Actions)

`EconomyActionValidator::validate` rejects non-`TurnAction::Economy` actions with `ValidationErrorCode::DomainNotSupported`, and relies on `fog_of_war`'s guard precedence (`MatchEnded` -> `NotActivePower` -> `WrongTurnPhase` -> domain). Direct calls to `execute_economy_action` re-check `victor.is_none()` (`EconomyErrorCode::MatchEnded`) and active non-capitulated `active_power` (`EconomyErrorCode::InactivePower`), then enforce exact parity with every rule below before committing any mutation:

| `EconomyAction` Variant | Validation Preconditions (`ValidationView` + `StaticScenario`) | Atomic State Mutation (`execute_economy_action`) |
| :--- | :--- | :--- |
| `ConvertCivilianFactory { hex, count }` | `count >= 1`; in-bounds land hex controlled by `active_power` (or its active aligned minor); `active_power.mobilization_bps >= factory_rules.min_mobilization_bps_for_conversion`; `hex.civilian_factories >= count`; `hex.military_factories.checked_add(count)` fits `u16`; `available_ic >= count * conversion_ic_cost`. | Deduct `count * conversion_ic_cost` from `available_ic`; update hex to `(civilian - count, military + count)` via `set_hex_factories`. |
| `BuildMilitaryFactory { hex, count }` | `count >= 1`; in-bounds land hex controlled by `active_power` (or its active aligned minor); `hex.military_factories.checked_add(count)` fits `u16`; `available_ic >= count * new_military_factory_ic_cost`. | Deduct `count * new_military_factory_ic_cost` from `available_ic`; update hex to `(civilian, military + count)` via `set_hex_factories`. |
| `DevelopMine { hex }` | In-bounds land hex declared in `scenario.deposit_hexes()`; controlled by `active_power` (or its active aligned minor); `!hex.mine_developed`; `available_ic >= mine_build_ic_cost`. | Deduct `mine_build_ic_cost` from `available_ic`; set `mine_developed = true` via `set_hex_mine_developed`. |
| `RepairInfra { hex, ic_spend }` | `ic_spend > 0`; in-bounds land hex owned by a nation satisfying `can_share_friendly_access(view, active_power, owner)`; `hex.infra_damage > 0`; `repair_points = (ic_spend * INFRA_REPAIR_STEP_POINTS) / infra_repair_ic_cost >= 1`; `available_ic >= ic_spend`. | Deduct `ic_spend` from `available_ic`; set `hex.infra_damage = hex.infra_damage.saturating_sub(repair_points)` via `set_hex_infra_damage`. |
| `InvestResearch { tech_track_id, ic_spend }` | `ic_spend > 0`; `tech_track_id` declared in `scenario.tech().tracks`; `unlocked_tech_tier < track.max_tier`; `tech_progress_ic.checked_add(ic_spend)` fits `i64`; `available_ic >= ic_spend`. | Deduct `ic_spend` from `available_ic`; add `ic_spend` to `tech_progress_ic` via `set_tech_progress_ic`. |
| `QueueProduction { unit_type_id, target_hex, command_node_id, owner_nation }` | `owner_nation` active, non-capitulated, controlled by `active_power`; `command_node_id` is an operational node (`TheaterBranchCommand` or `FieldHq`, never `NationalHighCommand`) owned by `active_power`; `unit_type_id` exists in `unit_types.{ground,naval,air}`; `target_hex` in-bounds land hex owned by a nation satisfying `can_share_friendly_access(view, active_power, hex_owner)` plus domain facility (`port_level > 0` for naval, `airfield_level > 0` for air); `production_queue_len < MAX_PRODUCTION_QUEUE_LEN`; `manpower >= def.manpower_cost` and `materials >= def.material_costs`. | Deduct `def.manpower_cost` and `def.material_costs` upfront via `set_power_economy`; append `ProductionQueueItem { unit_type_id, target_hex, command_node_id, owner_nation, remaining_ic: def.ic_cost, total_ic: def.ic_cost }` via `set_production_queue`. |
| `ReinforceGroundUnit { unit_id }` | Friendly active ground unit controlled by `active_power`; `LandHex` (not `Embarked`); `!has_acted`; `strength_bps < BPS_SCALE`; unit hex `supply_level >= MIN_SUPPLY_LEVEL_FOR_REFIT`; `available_ic`, `manpower`, and `materials` cover `compute_reinforce_cost(def.ic_cost, def.manpower_cost, &def.refit_material_costs, strength_bps)`. | Deduct proportional ceiling costs; dilute `veterancy` via `VeterancyXp::dilute_with_replacements(strength_bps, added_bps, VeterancyXp::ZERO)` (`RSK-024`); set `strength_bps + added_bps`, diluted XP, and `mark_acted = Some(true)` via `set_ground_unit_strength_and_xp`. |
| `RepairPortShip { ship_id }` | Friendly active port ship controlled by `active_power`; `hp_bps < BPS_SCALE`; `port_hex` `supply_level >= MIN_SUPPLY_LEVEL_FOR_REFIT`; stockpiles cover `compute_reinforce_cost(def.ic_cost, def.manpower_cost, &def.refit_material_costs, hp_bps)`. | Deduct proportional ceiling costs; dilute `veterancy` via `dilute_with_replacements(hp_bps, added_bps, VeterancyXp::ZERO)`; set `hp_bps + added_bps` and diluted XP via `set_port_ship_hp_and_xp`. |
| `ReinforceAirWing { air_wing_id }` | Friendly active air wing controlled by `active_power`; `!has_acted`; `strength_bps < BPS_SCALE`; `airfield_hex` `supply_level >= MIN_SUPPLY_LEVEL_FOR_REFIT`; stockpiles cover `compute_reinforce_cost(def.ic_cost, def.manpower_cost, &def.refit_material_costs, strength_bps)`. | Deduct proportional ceiling costs; dilute `veterancy` via `dilute_with_replacements(strength_bps, added_bps, VeterancyXp::ZERO)`; set `strength_bps + added_bps`, diluted XP, and `mark_acted = Some(true)` via `set_air_wing_strength_and_xp`. |
| `RefitEntity { target }` | Friendly active entity (`GroundUnit`, `PortShip`, or `AirWing`) controlled by `active_power`; ground unit must be `LandHex` (not `Embarked`) and `!has_acted`; air wing must have `!has_acted`; entity hex `supply_level >= MIN_SUPPLY_LEVEL_FOR_REFIT`; template declares `tech_track = Some(track)`; `unlocked_tech_tier(active_power, track) > entity.refit_tier`; `available_ic >= REFIT_IC_COST` and `materials >= def.refit_material_costs`. | Deduct `REFIT_IC_COST` and `def.refit_material_costs`; update `refit_tier = unlocked_tier` (preserving strength/HP and `veterancy`) and set `mark_acted = Some(true)` on ground units / air wings via `sim_core` mutators. |

* **Proportional Ceiling Cost Rule (`compute_reinforce_cost`):** Given `current_bps < BPS_SCALE`, `added_bps = (BPS_SCALE - current_bps).min(REINFORCE_STEP_BPS)`. For any non-negative base cost `c`: `scaled(c) = if c == 0 { 0 } else { ((i128::from(c) * i128::from(added_bps)) + 9_999) / 10_000 }` (ceiling division guarantees positive base costs never round down to `0` free reinforcement).
* **Validation Error Mapping Precedence:** Out-of-bounds hex -> `OutOfBounds`; unknown unit/ship/wing/track/deposit/type -> `UnknownVisibleEntity` or `InvalidTarget`; non-owned entity/hex -> `NotOwnedByActivePower`; non-land/missing port or airfield -> `InvalidTerrain`; invalid command node -> `InvalidCommandNode`; already acted -> `AlreadyActed`; insufficient IC/manpower/materials/civilian factories -> `InsufficientResources`; mobilization gate, zero/tiny spend, already developed/undamaged/max-tier/full-strength, embarked, insufficient hex supply, queue cap, or overflow -> `RuleViolation`.

#### 2.3.6 Production Queue Advancement & Deployment (`advance_power_production_queue`)

Executed at the end of a non-capitulated `power`'s turn (`PHASE_PRODUCTION_QUEUE_TICK`; fails closed on `victor.is_some()` or capitulated `power`, while `turn_engine` handles clearing capitulated power queues per `RSK-133`):
1. **Prune Capitulated Minor Orders:** Drop any queued item whose `owner_nation` is a capitulated aligned minor (incrementing `pruned_capitulated_count`).
2. **FIFO IC Funding:** Walking remaining items in FIFO order while `available_ic > 0`:
   * For each item with `item.remaining_ic > 0`, apply `applied_ic = item.remaining_ic.min(available_ic).min(MAX_PRODUCTION_IC_PER_ITEM_PER_TURN)`, decrement `item.remaining_ic -= applied_ic`, and decrement `available_ic -= applied_ic`.
3. **Deployment & Safe Deferral:** For each item with `item.remaining_ic == 0` (in FIFO order):
   * Resolve deployment hex: prefer `item.target_hex` if currently owned by a nation satisfying `can_share_friendly_access(world, power, owner)`, matching domain facility (`port_level > 0` for naval, `airfield_level > 0` for air), and unoccupied (`world.ground_unit_at(hex).is_none()` for ground). If `item.target_hex` is no longer friendly-accessible (enemy-captured), try `owner_nation`'s `capital_hex` under the same friendly-access, domain-facility, and occupancy checks.
   * If a legal deployment hex is found: resolve `deployed_tier` from `world.unlocked_tech_tier(power, track)` (`0` if `tech_track.is_none()`), allocate the deterministic entity ID via `world.allocate_unit_id()` / `allocate_ship_id()` / `allocate_air_wing_id()`, and spawn at full strength (`BPS_SCALE`), `VeterancyXp::ZERO`, `refit_tier: deployed_tier`, and full movement points / `has_acted: false` via `spawn_ground_unit` / `add_port_ship` / `add_air_wing`, removing the item from the queue.
   * If no legal deployment hex is currently open (e.g., ground hex temporarily occupied or capital lacks port/airfield): retain the item in the queue at `remaining_ic = 0` (`deferred_count += 1`) without blocking later queue items or losing the unit.
4. Persist updated `available_ic` via `set_power_economy` and updated queue via `set_production_queue`. All newly deployed entities and any sensor-affecting `unlocked_tech_tier` updates refresh persistent visibility cleanly from `WorldState` inside `fog_of_war` (`RSK-071`).

### 2.4 System Invariants

| ID | Core Link | Normative Invariant |
| :--- | :--- | :--- |
| **INV-1** | `CINV-1` | All resource extraction, manpower replenishment, factory scaling, convoy transfers, R&D ticks, action costs, and queue deployments execute deterministically using checked integer / `i128` arithmetic, canonical `BTreeMap`/`HexId`/`ConvoyRouteId`/`TechTrackId` ordering, and `SimRngKey(SimDomainId::Economy, PHASE_RESEARCH_TICK, EntityRngKey::TechResearch { major_power, tech_track })`, producing bit-identical canonical `WorldStateHash` values across native `x86_64` and `wasm32-unknown-unknown`. |
| **INV-2** | `CINV-4` | `EconomyActionValidator` inspects strictly `ValidationView` and `StaticScenario` (zero hidden enemy ground truth, preserving `CINV-2` and `RSK-121` pair-wise `belligerent == true` friendly-access gating), and every illegal `EconomyAction` or precondition failure returns a non-reflecting `ValidationError` / `EconomyError` with strictly zero `WorldState` mutation. |
| **INV-3** | `CINV-6` | Every unit, port ship, and air wing deployed from `production_queue`, reinforced/repaired, or refitted mutates solely via `sim_core` `CINV-6` mutators and upholds `WorldState::verify_cinv6() == Ok(())` (acyclic operational command-node attachment, single ground unit per hex, global ship conservation, and active non-capitulated ownership). |
| **INV-4** | Scope | Pure national-aggregate factory scaling over `BTreeMap<MaterialId, i64>` (`absent = 0`, zero entries stripped) conserves remainders, records `last_ic_headroom_bps` (`0..=10_000`), and never produces negative material, fuel, manpower, or IC stockpiles across extraction, convoys, factories, actions, or production queues. |
| **INV-5** | Scope | `hex.infra_damage` repair is owned exclusively by `economy_and_production` (bounded by `MAX_INFRA_DAMAGE`), `unlocked_tech_tier` advances strictly monotonically (`<= track.max_tier`), and nations with zero affinity and zero IC investment never progress a tech track. |
| **INV-6** | Scope | Reinforcements and port repairs proportionally dilute `VeterancyXp` via `VeterancyXp::dilute_with_replacements(..., VeterancyXp::ZERO)`, in-supply refits and reinforcements require `hex.supply_level >= MIN_SUPPLY_LEVEL_FOR_REFIT`, and unit deployments plus sensor-affecting `unlocked_tech_tier` upgrades refresh persistent visibility cleanly through `fog_of_war`. |

### 2.5 External Versions & Dependencies

| Dependency / Platform | Pinned Version | Role | Source / Anchor |
| :--- | :--- | :--- | :--- |
| Rust Toolchain | `1.93.0` (`edition = "2024"`, target `wasm32-unknown-unknown`) | Native `x86_64` & `wasm32` compilation and unit tests | `rust-toolchain.toml` |
| `sim_core` | `path = "../sim_core"` | Authoritative `WorldState`, `EconomyAction`, `CINV-6` mutators, math, PRNG | `crates/sim_core/Cargo.toml` |
| `fog_of_war` | `path = "../fog_of_war"` | `ValidationView`, `DomainActionValidator`, `ValidationError`, `FowError`, `FowSession` | `crates/fog_of_war/Cargo.toml` |
| `thiserror` | `2.0.21` (workspace) | Non-reflecting `EconomyError` derivation | Root `Cargo.toml` |
| `wasm-bindgen-test` | `0.3.80` (workspace, `wasm32` dev-dep only) | `wasm32-unknown-unknown` hash-parity verification on Node 22 LTS | Root `Cargo.toml` |

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* Pure-Rust `crates/economy_and_production` workspace crate registered in root `Cargo.toml` (`members` and `default-members`).
* Native unit tests, `FowSession` / `CompositeActionValidator` integration tests, and `wasm32-unknown-unknown` canonical hash-parity tests.

### 3.2 Explicit Non-Goals

* **No edits to Cuts 1–7 crates or TypeScript packages** (`scenario_schema`, `sim_core`, `fog_of_war`, `ground_and_supply`, `tactical_executor`, `xtask`, `packages/**`).
* **No macro turn-loop scheduling or cross-cut `DomainEvent` routing:** Owned by `turn_engine` (Cut 11), which invokes Cut 8's composable phase functions at named phases and handles `NationCapitulated` power-level queue clearing.
* **No convoy raider/escort interdiction calculation:** Owned by `naval_and_air_ops` (Cut 10), which writes `convoy_interdiction_bps` consumed read-only by Cut 8.
* **No per-factory `i128` Leontief deficit capping or currency/treasury stockpiling:** Excluded per v1 ruleset simplicity.

### 3.3 Deferred Options

| Option | Decision | Rationale / Revisit Path |
| :--- | :--- | :--- |
| Per-factory `i128` Leontief / Largest-Remainder deficit capping | Rejected (`Supersedes RSK-099`) | Locked to pure national-aggregate scaling for fungible Military IC (`RSK-137`), eliminating per-factory rounding complexity while preserving `BTreeMap<MaterialId, i64>` headroom and guaranteeing zero negative stockpiles. |
| Explicit `AllocateProductionIc` `EconomyAction` variant | Deferred / Avoided | Reuses existing `sim_core::EconomyAction` wire contract unchanged; unspent `available_ic` funds `production_queue` automatically in FIFO order up to `MAX_PRODUCTION_IC_PER_ITEM_PER_TURN` per item per turn. |
| Cross-power factory/mine construction on allied territory | Deferred / Avoided | `ConvertCivilianFactory`, `BuildMilitaryFactory`, and `DevelopMine` require hexes controlled by `active_power` (or its active aligned minors) so industrial ownership remains unambiguous; `RepairInfra` and `QueueProduction` allow friendly-accessible allied hexes under `can_share_friendly_access`. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `crates/economy_and_production/Cargo.toml` | linter |
| [ ] | Workspace `Cargo.toml` registration (`members` and `default-members`) | linter |
| [ ] | Ruleset Constants, Reserved `SimPhaseId`s, Error Taxonomy & Pure Cost Helpers (`economy_and_production`) | unit, linter |
| [ ] | Resource Extraction, Manpower Replenishment & Pure National-Aggregate Factory Scaling (`start_power_economy_turn`) | unit |
| [ ] | Sea Convoy Route Resolution (`resolve_convoy_routes`) | unit |
| [ ] | Monotonic Hardware Tech R&D Engine (`start_power_economy_turn` R&D tick) | unit |
| [ ] | Read-Only `EconomyActionValidator` & Atomic Two-Phase `execute_economy_action` (All 10 `EconomyAction` Variants) | unit |
| [ ] | Unified FIFO Production Queue Advancement & `CINV-6` Deployment (`advance_power_production_queue`) | unit |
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
   * `cargo clippy -j 8 -p economy_and_production --all-targets -- -D warnings`
   * `cargo test -j 8 -p economy_and_production` verifying:
     * Developed deposit extraction (including `hex.infra_damage` scaling, undeveloped deposits skipped, absent `MaterialId` defaulting to `0`), city-VP × mobilization manpower replenishment (including aligned minors), and pure national-aggregate Military Factory scaling across full capacity, partial deficit, zero-stockpile starvation, empty `input_recipe`, `ic_efficiency_bps` tech bonuses, and `last_ic_headroom_bps` telemetry with zero negative stockpiles (`G-2`, `INV-4`).
     * Sea convoy route transfers across active vs. enemy-captured ports, capitulated sender/receiver, pre-war neutral `belligerent == false` gating (`RSK-121`), `WeatherState` multipliers (`Clear`/`MudRain`/`SnowBlizzard`/`RoughSeasStorm`), port `infra_damage`, `convoy_interdiction_bps` losses, and multi-route sender stockpile capping in canonical `ConvoyRouteId` order (`G-3`, `INV-1`, `INV-4`).
     * Monotonic Hardware Tech R&D verifying zero progress on zero affinity + zero IC investment, affinity-driven passive progress, `InvestResearch` IC acceleration, seeded ±10% keyed-PRNG variance keyed by `(major_power_id, tech_track_id)`, monotonic tier caps (`max_tier`), and overflow progress carryover (`G-4`, `INV-1`, `INV-5`).
     * Full `EconomyActionValidator` (mounted in `CompositeActionValidator::with_economy` under both `FowSession::validate_stage2_action` and `validate_live_action`) and `execute_economy_action` parity across all 10 `EconomyAction` variants — verifying atomic zero-mutation rejection (unchanged `WorldStateHash`) on every illegal precondition, `hex.infra_damage` repair bounds, proportional `VeterancyXp` dilution, `MIN_SUPPLY_LEVEL_FOR_REFIT` supply gating, and `FowSession` persistent visibility refresh on unit deployments and sensor-bonus tech unlocks (`G-5`, `INV-2`, `INV-3`, `INV-5`, `INV-6`).
     * FIFO production queue advancement (`MAX_PRODUCTION_IC_PER_ITEM_PER_TURN` capping), ground/port-ship/air-wing deployment at current `unlocked_tech_tier` with monotonic `dyn_*` IDs and post-op `verify_cinv6()`, safe deferral on occupied/inaccessible target hexes (including capital fallback), and pruning of capitulated minor-nation orders (`G-6`, `INV-3`, `INV-6`).
2. **WebAssembly Determinism & Cross-Cut Drift Checks:**
   * `cargo test -j 8 --target wasm32-unknown-unknown -p economy_and_production` asserting bit-identical canonical `WorldStateHash` vectors across native and `wasm32` (`G-1`, `INV-1`).
   * `cargo test -j 8` across workspace `default-members` and `cargo run -j 8 -p xtask -- check` verifying zero upstream drift across Cuts 1–7.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
