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

`crates/economy_and_production` is **Cut 8** of the Open-Hex simulation architecture, depending strictly on `sim_core` (Cut 2) and `fog_of_war` (Cut 3). It implements the pure-Rust deterministic industrial economy, Industrial Capacity (IC) factory scaling, developed deposit extraction, infrastructure damage repair, Hardware Tech Research and Development (R&D), unified production queues and deployment, maintenance/refit actions, and sea convoy route transfers. `CINV-*` and `RSK-*` identifiers throughout this document reference `docs/openspec/architecture_brief.md` Sections 1 and 4.

### 1.2 Problem Statement

Cuts 1–5 established scenario loading, authoritative `WorldState` storage and mutators, allowlist Fog-of-War projection and action validation (`fog_of_war`), and land warfare, but Open-Hex currently lacks:
1. A deterministic industrial turn processor converting deposits, controlled land-hex victory points (VP), mobilization, convoys, and military factories into per-turn stockpiles and fungible IC without negative balances or cross-platform drift.
2. A monotonic Hardware Tech R&D engine combining national research affinities, optional IC acceleration, and keyed-PRNG (pseudorandom number generator) variance without advancing tracks holding zero cumulative investment.
3. A `ValidationView`-safe action validator and atomic two-phase executor covering all 10 `sim_core::EconomyAction` variants alongside unified first-in, first-out (FIFO) production queues, entity deployment, proportional veterancy dilution, and paid in-supply refits.

### 1.3 Measurable Goals

| Goal ID | Measurable Target |
| :--- | :--- |
| **G-1** | Deliver `crates/economy_and_production` as a pure-Rust workspace member (`sim_core`, `fog_of_war`, and `thiserror` runtime dependencies only; zero WASM/JS bindings or C `-sys` crates; native `x86_64` and `wasm32-unknown-unknown` clean builds under non-test panic-free clippy denies (§2.2.1)) exporting `ruleset_version` (`"1.0"`) constants, reserved `SimPhaseId` values, and closed non-reflecting `EconomyError` / `EconomyErrorCode` (§2.2.1–§2.2.3). |
| **G-2** | Deliver deterministic per-power start-of-turn deposit extraction, controlled land-hex VP × mobilization manpower replenishment, and pure national-aggregate factory scaling for fungible IC emitting `last_ic_headroom_bps` (`0..=10_000` basis points [bps]; raw-material coverage ratio: `10_000` = 100% coverage or no positive recipe inputs; `0` = zero effective factories, `nominal_ic == 0`, or zero coverage; may remain `> 0` if integer truncation yields `produced_ic == 0`) with zero negative stockpiles and `0..=sim_core::MAX_JS_SAFE_INT` bounds (§2.3.1–§2.3.2). |
| **G-3** | Deliver deterministic sea convoy route resolution (`resolve_convoy_routes`) in canonical `ConvoyRouteId` order gated by weather, port damage, `can_share_friendly_access`, and interdiction with zero negative sender stockpiles and host-only `ConvoyPhaseReport` output (§2.3.3). |
| **G-4** | Deliver monotonic Hardware Tech R&D (`unlocked_tech_tier`) combining affinity-driven passive progress, `InvestResearch` IC acceleration, strict zero progression when cumulative investment is zero (zero affinity and zero accumulated progress), and unbiased ±10% keyed-PRNG threshold variance (§2.3.4). |
| **G-5** | Deliver read-only `EconomyActionValidator` strictly over `ValidationView<'_>` and `StaticScenario` plus atomic two-phase `execute_economy_action` covering all 10 `EconomyAction` variants with friendly-access gating (`RSK-121`), bounded infra repair, proportional veterancy dilution, and in-supply refit enforcement (§2.3.5). |
| **G-6** | Deliver FIFO production queue advancement (`advance_power_production_queue`) and capitulated-order pruning (`prune_capitulated_production_orders`) deploying completed units/ships/air wings via `CINV-6` mutators and deterministic `dyn_*` (dynamically allocated entity) IDs with 4-tier hex fallback (Tier 3 minimized by ownership priority tier, then `hex_distance(target_coord, candidate_coord)`, then `candidate_hex_id`) and command-node fallback (§2.3.6). |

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
* Runtime dependencies strictly limited to `sim_core`, `fog_of_war`, and `thiserror.workspace = true` (zero `serde`/`schemars`/`ts-rs` wire codegen, zero WASM/JS crates, zero C `-sys` dependencies). Dev-dependencies include `scenario_schema = { path = "../scenario_schema" }` (for constructing `ScenarioBundle` test fixtures; zero edits to `scenario_schema`) plus exact-pinned `wasm-bindgen.workspace = true` (`"=0.2.130"`) and `wasm-bindgen-test.workspace = true` under `[target.'cfg(target_arch = "wasm32")'.dev-dependencies]`; `FowSession`, `CompositeActionValidator`, `validate_stage2_action`, and `validate_live_action` are imported directly from the runtime `fog_of_war` dependency (no `testkit` feature).
* Enforce `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]` at crate root.

#### 2.2.2 Reserved `SimPhaseId` & `ruleset_version` (`"1.0"`) Constants

| Constant | Type | Value | Meaning |
| :--- | :--- | :--- | :--- |
| `PHASE_CONVOY_TRANSFERS` | `SimPhaseId` | `SimPhaseId(200)` | Sea convoy route transfer phase in `economy_and_production`'s reserved `200..300` range. |
| `PHASE_POWER_ECONOMY_START` | `SimPhaseId` | `SimPhaseId(210)` | Start-of-power-turn extraction, manpower replenishment, and Military Factory scaling phase (`start_power_economy_turn`). |
| `PHASE_RESEARCH_TICK` | `SimPhaseId` | `SimPhaseId(230)` | Hardware Tech R&D passive progress and keyed-PRNG breakthrough evaluation phase. |
| `PHASE_PRODUCTION_QUEUE_TICK` | `SimPhaseId` | `SimPhaseId(240)` | End-of-power-turn FIFO production queue funding and unit/ship/air-wing deployment phase. |
| `MAX_INFRA_DAMAGE` | `u16` | `100` | Saturation ceiling for `hex.infra_damage` efficiency scaling (`0` = 100%, `100` = 0%; `RSK-048`, `RSK-069`). |
| `INFRA_REPAIR_STEP_POINTS` | `u16` | `10` | Infrastructure damage points repaired per `factory_rules.infra_repair_ic_cost` IC spent. |
| `MANPOWER_PER_VP_FULL_MOBILIZATION` | `i64` | `100` | Per-turn manpower gained per controlled land-hex `victory_points` point at `10_000` bps (`100%`) mobilization. |
| `BASE_PASSIVE_TECH_PROGRESS_BPS` | `u16` | `500` | Baseline passive R&D progress per turn (`5%` of next tier IC cost at `10_000` bps affinity). |
| `TECH_VARIANCE_MAX_BPS` | `i32` | `1_000` | Symmetric seeded R&D breakthrough threshold variance bound (`±10%`). |
| `MAX_PRODUCTION_QUEUE_LEN` | `usize` | `64` | Maximum concurrent queued production orders per `MajorPower`. |
| `MAX_PRODUCTION_IC_PER_ITEM_PER_TURN` | `i64` | `50` | Maximum IC applied to a single queued production item per power turn. |
| `REINFORCE_STEP_BPS` | `u16` | `2_500` | Maximum strength/HP basis points (`25%`) restored per `Reinforce*` / `RepairPortShip` action (compared against `sim_core::BPS_SCALE` = `10_000`). |
| `REFIT_IC_COST` | `i64` | `20` | Fixed Military IC cost per `RefitEntity` hardware upgrade alongside `refit_material_costs`. |
| `MIN_SUPPLY_LEVEL_FOR_REFIT` | `u16` | `50` | Minimum `hex.supply_level` on the `0..=100` scale (`50` = `50%` supply, matching `sim_core` and `ground_and_supply`) required for paid reinforcement, port repair, or refit. |
| `CONVOY_WEATHER_CLEAR_BPS` | `u16` | `10_000` | Convoy throughput weather factor for `WeatherState::Clear` (`100%`). |
| `CONVOY_WEATHER_MUD_RAIN_BPS` | `u16` | `9_000` | Convoy throughput weather factor for `WeatherState::MudRain` (`90%`). |
| `CONVOY_WEATHER_SNOW_BLIZZARD_BPS` | `u16` | `7_500` | Convoy throughput weather factor for `WeatherState::SnowBlizzard` (`75%`). |
| `CONVOY_WEATHER_STORM_BPS` | `u16` | `5_000` | Convoy throughput weather factor for `WeatherState::RoughSeasStorm` (`50%`). |

#### 2.2.3 Public API Signatures, Trust Boundaries & Telemetry Structs

* **Untrusted-Action Entrypoints:**
  * `pub struct EconomyActionValidator;` (`Debug, Clone, Copy, Default`) implementing `fog_of_war::DomainActionValidator` strictly over `(&ValidationView<'_>, &StaticScenario, &TurnAction) -> Result<(), ValidationError>` (`ValidationView<'_>` unifies `&'a FowView`—used for live/Stage 3 operational execution and Stage 2 strategic allocation overlays via `Stage2ValidationView::as_fow_view()`—and live `(&WorldState, &SideVisibility)` per `architecture_brief.md` Section 1; `RSK-119`).
  * `pub fn execute_economy_action(world: &mut WorldState, action: &EconomyAction) -> Result<EconomyActionOutcome, EconomyError>` — validates all preconditions against `world` (mirroring `EconomyActionValidator` per §2.3.5) before calling any `WorldState` mutator; never increments `world.turn_meta().action_seq` (owned strictly by `turn_engine` / the enclosing `SimulationEngine::apply_action` wrapper, not `FowSession::execute_action`).
* **Trusted-Host (`turn_engine`) Phase Entrypoints (Two-Phase Atomic, §2.3):**
  * `pub fn resolve_convoy_routes(world: &mut WorldState) -> Result<ConvoyPhaseReport, EconomyError>` (§2.3.3)
  * `pub fn start_power_economy_turn(world: &mut WorldState, power: &MajorPowerId) -> Result<PowerEconomyTickReport, EconomyError>` (§2.3.1, §2.3.2, §2.3.4)
  * `pub fn advance_power_production_queue(world: &mut WorldState, power: &MajorPowerId) -> Result<ProductionQueueTickReport, EconomyError>` (§2.3.6)
  * `pub fn prune_capitulated_production_orders(world: &mut WorldState, nation: &NationId) -> Result<usize, EconomyError>` — composable helper for `turn_engine` (`RSK-133`; precondition guards in the table below). Capitulated unaligned `MinorNation`s (`controlling_major_power == None`) return `Ok(0)` with zero mutations. Scan scope is strictly the enclosing `controlling_major_power`'s queue (or `nation`'s own queue for `NationId::Major`). If `0` items are removed (including an empty queue on a capitulated major power), skip `set_production_queue` and return `Ok(0)`; whenever `>= 1` item is removed, apply the shared queue-sanitization rule (§2.3.6 Step 3) before committing `set_production_queue`. Upfront `manpower_cost` and `material_costs` deducted by `QueueProduction` are forfeited; the returned `usize` is the deduplicated count of removed `ProductionQueueItem` entries. **Frame Condition:** Unrelated major powers' queues, surviving FIFO orders (except deterministic `command_node_id` reparenting of surviving items whose prior node was destroyed/invalid under §2.3.6 Step 3's shared queue-sanitization rule), and all `PowerEconomyState` stockpiles remain unmodified.

All four trusted-host phase entrypoints fail closed with `MatchEnded` when `victor.is_some()` and do **not** require `power` / `nation` to match `world.turn_meta().active_power`:

| Phase Entrypoint | Unknown / Unspawned `power` / `nation` | Non-Capitulated `power` / `nation` | Capitulated `power` / `nation` |
| :--- | :--- | :--- | :--- |
| `resolve_convoy_routes` | N/A | Evaluates route | Skips route (`active: false`) |
| `start_power_economy_turn` | `PreconditionFailed` | Allowed | `InactivePower` |
| `advance_power_production_queue` | `PreconditionFailed` | Allowed | `InactivePower` |
| `prune_capitulated_production_orders` | `PreconditionFailed` | `PreconditionFailed` | Allowed (intended cleanup; unaligned minor `Ok(0)`) |

* **Pure Cost / Projection Helpers (Shared by Validator, Executor & Downstream AI):**
  * `pub fn compute_reinforce_cost(base: ReinforceBaseCosts<'_>, current_bps: u16) -> Result<ReinforceCostQuote, EconomyError>` — returns `Err(PreconditionFailed)` on negative `base.ic_cost`, `base.manpower_cost`, or `base.material_costs` entries, or when `current_bps == 0 || current_bps >= BPS_SCALE`; computes `added_bps = (BPS_SCALE - current_bps).min(REINFORCE_STEP_BPS)` and, for any non-negative base cost `c`, proportional ceiling `scaled(c) = if c == 0 { 0 } else { (c * added_bps + 9_999) / 10_000 }` via checked `i128` arithmetic (preventing positive costs from rounding to `0` free reinforcement); enforces `<= sim_core::MAX_JS_SAFE_INT` on all output costs (returning `Err(IntegerOverflow)` if exceeded).
  * `pub fn compute_infra_repair_points(input: InfraRepairQuoteInput) -> Result<u16, EconomyError>` — returns `Err(PreconditionFailed)` when `input.cost_per_step <= 0`, `Ok(0)` when `input.ic_spend <= 0`, and clamps the checked `i128` quotient `(input.ic_spend * INFRA_REPAIR_STEP_POINTS) / input.cost_per_step` to `MAX_INFRA_DAMAGE` (`100`).
* **Public Quote & Host-Only Non-Hashed Telemetry Types:** All structs below use `MaterialMap` (`sim_core`'s canonical `BTreeMap<MaterialId, i64>`). All telemetry structs below are **authoritative host-only, non-hashed, `CINV-2`-sensitive diagnostics** (`RSK-076`), never persisted in checkpoints or forwarded unfiltered across sides (`ConvoyRouteOutcome` exposes `sender`/`receiver` for downstream side filtering). `ic_headroom_bps` uses the raw-material coverage ratio (`10_000` = 100% coverage or no positive recipe inputs; `0` = zero effective factories, `nominal_ic == 0`, or zero coverage; may remain `> 0` if integer truncation yields `produced_ic == 0`).

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InfraRepairQuoteInput {
    pub ic_spend: i64,
    pub cost_per_step: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReinforceBaseCosts<'a> {
    pub ic_cost: i64,
    pub manpower_cost: i64,
    pub material_costs: &'a MaterialMap,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReinforceCostQuote {
    pub added_bps: u16,
    pub ic_cost: i64,
    pub manpower_cost: i64,
    pub material_costs: MaterialMap,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EconomyActionOutcome {
    pub ic_spent: i64,
    pub manpower_spent: i64,
    pub materials_spent: MaterialMap,
    pub infra_repaired: u16,
    pub restored_bps: u16,
    pub new_refit_tier: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvoyRouteOutcome {
    pub route_id: ConvoyRouteId,
    pub sender: MajorPowerId,
    pub receiver: MajorPowerId,
    pub active: bool,
    pub capacity_bps: u16,
    pub interdiction_bps: u16,
    pub shipped_materials: MaterialMap,
    pub delivered_materials: MaterialMap,
    pub lost_materials: MaterialMap,
    pub shipped_fuel: i64,
    pub delivered_fuel: i64,
    pub lost_fuel: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvoyPhaseReport {
    pub routes: Vec<ConvoyRouteOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechBreakthrough {
    pub track_id: TechTrackId,
    pub previous_tier: u8,
    pub new_tier: u8,
    pub remaining_progress_ic: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerEconomyTickReport {
    pub power_id: MajorPowerId,
    pub extracted_materials: MaterialMap,
    pub extracted_fuel: i64,
    pub manpower_gained: i64,
    pub nominal_ic: i64,
    pub produced_ic: i64,
    pub consumed_materials: MaterialMap,
    pub ic_headroom_bps: u16,
    pub breakthroughs: Vec<TechBreakthrough>,
    pub pruned_capitulated_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeployedEntityRef {
    GroundUnit(UnitId),
    PortShip(ShipId),
    AirWing(AirWingId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionQueueTickReport {
    pub power_id: MajorPowerId,
    pub ic_spent: i64,
    pub deployed: Vec<DeployedEntityRef>,
    pub deferred_count: usize,
    pub pruned_capitulated_count: usize,
}
```

* **Closed Non-Reflecting Error Taxonomy (`EconomyError` / `EconomyErrorCode`):**
  * `EconomyErrorCode`: `MatchEnded`, `InactivePower`, `PreconditionFailed`, `IntegerOverflow`, `SimCoreError`.
  * `EconomyError { pub code: EconomyErrorCode, pub message: &'static str }` implementing `thiserror::Error` and infallible (non-panicking) `From<EconomyError> for FowError` (mapping `MatchEnded` -> `FowErrorCode::MatchEnded`, `IntegerOverflow` -> `FowErrorCode::IntegerOverflow`, and other variants -> `FowErrorCode::SimCoreError`, zero untrusted input reflection).

### 2.3 Normative Domain Rules & Fixed-Point Formulas

All intermediate multiplication/division uses checked `i128` / `u128` arithmetic converted back via `try_from` (returning `EconomyErrorCode::IntegerOverflow` on overflow, never wrapping or panicking). Persisted stockpiles (`materials`, `fuel`, `manpower`, `available_ic`), `tech_progress_ic`, and queue IC values (`remaining_ic`, `total_ic`) are bounded strictly to `0..=sim_core::MAX_JS_SAFE_INT` (`2^53 - 1`): explicit player/LLM actions (`InvestResearch`, `QueueProduction` with `def.ic_cost > MAX_JS_SAFE_INT`) fail closed pre-mutation, whereas passive turn accumulations and `PowerEconomyTickReport` telemetry totals (`start_power_economy_turn` extraction/manpower/factory IC/passive R&D and `resolve_convoy_routes` delivery) saturate deterministically at `MAX_JS_SAFE_INT` via checked/saturating `i128` clamping so long or high-yield campaigns never deadlock turn advancement or brick `FowSession` projections. All three composable phase functions and `prune_capitulated_production_orders` follow strict two-phase **precompute-and-pre-validate-then-commit** atomicity before issuing any `WorldState` mutation. `can_share_friendly_access` returns `true` for the power itself and its active aligned minors (even when `belligerent == false`), `true` for same-side belligerent allies, and `false` otherwise. Absent `MaterialId` keys across stockpiles, deposit yields, factory recipes, convoy payloads, and unit/refit costs deterministically default to `0` (`RSK-051`), and zero-valued map entries are stripped canonically via `sim_core::checked_add_materials` / `checked_sub_materials` / `normalize_material_map`.

#### 2.3.1 Infrastructure Efficiency, Deposit Extraction & Manpower Replenishment

* **Hex Infrastructure Efficiency (`hex_efficiency_bps`):** For any land hex, `clamped_damage = hex.infra_damage.min(MAX_INFRA_DAMAGE)` and `hex_efficiency_bps = (MAX_INFRA_DAMAGE - clamped_damage) * 100` (`0..=10_000` bps).
* **Nation Control Scope for National Economy:** A land hex contributes to `power`'s deposits, factories, and manpower iff its current dynamic `owner` is either `NationId::Major { id: power }` or an active (`spawned && !capitulated`) `MinorNation` whose `controlling_major_power == Some(power)`.
* **Developed Deposit Extraction:** Iterating `scenario.deposit_hexes()` in ascending `HexId` order, for each hex controlled by `power` with `hex.mine_developed == true`:
  * For each `(material_id, &base_yield)` in `deposit.yield_per_turn`: `extracted = (base_yield * hex_efficiency_bps) / 10_000`.
  * `extracted_fuel = (deposit.fuel_yield * hex_efficiency_bps) / 10_000`.
  * Accumulate non-zero extracted materials and fuel into `power`'s staged stockpile and `PowerEconomyTickReport` totals (`extracted_materials`, `extracted_fuel`, saturating per §2.3) before factory scaling so newly mined resources are usable on the same turn.
* **Manpower Replenishment:** Iterating all land hexes in ascending `HexId` order, sum `static_hex.victory_points` separately for `power` and for each active non-capitulated aligned minor controlled by `power`. For each contributing nation `n` (major or aligned minor) with `nation_vp_sum` and `nation_mobilization_bps`:
  * `nation_manpower = (nation_vp_sum * MANPOWER_PER_VP_FULL_MOBILIZATION * nation_mobilization_bps) / 10_000`.
  * Add summed `manpower_gained` into `power.manpower` (saturating per §2.3).
* **Frame Condition:** Untouched `PowerEconomyState` fields (`available_ic`, `last_ic_headroom_bps`, and unreferenced `MaterialId` keys) remain unmodified.

#### 2.3.2 Pure National-Aggregate Factory Scaling (`RSK-017`, `RSK-058`, `RSK-137`)

Factory scaling is locked strictly to **pure national-aggregate scaling for fungible Military IC** (Leontief rejection rationale in §3.3):
1. **Effective National Military Factory Capacity:** Sum `hex.military_factories * hex_efficiency_bps` across all land hexes controlled by `power` (yielding `total_effective_factory_bps`, where 1 undamaged military factory equals `10_000`).
2. **Nominal Full-Capacity Military IC:**
   * Resolve `tech_ic_bonus_bps = scenario.effective_ic_efficiency_bps(unlocked_tiers_for_power)?` strictly against turn-start **pre-breakthrough** `unlocked_tech_tier` (matching `PHASE_POWER_ECONOMY_START (210) < PHASE_RESEARCH_TICK (230)`).
   * `tech_multiplier_bps = (10_000 + tech_ic_bonus_bps).max(0)`.
   * `nominal_ic = (total_effective_factory_bps * factory_rules.ic_per_military_factory * tech_multiplier_bps) / (10_000 * 10_000)` (saturating per §2.3).
3. **National-Aggregate Raw-Material Scaling & Headroom Telemetry:**
   * `last_ic_headroom_bps` records the **raw-material coverage ratio** (`10_000` = 100% coverage or no positive recipe inputs; `0` = zero effective factories, `nominal_ic == 0`, or zero coverage; may remain `> 0` if integer truncation yields `produced_ic == 0`).
   * If `total_effective_factory_bps == 0 || nominal_ic == 0`: consume `0` raw materials, set `available_ic = 0`, and set `last_ic_headroom_bps = 0`.
   * Otherwise, for each `(material_id, &recipe_per_factory)` in `factory_rules.input_recipe` where `recipe_per_factory > 0`:
     * Compute ceiling full-capacity national demand `full_demand = (total_effective_factory_bps * recipe_per_factory + 9_999) / 10_000` (exact product for undamaged factories; prevents free IC under fractional damage).
     * Read `available = material_amount(&stockpile.materials, material_id)`.
     * Compute `ratio_bps = if available >= full_demand { 10_000 } else { (available * 10_000) / full_demand }` (`0..=10_000`).
   * `scale_bps = min(ratio_bps)` across all positive recipe entries (defaulting to `10_000` when `input_recipe` has no positive entries).
   * `produced_ic = (nominal_ic * scale_bps) / 10_000`.
   * If `produced_ic == 0`: consume `0` raw materials, set `available_ic = 0`, and set `last_ic_headroom_bps = scale_bps as u16`.
   * When `produced_ic > 0`, bill each positive recipe entry via checked `i128` ceiling `consumed = ((full_demand * produced_ic + nominal_ic - 1) / nominal_ic).min(available)` via `checked_sub_materials` (guaranteeing `>= 1` consumed per positive output, exact `full_demand` at `100%`, remainder conservation, and zero negative stockpiles).
   * Set `stockpile.available_ic = produced_ic` (per-turn industrial capacity flow; prior unspent IC resets cleanly on the next turn's start) and `stockpile.last_ic_headroom_bps = scale_bps as u16`.
* **Frame Condition:** Untouched `PowerEconomyState` fields (`fuel`, `manpower`, and unreferenced `MaterialId` keys) remain unmodified.

#### 2.3.3 Sea Convoy Route Transfers (`RSK-121`)

`resolve_convoy_routes(world)` enforces the §2.2.3 guard table, stages all power stockpiles in a local map, evaluates all routes in `scenario.convoy_routes()` in ascending `ConvoyRouteId` order, and commits `set_power_economy` updates only after every route validates:
1. **Route Eligibility (`sender: MajorPowerId`, `receiver: MajorPowerId`):**
   * `scenario_schema` enforces `sender != receiver`; return `EconomyErrorCode::PreconditionFailed` defensively if a corrupted state violates `sender != receiver`.
   * A route is active iff neither `route.sender` nor `route.receiver` has capitulated, `world.can_share_friendly_access(&route.sender, &NationId::Major { id: route.receiver.clone() })? == true` (signature: `can_share_friendly_access(&MajorPowerId, &NationId)`, enforcing pair-wise `belligerent == true` for cross-power allied transfers), and both `route.origin_port` and `route.dest_port` have dynamic owners (`owner == Some(...)`; an unowned port with `owner == None` evaluates as inactive with `active: false` without invoking `can_share_friendly_access`) satisfying `can_share_friendly_access(&route.sender, origin_owner)` and `can_share_friendly_access(&route.receiver, dest_owner)` respectively.
   * Inactive routes emit `ConvoyRouteOutcome` with `active: false`, `capacity_bps: 0`, `interdiction_bps: 0`, zero fuel totals (`shipped_fuel: 0`, `delivered_fuel: 0`, `lost_fuel: 0`), and empty material maps without mutating stockpiles.
2. **Port Damage & Sea-Zone Weather Factor:**
   * `port_factor_bps = min(hex_efficiency_bps(origin_port), hex_efficiency_bps(dest_port))`.
   * `ConvoyRouteDef::sea_zone_path` holds `SeaZoneId` values. In one linear pass over sea hexes in `static_hexes()`, pre-index `BTreeMap<SeaZoneId, u16>` (`sea_zone -> min_weather_bps`) via `scenario.sea_zone_for_slot(slot)?` and `scenario.weather_zone_for_slot(hex.weather_zone)?` (or a `Vec<u16>` sized to `scenario.sea_zone_table().len()` looked up via `binary_search`). Take the worst (minimum multiplier) `WeatherState` across `origin_port`'s land `weather_zone`, `dest_port`'s land `weather_zone`, and every `SeaZoneId` in `route.sea_zone_path` (defaulting any intermediate `SeaZoneId` with zero matching sea hexes on the map to `CONVOY_WEATHER_CLEAR_BPS` = `10_000`).
   * `capacity_bps = (port_factor_bps * weather_factor_bps) / 10_000`.
3. **Stockpile-Bounded Shipment & Interdiction Loss:**
   * Read `interdiction_bps = world.economy().convoy_interdiction_bps.get(route_id).copied().unwrap_or(0).min(10_000)` (corresponding to `architecture_brief.md`'s `route.current_interdiction_bps`).
   * For each `(material_id, &route_amount)` in `route.materials` (`route_amount > 0`):
     * `planned_ship = (route_amount * capacity_bps) / 10_000`.
     * `actual_shipped = planned_ship.min(sender_available)` (never negative).
     * `delivered = (actual_shipped * (10_000 - interdiction_bps)) / 10_000`.
     * `lost = actual_shipped - delivered`.
   * Apply the identical formula to `route.fuel`.
   * **Non-Chaining Same-Tick Settlement:** Outbound `sender_available` is capped strictly against pre-convoy turn-start balances minus earlier outbound shipments in ascending `ConvoyRouteId` order. Accumulate inbound `delivered` amounts in a separate staged inbound map and credit receivers only after all routes finish evaluating (zero same-tick `A -> B -> C` relay). `ConvoyRouteOutcome.delivered_materials` and `delivered_fuel` record pre-clamp delivered amounts (preserving exact `delivered + lost == actual_shipped` conservation), while receiver stockpile storage saturates per §2.3. Commit updated stockpiles via `set_power_economy` preserving `available_ic`, `manpower`, `last_ic_headroom_bps`, and unreferenced `MaterialId` keys.

#### 2.3.4 Monotonic Hardware Tech R&D (`RSK-058`, `RSK-069`)

Inside `start_power_economy_turn(world, power)` (enforcing the §2.2.3 guard table and §2.3 two-phase atomicity), evaluate extraction -> manpower -> factory scaling (§2.3.1–§2.3.2) strictly against turn-start **pre-breakthrough** `unlocked_tech_tier` (matching `PHASE_POWER_ECONOMY_START (210) < PHASE_RESEARCH_TICK (230)`, so same-turn R&D breakthroughs apply immediately to later `RefitEntity` and deployment actions this turn and take effect on factory scaling the following turn), count any pre-existing capitulated-minor orders in `power`'s queue (`pruned_capitulated_count`; `RSK-133`), and evaluate all Hardware Tech R&D tracks across `scenario.tech().tracks` in ascending `TechTrackId` order in memory:
1. Read `current_tier = world.unlocked_tech_tier(power, track_id)?`. If `current_tier >= track.max_tier`, skip.
2. Read `next_tier_cost = track.tier_costs_ic[usize::from(current_tier)]` (`> 0`), `affinity_bps = scenario.tech().national_affinities[power][track_id]` (default `0`), and `existing_progress = world.economy().tech_progress_ic[power][track_id]` (default `0`).
3. Compute passive affinity increment:
   * If `affinity_bps == 0`: `passive_ic = 0`.
   * If `affinity_bps > 0`: `passive_ic = ((next_tier_cost * BASE_PASSIVE_TECH_PROGRESS_BPS * affinity_bps) / (10_000 * 10_000)).max(1)`.
4. `updated_progress = (existing_progress + passive_ic).min(sim_core::MAX_JS_SAFE_INT) as i64`.
5. **Zero-Progress Invariant:** Zero-progress gating checks zero cumulative investment (`affinity_bps == 0 && updated_progress == 0`): when true, draw zero PRNG values and leave the track untouched. Zero-affinity tracks holding prior-turn `InvestResearch` progress (`existing_progress > 0`) continue rolling ±10% breakthrough variance.
6. **Keyed-PRNG Variance & Monotonic Breakthrough:** When `updated_progress > 0`:
   * Construct `SimRngKey` as `(match_seed, turn, PHASE_RESEARCH_TICK, SimDomainId::Economy, EntityRngKey::TechResearch { major_power, tech_track }, action_seq)` matching `architecture_brief.md` (`CINV-1`), initializing `draw_idx = 0` per `(major_power, tech_track)` key.
   * Draw unbiased `variance_bps = (rng_key.draw_bounded_u64(2 * TECH_VARIANCE_MAX_BPS + 1, &mut draw_idx)? as i64) - TECH_VARIANCE_MAX_BPS` (uniform `-TECH_VARIANCE_MAX_BPS..=+TECH_VARIANCE_MAX_BPS`, i.e., `-1_000..=+1_000` bps, `±10%`).
   * Compute `effective_threshold = ((next_tier_cost * (10_000 + variance_bps)) / 10_000).max(1)`.
   * If `updated_progress >= effective_threshold`: plan tier advance `+1` (`current_tier + 1`), remaining progress `if current_tier + 1 < track.max_tier { (updated_progress - next_tier_cost).max(0) as i64 } else { 0 }` (deducting `next_tier_cost` so sub-cost variance breakthroughs reset to `0` rather than generating free IC, while over-investment above `next_tier_cost` carries over cleanly), and a `TechBreakthrough` record.
   * Otherwise plan persisting `updated_progress`.
7. **Commit Phase:** Only after steps 1–6 and extraction/manpower/factory scaling all succeed in memory, skip `set_production_queue` when `pruned_capitulated_count == 0` (so a zero-operational-node power with no capitulated orders does not deadlock extraction, IC, or R&D). Whenever `pruned_capitulated_count > 0`, apply the shared queue-sanitization rule (§2.3.6 Step 3) in memory first (failing closed pre-mutation with `Err(EconomyErrorCode::PreconditionFailed)` and zero `WorldState` mutations if zero operational nodes exist for `power`) and commit `set_production_queue` strictly first before `set_power_economy` and per-track `advance_unlocked_tech_tier` / `set_tech_progress_ic` updates.
* **Frame Condition:** `set_production_queue` is skipped when `pruned_capitulated_count == 0`; surviving non-capitulated `ProductionQueueItem` entries retain FIFO order (modulo any §2.3.6 Step 3 `command_node_id` reparenting when pruned); maxed and zero-investment tech tracks keep unchanged `unlocked_tech_tier` and `tech_progress_ic`; and unrelated major powers' economy, tech, and production queue states stay untouched.

#### 2.3.5 `EconomyActionValidator` & `execute_economy_action` Rules (All 10 Actions)

`EconomyActionValidator::validate` rejects non-`TurnAction::Economy` actions with `ValidationErrorCode::DomainNotSupported`, relies on `fog_of_war`'s guard precedence (`MatchEnded` -> `NotActivePower` -> `WrongTurnPhase` -> domain), and explicitly enforces `!active_power.capitulated` (via `view.major_power_view(view.active_power()).is_some_and(|p| !p.capitulated)`) uniformly across all 10 `EconomyAction` variants at the start of domain validation, failing closed with `ValidationErrorCode::NotActivePower` to match `fog_of_war`'s outer guard and `execute_economy_action`'s `EconomyErrorCode::InactivePower` guard (`INV-2`). Direct calls to `execute_economy_action` re-check `victor.is_none()` (`EconomyErrorCode::MatchEnded`) and active non-capitulated `active_power` (`EconomyErrorCode::InactivePower`), then enforce exact parity with every rule below before committing any mutation. All remaining domain precondition rejections in `execute_economy_action` (outside `MatchEnded`, `InactivePower`, `IntegerOverflow`, and `SimCoreError`) return `EconomyErrorCode::PreconditionFailed`.

* **Shared Factory-Build Rules** (`ConvertCivilianFactory`, `BuildMilitaryFactory`): `count >= 1`; in-bounds land hex controlled by `active_power` (or its active aligned minor); `hex.military_factories.checked_add(count)` fits `u16`; deduct IC via `set_power_economy` and update factories via `set_hex_factories`.
* **Shared Entity Maintenance Rules** (`ReinforceGroundUnit`, `RepairPortShip`, `ReinforceAirWing`, `RefitEntity`):
  * Verify `entity.owner_nation` is spawned, non-capitulated, and controlled by `active_power`.
  * Verify the entity's current hex (`LandHex`, `port_hex`, or `airfield_hex`) has an owner satisfying `can_share_friendly_access(view/world, active_power, hex_owner) == true` (mapping same-side pre-war neutral denials to `ValidationErrorCode::BelligerentRequired`; `RSK-121`).
  * Verify `supply_level >= MIN_SUPPLY_LEVEL_FOR_REFIT`.
  * **Reinforcements & Port Repairs Only:** Charge `unit_def.refit_material_costs` (matching `scenario_schema`'s documented refit/reinforcement/repair material cost field) passed via `ReinforceBaseCosts` into `compute_reinforce_cost` (§2.2.3), deduct the returned proportional costs, and dilute XP via `entity.veterancy.dilute_with_replacements(current_bps, added_bps, VeterancyXp::ZERO)?` (returning `Result<VeterancyXp, SimError>`; `RSK-024`).
  * **Port Ship Multi-Repair Asymmetry (v1):** Frozen `sim_core::PortShipState` has no `has_acted` field, so unlike single-step ground units and air wings, `RepairPortShip` intentionally allows bounded multi-step repairs (up to full `BPS_SCALE`) in the same turn.
* **Frame Condition:** Untouched `PowerEconomyState` fields (`fuel`, `manpower` on non-manpower actions [`ConvertCivilianFactory`, `BuildMilitaryFactory`, `DevelopMine`, `RepairInfra`, `InvestResearch`, `RefitEntity`], `last_ic_headroom_bps`, unreferenced `MaterialId` keys), untouched entity fields (`AirWingState::directive`, `GroundUnitState::entrenchment`, and ground `movement_points_remaining` and `veterancy` on `RefitEntity`), and non-capitulated `ProductionQueueItem` entries remain unmodified in FIFO order (except deterministic `command_node_id` reparenting of surviving items whose prior node was destroyed/invalid under §2.3.6 Step 3's shared queue-sanitization rule).

| `EconomyAction` Variant | Variant-Specific Validation Preconditions | Atomic State Mutation (`execute_economy_action`) |
| :--- | :--- | :--- |
| `ConvertCivilianFactory { hex, count }` | Shared factory rules; `active_power.mobilization_bps >= factory_rules.min_mobilization_bps_for_conversion`; `hex.civilian_factories >= count`; `available_ic >= count * conversion_ic_cost`. | Deduct `count * conversion_ic_cost` from `available_ic`; set `(civilian - count, military + count)`. |
| `BuildMilitaryFactory { hex, count }` | Shared factory rules; `available_ic >= count * new_military_factory_ic_cost`. | Deduct `count * new_military_factory_ic_cost` from `available_ic`; set `(civilian, military + count)`. |
| `DevelopMine { hex }` | In-bounds land hex declared in `scenario.deposit_hexes()`; controlled by `active_power` (or its active aligned minor); `!hex.mine_developed`; `available_ic >= mine_build_ic_cost`. | Deduct `mine_build_ic_cost` from `available_ic`; set `mine_developed = true` via `set_hex_mine_developed`. |
| `RepairInfra { hex, ic_spend }` | `ic_spend > 0`; in-bounds land hex owned by a nation satisfying `can_share_friendly_access(view, active_power, owner)`; `hex.infra_damage > 0`; `repair_points = compute_infra_repair_points(InfraRepairQuoteInput { ic_spend, cost_per_step: infra_repair_ic_cost })? >= 1` (if `cost_per_step <= 0`, validator maps rejection to `RuleViolation`); `available_ic >= ic_spend`. | Compute `effective_before = hex.infra_damage.min(MAX_INFRA_DAMAGE)` and `new_damage = effective_before.saturating_sub(repair_points)` (`<= MAX_INFRA_DAMAGE` per `INV-5`); deduct `ic_spend`; persist `new_damage` via `set_hex_infra_damage`; record `infra_repaired = effective_before - new_damage` (actual damage removed). |
| `InvestResearch { tech_track_id, ic_spend }` | `ic_spend > 0`; `tech_track_id` declared in `scenario.tech().tracks`; `unlocked_tech_tier < track.max_tier`; `tech_progress_ic.checked_add(ic_spend)` fits `0..=sim_core::MAX_JS_SAFE_INT` (fails closed: `RuleViolation` in validator, `IntegerOverflow` in executor); `available_ic >= ic_spend`. | Deduct `ic_spend` from `available_ic`; add `ic_spend` to `tech_progress_ic` via `set_tech_progress_ic`. |
| `QueueProduction { unit_type_id, target_hex, command_node_id, owner_nation }` | `owner_nation` active, non-capitulated, controlled by `active_power`; `command_node_id` operational (exists, not destroyed, `TheaterBranchCommand` or `FieldHq`, never `NationalHighCommand`, owned by `active_power`); `unit_type_id` exists in `unit_types.{ground,naval,air}` with `0 <= def.ic_cost <= sim_core::MAX_JS_SAFE_INT` (`IntegerOverflow` / `PreconditionFailed` in executor, `RuleViolation` in validator); `target_hex` in-bounds land hex satisfying `can_share_friendly_access` plus domain facility (`port_level > 0` naval, `airfield_level > 0` air; occupied ground hexes are permitted); raw `production_queue_len < MAX_PRODUCTION_QUEUE_LEN` (parity with `ValidationView::production_queue_len`); `manpower >= def.manpower_cost` and `materials >= def.material_costs`. | Apply the shared queue-sanitization rule (§2.3.6 Step 3) to surviving items before appending `ProductionQueueItem { unit_type_id, target_hex, command_node_id, owner_nation, remaining_ic: def.ic_cost, total_ic: def.ic_cost }` (`action.command_node_id` is already validated operational, guaranteeing at least one operational node exists for `active_power` and preserving `INV-2` parity), pre-validate queue and economy state in memory, and commit `set_production_queue` **before** deducting `def.manpower_cost` and `def.material_costs` via `set_power_economy`. |
| `ReinforceGroundUnit { unit_id }` | Shared maintenance rules; `LandHex` (not `Embarked`); `!has_acted`; `strength_bps < BPS_SCALE`; stockpiles cover `compute_reinforce_cost`. | Apply proportional deduction and diluted XP; set `strength_bps + added_bps`, diluted XP, and `mark_acted = Some(true)` via `set_ground_unit_strength_and_xp`. |
| `RepairPortShip { ship_id }` | Shared maintenance rules; `hp_bps < BPS_SCALE`; stockpiles cover `compute_reinforce_cost` (no `has_acted` flag in v1). | Apply proportional deduction and diluted XP; set `hp_bps + added_bps` and diluted XP via `set_port_ship_hp_and_xp`. |
| `ReinforceAirWing { air_wing_id }` | Shared maintenance rules; `!has_acted`; `strength_bps < BPS_SCALE`; stockpiles cover `compute_reinforce_cost`. | Apply proportional deduction and diluted XP; set `strength_bps + added_bps`, diluted XP, and `mark_acted = Some(true)` via `set_air_wing_strength_and_xp`. |
| `RefitEntity { target }` | Shared maintenance rules; ground unit must be `LandHex` (not `Embarked`) and `!has_acted`; air wing must have `!has_acted`; template declares `tech_track = Some(track)`; `unlocked_tech_tier(active_power, track) > entity.refit_tier`; `available_ic >= REFIT_IC_COST` and `materials >= def.refit_material_costs`. | Deduct `REFIT_IC_COST` and `def.refit_material_costs`; update `refit_tier = unlocked_tier` (preserving strength/HP, `veterancy`, and ground `movement_points_remaining` unchanged) and set `mark_acted = Some(true)` on ground units / air wings via `sim_core` mutators. |

* **Deterministic `ValidationErrorCode` Evaluation Order (1:1):** `NotActivePower` (capitulated `active_power`, checked first in domain validation across all 10 variants) -> `OutOfBounds` -> `InvalidTerrain` (non-land hex or missing port/airfield) -> `UnknownVisibleEntity` (absent/not visible `unit_id`, `ship_id`, `air_wing_id`) / `InvalidTarget` (unknown `tech_track_id`, non-deposit hex, unknown `unit_type_id`, unit lacking `tech_track`, unknown `owner_nation` on `QueueProduction`) -> `NotOwnedByActivePower` (including `QueueProduction.owner_nation` controlled by another major power) / `BelligerentRequired` (same-side pre-war neutral denial per `RSK-121`) -> `InvalidCommandNode` -> `AlreadyActed` -> `InsufficientResources` -> `RuleViolation` (mobilization gate, `hex.civilian_factories < count` on `ConvertCivilianFactory`, unspawned or capitulated minor `owner_nation` controlled by `active_power` on `QueueProduction`, `cost_per_step <= 0` on `RepairInfra`, zero/tiny spend, already developed/undamaged/max-tier/full-strength, embarked, insufficient hex supply, queue cap, or `MAX_JS_SAFE_INT` / `u16` overflow), subject to three data-dependency prerequisite placements: (1) on `QueueProduction`, check land-hex `InvalidTerrain`, then `unit_type_id` `InvalidTarget`, then port/airfield `InvalidTerrain`; (2) on ground maintenance actions, check entity existence/ownership and `Embarked` (`RuleViolation`) before hex friendly-access checks; and (3) on `Reinforce*` / `RepairPortShip`, check `strength_bps < BPS_SCALE` / `hp_bps < BPS_SCALE` (`RuleViolation`) before calling `compute_reinforce_cost` and checking `InsufficientResources`.
* **Scenario Cost Assumption:** Outside `QueueProduction`'s explicit `0 <= def.ic_cost <= sim_core::MAX_JS_SAFE_INT` check, `EconomyActionValidator` and `execute_economy_action` assume scenario-validated non-negative costs (`manpower_cost`, `material_costs`, `refit_material_costs`, `factory_rules.*_ic_cost`).

#### 2.3.6 Production Queue Advancement & Deployment (`advance_power_production_queue`)

Enforces the §2.2.3 guard table (`PHASE_PRODUCTION_QUEUE_TICK`; `turn_engine` orchestrates capitulated-power cleanup via `prune_capitulated_production_orders` per `RSK-133`) and executes in two strict phases (pre-plan Steps 1–3 in memory, then commit Step 4):
1. **Prune Capitulated Minor Orders:** Drop any queued item whose `owner_nation` is a capitulated aligned minor (incrementing `pruned_capitulated_count`).
2. **FIFO IC Funding:** Walking remaining items in FIFO order while `available_ic > 0`:
   * For each item with `item.remaining_ic > 0`, apply `applied_ic = item.remaining_ic.min(available_ic).min(MAX_PRODUCTION_IC_PER_ITEM_PER_TURN)`, decrement `item.remaining_ic -= applied_ic`, and decrement `available_ic -= applied_ic`.
3. **Command-Node Reparenting, Deployment Planning & Pre-Commit Validation:**
   * **Shared Queue-Sanitization Rule & Command-Node Reparenting (`CINV-6`):** In frozen `sim_core`, `CommandNodeState` has no `destroyed` flag; `WorldState::remove_field_hq` removes the `FieldHq` and automatically reparents every `ProductionQueueItem` referencing it to its parent `TheaterBranchCommand` (which is already operational and therefore preserved unchanged by `economy_and_production`), while `WorldState::from_scenario`, `WorldState::from_checkpoint`, and `WorldState::set_production_queue` enforce `validate_operational_command_node` on every queued item (and require every `FieldHq` to have a `TheaterBranchCommand` parent). As a defensive safeguard before every `sim_core::WorldState::set_production_queue` write across `prune_capitulated_production_orders` (§2.2.3), `start_power_economy_turn` (§2.3.4), `QueueProduction` (§2.3.5), and `advance_power_production_queue` (§2.3.6): if the enclosing major power is capitulated, clear the queue to `Vec::new()`; otherwise drop every item whose `owner_nation` is already capitulated and, for any surviving non-capitulated item whose `command_node_id` fails §2.3.5's operational-node predicate (scoped to `power`), reparent it deterministically to (a) `owner_nation`'s `default_command_node_id` (for aligned minors, if valid and owned by `power`), else (b) the lowest-`CommandNodeId` active `TheaterBranchCommand` owned by `power`, else (c) the lowest-`CommandNodeId` active `FieldHq` owned by `power` — failing closed pre-mutation with `EconomyErrorCode::PreconditionFailed` (zero `WorldState` mutation) if zero active operational nodes exist for `power`. (Skip rules when no capitulated items are removed in §2.2.3 and §2.3.4 are stated in those subsections; surviving items whose `command_node_id` is already operational, including orders auto-reparented to a parent `TheaterBranchCommand` by `sim_core::WorldState::remove_field_hq`, keep their existing `command_node_id` unchanged.)
   * **4-Tier Deployment Hex Fallback (Completed Items, `remaining_ic == 0`, FIFO Order):** Naval port ships and air wings stack freely without single-entity occupancy checks. Resolve the deployment hex as:
     1. `item.target_hex` if friendly-accessible (`can_share_friendly_access`), facility-valid (`port_level > 0` for naval, `airfield_level > 0` for air), and unoccupied for ground (checking both `world.ground_unit_at` and this tick's locally claimed ground hexes in the `BTreeSet<HexId>`);
     2. `owner_nation.capital_hex` under the same checks whenever Tier 1 fails (captured, lacking facility, or occupied);
     3. any land hex satisfying `can_share_friendly_access(world, power, hex_owner) == true` (plus facility and occupancy checks) minimized lexicographically by `(owner_tier, hex_distance(target_coord, candidate_coord), candidate_hex_id)`, where `owner_tier = 0` (`hex_owner == item.owner_nation`), `owner_tier = 1` (other active nation controlled by `power`), and `owner_tier = 2` (same-side belligerent ally per `can_share_friendly_access`);
     4. defer at `remaining_ic = 0` (`deferred_count += 1`) only when zero legal hexes exist across Tiers 1–3.
   * **Pre-Commit Allocation Probe & Full Entity Precomputation:** When a deployment hex resolves, record ground hex ownership in the local `BTreeSet<HexId>` so a second simultaneous completion targeting the same hex falls back or defers cleanly. Run a local dry-run probing helper mirroring `sim_core`'s crate-private `probe_next_entity_id` algorithm across all planned FIFO deployments: advance a shared `next_entity_seq` cursor across mixed `UnitId`/`ShipId`/`AirWingId` allocations, evaluate `cursor.checked_add(1)` before checking candidate occupancy (so `u64::MAX` always returns `EconomyErrorCode::IntegerOverflow`), and skip IDs already present in `ground_units`, `port_ships` + `task_forces[*].ships`, `air_wings`, or earlier planned batch IDs. Precompute every planned entity's `deployed_tier = world.unlocked_tech_tier(power, track)?` (`0` if `tech_track.is_none()`), `movement_points` (`effective_ground_stats(&item.unit_type_id, deployed_tier)?.movement_points` for ground units), and full struct invariants, and pre-validate every retained queue item against `sim_core::set_production_queue` invariants before committing any mutation.
4. **Commit Phase & Initial Entity State:** Commit `set_production_queue` strictly **before** `set_power_economy` (persisting updated `available_ic`, matching §2.3.4 and §2.3.5), then allocate the pre-verified deterministic IDs (`allocate_unit_id()` / `allocate_ship_id()` / `allocate_air_wing_id()`) and spawn completed entities using the precomputed Step 3 structs (zero fallible lookups) at full strength (`BPS_SCALE`), `VeterancyXp::ZERO`, and `refit_tier: deployed_tier`: ground units with precomputed `movement_points_remaining`, `entrenchment: 0`, and `has_acted: false`; air wings with `directive: None` and `has_acted: false`; port ships via `add_port_ship`. Persistent visibility refreshes cleanly through `fog_of_war` when entities deploy at an upgraded `refit_tier` (seeded from `unlocked_tech_tier`) or upgrade via `EconomyAction::RefitEntity`, leaving `fog_of_war` unmodified (`RSK-071`).
* **Frame Condition:** Untouched `PowerEconomyState` fields (`materials`, `fuel`, `manpower`, `last_ic_headroom_bps`) remain unmodified, and unfunded or Tier-4 hex-deferred `ProductionQueueItem` entries remain in FIFO order with untouched metadata except for any Step 3 `command_node_id` reparenting (and Step 2 FIFO funding).

### 2.4 System Invariants

| ID | Core Link | Normative Invariant |
| :--- | :--- | :--- |
| **INV-1** | `CINV-1` | All resource extraction, manpower replenishment, factory scaling, convoy transfers, R&D ticks, action costs, and queue deployments execute deterministically using checked integer / `i128` arithmetic, canonical `BTreeMap`/`HexId`/`ConvoyRouteId`/`TechTrackId` ordering, and §2.3.4 Step 6's canonical 6-element `SimRngKey` tuple, producing bit-identical canonical `WorldStateHash` values across native `x86_64` and `wasm32-unknown-unknown`. |
| **INV-2** | `CINV-4` | `EconomyActionValidator` inspects strictly `ValidationView` and `StaticScenario` (zero hidden enemy ground truth, preserving `CINV-2` and `RSK-121` pair-wise `belligerent == true` friendly-access gating across convoys, repairs, production, reinforcement, and refits), and every illegal `EconomyAction` or precondition failure returns a non-reflecting `ValidationError` / `EconomyError` with strictly zero `WorldState` mutation. |
| **INV-3** | `CINV-6` | Every unit, port ship, and air wing deployed from `production_queue`, reinforced/repaired, or refitted mutates solely via `sim_core` `CINV-6` mutators and upholds `WorldState::verify_cinv6() == Ok(())` (acyclic operational command-node attachment, single ground unit per hex, global ship conservation, and active non-capitulated ownership). |
| **INV-4** | Scope | Pure national-aggregate factory scaling over `BTreeMap<MaterialId, i64>` (`absent = 0`, zero entries stripped) burns zero inputs at `0` IC, conserves remainders via ceiling billing when `produced_ic > 0`, records `last_ic_headroom_bps` (`0..=10_000`), keeps all persisted stockpiles/progress/queue IC values within `0..=sim_core::MAX_JS_SAFE_INT`, and never produces negative balances across extraction, convoys, factories, actions, or production queues. |
| **INV-5** | Scope | `hex.infra_damage` repair is owned exclusively by `economy_and_production` (post-repair `hex.infra_damage <= MAX_INFRA_DAMAGE`), `unlocked_tech_tier` advances strictly monotonically (`<= track.max_tier`), and tracks with zero cumulative investment (zero affinity and zero accumulated progress) never draw PRNG values or advance. |
| **INV-6** | Scope | Reinforcements and port repairs require friendly-accessible active hexes (`RSK-121`) and `supply_level >= MIN_SUPPLY_LEVEL_FOR_REFIT` and proportionally dilute XP via `entity.veterancy.dilute_with_replacements(..., VeterancyXp::ZERO)?`; persistent visibility refreshes cleanly through `fog_of_war` when entities deploy at an upgraded `refit_tier` or upgrade via `EconomyAction::RefitEntity`. |

### 2.5 External Versions & Dependencies

| Dependency / Platform | Pinned Version | Role | Source / Anchor |
| :--- | :--- | :--- | :--- |
| Rust Toolchain | `1.100.1` (`edition = "2024"`, target `wasm32-unknown-unknown`) | Native `x86_64` & `wasm32` compilation and unit tests | `rust-toolchain.toml` |
| `sim_core` | `path = "../sim_core"` | Authoritative `WorldState`, `EconomyAction`, `CINV-6` mutators, math, PRNG | `crates/sim_core/Cargo.toml` |
| `fog_of_war` | `path = "../fog_of_war"` | `ValidationView`, `DomainActionValidator`, `ValidationError`, `FowError`, `FowSession` | `crates/fog_of_war/Cargo.toml` |
| `thiserror` | `2.0.21` (workspace) | Non-reflecting `EconomyError` derivation | Root `Cargo.toml` |
| `wasm-bindgen` | `=0.2.130` (workspace, `wasm32` dev-dep only) | Exact-pinned `wasm-bindgen-cli` lockstep (`RSK-078`) | Root `Cargo.toml` |
| `wasm-bindgen-test` | `0.3.80` (workspace, `wasm32` dev-dep only) | `wasm32-unknown-unknown` hash-parity verification | Root `Cargo.toml` |
| Node.js | `22 LTS` | `wasm32-unknown-unknown` test execution runtime | CI / local toolchain |

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* Pure-Rust `crates/economy_and_production` workspace crate (manifest wiring in §2.2.1).
* Native unit tests, `FowSession` / `CompositeActionValidator` integration tests, and `wasm32-unknown-unknown` canonical hash-parity tests.

### 3.2 Explicit Non-Goals

* **No edits to Cuts 1–7 crates or TypeScript packages** (`scenario_schema`, `sim_core`, `fog_of_war`, `ground_and_supply`, `tactical_executor`, `xtask`, `packages/**`).
* **No macro turn-loop scheduling or cross-cut `DomainEvent` routing:** Owned by `turn_engine` (Cut 11), which invokes Cut 8's composable phase functions at named phases and orchestrates `NationCapitulated` cleanup (optionally invoking `prune_capitulated_production_orders`, `RSK-133`).
* **No convoy raider/escort interdiction calculation:** Owned by `naval_and_air_ops` (Cut 10), which writes `convoy_interdiction_bps` consumed read-only by Cut 8.
* **No currency/treasury stockpiling or per-factory Leontief capping** (see §3.3).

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
| [ ] | Unified FIFO Production Queue Advancement, Capitulated-Order Pruning & `CINV-6` Deployment (`advance_power_production_queue`, `prune_capitulated_production_orders`) | unit |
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
   * `cargo clippy -j 8 -p economy_and_production --all-targets -- -D warnings` (`G-1`)
   * `cargo test -j 8 -p economy_and_production` verifying:
     * Developed deposit extraction (including `hex.infra_damage` scaling, undeveloped deposits skipped, absent `MaterialId` defaulting to `0`), controlled land-hex VP × mobilization manpower replenishment (including aligned minors), and pure national-aggregate Military Factory scaling across full capacity, partial deficit, zero-stockpile starvation, empty `input_recipe`, `ic_efficiency_bps` tech bonuses, and `last_ic_headroom_bps` telemetry with zero negative stockpiles (`G-2`, `INV-4`).
     * Sea convoy route transfers across active vs. enemy-captured ports, capitulated sender/receiver, pre-war neutral `belligerent == false` gating (`RSK-121`), `WeatherState` multipliers (`Clear`/`MudRain`/`SnowBlizzard`/`RoughSeasStorm`), port `infra_damage`, `convoy_interdiction_bps` losses, and multi-route sender stockpile capping in canonical `ConvoyRouteId` order (`G-3`, `INV-1`, `INV-4`).
     * Monotonic Hardware Tech R&D verifying zero progress on zero cumulative investment (zero affinity and zero accumulated progress), affinity-driven passive progress, `InvestResearch` IC acceleration, unbiased seeded ±10% keyed-PRNG variance keyed per §2.3.4 Step 6's `SimRngKey` (`EntityRngKey::TechResearch`), monotonic tier caps (`max_tier`), clamped progress carryover, and pre-breakthrough factory-scaling timing (verifying a same-turn `ic_efficiency_bps` breakthrough evaluates breakthrough-turn factory scaling against the turn-start tier, applies immediately to later `RefitEntity` / deployment actions that turn, and takes effect on factory scaling the following turn) (`G-4`, `INV-1`, `INV-5`).
     * Full `EconomyActionValidator` (mounted in `CompositeActionValidator::with_economy` under `fog_of_war::validate_stage2_action` with `session.stage2_validation_view()?`, `FowSession::validate_action`, and `fog_of_war::validate_live_action`) and `execute_economy_action` parity across all 10 `EconomyAction` variants — verifying atomic zero-mutation rejection (unchanged `WorldStateHash`) on every illegal precondition, `hex.infra_damage` repair bounds, proportional `VeterancyXp` dilution, `RSK-121` friendly-access and `MIN_SUPPLY_LEVEL_FOR_REFIT` supply gating, `MAX_JS_SAFE_INT` boundary checks via `FowSession::execute_action` and `fow_view()`, and `FowSession` persistent visibility refresh when entities deploy at an upgraded `refit_tier` (seeded from `unlocked_tech_tier`) or upgrade via `EconomyAction::RefitEntity` (`G-5`, `INV-2`, `INV-3`, `INV-4`, `INV-5`, `INV-6`).
     * FIFO production queue advancement (`MAX_PRODUCTION_IC_PER_ITEM_PER_TURN` capping), ground/port-ship/air-wing deployment at current `unlocked_tech_tier` with monotonic `dyn_*` IDs and post-op `verify_cinv6()`, safe Tier-4 hex deferral with 4-tier hex fallback, `next_entity_seq` seeded near `u64::MAX` with colliding `dyn_*` IDs (including a ship inside an active `TaskForce`) asserting unchanged `WorldStateHash`, and pruning of capitulated minor-nation orders including `prune_capitulated_production_orders` regression tests for two-minor simultaneous capitulation and minor-after-major cleanup, plus post-`remove_field_hq` surviving-order tests across independent worlds for `prune_capitulated_production_orders`, `start_power_economy_turn` (also verifying `set_production_queue` skip when `pruned_capitulated_count == 0` on a zero-operational-node power with an empty queue), `QueueProduction`, and `advance_power_production_queue` (verifying `sim_core`'s parent-theater auto-reparented `command_node_id` is preserved intact). Because frozen `sim_core` enforces `validate_operational_command_node` on `WorldState` construction and auto-reparents on `remove_field_hq`, the defensive invalid-node fallback priorities `(a) -> (b) -> (c)` and zero-node `PreconditionFailed` abort over synthetic command-node maps are verified by crate-internal pure unit tests (`crates/economy_and_production/src/`) rather than black-box `WorldState` integration tests (`G-6`, `INV-3`, `INV-6`).
2. **WebAssembly Determinism & Cross-Cut Drift Checks:**
   * `cargo clippy -j 8 --target wasm32-unknown-unknown -p economy_and_production --lib -- -D warnings` verifying non-test `wasm32` panic-free clippy denies (`G-1`).
   * `cargo test -j 8 --target wasm32-unknown-unknown -p economy_and_production` asserting bit-identical canonical `WorldStateHash` vectors across native and `wasm32` (`G-1`, `INV-1`).
   * `cargo test -j 8` across workspace `default-members` and `cargo run -j 8 -p xtask -- check` verifying zero upstream drift across Cuts 1–7.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
