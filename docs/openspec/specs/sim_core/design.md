---
sdd_cut_archetype: module
sdd_spec_id: SPEC-sim_core
sdd_level: COMPONENT
sdd_implements: sim_core
sdd_impl_status: VERIFIED
---

# Design Specification: `sim_core`

## 1. Overview, Problem Statement & Operational Flows

### 1.1 Overview
`sim_core` (`crates/sim_core`) is the deterministic simulation kernel and canonical runtime state model that powers every playable campaign in `open-hex`—across Human vs. Human (local hotseat and portable play-by-email [PBEM]), Human vs. Standard AI, Human vs. Multi-Agent Large Language Model (LLM) command staffs, and headless batch runs. *(Traceability note: `CINV-*` Cross-Cut Invariants and `RSK-*` Risk/Decision IDs reference `docs/openspec/architecture_brief.md`; `REV-*` rulings reference `docs/openspec/specs/scenario_schema/implementation_notes.md`.)*

In the finished product, `sim_core` enables five core capabilities:
* **Verifiable PBEM turns, action-only replays, and cross-platform match parity:** Maintains the authoritative world state using pure integer/fixed-point arithmetic, stateless SHA-256 counter Pseudorandom Number Generator (PRNG) streams, and canonical SHA-256 state hashing so identical matches execute bit-identically across Windows, Linux, and browser WebAssembly (WASM) (`CINV-1`).
* **3-tier WWII nations, pre-war neutrality, and unambiguous command chains:** Models playable Allied and Axis Major Powers (including neutral pre-war Major Powers with war and cross-power transit/basing/supply gated until war entry), isolated neutral Minor Nations, and mid-game breakaway nations alongside acyclic `National High Command -> Theater / Branch Command -> Field HQ -> Combat Units` hierarchies (`CINV-2`, `CINV-6`).
* **Multi-domain operational math and hardware progression:** Supplies shared integer/basis-point (bps) foundations for ground Zones of Control (ZOC), airfield operational radii, sea-zone and convoy-route connectivity, cumulative unit combat veterancy, Close Air Support (CAS) and coastal shore-bombardment modifiers, hardware technology tier stat bonuses, and extensible string-keyed (`MaterialId`) raw material accounting (`RSK-024`, `RSK-048`, `RSK-051`).
* **Forward-only fail-closed mutations and cross-language command contracts:** Enforces pre-validated, forward-only state transitions across all domains (§2.2) while defining the canonical cross-language TypeScript/JSON Schema Data Transfer Object (DTO) contracts for turn actions, domain events, live command-staff role topologies, and faction-scoped persistent memory envelopes (`RSK-012`, `RSK-049`, `RSK-077`).
* **Responsive theater- and global-scale maps:** Expands sparse scenarios into contiguous hex arenas backed by `O(1)` per-hex occupancy tables and a `16x16` chunk spatial index so viewport queries inspect only visible regions (`CINV-8`).

### 1.2 Problem Statement
Without a unified deterministic core layer, four classes of gameplay and engineering failures emerge across native desktop, browser WASM, PBEM, and LLM play (normatively specified in §2.5 `INV-1`–`INV-7`):

1. **Cross-Platform Match & Replay Divergence (`CINV-1`, `INV-1`):** Floating-point drift, platform-width `usize`/`isize` fields, non-canonical map order, mutable RNG streams, integer overflows, or leaking `WorldState::action_seq` into AI RNG streams cause divergent outcomes and checksum mismatches across OSes and WASM.
2. **Half-Applied Mutations & Pre-War Neutrality Bypasses (`CINV-2`, `INV-2`, `INV-3`):** Unchecked partial writes corrupt state on failed orders, and missing pair-wise `belligerent` or `SideId` immutability checks allow pre-war neutral powers to enter combat or share allied transit prematurely.
3. **Broken Unit Custody, Phantom Ships & Command-Tree Loops (`CINV-6`, `INV-4`):** Unvalidated entity updates can stack multiple primary ground units on one hex, duplicate or lose ships between ports and Task Forces, strand embarked transports, or desynchronize `RoleTopology`.
4. **Full-Map Scan Stalls, WASM Panics & Wire Drift (`CINV-8`, `INV-5`–`INV-7`):** Unindexed map scans stall large theaters, Rust panics abort `wasm32`, and unguarded `bigint` or fail-open JSON Schemas break TypeScript wire clients.

### 1.3 Measurable Goals

| Goal ID | Objective | Measurable Acceptance Criterion |
| :--- | :--- | :--- |
| **G-1** | **Identical Outcomes Everywhere (`CINV-1`)** | 100% of conformance vectors yield bit-identical `WorldStateHash`, `WorldDynamicState` round-trips, PRNG draws, and checked integer math across Windows `x86_64`, Linux `x86_64`, and `wasm32` (§2.5 `INV-1`). |
| **G-2** | **Fail-Closed Mutators & Pre-War Neutrality (`CINV-2`)** | 100% of invalid mutator calls fail closed with `SimError` and unchanged `WorldStateHash`; 100% of `SideId` immutability, `belligerent` gating, and Fog-of-War View (`FowView`) caller restrictions hold (§2.5 `INV-2`, `INV-3`). |
| **G-3** | **Strict Unit Custody & Live Command Trees (`CINV-6`)** | 100% of `verify_cinv6()` invariants, `RoleTopology` bijections, and `MAX_THEATERS_PER_POWER` limits hold across all legal and illegal transitions (§2.5 `INV-4`). |
| **G-4** | **Fast Viewport Queries & Shared Wargame Math (`CINV-8`)** | Fixed-viewport `16x16` chunk queries touch constant chunks as map area scales (`32x32`..`256x256`+); `O(1)` occupancy and 100% of `StaticScenario`/`DiplomaticStatusView` predicates match golden outputs (§2.5 `INV-5`). |
| **G-5** | **Crash-Free WASM & Synced Rust/TypeScript Contracts (`RSK-079`, `RSK-126`, `RSK-136`)** | 0 disallowed crates in `wasm32` normal deps, 0 non-test panic Clippy violations, 100% `wasm32` parity, 0 `xtask -- check` drift, 0 `bigint` wire types, clean TS 6.0.3 ECMAScript Modules (ESM) build, and 100% Cut 1 (`scenario_schema`) preservation (§2.5 `INV-6`, `INV-7`). |

---

## 2. Architecture, Interface Schemas & System Invariants

### 2.1 High-Level Architecture & Module Topology

```mermaid
flowchart TD
    Bundle["Validated ScenarioBundle<br/>(from scenario_schema)"] --> Init["WorldState::from_scenario(bundle, seed)<br/>/ StaticScenario::from_bundle(bundle)"]
    Init --> Static["Arc&lt;StaticScenario&gt;<br/>(Copy StaticHex w/ Interned Zone Slots,<br/>Sparse city_names, Immutable Sides &amp; Faction Defs,<br/>UnitTypes, Tech/Econ/Event Defs, Static Chunks)"]
    Init --> Dyn["WorldState (Forward-Only Owned Domain Structs + Derived RoleTopology)"]

    subgraph Dyn["WorldState — Domain-Partitioned Owned Structs"]
        Meta["TurnMetaState<br/>(seed, turn, action_seq, next_entity_seq,<br/>active_side, active_power, victor, CombatSupportInput)"]
        Hexes["Vec&lt;HexDynamicState&gt;<br/>(Dense Copy Flat Arena: owner slot,<br/>supply, damage, interdiction, factories, mine)"]
        Entities["EntityState<br/>(Canonical Command Trees &amp; power_roles,<br/>Units, Port Ships, Task Forces, Air Wings)"]
        Spatial["DynamicSpatialIndex<br/>(Derived O(1) Occupancy, Recycled UnitSlots,<br/>16x16 Dynamic Chunks &amp; FieldHq CommandLinks)"]
        Econ["EconomyState<br/>(MaterialMap Stockpiles, Fuel/Manpower/Industrial Capacity (IC),<br/>unlocked_tech_tier, Production Queue,<br/>route.current_interdiction_bps)"]
        Diplo["DiplomacyWeatherState<br/>(belligerent/capitulated, zone.weather,<br/>decision_flags, fired_one_shot_events)"]
        Reveals["BTreeMap&lt;SideId, BTreeSet&lt;HexId&gt;&gt;<br/>(Turn-Cleared Transient Recon/Contact Reveals)"]
    end

    Static --> PureKernel["Pure FowView-Safe Kernels<br/>(StaticScenario Sea/Port/Convoy, Air-Range,<br/>ZOC via is_hostile_ground_at, Tech Stats,<br/>DiplomaticStatusView Predicates)"]
    Dyn --> Mut["Forward-Only CINV-6 Mutators<br/>(Upfront Precondition Checks, Fail-Closed SimError)"]
    Dyn --> Query["WorldState Delegating Queries &amp; Index<br/>(16x16 Viewport Chunks, O(1) Occupancy,<br/>Delegating Predicates, SHA-256 PRNG)"]
    Dyn --> Hash["Canonical Binary SHA-256 Hasher<br/>&amp; WorldDynamicState Checkpoint Serde"]
    DTO["Cross-Language Wire DTOs (opt-in codegen)<br/>(TurnAction, DomainEvent, MemoryEnvelope, RoleTopology)"] --> Xtask["crates/xtask -&gt; packages/protocol-types<br/>(JSON Schema 2020-12 + ESM TS, zero bigint)"]
```

**Workspace, Feature Isolation & Brownfield Preservation (`RSK-039`, `RSK-079`, `RSK-123`, `RSK-124`):**
* Root `Cargo.toml` adds `"crates/sim_core"` to both `members` and `default-members`, keeping `crates/xtask` excluded from `default-members` so `codegen` dependencies never unify into normal or `wasm32` builds.
* `crates/sim_core/Cargo.toml` defines `default = []` (pure Rust, `wasm32`-clean: depends strictly on `scenario_schema`, `serde`, `serde_json`, `sha2`, `thiserror`; zero C `*-sys` crates, zero `schemars`/`ts-rs`) and opt-in `codegen = ["scenario_schema/codegen", "dep:schemars", "dep:ts-rs"]` enabled solely by `crates/xtask`.
* `crates/sim_core/src/lib.rs` enforces `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]` (`RSK-123`, `REV-003`), with `[target.'cfg(target_arch = "wasm32")'.dev-dependencies]` for `wasm-bindgen` and `wasm-bindgen-test` (`REV-056`).
* **Additive Brownfield Extension in `crates/scenario_schema` (`INV-7`):**
  * `validate.rs` & `lib.rs`: Strictly additive, read-only `pub fn validate_canonical_bundle(bundle: &ScenarioBundle) -> Result<(), ScenarioError>` (reusing Cut 1's immutable domain validators plus complete read-only canonical-normalization checks) and `pub fn is_valid_key_string(value: &str) -> bool` (reused by `decision_flags` key hygiene).
  * Opt-in `#[cfg_attr(feature = "codegen", ...)]` (`schemars::JsonSchema` + `ts_rs::TS`, without `#[ts(export)]`) added **strictly** to types referenced by the 5 Cut 2 (`sim_core`) root DTOs (`AssetManifest`, `TurnAction`, `DomainEvent`, `MemoryEnvelope`, `RoleTopology`):
    * `types/mod.rs`: `HexCoord`, `NationId`, and the 15 referenced `*Id` newtypes (`SideId`, `MajorPowerId`, `MinorNationId`, `UnitTypeId`, `CommandNodeId`, `UnitId`, `ShipId`, `TaskForceId`, `AirWingId`, `ConvoyRouteId`, `TechTrackId`, `EventId`, `DecisionOptionId`, `StageId`, `RoleId`) using `#[cfg_attr(feature = "codegen", ts(as = "String"))]` / manual `impl ts_rs::TS` (`export type <Name> = string;`) and JSON Schema `type: "string"` with regex `pattern: "^[a-z][a-z0-9_-]{0,63}$"`.
    * `types/factions.rs`: `PlayableSide`, `RoleArchetype`, `StaffStagePhase`, `StaffStageDef`, `RoleBindingDef`.
    * Unreferenced types (`types/map.rs`, `types/oob.rs::CommandNodeKind`, `NavalShipClass`, `HexId`, `MaterialId`, `WeatherZoneId`, `SeaZoneId`, `AttachmentId`) defer `codegen` derives to Cut 3 (`fog_of_war`), preserving 100% of default/`wasm32`/`cli` builds, `ScenarioBundleHash`, and Cut 1 (`scenario_schema`) `AssetManifest` outputs (§2.5 `INV-7`).

### 2.2 Public Library API, Constants, Re-Exports & Error Taxonomy

#### Constants & Re-Exports (Single Normative Source; `RSK-051`)
* **Owned Constants (`crates/sim_core`):**
  * `pub const MEMORY_SCHEMA_VERSION: &str = "1.0";` (exact-match v1 per `RSK-077`)
  * `pub const CHUNK_SIZE: u16 = 16;` (`CINV-8`, `RSK-019`)
  * `pub const BPS_SCALE: u16 = 10_000;` (`10_000` basis points = 100%)
  * `pub const MAX_VETERANCY_XP: u32 = 10_000;` (`RSK-024`)
  * `pub const MAX_JS_SAFE_INT: i64 = (1_i64 << 53) - 1;` (`9_007_199_254_740_991`; JSON-safe TS `number` ceiling)
  * `pub const MAX_MEMORY_PAYLOAD_BYTES: u32 = 4 * 1024 * 1024;` (4 MiB envelope cap)
* **Re-Exported from `scenario_schema`:**
  * Constants: `SCHEMA_VERSION`, `RULESET_VERSION`, `CANONICAL_HASH_VERSION`, `DEFAULT_MATERIAL_ID`, `MAX_HEX_COUNT`, `MAX_STAFF_STAGES`, `MAX_THEATERS_PER_POWER`, `MAX_MAJOR_POWERS`, `MAX_TECH_AFFINITY_BPS`.
  * All 19 validated `*Id` newtypes: `MaterialId`, `WeatherZoneId`, `SeaZoneId`, `SideId`, `MajorPowerId`, `MinorNationId`, `UnitTypeId`, `CommandNodeId`, `UnitId`, `ShipId`, `TaskForceId`, `AirWingId`, `AttachmentId`, `ConvoyRouteId`, `TechTrackId`, `EventId`, `DecisionOptionId`, `StageId`, `RoleId`.
  * Map type alias: `MaterialMap`.
  * Core geometry, map/economy/unit/event defs, factions, and topology: `HexCoord`, `HexId`, `HexDir`, `NationId`, `PlayableSide`, `SideDef`, `MajorPowerDef`, `MinorNationDef`, `InitialAlignment`, `TerrainType`, `Season`, `WeatherState`, `WeatherSpec`, `WeatherZoneDef`, `SeaZoneDef`, `UnitTypesSpec`, `GroundUnitTypeDef`, `NavalShipTypeDef`, `AirWingTypeDef`, `NavalShipClass`, `FactoryRules`, `DepositDef`, `ConvoyRouteDef`, `TechSpec`, `TechTrackDef`, `TechTierModifiers`, `EventsSpec`, `DeclarativeEventDef`, `DecisionSpec`, `DecisionOptionDef`, `ConditionExpr`, `EventEffect`, `MobilizationUnitDef`, `RoleArchetype`, `StaffStagePhase`, `StaffStageDef`, `RoleBindingDef`, `CommandNodeKind`, `CalendarSpec`, `ScenarioMeta`, `ScenarioBundle`, `ScenarioBundleHash`, `odd_q_neighbors`.

#### Closed Error Taxonomy (`SimError` / `SimErrorCode`)
All constructors, mutators, checked math helpers, checkpoint loaders, deserializers, and envelope verifiers return `Result<T, SimError>` with zero panics (`RSK-123`) and fixed static error templates (zero reflection of unvalidated strings):

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SimErrorCode {
    InvalidScenario,
    VersionMismatch,
    OutOfBounds,
    InvalidTerrain,
    UnknownEntity,
    DuplicateEntity,
    HexOccupied,
    ShipConservationViolation,
    CommandTreeViolation,
    RoleTopologyViolation,
    TheaterLimitExceeded,
    ImmutableSideViolation,
    BelligerentRequired,
    InvalidStateTransition,
    IntegerOverflow,
    InvalidSafeInteger,
    DigestMismatch,
    PayloadTooLarge,
    SerializationError,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
pub struct SimError {
    pub code: SimErrorCode,
    pub message: &'static str,
}
```

#### Core Public Function & Method Signatures

```rust
// Construction, checkpointing, hashing, structural auditing & read accessors
impl WorldState {
    pub fn from_scenario(bundle: ScenarioBundle, match_seed: u64) -> Result<Self, SimError>;
    pub fn from_static_scenario(static_scenario: Arc<StaticScenario>, match_seed: u64) -> Result<Self, SimError>;
    pub fn from_checkpoint(static_scenario: Arc<StaticScenario>, dynamic_state: WorldDynamicState) -> Result<Self, SimError>;
    pub fn static_scenario(&self) -> &Arc<StaticScenario>;
    pub fn to_dynamic_state(&self) -> WorldDynamicState;
    /// Delegates directly to `compute_world_state_hash(self)`.
    pub fn compute_hash(&self) -> WorldStateHash;
    pub fn verify_cinv6(&self) -> Result<(), SimError>;
    pub fn role_topology(&self) -> &RoleTopology;

    // Read-only domain & lookup accessors
    pub fn turn_meta(&self) -> &TurnMetaState;
    pub fn hexes(&self) -> &[HexDynamicState];
    pub fn hex_dynamic(&self, hex: HexId) -> Result<&HexDynamicState, SimError>;
    pub fn entities(&self) -> &EntityState;
    pub fn economy(&self) -> &EconomyState;
    pub fn diplomacy_weather(&self) -> &DiplomacyWeatherState;
    pub fn transient_reveals(&self) -> &BTreeMap<SideId, BTreeSet<HexId>>;
    pub fn nation_for_slot(&self, slot: NationSlot) -> Result<&NationId, SimError>;
    pub fn controlling_major_power(&self, nation: &NationId) -> Result<Option<MajorPowerId>, SimError>;
    pub fn hex_id(&self, coord: HexCoord) -> Result<HexId, SimError>;
    pub fn hex_coord(&self, hex: HexId) -> Result<HexCoord, SimError>;
    pub fn active_power(&self) -> &MajorPowerId;
    pub fn active_side(&self) -> PlayableSide;

    // Sequence & deterministic ID allocators (forward-only; fail closed with zero state mutation on overflow)
    pub fn advance_action_seq(&mut self) -> Result<u64, SimError>;
    pub fn allocate_unit_id(&mut self) -> Result<UnitId, SimError>;
    pub fn allocate_ship_id(&mut self) -> Result<ShipId, SimError>;
    pub fn allocate_task_force_id(&mut self) -> Result<TaskForceId, SimError>;
    pub fn allocate_air_wing_id(&mut self) -> Result<AirWingId, SimError>;

    // Forward-only CINV-6 and Shared-Field mutators (preconditions checked upfront before any write).
    // Note: Non-optional `has_acted: bool` performs unconditional assignment (`entity.has_acted = has_acted`);
    // `has_acted` turn-action eligibility gating belongs to upstream domain validators rather than low-level `sim_core` mutators.
    // `None` on `refit_tier: Option<u8>` and `mark_acted: Option<bool>` leaves the existing field value unchanged
    // (in contrast to `None` on `set_air_wing_directive`, `set_task_force_convoy_mission`, and `set_hex_owner`, which clears to `None`).
    pub fn spawn_ground_unit(&mut self, unit_id: UnitId, state: GroundUnitState) -> Result<(), SimError>;
    pub fn move_ground_unit(&mut self, unit_id: &UnitId, dest_hex: HexId, remaining_mp: u8, has_acted: bool) -> Result<(), SimError>;
    pub fn set_ground_unit_mp_and_acted(&mut self, unit_id: &UnitId, movement_points_remaining: u8, has_acted: bool) -> Result<(), SimError>;
    pub fn embark_ground_unit(&mut self, unit_id: &UnitId, task_force_id: &TaskForceId) -> Result<(), SimError>;
    pub fn disembark_ground_unit(&mut self, unit_id: &UnitId, dest_hex: HexId) -> Result<(), SimError>;
    pub fn entrench_ground_unit(&mut self, unit_id: &UnitId, entrenchment: u8, has_acted: bool) -> Result<(), SimError>;
    pub fn set_ground_unit_strength_and_xp(&mut self, unit_id: &UnitId, strength_bps: u16, veterancy: VeterancyXp, refit_tier: Option<u8>, mark_acted: Option<bool>) -> Result<(), SimError>;
    pub fn destroy_ground_unit(&mut self, unit_id: &UnitId) -> Result<(), SimError>;

    pub fn add_field_hq(&mut self, node_id: CommandNodeId, major_power_id: MajorPowerId, parent_theater_id: CommandNodeId, hex: HexId) -> Result<(), SimError>;
    pub fn move_field_hq(&mut self, node_id: &CommandNodeId, dest_hex: HexId) -> Result<(), SimError>;
    pub fn remove_field_hq(&mut self, node_id: &CommandNodeId) -> Result<(), SimError>;

    pub fn add_port_ship(&mut self, ship_id: ShipId, ship: PortShipState) -> Result<(), SimError>;
    pub fn relocate_port_ship(&mut self, ship_id: &ShipId, dest_port_hex: HexId) -> Result<(), SimError>;
    pub fn set_port_ship_hp_and_xp(&mut self, ship_id: &ShipId, hp_bps: u16, veterancy: VeterancyXp, refit_tier: Option<u8>) -> Result<(), SimError>;
    pub fn remove_port_ship(&mut self, ship_id: &ShipId) -> Result<PortShipState, SimError>;

    pub fn assemble_task_force(&mut self, task_force_id: TaskForceId, owner_nation: NationId, command_node_id: CommandNodeId, sea_hex: HexId, ship_ids: &[ShipId]) -> Result<(), SimError>;
    pub fn move_task_force(&mut self, task_force_id: &TaskForceId, dest_sea_hex: HexId, remaining_mp: u8, has_acted: bool) -> Result<(), SimError>;
    pub fn set_task_force_mp_and_acted(&mut self, task_force_id: &TaskForceId, movement_points_remaining: u8, has_acted: bool) -> Result<(), SimError>;
    pub fn set_task_force_ship_hp_and_xp(&mut self, task_force_id: &TaskForceId, ship_id: &ShipId, hp_bps: u16, veterancy: VeterancyXp, refit_tier: Option<u8>) -> Result<(), SimError>;
    pub fn disband_task_force(&mut self, task_force_id: &TaskForceId, port_hex: HexId) -> Result<(), SimError>;
    pub fn sink_ships_in_task_force(&mut self, task_force_id: &TaskForceId, sunk_ship_ids: &BTreeSet<ShipId>) -> Result<Vec<UnitId>, SimError>;
    pub fn destroy_task_force(&mut self, task_force_id: &TaskForceId) -> Result<Vec<UnitId>, SimError>;
    pub fn set_task_force_convoy_mission(&mut self, task_force_id: &TaskForceId, mission: Option<ConvoyMissionAssignment>) -> Result<(), SimError>;

    pub fn add_air_wing(&mut self, air_wing_id: AirWingId, state: AirWingState) -> Result<(), SimError>;
    pub fn rebase_air_wing(&mut self, air_wing_id: &AirWingId, dest_airfield_hex: HexId, has_acted: bool) -> Result<(), SimError>;
    pub fn set_air_wing_directive(&mut self, air_wing_id: &AirWingId, directive: Option<ActiveAirDirective>, has_acted: bool) -> Result<(), SimError>;
    pub fn set_air_wing_strength_and_xp(&mut self, air_wing_id: &AirWingId, strength_bps: u16, veterancy: VeterancyXp, refit_tier: Option<u8>, mark_acted: Option<bool>) -> Result<(), SimError>;
    pub fn destroy_air_wing(&mut self, air_wing_id: &AirWingId) -> Result<(), SimError>;

    pub fn add_fixed_attachment(&mut self, attachment: FixedAttachmentState) -> Result<(), SimError>;
    pub fn remove_fixed_attachment(&mut self, attachment_id: &AttachmentId) -> Result<FixedAttachmentState, SimError>;
    pub fn reassign_command(&mut self, target: CommandableEntityRef, new_command_node_id: CommandNodeId) -> Result<(), SimError>;

    pub fn set_hex_owner(&mut self, hex: HexId, owner: Option<NationId>) -> Result<(), SimError>;
    pub fn set_hex_factories(&mut self, hex: HexId, civilian_factories: u16, military_factories: u16) -> Result<(), SimError>;
    pub fn set_hex_mine_developed(&mut self, hex: HexId, developed: bool) -> Result<(), SimError>;
    pub fn set_hex_fort_level(&mut self, hex: HexId, fort_level: u8) -> Result<(), SimError>;
    pub fn set_hex_infra_damage(&mut self, hex: HexId, infra_damage: u16) -> Result<(), SimError>;
    pub fn set_hex_supply_level(&mut self, hex: HexId, supply_level: u16) -> Result<(), SimError>;
    pub fn set_hex_air_interdiction(&mut self, hex: HexId, air_interdiction: u16) -> Result<(), SimError>;

    pub fn set_power_economy(&mut self, power: &MajorPowerId, state: PowerEconomyState) -> Result<(), SimError>;
    pub fn advance_unlocked_tech_tier(&mut self, power: &MajorPowerId, track: &TechTrackId, new_tier: u8) -> Result<(), SimError>;
    pub fn set_tech_progress_ic(&mut self, power: &MajorPowerId, track: &TechTrackId, progress_ic: i64) -> Result<(), SimError>;
    pub fn set_production_queue(&mut self, power: &MajorPowerId, queue: Vec<ProductionQueueItem>) -> Result<(), SimError>;
    pub fn set_convoy_interdiction_bps(&mut self, route_id: &ConvoyRouteId, interdiction_bps: u16) -> Result<(), SimError>;

    pub fn set_weather_zone_state(&mut self, zone_id: &WeatherZoneId, weather: WeatherState) -> Result<(), SimError>;
    pub fn set_nation_belligerent_true(&mut self, nation: &NationId) -> Result<(), SimError>;
    pub fn set_nation_morale_bps(&mut self, nation: &NationId, morale_bps: u16) -> Result<(), SimError>;
    pub fn set_nation_mobilization_bps(&mut self, nation: &NationId, mobilization_bps: u16) -> Result<(), SimError>;
    pub fn set_minor_alignment(&mut self, minor_id: &MinorNationId, alignment: Option<InitialAlignment>) -> Result<(), SimError>;
    pub fn capitulate_nation(&mut self, nation: &NationId) -> Result<(), SimError>;
    pub fn align_or_spawn_minor_nation(&mut self, minor_id: &MinorNationId, controlling_major_power: &MajorPowerId, target_command_node: Option<CommandNodeId>) -> Result<CommandNodeId, SimError>;
    pub fn transfer_minor_control(&mut self, minor_id: &MinorNationId, new_controlling_major_power: &MajorPowerId, target_command_node: Option<CommandNodeId>) -> Result<CommandNodeId, SimError>;
    pub fn set_decision_flag(&mut self, flag: &str, value: bool) -> Result<(), SimError>;
    pub fn mark_one_shot_event_fired(&mut self, event_id: &EventId) -> Result<(), SimError>;
    pub fn set_pending_decision(&mut self, event_id: EventId, power: MajorPowerId) -> Result<(), SimError>;
    pub fn clear_pending_decision(&mut self, event_id: &EventId) -> Result<(), SimError>;

    pub fn set_combat_support(&mut self, support: CombatSupportInput) -> Result<(), SimError>;
    pub fn clear_combat_support(&mut self);
    pub fn apply_transient_reveals(&mut self, side: &SideId, hexes: &[HexId]) -> Result<(), SimError>;
    pub fn clear_transient_reveals(&mut self, side: &SideId) -> Result<(), SimError>;
    pub fn advance_turn(&mut self, next_turn: u32, next_active_side: PlayableSide, next_active_power: MajorPowerId) -> Result<(), SimError>;
    pub fn refresh_power_turn_readiness(&mut self, power: &MajorPowerId) -> Result<(), SimError>;
    pub fn set_victor(&mut self, victor: PlayableSide) -> Result<(), SimError>;

    // Ground-truth occupancy, viewport chunks & thin delegating convenience wrappers (CINV-2, CINV-8, RSK-048, RSK-121)
    // Error semantics: ID/hex queries return Result<_, SimError> (UnknownEntity / OutOfBounds / InvalidStateTransition) on invalid IDs;
    // only simple membership/bounds queries (are_sea_zones_adjacent, ground_unit_at*, query_viewport_chunks) return false/None/empty.
    // FowView-only callers MUST use StaticScenario::* and DiplomaticStatusView (§2.3.5).
    pub fn ground_unit_at(&self, hex: HexId) -> Option<&UnitId>;
    pub fn ground_unit_at_coord(&self, coord: HexCoord) -> Option<&UnitId>;
    pub fn query_viewport_chunks(&self, rect: HexRect) -> ViewportChunkQuery;
    pub fn can_attack_or_raid(&self, actor: &MajorPowerId, target: &NationId) -> Result<bool, SimError>;
    pub fn can_share_friendly_access(&self, actor: &MajorPowerId, territory_owner: &NationId) -> Result<bool, SimError>;
    pub fn is_in_enemy_zoc(&self, hex: HexId, moving_power: &MajorPowerId) -> Result<bool, SimError>;
    pub fn is_hex_in_airfield_range(&self, airfield_hex: HexId, target_hex: HexId, owner_power: &MajorPowerId, air_wing_type_id: &UnitTypeId) -> Result<bool, SimError>;
    pub fn are_sea_zones_adjacent(&self, a: &SeaZoneId, b: &SeaZoneId) -> bool;
    pub fn port_adjacent_sea_zones(&self, port_hex: HexId) -> Result<BTreeSet<SeaZoneId>, SimError>;
    pub fn convoy_route_sea_zones(&self, route_id: &ConvoyRouteId) -> Result<&[SeaZoneId], SimError>;
    pub fn unlocked_tech_tier(&self, power: &MajorPowerId, track: &TechTrackId) -> Result<u8, SimError>;
    pub fn effective_tech_modifiers(&self, power: &MajorPowerId, track: &TechTrackId) -> Result<TechTierModifiers, SimError>;
    pub fn effective_ground_stats(&self, power: &MajorPowerId, unit_type_id: &UnitTypeId) -> Result<EffectiveGroundStats, SimError>;
    pub fn effective_naval_stats(&self, power: &MajorPowerId, unit_type_id: &UnitTypeId) -> Result<EffectiveNavalStats, SimError>;
    pub fn effective_air_stats(&self, power: &MajorPowerId, unit_type_id: &UnitTypeId) -> Result<EffectiveAirStats, SimError>;
    pub fn effective_ic_efficiency_bps(&self, power: &MajorPowerId) -> Result<i32, SimError>;
}

// Immutable static scenario constructor, read-only accessors & FowView-safe kernels (zero WorldState dependency)
impl StaticScenario {
    pub fn from_bundle(bundle: ScenarioBundle) -> Result<Arc<StaticScenario>, SimError>;
    pub fn bundle_hash(&self) -> ScenarioBundleHash;
    pub fn meta(&self) -> &ScenarioMeta;
    pub fn map_width(&self) -> u16;
    pub fn map_height(&self) -> u16;
    pub fn chunk_cols(&self) -> u16;
    pub fn chunk_rows(&self) -> u16;
    pub fn sides(&self) -> &BTreeMap<SideId, SideDef>;
    pub fn nation_table(&self) -> &[NationId];
    pub fn weather_zone_table(&self) -> &[WeatherZoneId];
    pub fn sea_zone_table(&self) -> &[SeaZoneId];
    pub fn static_hex(&self, hex: HexId) -> Result<&StaticHex, SimError>;
    pub fn static_hexes(&self) -> &[StaticHex];
    pub fn city_name(&self, hex: HexId) -> Option<&str>;
    pub fn city_names(&self) -> &BTreeMap<HexId, String>;
    pub fn major_power_defs(&self) -> &BTreeMap<MajorPowerId, MajorPowerDef>;
    pub fn minor_nation_defs(&self) -> &BTreeMap<MinorNationId, MinorNationDef>;
    pub fn sea_zones(&self) -> &BTreeMap<SeaZoneId, SeaZoneDef>;
    pub fn weather(&self) -> &WeatherSpec;
    pub fn unit_types(&self) -> &UnitTypesSpec;
    pub fn economy_rules(&self) -> &FactoryRules;
    pub fn deposit_hexes(&self) -> &BTreeMap<HexId, DepositDef>;
    pub fn convoy_routes(&self) -> &BTreeMap<ConvoyRouteId, ConvoyRouteDef>;
    pub fn tech(&self) -> &TechSpec;
    pub fn events(&self) -> &EventsSpec;
    pub fn minor_mobilization_forces(&self) -> &BTreeMap<MinorNationId, Vec<MobilizationUnitDef>>;
    pub fn staff_cycle(&self) -> &[StaffStageDef];
    pub fn nation_for_slot(&self, slot: NationSlot) -> Result<&NationId, SimError>;
    pub fn weather_zone_for_slot(&self, slot: WeatherZoneSlot) -> Result<&WeatherZoneId, SimError>;
    pub fn sea_zone_for_slot(&self, slot: SeaZoneSlot) -> Result<&SeaZoneId, SimError>;
    pub fn hex_id(&self, coord: HexCoord) -> Result<HexId, SimError>;
    pub fn hex_coord(&self, hex: HexId) -> Result<HexCoord, SimError>;

    pub fn are_sea_zones_adjacent(&self, a: &SeaZoneId, b: &SeaZoneId) -> bool;
    pub fn port_adjacent_sea_zones(&self, port_hex: HexId) -> Result<BTreeSet<SeaZoneId>, SimError>;
    pub fn convoy_route_sea_zones(&self, route_id: &ConvoyRouteId) -> Result<&[SeaZoneId], SimError>;
    pub fn is_hex_in_airfield_range(&self, airfield_hex: HexId, target_hex: HexId, air_wing_type_id: &UnitTypeId, tier: u8) -> Result<bool, SimError>;
    pub fn is_in_enemy_zoc<F>(&self, hex: HexId, is_hostile_ground_at: F) -> Result<bool, SimError> where F: FnMut(HexId) -> bool;
    pub fn effective_tech_modifiers(&self, track: &TechTrackId, tier: u8) -> Result<TechTierModifiers, SimError>;
    pub fn effective_ground_stats(&self, unit_type_id: &UnitTypeId, tier: u8) -> Result<EffectiveGroundStats, SimError>;
    pub fn effective_naval_stats(&self, unit_type_id: &UnitTypeId, tier: u8) -> Result<EffectiveNavalStats, SimError>;
    pub fn effective_air_stats(&self, unit_type_id: &UnitTypeId, tier: u8) -> Result<EffectiveAirStats, SimError>;
    pub fn effective_ic_efficiency_bps(&self, unlocked_tiers: &BTreeMap<TechTrackId, u8>) -> Result<i32, SimError>;
}

impl StaticHex {
    pub const fn has_river(self, dir: HexDir) -> bool;
    pub const fn has_strait(self, dir: HexDir) -> bool;
}

// Read-only diplomatic lookup trait & predicates for FowView-safe belligerent checks
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NationDiplomaticStatus {
    pub side_id: SideId,
    pub belligerent: bool,
    pub capitulated: bool,
    pub spawned: bool,
    pub controlling_major_power: Option<MajorPowerId>,
}

pub trait DiplomaticStatusView {
    fn nation_diplomatic_status(&self, nation: &NationId) -> Option<NationDiplomaticStatus>;
}

pub fn can_attack_or_raid(diplomacy: &impl DiplomaticStatusView, actor: &MajorPowerId, target: &NationId) -> Result<bool, SimError>;
pub fn can_share_friendly_access(diplomacy: &impl DiplomaticStatusView, actor: &MajorPowerId, territory_owner: &NationId) -> Result<bool, SimError>;

// Domain-separated stateless SHA-256 counter PRNG (CINV-1, RSK-097, RSK-122)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct SimPhaseId(pub u16); // Reserved numeric ranges: 0..100 sim_core/fog_of_war, 100..200 ground_and_supply, 200..300 economy_and_production, 300..400 campaign_and_events, 400..500 naval_and_air_ops, 500..600 turn_engine

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum SimDomainId {
    Ground = 0,
    Economy = 1,
    Campaign = 2,
    NavalAir = 3,
    TurnEngine = 4,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntityRngKey {
    Unit(UnitId),
    GroundCombat { attacker: UnitId, defender: UnitId },
    TechResearch { major_power: MajorPowerId, tech_track: TechTrackId },
    WeatherZone(WeatherZoneId),
    SeaZone(SeaZoneId),
    TaskForce(TaskForceId),
    AirWing(AirWingId),
    Ship(ShipId),
    NavalEngagement { attacker: TaskForceId, defender: TaskForceId },
    AirEngagement { attacker: AirWingId, defender: AirWingId },
    ConvoyRoute(ConvoyRouteId),
    AirSector { hex: HexId, side: SideId },
    Event(EventId),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SimRngKey {
    pub match_seed: u64,
    pub turn: u32,
    pub phase_id: SimPhaseId,
    pub domain_id: SimDomainId,
    pub entity_key: EntityRngKey,
    pub action_seq: u64,
}

impl SimRngKey {
    pub fn draw_bytes(&self, draw_idx: u32) -> [u8; 32];
    pub fn draw_u64(&self, draw_idx: u32) -> u64;
    pub fn draw_bounded_u64(&self, bound: u64, draw_idx: &mut u32) -> Result<u64, SimError>;
    pub fn draw_bps(&self, draw_idx: &mut u32) -> Result<u16, SimError>;
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AiRngKey {
    pub match_seed: u64,
    pub turn: u32,
    pub major_power_id: MajorPowerId,
    pub role_id: RoleId,
    pub ai_step_seq: u64,
}

impl AiRngKey {
    pub fn draw_bytes(&self, draw_idx: u32) -> [u8; 32];
    pub fn draw_u64(&self, draw_idx: u32) -> u64;
    pub fn draw_bounded_u64(&self, bound: u64, draw_idx: &mut u32) -> Result<u64, SimError>;
    pub fn draw_bps(&self, draw_idx: &mut u32) -> Result<u16, SimError>;
}

// Checked integer math, MaterialMap, VeterancyXp & SafeI64 helpers
impl SafeI64 {
    pub fn new(value: i64) -> Result<Self, SimError>;
    pub const fn get(self) -> i64;
}

impl VeterancyXp {
    pub const ZERO: Self;
    pub fn new(xp: u32) -> Result<Self, SimError>;
    pub const fn get(self) -> u32;
    pub const fn tier(self) -> VeterancyTier;
    pub const fn gain(self, delta: u32) -> Self;
    pub fn dilute_with_replacements(self, current_strength_bps: u16, added_strength_bps: u16, replacement_xp: Self) -> Result<Self, SimError>;
}

pub fn material_amount(map: &MaterialMap, id: &MaterialId) -> i64;
pub fn normalize_material_map(map: &mut MaterialMap) -> Result<(), SimError>;
pub fn checked_add_materials(dst: &mut MaterialMap, delta: &MaterialMap) -> Result<(), SimError>;
pub fn checked_sub_materials(dst: &mut MaterialMap, delta: &MaterialMap) -> Result<(), SimError>;
pub fn scale_bps_i64(value: i64, bps: i32) -> Result<i64, SimError>;
pub fn scale_bps_u32(value: u32, bps: u32) -> Result<u32, SimError>;
pub fn apply_modifier_bps_u16(base: u16, modifier_bps: i32) -> Result<u16, SimError>;

// MemoryEnvelope verification & non-reflecting wire DTO deserializers
impl MemoryEnvelope {
    pub fn compute_payload_digest(payload_utf8: &str) -> DigestHex;
    pub fn seal(side_id: SideId, major_power_id: MajorPowerId, turn_updated: u32, bank_kind: MemoryBankKind, payload_utf8: String) -> Result<Self, SimError>;
    pub fn verify(&self) -> Result<(), SimError>;
    pub fn from_verified_json(raw_json: &str) -> Result<Self, SimError>;
    pub fn verify_for_owner(&self, diplomacy: &impl DiplomaticStatusView, expected_power: &MajorPowerId, expected_bank: MemoryBankKind) -> Result<(), SimError>;
    pub fn verify_for_world(&self, state: &WorldState, expected_power: &MajorPowerId, expected_bank: MemoryBankKind) -> Result<(), SimError>;
}

// Non-reflecting JSON deserialization (maps serde_json::Error to SimErrorCode::SerializationError)
impl TurnAction { pub fn from_json_str(raw: &str) -> Result<Self, SimError>; }
impl DomainEvent { pub fn from_json_str(raw: &str) -> Result<Self, SimError>; }
impl RoleTopology { pub fn from_json_str(raw: &str) -> Result<Self, SimError>; }
impl WorldDynamicState { pub fn from_json_str(raw: &str) -> Result<Self, SimError>; }

// Pure standalone helpers
pub fn compute_world_state_hash(state: &WorldState) -> WorldStateHash;
pub fn hex_distance(a: HexCoord, b: HexCoord) -> u32;
```

### 2.3 Core Data Models & Cross-Domain Contracts

**Fail-Closed Schema Rule:** Every deserialized wire or checkpoint struct enforces `#[serde(deny_unknown_fields)]`, zero raw floats (`f32`/`f64`), zero platform-width integers (`usize`/`isize`), and canonical `BTreeMap`/`BTreeSet` maps. Any unknown field, out-of-range numeric/bps value, invalid slug, non-safe 64-bit wire integer (`|v| > MAX_JS_SAFE_INT`), or version mismatch fails closed with `SimError` and zero state mutation.

#### 1. `StaticScenario`, `WorldState` & `WorldDynamicState` (`CINV-1`)
* **`StaticScenario`** (immutable `Arc`-shared substrate constructed once in `StaticScenario::from_bundle` / `WorldState::from_scenario`):
  * **Identity & Map Dimensions:** `bundle_hash: ScenarioBundleHash`, `meta: ScenarioMeta`, `map_width: u16`, `map_height: u16`, `chunk_cols: u16`, `chunk_rows: u16`.
  * **Interning Tables & Sparse Text:** Canonical sorted `nation_table: Vec<NationId>` (`NationSlot(pub u16)`), `weather_zone_table: Vec<WeatherZoneId>` (`WeatherZoneSlot(pub u16)`), `sea_zone_table: Vec<SeaZoneId>` (`SeaZoneSlot(pub u16)`), and sparse `city_names: BTreeMap<HexId, String>`.
  * **Flat `Copy` Hex Arena (`static_hexes: Vec<StaticHex>`):** ~16 bytes/hex with zero per-hex heap allocations: `pub terrain: TerrainType`, `pub weather_zone: WeatherZoneSlot`, `pub sea_zone: Option<SeaZoneSlot>`, `pub victory_points: u16`, `pub port_level: u8`, `pub airfield_level: u8`, `pub depot_level: u8`, `pub base_fort_level: u8`, `pub rail: bool`, `pub road: bool`, `pub river_mask: u8`, `pub strait_mask: u8` (6-bit masks pinned to `1 << i` in `HexDir::ALL` order: `N = 0, NE = 1, SE = 2, S = 3, SW = 4, NW = 5`; queried via `StaticHex::{has_river, has_strait}`).
  * **Static Definitions & Chunk Index:** Immutable `sides: BTreeMap<SideId, SideDef>`, `major_power_defs: BTreeMap<MajorPowerId, MajorPowerDef>` (retaining `capitulation_threshold_bps` and initial defaults), `minor_nation_defs: BTreeMap<MinorNationId, MinorNationDef>` (retaining `capitulation_threshold_bps` and `spawnable_midgame`), `sea_zones`, `weather`, `unit_types`, `economy_rules`, `deposit_hexes`, `convoy_routes`, `tech`, `events`, `minor_mobilization_forces`, `staff_cycle: Vec<StaffStageDef>`, and `static_chunk_index: Vec<StaticChunkData>` (per-`16x16`-chunk `weather_zones`, `sea_zones`, and `convoy_routes`).
  * **Crate-Private Turn-0 Seed (`pub(crate) initial_turn_setup`):** Compact, sparse seed struct built once inside `StaticScenario::from_bundle` containing strictly: (1) sparse non-default hex dynamic overrides (`HexId`, `Option<NationSlot>`, `civilian_factories`, `military_factories` — never a dense `MAX_HEX_COUNT` `Vec`); (2) Turn-0 `OobSpec` command nodes and active placements; (3) `initial_power_roles: BTreeMap<MajorPowerId, BTreeMap<RoleId, RoleBindingDef>>`; (4) `initial_stockpiles: BTreeMap<MajorPowerId, NationEconomyInit>`; and (5) precomputed `initial_next_entity_seq: u64`. `StaticScenario` exposes zero public accessors for `initial_turn_setup` (protecting `CINV-2` `&StaticScenario` callers), and `WorldState::from_scenario` delegates `StaticScenario::from_bundle(bundle) -> WorldState::from_static_scenario`.
* **`WorldState` Owned Dynamic Fields & Derived Caches** (plain owned crate-private fields—zero rollback or copy-on-write [CoW] bucket wrappers; all writes route forward-only through §2.4 `CINV-6` mutators):
  * `turn_meta: TurnMetaState { pub match_seed: u64, pub turn: u32, pub active_side: PlayableSide, pub active_power: MajorPowerId, pub action_seq: u64, pub next_entity_seq: u64, pub victor: Option<PlayableSide>, pub combat_support: Option<CombatSupportInput> }` (`turn` 1-based; `active_power` validated to exist and belong to `active_side`; `action_seq` excluded from `FowView` per `CINV-2`/`RSK-122`).
  * `hexes: Vec<HexDynamicState>`: contiguous dense arena of `width * height` `Copy` entries: `pub owner: Option<NationSlot>`, `pub supply_level: u16`, `pub infra_damage: u16`, `pub air_interdiction: u16`, `pub fort_level: u8`, `pub civilian_factories: u16`, `pub military_factories: u16`, `pub mine_developed: bool`.
  * `entities: EntityState`: `pub command_nodes: BTreeMap<CommandNodeId, CommandNodeState>`, `pub power_roles: BTreeMap<MajorPowerId, BTreeMap<RoleId, RoleBindingDef>>` (canonical persisted role bindings), `pub ground_units: BTreeMap<UnitId, GroundUnitState>`, `pub port_ships: BTreeMap<ShipId, PortShipState>`, `pub task_forces: BTreeMap<TaskForceId, TaskForceState>`, `pub air_wings: BTreeMap<AirWingId, AirWingState>`, `pub fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentState>`.
  * `role_topology: RoleTopology`: derived cache on `WorldState` rebuilt deterministically from `StaticScenario::{staff_cycle, major_power_defs}` and `entities::{command_nodes, power_roles}` in `from_scenario`/`from_checkpoint` and refreshed in `align_or_spawn_minor_nation`/`transfer_minor_control` (excluded from `WorldDynamicState` serde and `WorldStateHash`).
  * `spatial_index: DynamicSpatialIndex` (derived in-memory cache maintained atomically by §2.4 mutators; excluded from `WorldDynamicState` serde and `WorldStateHash`; rebuilt deterministically in `from_checkpoint`):
    * `hex_ground_occupancy: Vec<Option<UnitSlot>>` (`UnitSlot(pub u32)` `Copy` 4-byte slot index into `unit_slots: Vec<Option<UnitId>>` for `O(1)` lookup) + `free_unit_slots: Vec<UnitSlot>` recycling stack.
    * `field_hq_subordinates: BTreeMap<CommandNodeId, BTreeSet<CommandableEntityRef>>` reverse index tracking **all** directly attached active entities across all four domains—explicitly including `GroundUnitLocation::Embarked` units—for atomic `move_field_hq` link refresh and `remove_field_hq` subordinate gating, plus `dynamic_chunk_index: Vec<DynamicChunkEntities>`: per-`16x16`-chunk sets of `ground_units`, `task_forces`, `air_wings`, `port_ships`, `field_hqs`, `fixed_attachments`, and rasterized spanning `command_links: BTreeSet<CommandLinkRef>` (`{ pub hq_id: CommandNodeId, pub subordinate: CommandableEntityRef }`) linking strictly on-map `FieldHq` nodes to directly attached on-map non-embarked subordinates.
  * `economy: EconomyState` (normalized per §2.4.2): `pub stockpiles: BTreeMap<MajorPowerId, PowerEconomyState>` (`PowerEconomyState { pub materials: MaterialMap, pub fuel: i64, pub manpower: i64, pub available_ic: i64, pub last_ic_headroom_bps: u16 }`), `pub unlocked_tech_tier: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, u8>>` (monotonic), `pub tech_progress_ic: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, i64>>`, `pub production_queue: BTreeMap<MajorPowerId, Vec<ProductionQueueItem>>`, `pub convoy_interdiction_bps: BTreeMap<ConvoyRouteId, u16>`.
  * `diplomacy_weather: DiplomacyWeatherState` (normalized per §2.4.2): `pub major_powers: BTreeMap<MajorPowerId, MajorPowerState>` (`MajorPowerState { pub side_id: SideId, pub belligerent: bool, pub capitulated: bool, pub morale_bps: u16, pub mobilization_bps: u16, pub capital_hex: HexId }`), `pub minor_nations: BTreeMap<MinorNationId, MinorNationState>` (`MinorNationState { pub side_id: SideId, pub controlling_major_power: Option<MajorPowerId>, pub default_command_node_id: Option<CommandNodeId>, pub belligerent: bool, pub capitulated: bool, pub spawned: bool, pub alignment: Option<InitialAlignment>, pub morale_bps: u16, pub mobilization_bps: u16, pub capital_hex: HexId }`), `pub weather_zones: BTreeMap<WeatherZoneId, WeatherState>`, `pub decision_flags: BTreeMap<String, bool>`, `pub fired_one_shot_events: BTreeSet<EventId>`, `pub pending_decisions: BTreeMap<EventId, MajorPowerId>`.
  * `transient_reveals: BTreeMap<SideId, BTreeSet<HexId>>`: per-side turn-cleared transient recon/contact reveal set (`RSK-057`, `RSK-069`, `RSK-121`; normalized per §2.4.2).
* **`WorldDynamicState` (Serializable Checkpoint Payload for Cut 12 `match_protocol`):**
  * Contains `pub bundle_hash: ScenarioBundleHash`, `pub nation_table: Vec<NationId>`, and the six canonical dynamic domains above (`pub turn_meta: TurnMetaState`, `pub hexes: Vec<HexDynamicState>`, `pub entities: EntityState`, `pub economy: EconomyState`, `pub diplomacy_weather: DiplomacyWeatherState`, `pub transient_reveals: BTreeMap<SideId, BTreeSet<HexId>>`)—excluding derived `spatial_index` and `role_topology`—deriving `Serialize`/`Deserialize` with `#[serde(deny_unknown_fields)]` for `from_checkpoint`.
* **Turn-1 `from_scenario` Initial Defaults:**
  * `turn = 1`, `active_side = PlayableSide::Allies`, `active_power` = lexicographically smallest `MajorPowerId` on `PlayableSide::Allies`, `action_seq = 0`, `next_entity_seq` seeded per §2.4.1 (`initial_turn_setup.initial_next_entity_seq`), `victor = None`, `combat_support = None`.
  * Per hex: baseline `owner`, `fort_level`, `civilian_factories`, and `military_factories` initialized from `MapBundle` / `hex_overrides` (`initial_turn_setup`), with `hex.supply_level = 0`, `hex.infra_damage = 0`, `hex.air_interdiction = 0`, `hex.mine_developed = deposit.starts_developed` (`false` if no deposit on hex).
  * Factions & Economy: `MinorNationState.spawned = !def.spawnable_midgame`; `stockpiles` seeded from `initial_turn_setup.initial_stockpiles`, `available_ic = 0`, `last_ic_headroom_bps = 0`, `convoy_interdiction_bps` populated with `0` for every declared `ConvoyRouteId`.
  * Units (from `initial_turn_setup`'s Turn-0 [initial scenario] Order of Battle [OOB]): `GroundUnitState.veterancy` from `placement.experience_bps`; naval and air `veterancy = VeterancyXp::ZERO`; `refit_tier` initialized from `tech.initial_tech_tiers` for the controlling `MajorPower` and `unit_type.tech_track` (absent = `0`); `entrenchment = 0`; `has_acted = false`; `GroundUnitState.movement_points_remaining` initialized to `effective_ground_stats(..., refit_tier).movement_points` and `TaskForceState.movement_points_remaining` initialized to the minimum `effective_naval_stats(..., ship.refit_tier).speed_knots` across `ships` from `StaticScenario`.

#### 2. Spatial, Tech & Entity Contract Structs
* **`ChunkId`, `HexRect` & `ViewportChunkQuery` (`CINV-8`):**
  * `#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)] pub struct ChunkId(pub u32);`
  * `HexRect { pub min_x: u16, pub min_y: u16, pub max_x: u16, pub max_y: u16 }` (inclusive bounds `min_x..=max_x`, `min_y..=max_y`).
  * `ViewportChunkQuery { pub chunk_ids: Vec<ChunkId>, pub ground_units: BTreeSet<UnitId>, pub task_forces: BTreeSet<TaskForceId>, pub air_wings: BTreeSet<AirWingId>, pub port_ships: BTreeSet<ShipId>, pub field_hqs: BTreeSet<CommandNodeId>, pub fixed_attachments: BTreeSet<AttachmentId>, pub command_links: BTreeSet<CommandLinkRef>, pub weather_zones: BTreeSet<WeatherZoneId>, pub sea_zones: BTreeSet<SeaZoneId>, pub convoy_routes: BTreeSet<ConvoyRouteId> }`.
* **Effective Tech-Adjusted Stat Structs:**
  * `EffectiveGroundStats { pub max_strength: u16, pub soft_attack: u16, pub hard_attack: u16, pub hardness_bps: u16, pub defense: u16, pub movement_points: u8, pub sensor_range: u8, pub supply_use: u16, pub fuel_use: u16 }`.
  * `EffectiveNavalStats { pub max_hp: u16, pub surface_attack: u16, pub anti_air: u16, pub asw: u16, pub armor: u16, pub speed_knots: u8, pub range_hexes: u16, pub sensor_range: u8, pub fuel_use: u16, pub ship_class: NavalShipClass, pub amphibious_capacity: u8 }` (`asw` = Anti-Submarine Warfare [ASW]).
  * `EffectiveAirStats { pub max_strength: u16, pub air_attack: u16, pub ground_attack: u16, pub naval_attack: u16, pub strategic_bombing: u16, pub defense: u16, pub range_hexes: u16, pub sensor_range: u8, pub fuel_use: u16 }`.
* **Canonical Entity & Queue Records:**
  * `GroundUnitLocation`: `LandHex { hex: HexId } | Embarked { task_force_id: TaskForceId }`.
  * `GroundUnitState { pub unit_type_id: UnitTypeId, pub owner_nation: NationId, pub command_node_id: CommandNodeId, pub location: GroundUnitLocation, pub strength_bps: u16, pub veterancy: VeterancyXp, pub entrenchment: u8, pub movement_points_remaining: u8, pub has_acted: bool, pub refit_tier: u8 }`.
  * `PortShipState { pub unit_type_id: UnitTypeId, pub owner_nation: NationId, pub command_node_id: CommandNodeId, pub port_hex: HexId, pub hp_bps: u16, pub veterancy: VeterancyXp, pub refit_tier: u8 }`.
  * `ShipRecord { pub unit_type_id: UnitTypeId, pub owner_nation: NationId, pub hp_bps: u16, pub veterancy: VeterancyXp, pub refit_tier: u8 }`.
  * `ConvoyMissionAssignment { pub route_id: ConvoyRouteId, pub mission: ActiveConvoyMissionKind }` (`ActiveConvoyMissionKind`: `Raid | Escort`, `#[serde(rename_all = "snake_case")]`, excluding `Clear` so idle is uniquely `None`).
  * `TaskForceState { pub owner_nation: NationId, pub command_node_id: CommandNodeId, pub sea_hex: HexId, pub ships: BTreeMap<ShipId, ShipRecord>, pub embarked_ground_units: BTreeSet<UnitId>, pub convoy_mission: Option<ConvoyMissionAssignment>, pub movement_points_remaining: u8, pub has_acted: bool }`.
  * `ActiveAirDirective { pub directive: ActiveAirDirectiveKind, pub target_hex: HexId, pub radius_hexes: u8 }` (`ActiveAirDirectiveKind`: `AirSuperiority | CloseAirSupport | Interdiction | StrategicBombing | ReconNavalPatrol`, `#[serde(rename_all = "snake_case")]`, excluding `StandDown` so idle is uniquely `None`).
  * `AirWingState { pub unit_type_id: UnitTypeId, pub owner_nation: NationId, pub command_node_id: CommandNodeId, pub airfield_hex: HexId, pub strength_bps: u16, pub veterancy: VeterancyXp, pub refit_tier: u8, pub directive: Option<ActiveAirDirective>, pub has_acted: bool }`.
  * `FixedAttachmentState { pub id: AttachmentId, pub owner_power: MajorPowerId, pub hex: HexId, pub fort_bonus: u8, pub aa_rating: u16, pub coastal_battery: u16 }`.
  * `CommandNodeState { pub major_power_id: MajorPowerId, pub parent: Option<CommandNodeId>, pub kind: CommandNodeKind }`.
  * `ProductionQueueItem { pub unit_type_id: UnitTypeId, pub target_hex: HexId, pub command_node_id: CommandNodeId, pub owner_nation: NationId, pub remaining_ic: i64, pub total_ic: i64 }`.

#### 3. `VeterancyXp`, `CombatSupportInput`, `SafeI64` & `WorldStateHash`
* **`VeterancyXp(u32)` (`RSK-024`, `RSK-097`):** Validated `0..=10_000` (`#[serde(transparent)]`). Read-only `tier() -> VeterancyTier`: `Green` (`0..2_000`), `Regular` (`2_000..4_000`), `Seasoned` (`4_000..6_000`), `Veteran` (`6_000..8_000`), `Elite` (`8_000..=10_000`). Supports saturating `gain(delta)` and `u128`-widened `dilute_with_replacements`.
* **`CombatSupportInput` (`RSK-048`, `RSK-069`, `RSK-120`):** `pub target_hex: HexId`, `pub attacker_side: PlayableSide`, `pub cas_attack_bonus_bps: i32`, `pub cas_defense_penalty_bps: i32`, `pub shore_bombardment_attack_bonus_bps: i32`, `pub shore_bombardment_defense_penalty_bps: i32`, `pub supporting_air_wings: BTreeSet<AirWingId>`, `pub supporting_task_forces: BTreeSet<TaskForceId>`.
* **`SafeI64(i64)` (JSON-Safe Cross-Language Wire Integer):** Private inner `i64` validated to `-MAX_JS_SAFE_INT..=MAX_JS_SAFE_INT`, serializing as a JSON integer. Under `feature = "codegen"`, emits JSON Schema `type: "integer"` with explicit `minimum`/`maximum` bounds and TypeScript `export type SafeI64 = number;` (zero `bigint` emission).
* **`WorldStateHash(pub [u8; 32])` / `DigestHex(pub [u8; 32])`:** Lowercase 64-character hex SHA-256 wrappers (`to_hex()`, `from_hex()`, manual string `Serialize`/`Deserialize`; `DigestHex` emits JSON Schema `pattern: "^[0-9a-f]{64}$"` and TS `export type DigestHex = string;` via `#[ts(as = "String")]` / manual `TS` impl under `codegen`).

#### 4. Cross-Language Wire DTOs (`codegen`-Gated, Exported by `crates/xtask` into `packages/protocol-types`)

All data-carrying wire enums use internally-tagged structs (`#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]` or `tag = "domain"` for `TurnAction`), and all unit-only exported wire enums (`ConvoyMissionKind`, `AirDirectiveKind`, `MemoryBankKind`, `RoleCommandNodeKind`) use `#[serde(rename_all = "snake_case")]`, with zero tuple variants and zero `bigint` fields (`RSK-012`, `RSK-037`, `RSK-049`, `RSK-077`, `RSK-125`):

* **`TurnAction` (4-Sub-Enum Contract; `EndTurn` strictly excluded):**
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
  #[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
  #[serde(tag = "domain", rename_all = "snake_case", deny_unknown_fields)]
  pub enum TurnAction {
      Ground { action: GroundAction },
      Economy { action: EconomyAction },
      Campaign { action: CampaignAction },
      NavalAir { action: NavalAirAction },
  }
  ```
  * **`GroundAction`:** `MoveUnit { unit_id: UnitId, path: Vec<HexCoord> }`, `AttackHex { attacker_id: UnitId, target_hex: HexCoord }`, `EntrenchUnit { unit_id: UnitId }`, `MoveFieldHq { command_node_id: CommandNodeId, target_hex: HexCoord }`, `ReassignCommand { target: CommandableEntityRef, new_command_node_id: CommandNodeId }`.
  * **`EconomyAction`:** `ConvertCivilianFactory { hex: HexCoord, count: u16 }`, `BuildMilitaryFactory { hex: HexCoord, count: u16 }`, `DevelopMine { hex: HexCoord }`, `RepairInfra { hex: HexCoord, ic_spend: SafeI64 }`, `InvestResearch { tech_track_id: TechTrackId, ic_spend: SafeI64 }`, `QueueProduction { unit_type_id: UnitTypeId, target_hex: HexCoord, command_node_id: CommandNodeId, owner_nation: NationId }`, `ReinforceGroundUnit { unit_id: UnitId }`, `RepairPortShip { ship_id: ShipId }`, `ReinforceAirWing { air_wing_id: AirWingId }`, `RefitEntity { target: RefitEntityRef }`.
  * **`CampaignAction`:** `DeclareWar { target: NationId }`, `InfluenceMinor { minor_nation_id: MinorNationId, ic_spend: SafeI64 }`, `RespondDecision { event_id: EventId, option_id: DecisionOptionId }`.
  * **`NavalAirAction`:** `AssembleTaskForce { port_hex: HexCoord, ship_ids: Vec<ShipId>, sea_hex: HexCoord, command_node_id: CommandNodeId, owner_nation: NationId }`, `DisbandTaskForce { task_force_id: TaskForceId, port_hex: HexCoord }`, `MoveTaskForce { task_force_id: TaskForceId, path: Vec<HexCoord> }`, `NavalAttack { attacker_task_force_id: TaskForceId, target_hex: HexCoord }`, `EmbarkGroundUnit { unit_id: UnitId, task_force_id: TaskForceId }`, `DisembarkGroundUnit { task_force_id: TaskForceId, unit_id: UnitId, target_hex: HexCoord }`, `AmphibiousAssault { task_force_id: TaskForceId, unit_id: UnitId, target_hex: HexCoord }`, `SetConvoyMission { task_force_id: TaskForceId, route_id: ConvoyRouteId, mission: ConvoyMissionKind }`, `RebaseAirWing { air_wing_id: AirWingId, target_airfield_hex: HexCoord }`, `SetAirDirective { air_wing_id: AirWingId, directive: AirDirectiveKind, target_hex: HexCoord, radius_hexes: u8 }`.
  * Supporting closed enums: `CommandableEntityRef` (`GroundUnit { id: UnitId } | PortShip { id: ShipId } | TaskForce { id: TaskForceId } | AirWing { id: AirWingId }` — explicitly excludes `FieldHq` in v1, with `FieldHq` theater reassignment deferred post-v1), `RefitEntityRef` (`GroundUnit { id: UnitId } | PortShip { id: ShipId } | AirWing { id: AirWingId }`), `ConvoyMissionKind` (`Raid | Escort | Clear`), `AirDirectiveKind` (`AirSuperiority | CloseAirSupport | Interdiction | StrategicBombing | ReconNavalPatrol | StandDown`).
* **`DomainEvent` (Zero `MajorPowerSideSwitched` in v1 per `RSK-040`):**
  * `HexCaptured { hex: HexCoord, old_owner: Option<NationId>, new_owner: NationId, has_port: bool, has_airfield: bool }`
  * `NationCapitulated { nation: NationId, victor_side: PlayableSide }`
  * `SurpriseEncounter { moving_unit_id: UnitId, halting_hex: HexCoord, spotted_enemy_hex: HexCoord, spotted_enemy_unit_id: UnitId }`
  * `ZocContact { moving_unit_id: UnitId, halted_hex: HexCoord, contact_hexes: Vec<HexCoord> }`
  * `NonCombatSeaContact { task_force_id: TaskForceId, halted_hex: HexCoord, neutral_hex: HexCoord }` (`RSK-121`)
  * `WarEntered { nation: NationId, side_id: SideId }`
  * `MinorAligned { minor_nation_id: MinorNationId, controlling_major_power: MajorPowerId, command_node_id: CommandNodeId }`
  * `MinorSpawned { minor_nation_id: MinorNationId, controlling_major_power: MajorPowerId, command_node_id: CommandNodeId }`
  * `FacilityReconciled { hex: HexCoord, relocated_ships: Vec<ShipId>, destroyed_ships: Vec<ShipId>, relocated_air_wings: Vec<AirWingId>, destroyed_air_wings: Vec<AirWingId> }`
  * `VictoryTriggered { winner: PlayableSide }`
* **`RoleTopology` (`RSK-033`, `RSK-041`, `RSK-071`, `REV-092`, reusing `scenario_schema::StaffStageDef` & `RoleBindingDef`; coordinate-free per `CINV-2`):**
  * `RoleTopology { pub staff_cycle: Vec<StaffStageDef>, pub major_powers: BTreeMap<MajorPowerId, PowerRoleTopology> }`
  * `PowerRoleTopology { pub side_id: SideId, pub national_high_command: CommandNodeId, pub command_tree: BTreeMap<CommandNodeId, CommandNodeSummary>, pub roles: BTreeMap<RoleId, RoleBindingDef> }`
  * `RoleCommandNodeKind` (`#[serde(rename_all = "snake_case")]`): `NationalHighCommand | TheaterBranchCommand` (strictly coordinate-free strategic nodes; on-map `FieldHq { hex }` nodes stay solely in `EntityState::command_nodes` for per-side Cut 3 `fog_of_war` projection).
  * `CommandNodeSummary { pub kind: RoleCommandNodeKind, pub parent: Option<CommandNodeId>, pub children: BTreeSet<CommandNodeId> }` (`children` is strictly closed over strategic keys in `PowerRoleTopology::command_tree`: `NationalHighCommand::children` holds strictly its `TheaterBranchCommand` IDs; every `TheaterBranchCommand::children` is always empty, with zero `FieldHq` IDs ever included in `RoleTopology`).
* **`MemoryEnvelope` (`RSK-049`, `RSK-077`, `CINV-2`, `CINV-7`):**
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
  #[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
  #[serde(deny_unknown_fields)]
  pub struct MemoryEnvelope {
      pub memory_schema_version: String, // exact match MEMORY_SCHEMA_VERSION ("1.0")
      pub side_id: SideId,
      pub major_power_id: MajorPowerId,
      pub turn_updated: u32,
      pub bank_kind: MemoryBankKind,     // Intel | Strategic
      pub payload_utf8: String,          // opaque UTF-8 bytes <= MAX_MEMORY_PAYLOAD_BYTES
      pub payload_digest: DigestHex,     // unprefixed lowercase 64-char hex SHA-256(payload_utf8.as_bytes())
  }
  ```
  * `from_verified_json` deserializes a private `#[serde(deny_unknown_fields)]` raw wire struct first (mapping JSON parse/unknown-field errors to non-reflecting `SimErrorCode::SerializationError`) and then calls `envelope.verify()?` directly so `VersionMismatch`, `PayloadTooLarge`, and `DigestMismatch` propagate intact, while custom validating `Deserialize` protects nested container structs. `verify_for_owner(&impl DiplomaticStatusView, expected_power, expected_bank)` re-invokes `self.verify()` and checks `major_power_id`, `bank_kind`, and immutable `side_id`; `verify_for_world(&WorldState, expected_power, expected_bank)` delegates to `verify_for_owner` and asserts `self.turn_updated <= state.turn_meta().turn`.

#### 5. `CINV-2` Ground-Truth Caller Authorization & Trust Boundary
* **Ground-Truth Classification:** `WorldState`, `WorldDynamicState`, raw `DomainEvent` streams (filtered by Cut 3 `fog_of_war` into `Side`-filtered `TurnEventLog`/`CombatReport` outputs before reaching UI or LLM callers), and specifically `TurnMetaState::action_seq` plus unredacted enemy `hexes`, `entities`, `economy`, and `transient_reveals` are **authoritative ground truth**.
* **Authorized `WorldState` Callers:** Direct `&WorldState` / `&mut WorldState` access is restricted strictly to authoritative simulation, Fog-of-War projection, and checkpoint/replay cuts: `sim_core` (Cut 2), `fog_of_war` projector and `SimulationEngine` host (Cut 3), authoritative domain rules and turn orchestration (Cuts 4 `ground_and_supply`, 8 `economy_and_production`, 9 `campaign_and_events`, 10 `naval_and_air_ops`, 11 `turn_engine`), `match_protocol` checkpoint/replay persistence (Cut 12), and the `wasm_bridge` host boundary (Cut 14, exposing only `FowView`-filtered projections to non-authoritative UI clients).
* **Prohibited Direct `WorldState` Callers (`RSK-003`, `RSK-071`, `RSK-122`):** `FowView`-only action validation (`fog_of_war::validate_action` plugins across Cuts 4, 8, 9, 10), `tactical_executor` (Cut 5), `agent_prompts_and_memory` (Cut 6), `llm_orchestrator` (Cut 7), `standard_ai` (Cut 13), `map_renderer` (Cut 15), and `web_client` (Cut 16) are **strictly prohibited** from taking `&WorldState` or calling `WorldState::*` methods. They operate exclusively on `&FowView` / `&Stage2ValidationView` / `&StaticScenario` and invoke `StaticScenario::*` and `DiplomaticStatusView`-based pure predicates, preventing Fog-of-War rejection oracles and `action_seq` side-channel leaks.
* **Single-Source-of-Truth Delegation:** `WorldState` implements `DiplomaticStatusView` (matching `DiplomacyWeatherState`), and every `WorldState::*` spatial, diplomatic, and tech method is a thin delegating convenience wrapper over `self.static_scenario`, `DiplomaticStatusView`, and `self.economy.unlocked_tech_tier`.

### 2.4 Core Algorithms: Validation Boundaries, Hashing, PRNG, Spatial & `CINV-6` Mutators

1. **Fail-Closed `from_scenario` & `from_checkpoint` Trust Boundaries (`CINV-2`, `CINV-6`, `RSK-040`, `RSK-075`):**
   * **`StaticScenario::from_bundle`, `WorldState::from_scenario` & `WorldState::from_static_scenario`:** `StaticScenario::from_bundle` invokes `scenario_schema::validate_canonical_bundle(&bundle)` upfront (mapping `ErrorCode::VersionMismatch` -> `SimErrorCode::VersionMismatch` and other errors -> `SimErrorCode::InvalidScenario`) so Cut 1's immutable domain validators and canonical-normalization preconditions are reused without duplication. `sim_core` enforces `sim_core`-specific preconditions—`u16` intern-table ceilings (`nation_table.len()`, `weather_zone_table.len()`, `sea_zone_table.len() <= u16::MAX`) and scanning Turn-0 `ground_units`, `port_ships`, `task_forces`, `task_forces[*].ships`, and `air_wings` for `dyn_{u,s,tf,aw}_<u64>` suffixes to precompute `initial_next_entity_seq` strictly above the maximum observed suffix (defaulting to `1` when none exist, failing closed with `IntegerOverflow` if any suffix `== u64::MAX`)—before constructing `StaticScenario` with its compact crate-private `initial_turn_setup` seed struct (§2.3.1). `WorldState::from_scenario` delegates `StaticScenario::from_bundle(bundle) -> WorldState::from_static_scenario`.
   * **`WorldState::from_checkpoint`:** Re-validates the entire `WorldDynamicState` payload before rebuilding `DynamicSpatialIndex` and the derived `role_topology` cache:
     * Checks `bundle_hash == static_scenario.bundle_hash`, `nation_table == static_scenario.nation_table`, `hexes.len() == width * height`, and exact declared key-set and immutable land `capital_hex` concordance against `StaticScenario` for `major_powers`, `minor_nations`, `weather_zones`, `economy.stockpiles`, `economy.production_queue`, and `economy.convoy_interdiction_bps`.
     * Enforces immutable `MajorPower::side_id` concordance against `static_scenario.major_power_defs`; one-way initial belligerency (`def.initial_belligerent == true` requires `belligerent == true` for all major powers and minors); full `MinorNationState` `CINV-2` cross-invariants (Turn-0 pre-aligned minors preserve immutable `def.side_id` and remain aligned with `controlling_major_power.is_some()`, allowing same-side control transfer; unaligned minors retain their exact declared `def.side_id` preventing neutral `SideId` collisions, with `belligerent == false`, `default_command_node_id == None`, zero units, and zero owned hexes when `spawned == false`; `spawned == false` permitted only when `spawnable_midgame && controlling_major_power.is_none() && !belligerent && !capitulated && alignment.is_none()`; `Some(InitialAlignment { bps: 0 })` rejected; aligned minors satisfy `side_id == controller.side_id`, `alignment == None`, `spawned == true`, valid controller-owned `default_command_node_id`, `minor.belligerent == controller.belligerent` when `!minor.capitulated`, and monotonic `(!minor.belligerent || controller.belligerent)` when `minor.capitulated`); `HexDynamicState::owner` `NationSlot` bounds (`< nation_table.len()`) rejecting land factories on unowned land, ownership by unspawned minors, or sea-hex owners/factories/forts/mines (`mine_developed` subset of `deposit_hexes`).
     * Enforces terrain/facility domain match (`FieldHq` hexes must be owned land hexes), domain-matched `unit_type_id`, active entities and `ProductionQueueItem`s attached strictly to `TheaterBranchCommand | FieldHq` (rejecting `NationalHighCommand`), valid `refit_tier` (`0` if `tech_track == None` else `<= track.max_tier`), `1..=BPS_SCALE` active `strength_bps`/`hp_bps`, non-empty `TaskForce::ships` with same-controller `ShipRecord::owner_nation`, `TaskForceState::convoy_mission.route_id` in `static_scenario.convoy_routes`, `AirWingState::directive.target_hex < width * height`, bidirectional `GroundUnitLocation::Embarked <-> TaskForceState::embarked_ground_units` with `embarked.len() <= sum(ship amphibious_capacity)` and same-controlling-power or `can_share_friendly_access` compatibility between every `Embarked` unit and its carrying `TaskForce`, `FixedAttachmentState` (map key `== value.id`, owned land, existing `owner_power`, coastal sea adjacency when `coastal_battery > 0`), `ProductionQueueItem` integrity (valid `unit_type_id`, domain-matched `target_hex`, `controlling_major_power(owner_nation) == Some(power)` for the enclosing queue's `MajorPower`, `command_node_id` owned by `power`, `0 <= remaining_ic <= total_ic`), `power_roles` bijection / `MAX_THEATERS_PER_POWER` matching `command_nodes` (with `RoleTopology::CommandNodeSummary::children` strictly closed over strategic keys in `PowerRoleTopology::command_tree`—zero `FieldHq` IDs), and full `verify_cinv6()`.
     * Validates `turn >= 1`, `active_power` exists and belongs to `active_side`, `unlocked_tech_tier <= track.max_tier`, `bps <= BPS_SCALE`, `VeterancyXp <= MAX_VETERANCY_XP`, non-negative economy stockpiles/`available_ic`/`tech_progress_ic`, `decision_flags` control/Bidi/zero-width hygiene, valid IDs across `transient_reveals` (`HexId < width * height`, rejecting vacated or unspawned Neutral `SideId`s), `combat_support` (`target_hex` in-bounds land hex, every `supporting_air_wings`/`supporting_task_forces` ID exists and belongs to `attacker_side`), `pending_decisions`, `fired_one_shot_events`, and canonical map normalization.
2. **Canonical Binary SHA-256 `WorldStateHash` (`CINV-1`, `RSK-074`):**
   * Initializes `Sha256::new()` with domain separator `b"open-hex:world-state:v1\0"` (raw bytes, no length prefix).
   * **Canonical Binary Encoding Rules (shared with §2.4.3):** All integers stream big-endian (`to_be_bytes()`); `bool` streams `0u8` (`false`) / `1u8` (`true`); `Option<T>` streams `0u8` (`None`) or `1u8 || T` (`Some(v)`); strings and `*Id` slugs stream `u32_be(utf8_len) || utf8_bytes`; `Vec`, `BTreeSet`, and `BTreeMap` stream `u32_be(len)` followed by items/entries in canonical order; `ScenarioBundleHash` streams its raw 32 bytes; wrapper newtypes stream their inner value (`HexId(u32)`, `HexCoord(x: u16, y: u16)`, `VeterancyXp(u32)`, `SimPhaseId(u16)`, `SimDomainId as u8`); structs stream fields strictly in declaration order (§2.3).
   * **Pinned `u8` Enum Discriminants (declaration order):** `PlayableSide` (`Allies=0, Axis=1`); `NationId` (`Major=0, Minor=1`); `CommandNodeKind` (`NationalHighCommand=0, TheaterBranchCommand=1, FieldHq=2` + `hex: HexCoord`); `RoleArchetype` (`CivilianLeadership=0, IntelligenceOffice=1, HighCommand=2, TheaterBranchCommander=3`); `GroundUnitLocation` (`LandHex=0` + `hex: HexId`, `Embarked=1` + `task_force_id`); `ActiveConvoyMissionKind` (`Raid=0, Escort=1`); `ActiveAirDirectiveKind` (`AirSuperiority=0, CloseAirSupport=1, Interdiction=2, StrategicBombing=3, ReconNavalPatrol=4`); `WeatherState` (`Clear=0, MudRain=1, SnowBlizzard=2, RoughSeasStorm=3`).
   * **Pinned Top-Level Traversal Order:** (1) `StaticScenario::bundle_hash` (raw 32 bytes); (2) `turn_meta` (`match_seed`, `turn`, `active_side`, `active_power`, `action_seq`, `next_entity_seq`, `victor`, `combat_support` [`target_hex`, `attacker_side`, `cas_attack_bonus_bps`, `cas_defense_penalty_bps`, `shore_bombardment_attack_bonus_bps`, `shore_bombardment_defense_penalty_bps`, `supporting_air_wings`, `supporting_task_forces`]); (3) dense `hexes` (`u32_be(len)` then per hex: `owner` resolved from `Option<NationSlot>` to canonical `Option<NationId>` so output is independent of internal slot numbering, `supply_level`, `infra_damage`, `air_interdiction`, `fort_level`, `civilian_factories`, `military_factories`, `mine_developed`); (4) `entities` (`command_nodes`, `power_roles`, `ground_units`, `port_ships`, `task_forces`, `air_wings`, `fixed_attachments` — explicitly including `entities.power_roles` while excluding derived `role_topology` and `DynamicSpatialIndex`); (5) `economy` (`stockpiles`, `unlocked_tech_tier`, `tech_progress_ic`, `production_queue`, `convoy_interdiction_bps`); (6) `diplomacy_weather` (`major_powers`, `minor_nations`, `weather_zones`, `decision_flags`, `fired_one_shot_events`, `pending_decisions`); (7) `transient_reveals` (`BTreeMap<SideId, BTreeSet<HexId>>`). Zero `Arc` addresses, zero floats, zero `usize`/`isize`.
   * All mutators and `from_checkpoint` enforce canonical map normalization before hashing: empty `BTreeSet` keys stripped from `transient_reveals`; explicit `0` entries and empty inner maps stripped from `MaterialMap`, `unlocked_tech_tier`, and `tech_progress_ic`; `false` entries stripped from `decision_flags`; and exact declared key-sets maintained for `production_queue` (all declared `MajorPowerId`s) and `convoy_interdiction_bps` (all declared `ConvoyRouteId`s).
3. **Domain-Separated SHA-256 Counter PRNG (`CINV-1`, `RSK-097`, `RSK-122`):**
   * Two disjoint key structs with distinct domain separators (`b"open-hex:sim-rng:v1\0"` and `b"open-hex:ai-rng:v1\0"`, raw bytes, no length prefix):
     * `SimRngKey { match_seed: u64, turn: u32, phase_id: SimPhaseId, domain_id: SimDomainId, entity_key: EntityRngKey, action_seq: u64 }` (§2.2), streamed in declaration order followed by `draw_idx: u32_be`.
     * `AiRngKey { match_seed: u64, turn: u32, major_power_id: MajorPowerId, role_id: RoleId, ai_step_seq: u64 }` (statically unable to read `WorldState::action_seq`), streamed in declaration order followed by `draw_idx: u32_be`.
   * **Pinned `EntityRngKey` `u8` Discriminants (declaration order, fields in declaration order using §2.4.2 binary encoding):** `Unit=0`, `GroundCombat=1` (`attacker`, `defender`), `TechResearch=2` (`major_power`, `tech_track`), `WeatherZone=3`, `SeaZone=4`, `TaskForce=5`, `AirWing=6`, `Ship=7`, `NavalEngagement=8` (`attacker`, `defender`), `AirEngagement=9` (`attacker`, `defender`), `ConvoyRoute=10`, `AirSector=11` (`hex: HexId`, `side: SideId`), `Event=12`.
   * All fields serialize injectively via SHA-256 Pseudorandom Function (PRF) to produce `[u8; 32]` (`draw_bytes`) and `u64` (`draw_u64` from first 8 big-endian bytes).
   * `draw_bounded_u64(bound: u64, draw_idx: &mut u32) -> Result<u64, SimError>` rejects `bound == 0` with `Err(SimErrorCode::InvalidStateTransition)`, advances `*draw_idx` via `checked_add(1)` on **every** attempt (accepted or rejected, failing closed with `SimErrorCode::IntegerOverflow` on `u32::MAX` exhaustion), and accepts strictly on `sample < threshold` (`threshold = u64::MAX - (u64::MAX % bound)`), returning `sample % bound` with zero modulo bias. `draw_bps` delegates to `draw_bounded_u64(BPS_SCALE as u64, draw_idx)` in `0..10_000`.
4. **Checked Integer Math, `MaterialMap` & `ScenarioBundle::tech` Helpers (`RSK-051`, `RSK-097`):**
   * `MaterialMap` mutating helpers (`checked_add_materials`, `checked_sub_materials`, `normalize_material_map`) pre-validate all keys/deltas upfront before mutating `dst`, treat absent `MaterialId` keys as `0`, strip explicit `0` entries on normalization, and fail closed with `SimErrorCode::IntegerOverflow` or `InvalidStateTransition` before allowing negative stockpiles or `i64` overflow.
   * Basis-point scaling truncates toward zero with exact `IntegerOverflow` bounds: `scale_bps_i64` computes `(value as i128 * bps as i128) / (BPS_SCALE as i128)` returning `Err(SimErrorCode::IntegerOverflow)` if outside `i64::MIN..=i64::MAX`; `scale_bps_u32` computes `(value as u128 * bps as u128) / (BPS_SCALE as u128)` returning `Err(SimErrorCode::IntegerOverflow)` if `> u32::MAX`; and `apply_modifier_bps_u16` computes `(base as i128 * (BPS_SCALE as i128 + modifier_bps as i128)) / (BPS_SCALE as i128)` returning `Err(SimErrorCode::IntegerOverflow)` if `< 0` or `> u16::MAX`.
   * `StaticScenario` owns the pure `FowView`-safe `ScenarioBundle::tech` stat-resolution kernels:
     * `effective_tech_modifiers(&self, track, tier)` returns zero `TechTierModifiers` at tier `0` or cumulative `TechTrackDef::tier_modifiers[tier - 1]` for `1..=track.max_tier` (`Err(UnknownEntity)` / `Err(OutOfBounds)` otherwise).
     * `effective_{ground,naval,air}_stats(&self, unit_type_id, tier)` and `is_hex_in_airfield_range(..., tier)` take `tier: u8` directly: if `unit_type.tech_track == Some(track)`, validates `tier <= track.max_tier` and applies `tier_modifiers[tier - 1]` when `tier > 0` (zero modifiers at `tier == 0`); if `None`, requires `tier == 0` else `Err(OutOfBounds)`. (`WorldState::effective_{ground,naval,air}_stats` and `WorldState::is_hex_in_airfield_range` validate upfront that `power` exists in `self.diplomacy_weather.major_powers`—returning `Err(SimErrorCode::UnknownEntity)` if absent regardless of `unit_type.tech_track`—and then look up the power's current `unlocked_tech_tier` for `unit_type.tech_track` for production previews/power defaults, while active entities pass their own `refit_tier` directly to `StaticScenario`.)
     * Multiplicative bps scaling uses the saturating `i128` formula `(((base as i128) * (BPS_SCALE as i128 + bonus_bps as i128) / (BPS_SCALE as i128)).clamp(0, u16::MAX as i128) as u16)` (distinct from checked `apply_modifier_bps_u16`), clamped to `movement_points`/`speed_knots` in `1..=u8::MAX`, `range_hexes` in `1..=u16::MAX`, `sensor_range` in `0..=u8::MAX`, and all `u16` combat/defense/armor/anti-air/ASW/strategic-bombing ratings in `0..=u16::MAX`:
       * **Ground:** `soft_attack`/`hard_attack` ← `attack_bonus_bps`, `defense` ← `defense_bonus_bps`, `movement_points` ← `movement_bonus`, `sensor_range` ← `sensor_bonus`.
       * **Naval:** `surface_attack`/`asw` ← `attack_bonus_bps`, `anti_air`/`armor` ← `defense_bonus_bps`, `speed_knots` ← `movement_bonus`, `range_hexes` ← `range_bonus`, `sensor_range` ← `sensor_bonus`.
       * **Air:** `air_attack`/`ground_attack`/`naval_attack`/`strategic_bombing` ← `attack_bonus_bps`, `defense` ← `defense_bonus_bps`, `range_hexes` ← `range_bonus`, `sensor_range` ← `sensor_bonus`.
     * `effective_ic_efficiency_bps(&self, unlocked_tiers)` validates every key exists in `tech.tracks` with `tier <= track.max_tier` and returns a `0`-baseline saturating `i32` sum of cumulative `tier_modifiers[tier - 1].ic_efficiency_bps` across `tier > 0` entries (`Result<i32, SimError>`).
5. **`16x16` Chunk Spatial Index & Pure Spatial/Diplomatic Predicates (`CINV-8`, `RSK-019`, `RSK-048`, `RSK-121`):**
   * Map dimensions `(width, height)` partition into `chunk_cols = width.div_ceil(16)` by `chunk_rows = height.div_ceil(16)` chunks (`ChunkId = (cy as u32) * (chunk_cols as u32) + (cx as u32)`).
   * `query_viewport_chunks(rect: HexRect)` short-circuits to an empty `ViewportChunkQuery` whenever `rect.min_x > rect.max_x || rect.min_y > rect.max_y || rect.min_x >= map_width || rect.min_y >= map_height`; otherwise clamps `rect` to map bounds and loops strictly over `[min_x/16 ..= max_x/16] × [min_y/16 ..= max_y/16]`.
   * `DynamicChunkEntities::command_links` indexes strictly on-map `FieldHq { hex }` nodes to directly attached on-map non-embarked subordinates across chunks visited by pure-integer hex-space supercover line traversal from `hq_hex (x0, y0)` to `subordinate_hex (x1, y1)`, projecting each visited hex to chunk `(x / 16, y / 16)` (deduplicated per link); `StaticChunkData::convoy_routes` stores the union of chunks containing `origin_port`, `dest_port`, and every hex whose `sea_zone_id` belongs to `route.sea_zone_path`.
   * `hex_distance(a, b)` converts `odd-q` coordinates (`y = 0` North, odd `x` shifted south) to axial/cube coordinates in `i32` arithmetic and returns `max(|dq|, |dr|, |ds|)`.
   * Pure spatial kernels on `StaticScenario`:
     * `is_in_enemy_zoc`: `Err(OutOfBounds)` on invalid `HexId`, `Ok(false)` on sea hexes, inspects adjacent land hexes (`odd_q_neighbors`) via the caller's `is_hostile_ground_at` predicate (which is responsible for filtering to non-embarked ground combat units excluding `FieldHq`s, fixed attachments, and unspawned/capitulated/non-belligerent units), projects across river edges but not sea/strait gaps, and ignores friendly occupancy. (`WorldState::is_in_enemy_zoc` validates `moving_power` exists in `diplomacy_weather.major_powers` upfront and returns `Err(UnknownEntity)` if absent before delegating to `StaticScenario::is_in_enemy_zoc`.)
     * `is_hex_in_airfield_range(..., tier: u8)`: `Err(OutOfBounds)` / `Err(UnknownEntity)` / `Err(InvalidStateTransition)` on bad bounds, bad `tier`, or unknown/non-air `UnitTypeId`, `Ok(false)` if `airfield_level == 0`, else `hex_distance <= effective_air_stats(air_wing_type_id, tier)?.range_hexes`. (`WorldState::is_hex_in_airfield_range` validates upfront that `owner_power` exists in `self.diplomacy_weather.major_powers`, returning `Err(SimErrorCode::UnknownEntity)` if absent regardless of `unit_type.tech_track`.)
     * `port_adjacent_sea_zones`: `Err(OutOfBounds)` on invalid `HexId`, `Ok(empty)` if `port_level == 0`, else `sea_zone_id`s of adjacent sea hexes. `are_sea_zones_adjacent` returns `bool`.
   * Pure diplomatic predicates (`can_attack_or_raid`, `can_share_friendly_access`) over `&impl DiplomaticStatusView` strictly evaluate in precedence order: (1) resolve both nations (`Err(UnknownEntity)` if absent); (2) return `Ok(false)` if either is `!spawned || capitulated`; (3) for `can_share_friendly_access` only, return `Ok(true)` if same-power (`actor == territory_owner` or `territory_owner.controlling_major_power == Some(actor)`); (4) require pair-wise `belligerent == true` with matching `SideId` (`can_share_friendly_access`) or opposite `SideId` (`can_attack_or_raid`).
6. **`CINV-6` Mutator Rules & Runtime `MinorNation` Alignment/Spawn (`CINV-6`, `RSK-040`, `RSK-041`, `RSK-075`, `REV-092`):**
   * **Forward-Only Precondition Atomicity, `spatial_index` & `verify_cinv6()`:** Every mutator validates all preconditions, entity lookups, bounds, `1..=BPS_SCALE` active `strength_bps`/`hp_bps`, valid `refit_tier` (against `unit_type.tech_track`), conservation rules, and checked arithmetic upfront before mutating any field so invalid calls fail closed with `SimError` and zero partial state mutation. Ground and spatial mutators maintain `spatial_index: DynamicSpatialIndex` (`hex_ground_occupancy`, recycled `free_unit_slots`, `field_hq_subordinates`, `dynamic_chunk_index`) in lockstep with `entities`; `verify_cinv6()` audits all `from_checkpoint` structural/referential invariants (§2.4.1), full `DynamicSpatialIndex` coherence (`hex_ground_occupancy`, `unit_slots`/`free_unit_slots`, `field_hq_subordinates` including embarked units, per-chunk entity sets, and `command_links`), and `RoleTopology::CommandNodeSummary::children` strategic-key closure (§2.3.4).
   * **Minor Alignment/Spawn, Gauges & Slug Truncation:**
     * `align_or_spawn_minor_nation(minor_id, controlling_major_power, target_command_node)` rejects strictly when `minor.controlling_major_power.is_some() || minor.capitulated || controller.capitulated`; binds the minor to `controlling_major_power` and its immutable playable `SideId`; sets `minor.spawned = true`, `minor.belligerent = controlling_power.belligerent`, `minor.alignment = None`, and `minor.default_command_node_id = Some(resolved_node)`; prunes the vacated neutral `SideId` from `transient_reveals` (keeping `StaticScenario::sides` immutable); and leaves spawning `minor_mobilization_forces` to Cut 9 (`campaign_and_events`).
     * `transfer_minor_control(minor_id, new_controlling_major_power, target_command_node)` transfers an already-aligned, spawned, non-capitulated minor (Turn-0 pre-aligned or mid-game aligned) to a distinct active major power on the same `SideId` and matching `belligerent` state (rejecting unaligned, capitulated, same-controller, cross-side with `ImmutableSideViolation`, mismatched belligerency or non-belligerent cross-nation embarkation with `BelligerentRequired`, and mixed-nation task-force ship custody with `ShipConservationViolation`); resolves or creates the target operational command node (probing `_2`, `_3` suffixes on `minor_theater_<slug>` collisions and refreshing `role_topology`); reparents all active ground units, port ships, task forces, and air wings owned by the minor onto the resolved command node while keeping `spatial_index` coherent; migrates any `ProductionQueueItem`s owned by the minor from the previous controller's queue to the new controller's queue with updated `command_node_id`; and updates `controlling_major_power` and `default_command_node_id`.
     * When `target_command_node` is `Some(node_id)`, it must be an existing same-power `TheaterBranchCommand | FieldHq` (rejecting `NationalHighCommand` and foreign powers); when `None`, enforces `< MAX_THEATERS_PER_POWER` (`32`, else `TheaterLimitExceeded`), builds deterministic `CommandNodeId` (`minor_theater_<minor_id>`) and `RoleId` (`minor_role_<minor_id>`) using deterministic ASCII-prefix truncation (`64 - prefix.len() - suffix.len()`) probing independently in their respective namespaces (starting from empty initial suffix `""` before `_2`/`_3` suffixing) so slugs stay `<= 64` bytes, creates the `TheaterBranchCommand` (parented under `controlling_major_power`'s `NationalHighCommand`), updates `entities.power_roles` (`TheaterBranchCommander`), and refreshes the derived `role_topology` cache.
     * `set_nation_morale_bps` and `set_nation_mobilization_bps` enforce `0..=BPS_SCALE` and reject unknown or unspawned nations; `set_minor_alignment` accepts unaligned non-`spawnable_midgame` non-capitulated minors only, validating `bps <= BPS_SCALE` and normalizing `bps == 0` to `None`.
   * **Coupled Belligerency, Turn Readiness, One-Way Capitulation & Turn Lifecycle:**
     * `set_nation_belligerent_true` is strictly one-way (`false -> true`), rejecting any target nation with `capitulated == true` (`SimErrorCode::InvalidStateTransition`), unaligned/unspawned minors, and minors of non-belligerent powers (`BelligerentRequired`), and atomically propagating `belligerent = true` strictly to all aligned non-capitulated minors upon `MajorPower` war entry.
     * `capitulate_nation` is strictly one-way (`false -> true`), rejecting already-capitulated or unspawned nations (controlled-minor disposition on `MajorPower` capitulation is coordinated by Cut 9 `campaign_and_events` / Cut 11 `turn_engine` while preserving `CINV-6`); `set_victor` is strictly one-way (`None -> Some(victor)`, else `InvalidStateTransition`).
     * `advance_turn(next_turn, next_active_side, next_active_power)` rejects calls when `turn_meta.victor.is_some()` (`InvalidStateTransition`), enforces `next_turn == current_turn || next_turn == current_turn.checked_add(1)` (`IntegerOverflow` on `u32::MAX` overflow, `InvalidStateTransition` otherwise), validates non-capitulated `next_active_power` belonging to `next_active_side`, and clears `turn_meta.combat_support = None`.
     * `refresh_power_turn_readiness(power)` validates `power` exists, resets `has_acted = false` across all active ground units, Task Forces, and air wings controlled by `power`, and refills `movement_points_remaining` from `StaticScenario::effective_ground_stats(..., unit.refit_tier)` and min `StaticScenario::effective_naval_stats(..., ship.refit_tier).speed_knots`.
   * **Ground, Naval/Task Force, Air & Attachment Custody:**
     * *Ground:* `spawn_ground_unit` is restricted to `GroundUnitLocation::LandHex` (unoccupied land hex, `TheaterBranchCommand | FieldHq` ownership, `1..=BPS_SCALE`, valid `unit_type_id`/`refit_tier`). `move_ground_unit` and `entrench_ground_unit` reject `Embarked` units (`move_ground_unit` permits `dest_hex == current_hex` without tripping `HexOccupied`). `embark_ground_unit` requires same-controlling-power or `can_share_friendly_access` compatibility, recycles the vacated `UnitSlot` into `free_unit_slots`, drops `command_links` while retaining the unit in `field_hq_subordinates`, and widens `amphibious_capacity` sums to `u32` (`embarked_ground_units.len() < sum`). `disembark_ground_unit` rejects `LandHex` units, requires an unoccupied land `dest_hex`, sets `movement_points_remaining = 0` and `has_acted = true`, and re-rasterizes `command_links` if attached to a `FieldHq`. `destroy_ground_unit` recycles `UnitSlot` only for `LandHex` units, removes its ID from `embarked_ground_units` when `Embarked`, and purges it from `field_hq_subordinates` (including cross-power allied `FieldHq`s).
     * *Ports & Task Forces:* `add_port_ship` / `relocate_port_ship` require land `port_level > 0`, `TheaterBranchCommand | FieldHq` ownership, and update `DynamicSpatialIndex` atomically. `assemble_task_force` rejects empty or duplicate `ship_ids` upfront, requires `sea_hex` to be a sea hex adjacent to every ship's `port_hex` and `command_node_id` to be a power-owned `TheaterBranchCommand | FieldHq`, preserves per-ship `ShipRecord::owner_nation` with same controlling `MajorPower` custody, and initializes `movement_points_remaining` to min `effective_naval_stats(..., ship.refit_tier).speed_knots` and `has_acted = false`. `disband_task_force` rejects non-empty `embarked_ground_units`, requires `port_hex` to be a land hex with `port_level > 0` adjacent to `tf.sea_hex` and owned/friendly-accessible by `tf.owner_nation`, returns each ship to its original `owner_nation`, and prunes `turn_meta.combat_support`. `set_task_force_ship_hp_and_xp` enforces `hp_bps` in `1..=BPS_SCALE` (`refit_tier: None` = leave unchanged); `set_task_force_convoy_mission` validates `route_id` in `static_scenario.convoy_routes`. `sink_ships_in_task_force` atomically removes sunk ships and deterministically destroys excess embarked ground units in descending `UnitId` order when remaining lift capacity falls below embarked count (removing the `TaskForce` cleanly if zero ships remain); `destroy_task_force` atomically removes TF, ships, and embarked units; both atomically purge every destroyed embarked `UnitId` from its owning `FieldHq`'s `field_hq_subordinates` (including cross-power allied `FieldHq`s) and prune removed `TaskForceId`s from `turn_meta.combat_support`.
     * *Air Wings & Fixed Attachments:* `add_air_wing` / `rebase_air_wing` require land `airfield_level > 0`, `TheaterBranchCommand | FieldHq` ownership, and `1..=BPS_SCALE`; `set_air_wing_directive` validates `target_hex < width * height`; `destroy_air_wing` prunes `turn_meta.combat_support`. `add_fixed_attachment` validates unique `AttachmentId`, known `owner_power`, owned land `hex`, coastal sea adjacency when `coastal_battery > 0`, and updates `DynamicSpatialIndex`.
   * **Command-Tree Removal, Reassignment & Global ID Allocation:**
     * `add_field_hq` validates unique `node_id`, known `major_power_id`, power-owned `TheaterBranchCommand` `parent_theater_id`, and owned land `hex`. `move_field_hq` validates `node_id` is a `FieldHq`, `dest_hex` is an owned land hex, and re-rasterizes all directly attached on-map subordinate `command_links` across all four domains via `field_hq_subordinates` (skipping `Embarked` entries). `remove_field_hq` validates `node_id` is a `FieldHq`, rejects removal while **any** directly attached active entity (map-deployed or `Embarked`) remains in `field_hq_subordinates` (`CommandTreeViolation`), and atomically reparents any `MinorNationState::default_command_node_id` and `ProductionQueueItem::command_node_id` referencing `node_id` to the `FieldHq`'s parent `TheaterBranchCommand`.
     * `reassign_command` restricts `new_command_node_id` to same-power `TheaterBranchCommand | FieldHq` (rejecting `NationalHighCommand` and foreign powers) and updates `field_hq_subordinates` without rasterizing `command_links` for `Embarked` ground units.
     * All four `allocate_*_id` methods probe forward atomically with a local cursor via `checked_add(1)` skipping occupied IDs in their namespace (`port_ships` union all `TaskForce::ships` for ships), committing `next_entity_seq` only once a free ID is found and leaving `next_entity_seq` unchanged on `u64::MAX` exhaustion (`IntegerOverflow`, emitting `dyn_u_<seq>`, `dyn_s_<seq>`, `dyn_tf_<seq>`, `dyn_aw_<seq>`).
   * **Shared-Field, Hex, Economy, Event & Reveal Preconditions (Parity with `from_checkpoint`):**
     * *Hex Mutators:* `set_hex_owner` rejects out-of-bounds or sea hexes (`InvalidTerrain`), unknown or unspawned nations (`UnknownEntity` / `InvalidStateTransition`), and `None` on any hex holding non-zero factories, an active `FieldHq`, or a `FixedAttachment`. `set_hex_factories`, `set_hex_mine_developed`, `set_hex_fort_level`, `set_hex_infra_damage`, `set_hex_supply_level`, and `set_hex_air_interdiction` require land-only hexes (`InvalidTerrain` on sea); `set_hex_factories` requires owned land; `set_hex_mine_developed(true)` requires `hex` in `static_scenario.deposit_hexes`.
     * *Economy & Tech:* `set_power_economy` validates `power` exists, non-negative `materials`/`fuel`/`manpower`/`available_ic`, `last_ic_headroom_bps <= BPS_SCALE`, and `0`-strips `materials`. `set_production_queue` validates `power` exists and every item has `controlling_major_power(owner_nation) == Some(power)`, spawned non-capitulated `owner_nation`, `power`-owned `TheaterBranchCommand | FieldHq`, domain-matched `unit_type_id`/`target_hex`, and `0 <= remaining_ic <= total_ic` (permitting `vec![]` on capitulated powers for `RSK-133` cleanup). `advance_unlocked_tech_tier` validates `power` and `track` exist, enforcing strict `new_tier > current_tier` (`InvalidStateTransition` if `<= current_tier`, `OutOfBounds` if `> track.max_tier`); `set_tech_progress_ic` validates `power` and `track` exist and `>= 0` (stripping `0` entries); `set_convoy_interdiction_bps` validates `route_id` exists and `<= BPS_SCALE`.
     * *Weather, Events, Reveals & Combat Support:* `set_weather_zone_state` validates known `zone_id`; `set_decision_flag` validates key hygiene (`scenario_schema::is_valid_key_string`) and strips `false`; `mark_one_shot_event_fired` requires known `one_shot == true` event not already fired; `set_pending_decision`/`clear_pending_decision` validate known events (`set_pending_decision` requires `decision_prompt.target_major_power == power`); `apply_transient_reveals`/`clear_transient_reveals` reject unknown, vacated, or unspawned Neutral `SideId`s and out-of-bounds `HexId`s and never insert/retain empty sets; `set_combat_support` requires an in-bounds land `target_hex` and validates every `supporting_air_wings`/`supporting_task_forces` ID exists and belongs to `attacker_side`.
7. **Build Pipeline Step 2 (`crates/xtask` -> `packages/protocol-types`):**
   * `crates/xtask` adds `sim_core = { path = "../sim_core", features = ["codegen"] }` and extends `generate_in_memory()` to export JSON Schema Draft 2020-12 and ESM TypeScript DTOs (`ts_rs::Config::default().with_import_extension(Some("js"))`, LF normalized) strictly for the transitive closure of the 5 root DTOs (§2.1), enforces fail-closed `bigint`-token rejection directly inside `generate_in_memory()`, updates `ts/index.ts`, and recomputes `PROTOCOL_ABI_VERSION` without mutating Rust source crates.

### 2.5 System Invariants

| Invariant ID | Traceability | Specification |
| :--- | :--- | :--- |
| **INV-1** | `CINV-1`, `RSK-001`, `RSK-070`, `RSK-074`, `RSK-078`, `RSK-097`, `RSK-122` | `sim_core` uses strictly pure integer/fixed-point arithmetic (zero raw floats, zero `usize`/`isize` in hashed/serialized state) with checked/saturating/`i128` widening math, domain-separated `u32_be(count)` length-framed canonical binary SHA-256 `WorldStateHash` over canonically normalized maps (covering `action_seq` and `transient_reveals`, excluding `Arc` addresses and derived `DynamicSpatialIndex`), exact `WorldDynamicState` checkpoint round-trips, and collision-free SHA-256 counter PRNG streams (`SimPhaseId(u16)`, `SimDomainId`, expanded `EntityRngKey`, zero-bound guard, monotonic `draw_idx`, strict-inequality rejection) producing bit-identical outputs across Windows `x86_64`, Linux `x86_64`, and `wasm32-unknown-unknown`. |
| **INV-2** | `CINV-2`, `RSK-040`, `RSK-075`, `RSK-121`, `RSK-122` | `WorldState`, raw `DomainEvent` streams, and `action_seq` are ground truth restricted strictly to authoritative simulation, FoW, and checkpoint cuts (§2.3.5), prohibiting `FowView`-only validation, AI, and UI callers from querying `WorldState` directly; `RoleTopology` excludes `FieldHq` coordinates and `FieldHq` IDs (`RoleCommandNodeKind`, `CommandNodeSummary::children` closed over strategic keys); `WorldState` enforces strictly two playable sides (`Allies`, `Axis` on `StaticScenario::sides`) with immutable permanent `MajorPower` `SideId`s gated by coupled one-way `belligerent: bool` (pair-wise `belligerent == true` for hostile attacks/raids and cross-power friendly access), isolated 1:1 neutral `SideId`s for unaligned/`spawnable_midgame` `MinorNation`s, `SideId`-keyed `transient_reveals`, and static separation of `AiRngKey` from `WorldState::action_seq`. |
| **INV-3** | `REV-004` (supersedes `CINV-4` Stage 2 rollback), `RSK-011` | `WorldState` mutations are strictly forward-only with zero rollback, CoW bucket wrappers, or staging-transaction machinery (`Arc<StaticScenario>` remains shared read-only); every `sim_core` constructor, checkpoint loader, `MemoryEnvelope` deserializer, and mutator validates all preconditions upfront before writing so illegal operations or malformed inputs fail closed via `SimError` with zero partial state mutation. |
| **INV-4** | `CINV-6`, `RSK-040`, `RSK-041`, `REV-092` | Every active ground unit, Field HQ, port ship, Task Force, and air wing remains attached to an acyclic single-owner 3-tier `MajorPower` command tree (`TheaterBranchCommand | FieldHq` for active entities/queues; `remove_field_hq` blocked while any directly attached active map-deployed or `Embarked` subordinate references `node_id` while reparenting minor defaults/queues; `ReassignCommand` restricted to same-power `TheaterBranchCommand | FieldHq`; destroyed embarked units purged atomically from `field_hq_subordinates`); at most one non-embarked primary ground unit occupies any land hex (matching `O(1)` occupancy); every `ShipId` is conserved exclusively in `port_ships` XOR exactly one `TaskForce` (preserving per-ship `owner_nation`, `u32` `amphibious_capacity` bounds, friendly-access embark compatibility, and atomic sunk-transport cleanup); all active `strength_bps`/`hp_bps` stay in `1..=BPS_SCALE`; derived `RoleTopology` maintains valid monotonic `staff_cycle` waves, 1:1 `TheaterBranchCommand <-> TheaterBranchCommander` bijection (`<= MAX_THEATERS_PER_POWER`, `<= 64`-byte truncated slugs) over canonical `entities.power_roles`, and `CommandNodeSummary::children` closed strictly over strategic keys in `PowerRoleTopology::command_tree` (zero `FieldHq` IDs); and `verify_cinv6()` audits these invariants. |
| **INV-5** | `CINV-8`, `RSK-019`, `RSK-048`, `RSK-051` | `StaticHex` is flat `Copy` with zero per-hex heap allocations (interned zone slots + sparse `city_names`), `DynamicSpatialIndex` is decoupled from `EntityState` with `free_unit_slots` recycling and audited by `verify_cinv6()`, `ground_unit_at` is `O(1)`, and `query_viewport_chunks` short-circuits inverted/off-map inclusive `HexRect`s and inspects strictly `16x16` chunks (`u32` `ChunkId`, hex-space integer supercover `CommandLinkRef`s, unioned `convoy_routes`); pure ZOC, `tier: u8` airfield-range, sea-zone/port/convoy, `DiplomaticStatusView`, `MaterialMap`, `VeterancyXp`, and `StaticScenario` tech-stat kernels run without `WorldState` dependency and `WorldState::*` convenience wrappers delegate directly to them. |
| **INV-6** | `RSK-012`, `RSK-037`, `RSK-049`, `RSK-077`, `RSK-079`, `RSK-123`, `RSK-124`, `RSK-125`, `RSK-126`, `RSK-136` | `crates/sim_core` builds cleanly on `wasm32-unknown-unknown` with zero `schemars`/`ts-rs`/C `*-sys` crates in normal deps and zero non-test panic Clippy violations; `MemoryEnvelope` enforces exact `MEMORY_SCHEMA_VERSION = "1.0"`, `#[serde(deny_unknown_fields)]`, raw-byte SHA-256 digest checks, and `verify_for_owner` faction/bank binding; unit-only wire enums enforce `#[serde(rename_all = "snake_case")]`; `crates/xtask` exports strictly the 5-DTO transitive closure into `packages/protocol-types` with native `bigint` rejection, recursive `additionalProperties: false` checks across every fixed-property object and tagged-variant schema node, zero `xtask -- check` drift, and clean TypeScript 6.0.3 ESM compilation. |
| **INV-7** | Brownfield `MODIFY` Preservation | Additive opt-in `codegen` impls in `crates/scenario_schema` (scoped strictly to Cut 2 DTO-referenced types in `types/mod.rs` and `types/factions.rs`), additive read-only `validate_canonical_bundle` / `is_valid_key_string` helpers in `crates/scenario_schema/src/{lib.rs, validate.rs}`, workspace edits in `Cargo.toml`, and `crates/xtask` extensions preserve 100% of existing `scenario_schema` default/`wasm32`/`cli` behavior, `ScenarioBundle` serialization/`ScenarioBundleHash`, `AssetManifest.schema.json`/`AssetManifest.ts` outputs, `xtask` symlink/junction/CRLF guards, and `crates/xtask` exclusion from workspace `default-members`. |

### 2.6 External Versions

`sim_core` introduces **zero new external dependencies**; all crate and toolchain versions reuse the workspace pins locked in `Cargo.toml`, `rust-toolchain.toml`, and `package.json`:

| Dependency / Tool | Pinned Version / Spec | Purpose & Feature Flags | Official Source URL |
| :--- | :--- | :--- | :--- |
| **Rust Toolchain** | `1.100.1` (Edition `2024`, `wasm32-unknown-unknown`) | Pinned in `rust-toolchain.toml` for deterministic native + WASM compilation (`CINV-1`) | https://releases.rs/docs/1.100.1/ |
| **`serde`** | `1.0.229` (`features = ["derive"]`) | Strict `#[serde(deny_unknown_fields)]` wire DTO and checkpoint serialization | https://crates.io/crates/serde |
| **`serde_json`** | `1.0.154` | Wire DTO JSON round-trips and schema serialization in `xtask` | https://crates.io/crates/serde_json |
| **`sha2`** | `0.11.1` | Canonical binary `WorldStateHash`, `MemoryEnvelope` digest, and counter-based PRNG PRF | https://crates.io/crates/sha2 |
| **`thiserror`** | `2.0.21` | Typed panic-free `SimError` definitions | https://crates.io/crates/thiserror |
| **`schemars`** | `1.2.3` (opt-in `codegen` feature only) | JSON Schema Draft 2020-12 export for `sim_core` DTOs via `xtask` | https://crates.io/crates/schemars |
| **`ts-rs`** | `12.0.1` (opt-in `codegen` feature only; `with_import_extension(Some("js"))`) | ESM TypeScript DTO export for `sim_core` DTOs via `xtask` | https://crates.io/crates/ts-rs |
| **`wasm-bindgen` / `wasm-bindgen-cli`** | `0.2.130` (dev-dep + CLI lock) | `wasm32-unknown-unknown` test harness bridge (`RSK-078`) | https://crates.io/crates/wasm-bindgen |
| **`wasm-bindgen-test`** | `0.3.80` (dev-dep, paired with `wasm-bindgen 0.2.130`) | Node 22 LTS `wasm32` hash/PRNG parity tests (`RSK-070`, `RSK-078`) | https://crates.io/crates/wasm-bindgen-test |
| **Node.js** | `22 LTS` | `wasm-bindgen-test-runner` host and `@open-hex/protocol-types` ESM smoke test | https://nodejs.org/en/about/previous-releases |
| **`pnpm`** | `12.25.1` | Offline monorepo JS/TS workspace manager (`"packageManager"`) | https://pnpm.io/ |
| **TypeScript** | `6.0.3` | Compiles `packages/protocol-types/generated/ts/*.ts` into ESM `dist/` (`RSK-136`) | https://www.typescriptlang.org/ |

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In-Scope vs. Out-of-Scope Boundaries
* **In Scope:** `crates/sim_core` deterministic simulation kernel and cross-language wire DTOs (§2.1–§2.4), opt-in `codegen` impls on Cut 2 DTO-referenced `crates/scenario_schema` types (§2.1), and `crates/xtask` + `packages/protocol-types` Step 2 codegen/drift-gate updates (§2.4 Item 7, §4.1).
* **Out of Scope (Handled by Later Cuts or Post-v1):**
  * Persistent Fog-of-War visibility calculation/caching, `FowView`, `Stage2ValidationView`, `TheaterFowSlice`, `RenderSlice`, `Side`-filtered `TurnEventLog`/`CombatReport`, read-only `validate_action` harness, `SimulationEngine` trait, and `testkit` (Cut 3 `fog_of_war`, `RSK-071`).
  * Domain gameplay rules: seasonal weather ticks, ground movement/combat/ambushes, Dijkstra supply propagation (Cut 4 `ground_and_supply`); factory IC scaling, R&D rolls, production/reinforcement/refit, convoy throughput (Cut 8 `economy_and_production`); diplomatic state machine and declarative event evaluation (Cut 9 `campaign_and_events`); naval/air combat, `reconcile_captured_facility`, convoy raiding, Air Directive resolution (Cut 10 `naval_and_air_ops`); and sequential Major Power turn orchestration (Cut 11 `turn_engine`).
  * Save/PBEM container framing, compression, `EndTurn` replay log wrapping, and LRU keyframe caching (Cut 12 `match_protocol`).
  * Rust-side `PROTOCOL_ABI_VERSION` codegen emission (deferred to wire-protocol boundaries in Cut 5 `tactical_executor` and Cut 14 `wasm_bridge`; `crates/sim_core` remains free of codegen-mutated Rust files).
  * `wasm-bindgen` JS FFI bindings and dual `wasm-pack` web/Node distributions (Cut 14 `wasm_bridge`).

### 3.2 Deferred Options & Architectural Trade-offs

| Option / Item | Status | Rationale & Architectural Alignment Note |
| :--- | :--- | :--- |
| **Transactional Rollback, `Stage2StagingTx`, Undo Journals & `Arc::make_mut` CoW Snapshots (`RSK-045`, `RSK-066`, `RSK-072`, `RSK-119`)** | **Eliminated by Architectural Decision (`REV-004`; Adopted Forward-Only Mutators)** | Stage 2 rollback, `WorldState::try_transact`, `Stage2StagingTx`, manual append-only undo journals, and `Arc::make_mut` CoW bucket wrappers were eliminated from `sim_core` by architectural decision (superseding `RSK-045`/`RSK-066`/`RSK-072`/`RSK-119` Stage 2 snapshot rollback; valid Stage 2a actions remain committed forward-only and `docs/openspec/architecture_brief.md` `CINV-4` is aligned accordingly). Action legality is pre-validated read-only before mutating, and all `sim_core` writes enforce upfront precondition checks with zero partial mutation (`INV-3`) while retaining `Arc<StaticScenario>` for immutable blueprint sharing. |
| **Inline `ChaCha8` block cipher or interned `u32` SplitMix64 PRNG (`RSK-097`, `RSK-122`)** | **Deferred / Rejected for v1 (Adopted direct SHA-256 counter PRF)** | Direct domain-separated SHA-256 over length-framed typed `EntityRngKey` reuses already-pinned `sha2 0.11.1` (zero new crates, zero handwritten cipher code), guarantees injective collision-free composite string keys regardless of spawn order, and costs <1 ms/turn at v1 draw volumes. |
| **Immutable Turn-0 `RoleTopology` (always binding aligned minors to existing theaters) (`RSK-041`, `REV-092`)** | **Available as opt-in override (`target_command_node: Option<CommandNodeId>`)** | Honors `architecture_brief.md`'s runtime minor `TheaterBranchCommand` creation + `REV-092`'s 1:1 `RoleTopology` bijection by default (failing closed at `MAX_THEATERS_PER_POWER = 32`), while allowing `campaign_and_events` to pass an explicit existing `TheaterBranchCommand` when desired. |
| **Embedding `EndTurn` as a 5th `TurnAction` variant (`RSK-133`)** | **Rejected for v1** | Keeping `TurnAction` strictly to the 4 gameplay domains prevents `EndTurn` from leaking into LLM Stage 2 schemas or `tactical_executor` action lists; `EngineTransport`/`turn_engine` expose explicit `end_turn` and `match_protocol` wraps `Action \| EndTurn` in replay streams. |
| **Streaming JSON `WorldState` canonical hashing** | **Rejected for v1 (Adopted direct canonical binary SHA-256 framing)** | Formatting up to 1M dense hex structs into ASCII JSON per turn hash wastes tens of MB of serialization overhead; direct big-endian binary framing over canonical fields is sub-millisecond on theater maps and 100% arch/WASM bit-identical. |
| **>2 playable sides & pre-war `MajorPower` FoW isolation (`RSK-075`)** | **Deferred to v2** | v1 models strictly two playable sides (`Allies`, `Axis`) with immutable `MajorPower` `SideId`s gated by `belligerent: bool` and isolated neutral `MinorNation` `Side`s. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [x] | `Cargo.toml` | `probe` |
| [x] | `Cargo.lock` | `probe` |
| [x] | `crates/sim_core/Cargo.toml` | `linter, probe` |
| [x] | `crates/sim_core/src/lib.rs` | `unit, linter` |
| [x] | `crates/scenario_schema/src/lib.rs` | `unit, linter` |
| [x] | `crates/scenario_schema/src/validate.rs` | `unit, linter` |
| [x] | `crates/scenario_schema/src/types/mod.rs` | `unit, linter` |
| [x] | `crates/scenario_schema/src/types/factions.rs` | `unit, linter` |
| [x] | `crates/xtask/Cargo.toml` | `linter, probe` |
| [x] | `crates/xtask/src/lib.rs` | `unit, linter` |
| [x] | `packages/protocol-types/tsconfig.json` | `probe` |
| [x] | `packages/protocol-types/generated/schemas/*` | `unit, probe` |
| [x] | `packages/protocol-types/generated/ts/*` | `unit, probe` |

### 4.2 Invariant & Requirement Coverage Table

All verification checks in this cut reference §1.3 and §2.5 and use **Deterministic Assertion** policy (§4.3.2).

| Requirement / Invariant | Primary Verification Tier | Grading / Verification Policy |
| :--- | :--- | :--- |
| **INV-1 / G-1** (`CINV-1`) | `unit` | `Deterministic Assertion` |
| **INV-2 / G-2** (`CINV-2`) | `unit` | `Deterministic Assertion` |
| **INV-3 / G-2** (`REV-004` Forward-Only / Fail-Closed) | `unit` | `Deterministic Assertion` |
| **INV-4 / G-3** (`CINV-6`) | `unit` | `Deterministic Assertion` |
| **INV-5 / G-4** (`CINV-8`) | `unit` | `Deterministic Assertion` |
| **INV-6 / G-5 (Linter)** (`RSK-123`) | `linter` | `Deterministic Assertion` |
| **INV-6 / G-5 (WASM / Dep / ESM Probe)** (`RSK-079`, `RSK-136`) | `probe` | `Deterministic Assertion` |
| **INV-6 / G-5 (Codegen / DTOs / `MemoryEnvelope`)** (`RSK-049`, `RSK-077`, `RSK-126`) | `unit` | `Deterministic Assertion` |
| **INV-7 / G-5 (Brownfield Preservation)** | `unit` | `Deterministic Assertion` |
| **INV-7 / G-5 (Workspace / Isolation Probe)** | `probe` | `Deterministic Assertion` |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Hermetic Offline Verification Plan
All verification runs execute offline against pinned `Cargo.lock`, `pnpm-lock.yaml`, and `rust-toolchain.toml` (§2.6) with zero network access:

1. **Native Workspace Build & Unit/Integration Tests (`CINV-1`, `CINV-2`, `CINV-6`, `CINV-8`, `INV-1`–`INV-7`, `RSK-124`):**
   * `cargo test --offline --locked` (runs workspace `default-members`: `scenario_schema` + `sim_core`, excluding `crates/xtask`)
   * `cargo test --offline --locked -p scenario_schema --features cli` (verifies zero regression in Cut 1 CLI)
2. **`wasm32` Target Compilation & Dependency Isolation Probes (`RSK-039`, `RSK-079`, `REV-091`):**
   * `cargo check --offline --locked --target wasm32-unknown-unknown -p sim_core`
   * `cargo tree --offline --locked -p sim_core --target wasm32-unknown-unknown -e normal` — assert zero occurrences of `schemars`, `ts-rs`, `clap`, or any C `*-sys` crate.
   * `cargo tree --offline --locked -p scenario_schema --target wasm32-unknown-unknown -e normal` — assert Cut 1 isolation remains intact (`INV-7`).
3. **`wasm32` Determinism & Panic-Free Verification (`CINV-1`, `RSK-070`, `RSK-078`):**
   * `cargo test --offline --locked --target wasm32-unknown-unknown -p sim_core --test wasm_parity` (via `.cargo/config.toml` `wasm-bindgen-test-runner` on Node 22 LTS), asserting `WorldStateHash` and PRNG parity against native golden vectors and panic-free `SimError` returns.
   * `cargo test --offline --locked --target wasm32-unknown-unknown -p scenario_schema --test wasm_parity` (`INV-7`).
4. **Static Linters & Formatting (`RSK-123`, `REV-074`):**
   * `cargo fmt --all -- --check`
   * `cargo clippy --offline --locked --all-targets -- -D warnings`
   * `cargo clippy --offline --locked --target wasm32-unknown-unknown -p sim_core -- -D warnings`
   * `cargo clippy --offline --locked -p sim_core --features codegen --all-targets -- -D warnings`
   * `cargo clippy --offline --locked -p scenario_schema --features codegen --all-targets -- -D warnings`
   * `cargo clippy --offline --locked -p xtask --all-targets -- -D warnings`
5. **Codegen Drift Gate, Zero-`bigint` Check, TypeScript 6.0.3 Compilation & Node 22 ESM Smoke Test (`RSK-126`, `RSK-136`):**
   * `cargo test --offline --locked -p xtask` (asserts Draft 2020-12 schemas, recursive `additionalProperties: false` across every fixed-property object and tagged-variant schema node in `schemas/*.schema.json` while `BTreeMap<*Id, V>` map nodes emit typed value schemas, `PROTOCOL_ABI_VERSION` stability, zero `bigint`, and zero source-crate mutations)
   * `cargo run --offline --locked -p xtask -- check` (enforces zero drift and native `bigint`-token rejection inside `generate_in_memory()`; on drift, remediate via `cargo run -p xtask -- codegen`)
   * `pnpm install --offline --frozen-lockfile`
   * `pnpm --filter @open-hex/protocol-types exec tsc -p tsconfig.json`
   * `pnpm --filter @open-hex/protocol-types exec node --input-type=module -e "import { PROTOCOL_ABI_VERSION } from '@open-hex/protocol-types'; import fs from 'node:fs'; for (const s of ['AssetManifest','TurnAction','DomainEvent','MemoryEnvelope','RoleTopology']) { const p = JSON.parse(fs.readFileSync('./generated/schemas/' + s + '.schema.json', 'utf8')); if (p.$schema !== 'https://json-schema.org/draft/2020-12/schema') process.exit(1); } if (!/^[0-9a-f]{64}$/.test(PROTOCOL_ABI_VERSION)) process.exit(1);"`

#### 4.3.2 Behavioral Evaluation Harness Architecture
`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
