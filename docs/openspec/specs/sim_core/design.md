---
sdd_cut_archetype: module
sdd_spec_id: SPEC-sim_core
sdd_level: COMPONENT
sdd_implements: sim_core
---

# Design Specification: `sim_core`

## 1. Overview, Problem Statement & Operational Flows

### 1.1 Overview
`sim_core` (`crates/sim_core`) is the deterministic simulation kernel and canonical runtime state model that powers every playable campaign in `open-hex`—across Human vs. Human (local hotseat and portable play-by-email), Human vs. Standard AI, Human vs. Multi-Agent LLM command staffs, and headless batch runs. *(Traceability note: `CINV-*` Cross-Cut Invariants and `RSK-*` Risk/Decision IDs reference `docs/openspec/architecture_brief.md`; `REV-*` rulings reference `docs/openspec/specs/scenario_schema/implementation_notes.md`.)*

In the finished product, `sim_core` directly enables five core capabilities:
* **Verifiable PBEM turns, action-only replays, and cross-platform match parity:** Maintains the authoritative world map, units, stockpiles, diplomatic state, and seeded randomness using pure integer/fixed-point arithmetic, stateless SHA-256 counter PRNG streams, and canonical SHA-256 state hashing so identical matches execute bit-identically across Windows, Linux, and browser WebAssembly (`CINV-1`).
* **3-tier WWII nations, pre-war neutrality, and unambiguous command chains:** Models playable Allied and Axis Major Powers (including neutral pre-war Major Powers running mobilization, industrial, and R&D turns with war and cross-power transit/basing/supply gated until war entry), isolated neutral Minor Nations, and mid-game breakaway nations alongside acyclic `National High Command -> Theater / Branch Command -> Field HQ -> Combat Units` hierarchies—guaranteeing one primary ground unit per hex, conserved naval ships (exclusively in port rosters or at-sea Task Forces), and single-owner unit custody across combat, capture, and capitulation (`CINV-2`, `CINV-6`).
* **Multi-domain operational math and hardware progression:** Supplies the shared numeric and spatial foundations for ground Zones of Control, airfield operational radii, sea-zone and convoy-route connectivity, cumulative unit combat veterancy (including replacement dilution), Close Air Support and coastal shore-bombardment combat modifiers, hardware technology tier stat bonuses, and open-keyed raw material accounting (`RSK-024`, `RSK-048`, `RSK-051`).
* **Atomic strategic staging and cross-language command contracts:** Enables multi-stage LLM strategic turns (where Civilian Leadership and High Command issue dependent industrial, R&D, production, and diplomatic orders) and compound facility-capture updates to commit atomically or roll back cleanly with zero leftover partial state (`CINV-4`), while defining the canonical cross-language TypeScript/JSON Schema contracts for player/AI turn actions, domain events, live command-staff role topologies, and faction-scoped persistent memory envelopes (`RSK-012`, `RSK-049`, `RSK-077`).
* **Responsive theater- and global-scale maps:** Expands scenario maps into contiguous hex arenas backed by `O(1)` per-hex occupancy tables and a `16x16` chunk spatial index so camera-viewport queries inspect only visible regions rather than scanning the entire world map (`CINV-8`).

### 1.2 Problem Statement
Without a unified deterministic core layer, four concrete classes of gameplay and engineering failures emerge across native desktop, browser WebAssembly, PBEM, and LLM play (detailed normatively in §2.5 `INV-1`–`INV-7`):

1. **Matches Diverging Across Machines or Replays (`CINV-1`, `RSK-001`, `RSK-070`, `RSK-074`, `RSK-078`, `RSK-097`, `RSK-122`):** *In a match:* two PBEM players on Windows and Linux (or a browser replay) could see different combat outcomes or checksum mismatches from the same turn log, or an AI could indirectly observe hidden enemy turn activity. *Technical root cause:* floating-point rounding drift, platform-width `usize`/`isize` in hashed/serialized state, non-canonical map iteration, mutable coupled RNG streams, integer overflow traps, naive 64-bit bit-packing of variable-length string IDs, or leaking `WorldState::action_seq` into AI RNG streams (`CINV-2`).
2. **Half-Applied Turns on LLM/Action Failures & Slow Undo Copies (`CINV-2`, `CINV-4`, `RSK-011`, `RSK-045`, `RSK-066`, `RSK-072`, `RSK-075`, `RSK-119`, `RSK-121`):** *In a match:* if an LLM High Command call times out after Civilian Leadership already spent Industrial Capacity, or a port capture fails partway through, the game would either strand spent resources, corrupt unit ownership, or lag by copying massive map arrays on every turn. *Technical root cause:* multi-step Stage 2a→2b strategic dependencies and cross-cut mutations require deterministic all-or-nothing rollback without cloning immutable scenario data, copying untouched hex arenas on pure economy/diplomacy turns, or maintaining brittle manual inverse undo logs—while keeping permanent two-side (`Allies`/`Axis`) `MajorPower` `Side` immutability (`belligerent: bool`) and isolated neutral `MinorNation` `Side`s intact.
3. **Broken Unit Custody, Phantom Ships & Command-Tree Loops (`CINV-6`, `RSK-040`, `RSK-041`, `REV-092`):** *In a match:* combat losses, port captures, capitulations, or newly entering minor allies (such as Romania or Vichy France) could accidentally stack two armies on one hex, duplicate or vanish ships moving between ports and sea fleets, or orphan units from their theater commander. *Technical root cause:* unchecked direct state mutations can violate single-owner acyclic command trees, one-primary-ground-unit-per-hex occupancy, exclusive port-roster XOR Task Force ship conservation, and 1:1 `TheaterBranchCommand <-> TheaterBranchCommander` `RoleTopology` bijections.
4. **Sluggish Large Maps, Browser WASM Crashes & JS Wire Mismatches (`CINV-8`, `RSK-012`, `RSK-019`, `RSK-037`, `RSK-048`, `RSK-049`, `RSK-077`, `RSK-079`, `RSK-123`, `RSK-125`, `RSK-126`, `RSK-136`):** *In a match:* panning across a global WWII map stalls if every frame scans all hexes, a Rust panic kills the browser WebAssembly instance (`panic = "abort"`), and TypeScript clients crash parsing JSON actions if 64-bit integers are typed as `bigint`. *Technical root cause:* full-map scans scale with total map size (up to `MAX_HEX_COUNT = 1_048_576`) instead of visible viewport area; panics unwind unsafely in `wasm32`; and `ts-rs` 12.0.1 defaults Rust `i64`/`u64` to TypeScript `bigint` despite JSON `number` serialization.

### 1.3 Measurable Goals

| Goal ID | Objective & Plain-English Outcome | Measurable Acceptance Criterion |
| :--- | :--- | :--- |
| **G-1** | **Identical Outcomes Everywhere (`CINV-1`, `RSK-070`, `RSK-078`, `RSK-097`, `RSK-122`)** — Same scenario, seed, and actions always produce the exact same board state, dice rolls, and checksum on Windows, Linux, and browser WASM. | 100% of conformance vectors yield bit-identical `WorldStateHash` SHA-256 digests, `WorldDynamicState` serialization round-trips, collision-free SHA-256 counter PRNG outputs (simulation + isolated AI streams), and checked/widened integer math results across Windows `x86_64`, Linux `x86_64`, and `wasm32-unknown-unknown` (§2.5 `INV-1`). |
| **G-2** | **Clean All-or-Nothing Rollback & Pre-War Neutrality (`CINV-2`, `CINV-4`, `RSK-045`, `RSK-066`, `RSK-072`, `RSK-075`, `RSK-119`, `RSK-121`)** — Failed strategic LLM turns or multi-step updates revert cleanly without wasting map copies, and pre-war neutral powers stay blocked from war/allied transit until war entry. | 100% of aborted `try_transact` closures and dropped `Stage2StagingTx` sessions restore bit-identical pre-transaction `WorldStateHash` (including `action_seq` and `transient_reveals`) with zero dynamic-hex `Arc` clones on non-hex mutations; 100% of two-side/isolated-neutral faction boundaries and pair-wise `belligerent == true` access/attack predicates pass (§2.5 `INV-2`, `INV-3`). |
| **G-3** | **Strict Unit Custody & Live Command Trees (`CINV-6`, `RSK-040`, `RSK-041`, `REV-092`)** — Armies never double-stack, ships are never duplicated or lost between ports and fleets, and mid-game minor allies join cleanly under a Major Power's command structure. | 100% of cyclic command-tree, duplicate ground-hex occupancy, dual-located/orphaned ship, immutable `MajorPower` `Side`, and `> MAX_THEATERS_PER_POWER` mid-game alignment/spawn violations fail closed with typed `SimError` and zero state mutation while valid alignments preserve 1:1 `RoleTopology` bijection (§2.5 `INV-4`). |
| **G-4** | **Fast Viewport Queries & Shared Wargame Math (`CINV-8`, `RSK-019`, `RSK-048`, `RSK-051`)** — Map queries scale with what is on screen rather than total map size, and shared ZOC, air-range, sea-zone, veterancy, and tech formulas stay consistent everywhere. | Fixed-viewport `16x16` chunk queries touch constant chunk/hex counts as total map area scales from `32x32` to `256x256`+ (zero full-map scans); `O(1)` occupancy and 100% of pure ZOC, airfield-range, sea-zone/port adjacency, `MaterialMap` absent-key-zero, `VeterancyXp` dilution/tier, and `ScenarioBundle::tech` stat queries match expected golden outputs (§2.5 `INV-5`). |
| **G-5** | **Crash-Free WASM & Synced Rust/TypeScript Contracts (`RSK-012`, `RSK-037`, `RSK-049`, `RSK-077`, `RSK-079`, `RSK-123`, `RSK-124`, `RSK-125`, `RSK-126`, `RSK-136`)** — Browser builds stay small and panic-free while TypeScript clients consume auto-generated, JSON-safe schemas with zero manual drift. | 0 `schemars`/`ts-rs`/C `*-sys` crates in `wasm32` normal dependency graph, 0 non-test panic Clippy violations, 100% `wasm32` test parity, 0 `xtask -- check` drift, 0 `bigint` emissions on JSON-wire TypeScript DTOs, 100% non-destructive preservation of Cut 1 `scenario_schema` `AssetManifest` schemas/hashes/tests, and clean TypeScript 6.0.3 ESM compilation in `@open-hex/protocol-types` (§2.5 `INV-6`, `INV-7`). |

### 1.4 Critical User Journey (CUJ) Operational Matrix

`sim_core` is a pure-Rust library crate (`crates/sim_core`) with workspace codegen integration through `crates/xtask`; gameplay engine operations are verified via native/`wasm32` test commands and Step 2 `xtask` CLI runs.

| CUJ ID / Flow | CLI Invocation | Disk State Transition | Exit / Error Behavior |
| :--- | :--- | :--- | :--- |
| **CUJ-1: Start a Campaign & Verify Cross-Platform Board Checksum** *(Expand validated scenario + seed into live world state on desktop and WASM)* | `cargo test -p sim_core --test state_and_determinism` and `cargo test --target wasm32-unknown-unknown -p sim_core --test wasm_parity` (§4.3.1) | Read-only in-memory `WorldState::from_scenario(&bundle, match_seed)` expansion from sparse `MapBundle` into dense `Vec<HexDynamicState>`, `O(1)` occupancy, `16x16` chunks, and `RoleTopology`. Zero files written. | Exits `0` asserting bit-identical `WorldStateHash` across native and `wasm32`, or returns typed `Err(SimError)` with zero panics on invalid/overflowing inputs (§2.2). |
| **CUJ-2: Stage & Roll Back a Multi-Step Strategic Turn** *(Apply dependent Civilian/High Command orders safely and discard cleanly on failure)* | `cargo test -p sim_core --test transactions_and_cinv6` (§4.3.1) | Pure in-memory CoW `Arc::make_mut` transaction staging, commit, and error/drop rollback across economy, hex, entity, `action_seq`, and `transient_reveals` buckets. Zero files written. | Exits `0` asserting bit-identical pre-transaction `WorldStateHash` on rollback and zero `hexes` `Arc` clones (`Arc::ptr_eq`) on non-hex transactions; returns `Err(E)` cleanly on closure error. |
| **CUJ-3: Move Armies, Compose Fleets & Align Mid-Game Minor Nations** *(Enforce unit custody, ship conservation, and live command trees)* | `cargo test -p sim_core --test transactions_and_cinv6` (§4.3.1) | Pure in-memory command-tree, ground-unit move/spawn/destroy, port↔Task Force ship transfer, air-wing rebase, capitulation, and `MinorNation` alignment/spawn mutations updating live `RoleTopology`. Zero files written. | Exits `0` asserting `WorldState::verify_cinv6()` holds after every legal transition and illegal transitions fail closed with typed `SimError` and unchanged `WorldStateHash`. |
| **CUJ-4: Query Visible Map Area, Combat Rules & Seeded Dice Rolls** *(Viewport-bounded chunk lookups, ZOC/air/sea checks, tech bonuses, and PRNG)* | `cargo test -p sim_core --test spatial_and_prng` and `cargo test --target wasm32-unknown-unknown -p sim_core --test wasm_parity` (§4.3.1) | Pure in-memory read-only viewport chunk queries, `O(1)` hex occupancy lookups, ZOC/airfield-range/sea-zone/belligerent predicates, `ScenarioBundle::tech` stat resolution, and SHA-256 counter PRNG draws. Zero files written. | Exits `0` asserting constant chunk inspection under fixed viewport (`CINV-8`), collision-free simulation/AI PRNG parity across native & `wasm32`, and safe `Err`/`None` on out-of-bounds or invalid queries. |
| **CUJ-5: Save/Reload World Snapshot & Verify Faction Memory Integrity** *(Round-trip dynamic state checkpoints and check faction-memory digests)* | `cargo test -p sim_core --test state_and_determinism` (§4.3.1) | Pure in-memory serialization/deserialization of `WorldDynamicState` (re-attaching `Arc<StaticScenario>` and rebuilding derived indices) and exact-match `MEMORY_SCHEMA_VERSION` + raw-byte SHA-256 `MemoryEnvelope` verification. Zero files written. | Exits `0` asserting identical `WorldStateHash` post-reload and deterministic `Err(SimError)` on unknown fields, version mismatch, or corrupted `MemoryEnvelope` digest. |
| **CUJ-6: Sync Rust Engine Contracts to TypeScript Packages** *(Regenerate, drift-check, and compile `@open-hex/protocol-types`)* | `cargo run -p xtask -- codegen`, `cargo run -p xtask -- check`, `pnpm --filter @open-hex/protocol-types build` (§4.3.1) | `codegen` updates `packages/protocol-types/generated/{schemas,ts}` (adding `sim_core` DTOs alongside preserved `AssetManifest` outputs); `check` compares read-only; `build` compiles ESM `dist/`. | `codegen` exits `0`; `check` exits `0` on zero drift or `1` listing drifted paths; `tsc` and Node 22 ESM smoke test exit `0` with zero `bigint` wire types. |

---

## 2. Architecture, Interface Schemas & System Invariants

### 2.1 High-Level Architecture & Module Topology

**Plain-English Summary:** When a campaign starts, `sim_core` splits the validated scenario into two halves: a read-only **blueprint** (`Arc<StaticScenario>` containing terrain, map edges, unit templates, tech tables, and event rules that never change) and a **live board** (`WorldState`) divided into five independent copy-on-write buckets (`hexes`, `entities`, `economy`, `diplomacy_weather`, `transient_reveals`). Every mutation passes through guardrailed mutators that keep unit ownership, ship conservation, `O(1)` hex occupancy, and `16x16` map chunks synchronized, while transactions (`try_transact` / `Stage2StagingTx`) copy only the buckets actually touched.

```mermaid
flowchart TD
    Bundle["Validated ScenarioBundle<br/>(from scenario_schema)"] --> Init["WorldState::from_scenario(bundle, seed)"]
    Init --> Static["Arc&lt;StaticScenario&gt;<br/>(Immutable Terrain/Edges, UnitTypes,<br/>Tech/Economy/Event Defs, Static Chunks)"]
    Init --> Dyn["WorldState (CoW Dynamic Buckets)"]

    subgraph Dyn["WorldState — Domain-Partitioned Arc::make_mut Buckets"]
        Meta["Arc&lt;TurnMetaState&gt;<br/>(seed, turn, action_seq, next_entity_seq,<br/>active_power, victor, CombatSupportInput)"]
        Hexes["Arc&lt;Vec&lt;HexDynamicState&gt;&gt;<br/>(Dense Copy Flat Arena: owner slot,<br/>supply, damage, interdiction, factories, mine)"]
        Entities["Arc&lt;EntityState&gt;<br/>(Command Trees, Live RoleTopology, Units,<br/>Port Ships, Task Forces, Air Wings,<br/>Derived O(1) Occupancy &amp; 16x16 Chunks)"]
        Econ["Arc&lt;EconomyState&gt;<br/>(MaterialMap Stockpiles, Fuel/Manpower/IC,<br/>unlocked_tech_tier, Production Queue,<br/>route.current_interdiction_bps)"]
        Diplo["Arc&lt;DiplomacyWeatherState&gt;<br/>(2 Playable Sides + Neutral Sides,<br/>belligerent/capitulated, zone.weather,<br/>decision_flags, fired_one_shot_events)"]
        Reveals["Arc&lt;BTreeMap&lt;SideId, BTreeSet&lt;HexId&gt;&gt;&gt;<br/>(Turn-Cleared Transient Recon/Contact Reveals)"]
    end

    Dyn --> Mut["CINV-6 Mutators &amp; CoW Transactions<br/>(try_transact / Stage2StagingTx)"]
    Dyn --> Query["Pure Read-Only Queries &amp; Kernel<br/>(16x16 Viewport Chunks, O(1) Occupancy,<br/>ZOC/Air/Sea/Belligerent Predicates,<br/>Tech Modifiers, VeterancyXp, SHA-256 PRNG)"]
    Dyn --> Hash["Canonical Binary SHA-256 Hasher<br/>&amp; WorldDynamicState Checkpoint Serde"]
    DTO["Cross-Language Wire DTOs (opt-in codegen)<br/>(TurnAction, DomainEvent, MemoryEnvelope, RoleTopology)"] --> Xtask["crates/xtask -&gt; packages/protocol-types<br/>(JSON Schema 2020-12 + ESM TS, zero bigint)"]
```

**Workspace, Feature Isolation & Brownfield Preservation (`RSK-039`, `RSK-079`, `RSK-123`, `RSK-124`):**
* Root `Cargo.toml` adds `"crates/sim_core"` to both `members` and `default-members`, keeping `crates/xtask` excluded from `default-members` so `codegen` dependencies never unify into normal or `wasm32` builds.
* `crates/sim_core/Cargo.toml` defines `default = []` (pure Rust, `wasm32`-clean: depends strictly on `scenario_schema`, `serde`, `serde_json`, `sha2`, `thiserror`; zero C `*-sys` crates, zero `schemars`/`ts-rs`) and opt-in `codegen = ["scenario_schema/codegen", "dep:schemars", "dep:ts-rs"]` enabled solely by `crates/xtask`.
* `crates/sim_core/src/lib.rs` enforces `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]` (`RSK-123`, `REV-003`), with `[target.'cfg(target_arch = "wasm32")'.dev-dependencies]` for `wasm-bindgen` and `wasm-bindgen-test` (`REV-056`).
* **Additive Brownfield Extension in `crates/scenario_schema`:** Shared types re-exported by `sim_core` (`MaterialId`, all 18 validated domain `*Id` newtypes, `HexCoord`, `HexId`, `HexDir`, `NationId`, `PlayableSide`, `TerrainType`, `Season`, `WeatherState`, `NavalShipClass`, `RoleArchetype`, `StaffStagePhase`, `CommandNodeKind`) gain opt-in `#[cfg_attr(feature = "codegen", ...)]` (`schemars::JsonSchema` + `ts_rs::TS`) implementations without `#[ts(export)]` (`REV-036`). The 19 private-field `*Id` newtypes emit JSON Schema `type: "string"` carrying their exact slug regex `pattern` (`^[a-z][a-z0-9_]{0,31}$` or `^[a-z][a-z0-9_-]{0,63}$`) and TypeScript `export type <Name> = string;`. Zero changes occur to default/`wasm32`/`cli` builds, `ScenarioBundle` hashing, or Cut 1 `AssetManifest` outputs (§2.5 `INV-7`).

### 2.2 Public Library API, Constants, Re-Exports & Error Taxonomy

#### Constants & Re-Exports (Zero Duplicate `MaterialId`, `RSK-051`)
* **Owned Constants (`crates/sim_core`):**
  * `pub const MEMORY_SCHEMA_VERSION: &str = "1.0";` (exact-match v1 per `RSK-077`)
  * `pub const CHUNK_SIZE: u16 = 16;` (`CINV-8`, `RSK-019`)
  * `pub const BPS_SCALE: u16 = 10_000;` (`10_000` bps = 100%)
  * `pub const MAX_VETERANCY_XP: u32 = 10_000;` (`RSK-024`)
  * `pub const MAX_JS_SAFE_INT: i64 = (1_i64 << 53) - 1;` (`9_007_199_254_740_991`; JSON-safe TS `number` ceiling)
  * `pub const MAX_MEMORY_PAYLOAD_BYTES: u32 = 4 * 1024 * 1024;` (4 MiB envelope cap)
* **Re-Exported from `scenario_schema`:**
  * Constants: `SCHEMA_VERSION`, `RULESET_VERSION`, `CANONICAL_HASH_VERSION`, `DEFAULT_MATERIAL_ID`, `MAX_HEX_COUNT`, `MAX_STAFF_STAGES`, `MAX_THEATERS_PER_POWER`, `MAX_MAJOR_POWERS`.
  * All 19 validated IDs & map alias: `MaterialId`, `MaterialMap`, `WeatherZoneId`, `SeaZoneId`, `SideId`, `MajorPowerId`, `MinorNationId`, `UnitTypeId`, `CommandNodeId`, `UnitId`, `ShipId`, `TaskForceId`, `AirWingId`, `AttachmentId`, `ConvoyRouteId`, `TechTrackId`, `EventId`, `DecisionOptionId`, `StageId`, `RoleId`.
  * Core geometry & domain vocabularies: `HexCoord`, `HexId`, `HexDir`, `NationId`, `PlayableSide`, `TerrainType`, `Season`, `WeatherState`, `NavalShipClass`, `RoleArchetype`, `StaffStagePhase`, `CommandNodeKind`, `CalendarSpec`, `TechTierModifiers`, `ScenarioBundle`, `ScenarioBundleHash`, `odd_q_neighbors`.

#### Closed Error Taxonomy (`SimError` / `SimErrorCode`)
All constructors, mutators, checked math helpers, checkpoint loaders, and envelope verifiers return `Result<T, SimError>` with zero panics (`RSK-123`) and fixed static error templates (zero reflection of unvalidated strings):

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
// Construction, checkpointing, hashing & structural auditing
impl WorldState {
    pub fn from_scenario(bundle: ScenarioBundle, match_seed: u64) -> Result<Self, SimError>;
    pub fn from_checkpoint(static_scenario: Arc<StaticScenario>, dynamic_state: WorldDynamicState) -> Result<Self, SimError>;
    pub fn static_scenario(&self) -> &Arc<StaticScenario>;
    pub fn to_dynamic_state(&self) -> WorldDynamicState;
    pub fn compute_hash(&self) -> WorldStateHash;
    pub fn verify_cinv6(&self) -> Result<(), SimError>;
    pub fn role_topology(&self) -> &RoleTopology;

    // Domain-partitioned CoW transactions (RSK-045, RSK-066, RSK-072, RSK-119)
    pub fn try_transact<T, E, F>(&mut self, operation: F) -> Result<T, E>
    where
        F: FnOnce(&mut WorldState) -> Result<T, E>;
    pub fn begin_stage2_staging(&self) -> Stage2StagingTx;

    // Sequence & deterministic ID allocators
    pub fn advance_action_seq(&mut self) -> Result<u64, SimError>;
    pub fn allocate_unit_id(&mut self) -> Result<UnitId, SimError>;
    pub fn allocate_ship_id(&mut self) -> Result<ShipId, SimError>;
    pub fn allocate_task_force_id(&mut self) -> Result<TaskForceId, SimError>;
    pub fn allocate_air_wing_id(&mut self) -> Result<AirWingId, SimError>;

    // Spatial, occupancy, diplomatic, tech & pure wargame predicates (CINV-8, RSK-048, RSK-121)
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
    pub fn unlocked_tech_tier(&self, power: &MajorPowerId, track: &TechTrackId) -> u8;
    pub fn effective_tech_modifiers(&self, power: &MajorPowerId, track: &TechTrackId) -> TechTierModifiers;
    pub fn effective_ground_stats(&self, power: &MajorPowerId, unit_type_id: &UnitTypeId) -> Result<EffectiveGroundStats, SimError>;
    pub fn effective_naval_stats(&self, power: &MajorPowerId, unit_type_id: &UnitTypeId) -> Result<EffectiveNavalStats, SimError>;
    pub fn effective_air_stats(&self, power: &MajorPowerId, unit_type_id: &UnitTypeId) -> Result<EffectiveAirStats, SimError>;
    pub fn effective_ic_efficiency_bps(&self, power: &MajorPowerId) -> i32;
}

impl Stage2StagingTx {
    pub fn staged(&self) -> &WorldState;
    pub fn staged_mut(&mut self) -> &mut WorldState;
    pub fn commit_into(self, target: &mut WorldState);
}

// Pure standalone helpers
pub fn compute_world_state_hash(state: &WorldState) -> WorldStateHash;
pub fn hex_distance(a: HexCoord, b: HexCoord) -> u32;
```

### 2.3 Core Data Models & Cross-Domain Contracts

**Fail-Closed Schema Rule:** Every deserialized wire or checkpoint struct enforces `#[serde(deny_unknown_fields)]`, zero raw floats (`f32`/`f64`), zero platform-width integers (`usize`/`isize`), and canonical `BTreeMap`/`BTreeSet` maps. Any unknown field, out-of-range numeric/bps value, invalid slug, non-safe 64-bit wire integer (`|v| > MAX_JS_SAFE_INT`), or version mismatch fails closed with `SimError` and zero state mutation.

#### 1. `StaticScenario`, `WorldState` & `WorldDynamicState` (`CINV-1`, `RSK-045`)
* **`StaticScenario`** (immutable `Arc`-shared substrate constructed once in `WorldState::from_scenario`):
  * Stores `bundle_hash: ScenarioBundleHash`, `meta: ScenarioMeta`, `map_width: u16`, `map_height: u16`, `chunk_cols: u16`, `chunk_rows: u16`, canonical sorted `nation_table: Vec<NationId>` (interning every declared `MajorPower` and `MinorNation` into compact `Copy` `NationSlot(u16)` indices for zero-heap per-hex ownership), dense `static_hexes: Vec<StaticHex>` (`terrain`, `weather_zone_id`, `sea_zone_id`, `city_name`, `victory_points`, `port_level`, `airfield_level`, `depot_level`, `base_fort_level`, `rail`, `road`, `river_mask: u8`, `strait_mask: u8` — 6-bit `HexDir` masks), `sea_zones`, `weather`, `unit_types`, `economy_rules`, `deposit_hexes`, `convoy_routes`, `tech`, `events`, `minor_mobilization_forces`, and `static_chunk_index: Vec<StaticChunkData>` (precomputed per-`16x16`-chunk `weather_zones`, `sea_zones`, and spanning `convoy_routes`).
* **`WorldState` Dynamic CoW Buckets** (all internal `Arc` fields crate-private so mutations route strictly through §2.4 `CINV-6` mutators):
  * `turn_meta: Arc<TurnMetaState>`: `match_seed: u64`, `turn: u32` (1-based), `active_side: PlayableSide`, `active_power_index: u16`, `action_seq: u64` (excluded from `FowView` per `CINV-2`/`RSK-122`), `next_entity_seq: u64`, `victor: Option<PlayableSide>`, `combat_support: Option<CombatSupportInput>`.
  * `hexes: Arc<Vec<HexDynamicState>>`: flat contiguous dense arena of `width * height` `Copy` entries (~16 bytes/hex, zero heap allocations): `owner: Option<NationSlot>`, `supply_level: u16`, `infra_damage: u16`, `air_interdiction: u16`, `fort_level: u8`, `civilian_factories: u16`, `military_factories: u16`, `mine_developed: bool`.
  * `entities: Arc<EntityState>`:
    * Canonical state: `command_nodes: BTreeMap<CommandNodeId, CommandNodeState>`, `role_topology: RoleTopology`, `ground_units: BTreeMap<UnitId, GroundUnitState>` (with `location: GroundUnitLocation` = `LandHex { hex: HexId } | Embarked { task_force_id: TaskForceId }`, preventing embarked units from ghost-occupying departure land hexes), `port_ships: BTreeMap<ShipId, PortShipState>`, `task_forces: BTreeMap<TaskForceId, TaskForceState>` (owning `ships: BTreeMap<ShipId, ShipRecord>`, `embarked_ground_units: BTreeSet<UnitId>`, `convoy_mission: Option<ConvoyMissionAssignment>`), `air_wings: BTreeMap<AirWingId, AirWingState>` (owning `directive: Option<ActiveAirDirective>`), `fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentState>`.
    * Derived in-memory acceleration caches (maintained atomically by §2.4 mutators; excluded from `WorldDynamicState` serde and canonical SHA-256 hash; rebuilt deterministically in `from_checkpoint`): `hex_ground_occupancy: Vec<Option<UnitSlot>>` (4 bytes/hex `Copy` slot index into `unit_slots: Vec<Option<UnitId>>` for `O(1)` lookup) and `dynamic_chunk_index: Vec<DynamicChunkEntities>` (per-`16x16`-chunk sets of `ground_units`, `task_forces`, `air_wings`, `port_ships`, `field_hqs`, `fixed_attachments`, and rasterized spanning `command_links: BTreeSet<(CommandNodeId, CommandNodeId)>`).
  * `economy: Arc<EconomyState>`: `stockpiles: BTreeMap<MajorPowerId, PowerEconomyState>` (`materials: MaterialMap`, `fuel: i64`, `manpower: i64`, `available_ic: i64`, `last_ic_headroom_bps: u16`), `unlocked_tech_tier: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, u8>>` (initialized from `ScenarioBundle::tech.initial_tech_tiers`, zero entries stripped, monotonic), `tech_progress_ic: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, i64>>`, `production_queue: BTreeMap<MajorPowerId, Vec<ProductionQueueItem>>`, `convoy_interdiction_bps: BTreeMap<ConvoyRouteId, u16>` (`route.current_interdiction_bps`).
  * `diplomacy_weather: Arc<DiplomacyWeatherState>`: `sides: BTreeMap<SideId, SideDef>`, `major_powers: BTreeMap<MajorPowerId, MajorPowerState>` (`side_id` immutable, `belligerent: bool`, `capitulated: bool`, `morale_bps: u16`, `mobilization_bps: u16`, `capital_hex: HexId`), `minor_nations: BTreeMap<MinorNationId, MinorNationState>` (`side_id`, `controlling_major_power: Option<MajorPowerId>`, `default_command_node_id: Option<CommandNodeId>`, `belligerent: bool`, `capitulated: bool`, `spawned: bool`, `alignment: Option<InitialAlignment>`, `morale_bps: u16`, `mobilization_bps: u16`, `capital_hex: HexId`), `weather_zones: BTreeMap<WeatherZoneId, WeatherState>` (`zone.weather`), `decision_flags: BTreeMap<String, bool>`, `fired_one_shot_events: BTreeSet<EventId>`, `pending_decisions: BTreeMap<EventId, MajorPowerId>`.
  * `transient_reveals: Arc<BTreeMap<SideId, BTreeSet<HexId>>>`: per-side turn-cleared transient recon/contact reveal set (`RSK-057`, `RSK-069`, `RSK-073`, `RSK-121`).
* **`WorldDynamicState` (Serializable Checkpoint Payload for `match_protocol`):** Mirrors the canonical dynamic fields above (converting `Option<NationSlot>` hex owners to canonical `Option<NationId>` or validated `scenario_bundle_hash`-bound `NationSlot` table, omitting derived occupancy/chunk caches), derives `Serialize`/`Deserialize` with `#[serde(deny_unknown_fields)]`, and passes full `verify_cinv6()` + `bundle_hash` verification inside `WorldState::from_checkpoint`.

#### 2. `VeterancyXp`, `CombatSupportInput`, `SafeI64` & `WorldStateHash`
* **`VeterancyXp(u32)` (`RSK-024`, `RSK-097`):** Validated `0..=10_000` (`#[serde(transparent)]`). Read-only `tier(&self) -> VeterancyTier`: `Green` (`0..2_000`), `Regular` (`2_000..4_000`), `Seasoned` (`4_000..6_000`), `Veteran` (`6_000..8_000`), `Elite` (`8_000..=10_000`). Supports saturating `gain(delta: u32)` and `u128`-widened `dilute_with_replacements(current_strength_bps: u16, added_strength_bps: u16, replacement_xp: VeterancyXp) -> VeterancyXp`.
* **`CombatSupportInput` (`RSK-048`, `RSK-069`, `RSK-120`):** `target_hex: HexId`, `attacker_side: PlayableSide`, `cas_attack_bonus_bps: i32`, `cas_defense_penalty_bps: i32`, `shore_bombardment_attack_bonus_bps: i32`, `shore_bombardment_defense_penalty_bps: i32`, `supporting_air_wings: BTreeSet<AirWingId>`, `supporting_task_forces: BTreeSet<TaskForceId>`.
* **`SafeI64(i64)` (JSON-Safe Cross-Language Wire Integer):** Private inner `i64` validated to `-MAX_JS_SAFE_INT..=MAX_JS_SAFE_INT` (`-(2^53 - 1)..=(2^53 - 1)`), serializing as a JSON integer. Under `feature = "codegen"`, emits JSON Schema `type: "integer"` with explicit `minimum`/`maximum` bounds and TypeScript `export type SafeI64 = number;` (zero `bigint` emission).
* **`WorldStateHash(pub [u8; 32])` / `DigestHex(pub [u8; 32])`:** Lowercase 64-character hex SHA-256 wrappers (`to_hex()`, `from_hex()`, manual string `Serialize`/`Deserialize`; `DigestHex` emits JSON Schema `pattern: "^[0-9a-f]{64}$"` and TS `type DigestHex = string` under `codegen`).

#### 3. Cross-Language Wire DTOs (`codegen`-Gated, Exported by `crates/xtask` into `packages/protocol-types`)

All data-carrying wire enums use internally-tagged structs (`#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]` or `tag = "domain"` for `TurnAction`) with zero tuple variants and zero `bigint` fields (`RSK-012`, `RSK-037`, `RSK-049`, `RSK-077`, `RSK-125`):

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
  * **`EconomyAction`:** `ConvertCivilianFactory { hex: HexCoord, count: u16 }`, `BuildMilitaryFactory { hex: HexCoord, count: u16 }`, `DevelopMine { hex: HexCoord }`, `RepairInfra { hex: HexCoord, ic_spend: SafeI64 }`, `InvestResearch { tech_track_id: TechTrackId, ic_spend: SafeI64 }`, `QueueProduction { unit_type_id: UnitTypeId, target_hex: HexCoord, command_node_id: CommandNodeId, owner_nation: NationId }`, `ReinforceGroundUnit { unit_id: UnitId }`, `RepairPortShip { ship_id: ShipId }`, `RefitEntity { target: RefitEntityRef }`.
  * **`CampaignAction`:** `DeclareWar { target: NationId }`, `InfluenceMinor { minor_nation_id: MinorNationId, ic_spend: SafeI64 }`, `RespondDecision { event_id: EventId, option_id: DecisionOptionId }`.
  * **`NavalAirAction`:** `AssembleTaskForce { port_hex: HexCoord, ship_ids: Vec<ShipId>, sea_hex: HexCoord, command_node_id: CommandNodeId, owner_nation: NationId }`, `DisbandTaskForce { task_force_id: TaskForceId, port_hex: HexCoord }`, `MoveTaskForce { task_force_id: TaskForceId, path: Vec<HexCoord> }`, `NavalAttack { attacker_task_force_id: TaskForceId, target_hex: HexCoord }`, `EmbarkGroundUnit { unit_id: UnitId, task_force_id: TaskForceId }`, `AmphibiousAssault { task_force_id: TaskForceId, unit_id: UnitId, target_hex: HexCoord }`, `SetConvoyMission { task_force_id: TaskForceId, route_id: ConvoyRouteId, mission: ConvoyMissionKind }`, `RebaseAirWing { air_wing_id: AirWingId, target_airfield_hex: HexCoord }`, `SetAirDirective { air_wing_id: AirWingId, directive: AirDirectiveKind, target_hex: HexCoord, radius_hexes: u8 }`.
  * Supporting closed enums: `CommandableEntityRef` (`GroundUnit { id: UnitId } | PortShip { id: ShipId } | TaskForce { id: TaskForceId } | AirWing { id: AirWingId }`), `RefitEntityRef` (`GroundUnit { id: UnitId } | PortShip { id: ShipId } | AirWing { id: AirWingId }`), `ConvoyMissionKind` (`Raid | Escort | Clear`), `AirDirectiveKind` (`AirSuperiority | CloseAirSupport | Interdiction | StrategicBombing | ReconNavalPatrol | StandDown`).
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
* **`RoleTopology` (`RSK-033`, `RSK-041`, `RSK-071`, `REV-092`):**
  * `staff_cycle: Vec<StaffStageNode>` (`stage_id: StageId`, `phase: StaffStagePhase`, `roles: BTreeSet<RoleArchetype>`)
  * `major_powers: BTreeMap<MajorPowerId, PowerRoleTopology>` (`side_id: SideId`, `national_high_command: CommandNodeId`, `command_tree: BTreeMap<CommandNodeId, CommandNodeSummary>`, `roles: BTreeMap<RoleId, RoleBindingSummary>`).
* **`MemoryEnvelope` (`RSK-049`, `RSK-077`, `CINV-2`, `CINV-7`):**
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
  #[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
  #[serde(deny_unknown_fields)]
  pub struct MemoryEnvelope {
      pub memory_schema_version: String, // exact match MEMORY_SCHEMA_VERSION ("1.0")
      pub side_id: SideId,
      pub major_power_id: MajorPowerId,
      pub turn_updated: u32,
      pub bank_kind: MemoryBankKind,     // Intel | Strategic
      pub payload_utf8: String,          // opaque UTF-8 JSON <= MAX_MEMORY_PAYLOAD_BYTES
      pub payload_digest: DigestHex,     // SHA-256 over raw bytes prior to TS hydration
  }
  ```

### 2.4 Core Algorithms: Canonical Hashing, Counter PRNG, Spatial Indexing & `CINV-6` Mutators

**Plain-English Summary:** Rather than formatting megabytes of JSON every turn to check board identity, `sim_core` streams compact big-endian binary fields directly into SHA-256. Randomness is completely stateless—recomputing any dice roll from its exact turn/entity key via SHA-256 so order of unrelated actions never shifts outcomes. And every change to units, fleets, or command trees goes through checked mutators that reject illegal states before modifying anything.

1. **Canonical Binary SHA-256 `WorldStateHash` (`CINV-1`, `RSK-074`):**
   * Initializes `Sha256::new()` with domain separator `b"open-hex:world-state:v1\0"`.
   * Streams big-endian fixed-width integers (`to_be_bytes()`), `u8` option/enum tags, and `u32_be(len) || utf8_bytes` strings across: `StaticScenario::bundle_hash`, `turn_meta` (including `action_seq`, `next_entity_seq`, and `combat_support`), dense `hexes` (resolving `Option<NationSlot>` to canonical `NationId` variant/slug strings so hash output is independent of internal slot numbering), `entities` canonical `BTreeMap`s (explicitly excluding derived `hex_ground_occupancy` and `dynamic_chunk_index`), `economy`, `diplomacy_weather`, and `transient_reveals` (`BTreeMap<SideId, BTreeSet<HexId>>`). Zero `Arc` addresses, zero floats, zero `usize`/`isize`.
2. **Domain-Separated SHA-256 Counter PRNG (`CINV-1`, `RSK-097`, `RSK-122`):**
   * Two disjoint key structs with distinct domain separators (`b"open-hex:sim-rng:v1\0"` and `b"open-hex:ai-rng:v1\0"`):
     * `SimRngKey { match_seed: u64, turn: u32, phase_id: SimPhaseId, domain_id: SimDomainId, entity_key: EntityRngKey, action_seq: u64 }` where `EntityRngKey` is a closed typed enum (`Unit(UnitId)`, `GroundCombat { attacker: UnitId, defender: UnitId }`, `TechResearch { major_power: MajorPowerId, tech_track: TechTrackId }`, `WeatherZone(WeatherZoneId)`, `SeaZone(SeaZoneId)`, `NavalEngagement { attacker: TaskForceId, defender: TaskForceId }`, `ConvoyRoute(ConvoyRouteId)`, `AirSector { hex: HexId, side: SideId }`, `Event(EventId)`).
     * `AiRngKey { match_seed: u64, turn: u32, major_power_id: MajorPowerId, role_id: RoleId, ai_step_seq: u64 }` (statically unable to read `WorldState::action_seq`).
   * All fields serialize injectively (variant `u8` tag + fixed-width big-endian integers + `u32_be(len) || utf8_bytes` framing + `draw_idx: u32`) into `Sha256` to produce `[u8; 32]` (`draw_bytes`) and `u64` (`draw_u64` from first 8 big-endian bytes). Bounded draws (`draw_bounded_u64(bound, &mut draw_idx)` and `draw_bps(&mut draw_idx)` in `0..10_000`) use deterministic rejection sampling (`threshold = u64::MAX - (u64::MAX % bound)`) incrementing `draw_idx` via `checked_add(1)` on rejection (zero modulo bias).
3. **Checked Integer Math, `MaterialMap` & `ScenarioBundle::tech` Helpers (`RSK-051`, `RSK-097`):**
   * `MaterialMap` helpers treat absent `MaterialId` keys as `0`, strip explicit `0` entries on normalization, and fail closed with `SimErrorCode::IntegerOverflow` or `InvalidStateTransition` before allowing negative stockpiles or `i64` overflow.
   * Basis-point scaling (`scale_bps_i64`, `scale_bps_u32`, `apply_modifier_bps_u16`) widens intermediate products to `i128`/`u128` before truncating toward zero and checked-narrowing back to target width.
   * `ScenarioBundle::tech` helpers read `unlocked_tech_tier` (`0..=max_tier`, absent = `0`), look up `TechTrackDef::tier_modifiers[tier - 1]` (or zero modifiers at tier `0`), and compute effective ground/naval/air/IC stats with safe lower clamps (`movement_points >= 1`, `range_hexes >= 1`, `sensor_range >= 0`).
4. **`16x16` Chunk Spatial Index & Pure Spatial/Diplomatic Predicates (`CINV-8`, `RSK-019`, `RSK-048`, `RSK-121`):**
   * Map dimensions `(width, height)` partition into `chunk_cols = width.div_ceil(16)` by `chunk_rows = height.div_ceil(16)` chunks (`ChunkId = cy * chunk_cols + cx`).
   * `query_viewport_chunks(rect: HexRect)` clamps `rect` to map bounds and loops strictly over `[min_x/16 ..= max_x/16] × [min_y/16 ..= max_y/16]`, aggregating chunk-local `StaticChunkData` + `DynamicChunkEntities` without iterating off-screen chunks or hexes. Spanning command links `(parent_hq_or_theater, child_hq)` register into every chunk crossed by their hex-center grid line.
   * `hex_distance(a, b)` converts flat-top `odd-q` coordinates `(x, y)` to axial/cube coordinates (`q = x`, `r = y - (x - (x & 1)) / 2`, `s = -q - r`) in `i32` arithmetic and returns `max(|dq|, |dr|, |ds|)`.
   * Pair-wise `belligerent == true` predicates (`can_attack_or_raid`, `can_share_friendly_access`) permit pre-war intra-power access between a `MajorPower` and its own aligned `MinorNation`s (`REV-070`), while gating cross-power friendly transit/basing/supply sharing and all hostile attacks/raids on pair-wise `belligerent == true` (`RSK-121`).
5. **`CINV-6` Mutator Rules & Runtime `MinorNation` Alignment/Spawn (`CINV-6`, `RSK-040`, `RSK-041`, `RSK-075`, `REV-092`):**
   * **Command Trees & Live `RoleTopology`:** Enforces single-owner acyclic `NationalHighCommand -> TheaterBranchCommand -> FieldHq` hierarchy strictly under `MajorPower`s (`MinorNation` command trees forbidden). `align_or_spawn_minor_nation(minor_id, controlling_major_power, target_command_node: Option<CommandNodeId>)` binds the unaligned/`spawnable_midgame` minor to `controlling_major_power` and its immutable playable `SideId`; when `target_command_node` is `None`, enforces `theaters(controlling_major_power).len() < MAX_THEATERS_PER_POWER` (`32`, failing closed with `SimErrorCode::TheaterLimitExceeded`), allocates deterministic collision-free `CommandNodeId` (`minor_theater_<minor_id>` with `_2`/`_3` suffix disambiguation, `<= 64` bytes) and `RoleId` (`minor_role_<minor_id>`), creates the `TheaterBranchCommand` under `NationalHighCommand`, and registers its 1:1 `TheaterBranchCommander` role in `RoleTopology`. When `Some(cmd)` is supplied, validates `cmd` is an existing `TheaterBranchCommand` owned by `controlling_major_power` without altering `RoleTopology`.
   * **Entity Conservation:** Ground mutators maintain `hex_ground_occupancy` and `dynamic_chunk_index` in lockstep, rejecting dual land-hex occupancy (`HexOccupied`) and clearing land occupancy while embarked on a `TaskForce`. Naval mutators maintain strict global `ShipId` partition (`port_ships` XOR exactly one `TaskForce`, rejecting duplicates, missing ships, or disbanding/emptying a `TaskForce` carrying embarked ground units). `set_nation_belligerent_true` is strictly one-way (`false -> true`) and no mutator may alter a `MajorPower`'s `SideId`.
   * **Deterministic Runtime Entity IDs:** `allocate_*_id` advances `next_entity_seq` via `checked_add(1)` and emits collision-free validated slugs (`dyn_u_<seq>`, `dyn_s_<seq>`, `dyn_tf_<seq>`, `dyn_aw_<seq>`), skipping any colliding scenario-authored slug deterministically.
6. **Build Pipeline Step 2 (`crates/xtask` -> `packages/protocol-types`):**
   * `crates/xtask` adds `sim_core = { path = "../sim_core", features = ["codegen"] }` and extends `generate_in_memory()` to export JSON Schema Draft 2020-12 and ESM TypeScript DTOs (with programmatic `ts_rs::Config::default().with_import_extension(Some("js"))` and LF normalization) for `TurnAction`, `DomainEvent`, `MemoryEnvelope`, and `RoleTopology` plus their referenced sub-types alongside the preserved `AssetManifest` outputs, updating `ts/index.ts` (type-only `export type` + value `export { PROTOCOL_ABI_VERSION }`) and recomputing deterministic `PROTOCOL_ABI_VERSION` over all canonical schema and DTO inputs without mutating `crates/scenario_schema` or `crates/sim_core` at codegen time.

### 2.5 System Invariants

| Invariant ID | Traceability | Specification |
| :--- | :--- | :--- |
| **INV-1** | `CINV-1`, `RSK-001`, `RSK-070`, `RSK-074`, `RSK-078`, `RSK-097`, `RSK-122` | `sim_core` uses strictly pure integer/fixed-point arithmetic (zero raw floats, zero `usize`/`isize` in hashed/serialized state) with checked/saturating/`i128` widening math, domain-separated canonical binary SHA-256 `WorldStateHash` (covering `action_seq` and `transient_reveals`, excluding `Arc` addresses and derived indices), exact `WorldDynamicState` checkpoint round-trips, and collision-free length-framed SHA-256 counter PRNG streams producing bit-identical outputs across Windows `x86_64`, Linux `x86_64`, and `wasm32-unknown-unknown`. |
| **INV-2** | `CINV-2`, `RSK-040`, `RSK-075`, `RSK-121`, `RSK-122` | `WorldState` enforces strictly two playable sides (`Allies`, `Axis`) with immutable permanent `MajorPower` `SideId`s gated by one-way `belligerent: bool` (enforcing pair-wise `belligerent == true` for hostile attacks/raids and cross-power friendly access while permitting intra-power access to own aligned minors), isolated 1:1 neutral `SideId`s for unaligned/`spawnable_midgame` `MinorNation`s, `SideId`-keyed `transient_reveals`, and static separation of `AiRngKey` from `WorldState::action_seq`. |
| **INV-3** | `CINV-4`, `RSK-011`, `RSK-045`, `RSK-066`, `RSK-072`, `RSK-119` | `WorldState::try_transact` and unobserved `Stage2StagingTx` use domain-partitioned `Arc::make_mut` CoW snapshots guaranteeing bit-identical state restoration (including `action_seq` and `transient_reveals`) on error or drop rollback with zero dynamic-hex `Arc` clones on non-hex mutations; every illegal mutation or malformed deserialization fails closed via `SimError` with zero state mutation. |
| **INV-4** | `CINV-6`, `RSK-040`, `RSK-041`, `REV-092` | Every active ground unit, Field HQ, port ship, Task Force, and air wing remains attached to an acyclic single-owner 3-tier `MajorPower` command tree; at most one non-embarked primary ground unit occupies any land hex (matching `O(1)` occupancy); every `ShipId` is conserved exclusively in `port_ships` XOR exactly one `TaskForce`; and live `RoleTopology` maintains valid monotonic `staff_cycle` waves and 1:1 `TheaterBranchCommand <-> TheaterBranchCommander` bijection (`<= MAX_THEATERS_PER_POWER`) across Turn 0 and mid-game `MinorNation` alignments/spawns. |
| **INV-5** | `CINV-8`, `RSK-019`, `RSK-048`, `RSK-051` | `ground_unit_at` executes in `O(1)` direct array lookup, and `query_viewport_chunks` inspects strictly `16x16` chunks intersecting the clamped `HexRect` (constant chunk work as total map area and off-screen units scale upward); pure ZOC, airfield-range, sea-zone adjacency, `MaterialMap` absent-key-zero, `VeterancyXp`, and `ScenarioBundle::tech` queries execute deterministically without mutating state. |
| **INV-6** | `RSK-012`, `RSK-037`, `RSK-049`, `RSK-077`, `RSK-079`, `RSK-123`, `RSK-124`, `RSK-125`, `RSK-126`, `RSK-136` | `crates/sim_core` builds cleanly on `wasm32-unknown-unknown` with zero `schemars`/`ts-rs`/C `*-sys` crates in normal deps and zero non-test panic Clippy violations; `MemoryEnvelope` enforces exact `MEMORY_SCHEMA_VERSION = "1.0"`, `#[serde(deny_unknown_fields)]`, and raw-byte SHA-256 digest checks; `crates/xtask` exports `TurnAction`, `DomainEvent`, `MemoryEnvelope`, and `RoleTopology` into `packages/protocol-types` with zero `bigint` wire types, zero drift (`xtask -- check`), and clean TypeScript 6.0.3 ESM compilation. |
| **INV-7** | Brownfield `MODIFY` Preservation | Additive opt-in `codegen` impls in `crates/scenario_schema`, workspace edits in `Cargo.toml`, and `crates/xtask` extensions preserve 100% of existing `scenario_schema` default/`wasm32`/`cli` behavior, `ScenarioBundle` serialization/`ScenarioBundleHash`, `AssetManifest.schema.json`/`AssetManifest.ts` outputs, `xtask` symlink/junction/CRLF guards, and `crates/xtask` exclusion from workspace `default-members`. |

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
* **In Scope:** `crates/sim_core` library crate (`WorldState`, `StaticScenario`, `WorldDynamicState`, `Arc::make_mut` CoW `try_transact`/`Stage2StagingTx`, binary SHA-256 `compute_world_state_hash`, SHA-256 counter PRNG, checked math & `MaterialMap` helpers, `VeterancyXp`, `CombatSupportInput`, `ScenarioBundle::tech` helpers, `O(1)` occupancy & `16x16` chunk spatial index, pure ZOC/airfield-range/sea-zone/belligerent predicates, `CINV-6` mutators & live `RoleTopology`, canonical `TurnAction`/`DomainEvent`/`MemoryEnvelope`/`RoleTopology` DTOs), opt-in `codegen` impls on shared `scenario_schema` types, and `crates/xtask` + `packages/protocol-types` codegen updates.
* **Out of Scope (Handled by Later Cuts or Post-v1):**
  * Persistent Fog-of-War visibility calculation/caching, `FowView`, `Stage2ValidationView`, `TheaterFowSlice`, `RenderSlice`, `Side`-filtered `TurnEventLog`/`CombatReport`, read-only `validate_action` harness, `SimulationEngine` trait, and `testkit` (Cut 3 `fog_of_war`, `RSK-071`).
  * Domain gameplay rules: seasonal weather ticks, ground movement/combat/ambushes, Dijkstra supply propagation (Cut 4 `ground_and_supply`); factory IC scaling, R&D rolls, production/reinforcement/refit, convoy throughput (Cut 8 `economy_and_production`); diplomatic state machine and declarative event evaluation (Cut 9 `campaign_and_events`); naval/air combat, `reconcile_captured_facility`, convoy raiding, Air Directive resolution (Cut 10 `naval_and_air_ops`); and sequential Major Power turn orchestration (Cut 11 `turn_engine`).
  * Save/PBEM container framing, compression, `EndTurn` replay log wrapping, and LRU keyframe caching (Cut 12 `match_protocol`).
  * Rust-side `PROTOCOL_ABI_VERSION` codegen emission (deferred to wire-protocol boundaries in Cut 5 `tactical_executor` and Cut 14 `wasm_bridge`; `crates/sim_core` remains free of codegen-mutated Rust files).
  * `wasm-bindgen` JS FFI bindings and dual `wasm-pack` web/Node distributions (Cut 14 `wasm_bridge`).

### 3.2 Deferred Options & Architectural Trade-offs

| Option / Item | Status | Rationale & Architectural Alignment Note |
| :--- | :--- | :--- |
| **Append-only Undo Journal for `WorldState::try_transact` (`RSK-045`)** | **Rejected for v1 (Adopted domain-partitioned `Arc::make_mut` CoW)** | Stage 3 tactical moves do not roll back (`RSK-066`/`RSK-072`), leaving rollback scoped to Stage 2 staging and compound cross-cut transactions. Domain-partitioned `Arc::make_mut` CoW skips copying `Vec<HexDynamicState>` on non-hex mutations while eliminating the multi-cut inverse-mutation bug surface of a manual undo journal. |
| **Plain deep `Clone` of all dynamic state (`RSK-045`)** | **Rejected for v1** | Copies the full dynamic hex array (up to ~16–20 MB at `MAX_HEX_COUNT`) even on pure economy, R&D, or diplomacy transactions; domain-partitioned `Arc` buckets eliminate that waste with minimal code overhead. |
| **Inline `ChaCha8` block cipher or interned `u32` SplitMix64 PRNG (`RSK-097`, `RSK-122`)** | **Deferred / Rejected for v1 (Adopted direct SHA-256 counter PRF)** | Direct domain-separated SHA-256 over length-framed typed `EntityRngKey` reuses already-pinned `sha2 0.11.1` (zero new crates, zero handwritten cipher code), guarantees injective collision-free composite string keys regardless of spawn order, and costs <1 ms/turn at v1 draw volumes. |
| **Immutable Turn-0 `RoleTopology` (always binding aligned minors to existing theaters) (`RSK-041`, `REV-092`)** | **Available as opt-in override (`target_command_node: Option<CommandNodeId>`)** | Honors `architecture_brief.md`'s runtime minor `TheaterBranchCommand` creation + `REV-092`'s 1:1 `RoleTopology` bijection by default (failing closed at `MAX_THEATERS_PER_POWER = 32`), while allowing `campaign_and_events` to pass an explicit existing `TheaterBranchCommand` when desired. |
| **Embedding `EndTurn` as a 5th `TurnAction` variant (`RSK-133`)** | **Rejected for v1** | Keeping `TurnAction` strictly to the 4 gameplay domains prevents `EndTurn` from leaking into LLM Stage 2 schemas or `tactical_executor` action lists; `EngineTransport`/`turn_engine` expose explicit `end_turn` and `match_protocol` wraps `Action \| EndTurn` in replay streams. |
| **Streaming JSON `WorldState` canonical hashing** | **Rejected for v1 (Adopted direct canonical binary SHA-256 framing)** | Formatting up to 1M dense hex structs into ASCII JSON per turn hash wastes tens of MB of serialization overhead; direct big-endian binary framing over canonical fields is sub-millisecond on theater maps and 100% arch/WASM bit-identical. |
| **>2 playable sides & pre-war `MajorPower` FoW isolation (`RSK-075`)** | **Deferred to v2** | v1 models strictly two playable sides (`Allies`, `Axis`) with immutable `MajorPower` `SideId`s gated by `belligerent: bool` and isolated neutral `MinorNation` `Side`s. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Target Files Delta Table

**Plain-English Summary:** Most changes create the new pure-Rust `crates/sim_core` crate and its native + WebAssembly test suites; the only edits to existing code are wiring `sim_core` into root `Cargo.toml`, adding opt-in codegen derives to shared `scenario_schema` ID/coord types (zero effect on default/WASM/CLI builds), and extending `crates/xtask` to export `sim_core`'s TypeScript/JSON Schema contracts into `packages/protocol-types`.

| Target File | Action | Scope / Architectural Delta |
| :--- | :---: | :--- |
| `Cargo.toml` | `MODIFY` | Add `"crates/sim_core"` to `[workspace] members` and `default-members` (keeping `"crates/xtask"` excluded from `default-members`). |
| `Cargo.lock` | `MODIFY` | Lock workspace crate graph for `crates/sim_core` with zero new external crates. |
| `crates/scenario_schema/src/types/mod.rs` | `MODIFY` | Add opt-in `#[cfg_attr(feature = "codegen", ...)]` (`JsonSchema` + `TS`) impls on the 19 validated `*Id` newtypes (JSON Schema string + regex `pattern`, TS `string` alias), `HexCoord`, `HexId`, and `NationId` (preserving default/`wasm32`/`cli` builds and `AssetManifest` outputs per `INV-7`). |
| `crates/scenario_schema/src/types/map.rs` | `MODIFY` | Add opt-in `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]` on `HexDir`, `TerrainType`, `Season`, and `WeatherState`. |
| `crates/scenario_schema/src/types/factions.rs` | `MODIFY` | Add opt-in `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]` on `PlayableSide`, `RoleArchetype`, and `StaffStagePhase`. |
| `crates/scenario_schema/src/types/oob.rs` | `MODIFY` | Add opt-in `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]` on `NavalShipClass` and `CommandNodeKind`. |
| `crates/sim_core/Cargo.toml` | `NEW` | Crate manifest (`default = []`, `codegen = ["scenario_schema/codegen", "dep:schemars", "dep:ts-rs"]`, pure-Rust normal deps, `wasm32`-gated `wasm-bindgen`/`wasm-bindgen-test` dev-deps). |
| `crates/sim_core/src/lib.rs` | `NEW` | Public API surface, §2.2 constants, `scenario_schema` re-exports (`MaterialId` + 18 `*Id`s, geometry/enums), and non-test panic-free Clippy `deny` attributes. |
| `crates/sim_core/src/error.rs` | `NEW` | Closed `SimErrorCode` and non-reflecting `SimError` definitions (§2.2). |
| `crates/sim_core/src/math.rs` | `NEW` | `SafeI64`, `VeterancyXp` (`VeterancyTier`, `gain`, `u128` `dilute_with_replacements`), `MaterialMap` absent-key-zero / normalization / checked math, and `i128`-widened bps helpers (§2.3–§2.4). |
| `crates/sim_core/src/prng.rs` | `NEW` | Domain-separated SHA-256 counter PRNG (`SimRngKey`, `SimPhaseId`, `SimDomainId`, `EntityRngKey`, `AiRngKey`) with rejection-sampled `draw_bounded_u64` and `draw_bps` (§2.4). |
| `crates/sim_core/src/hash.rs` | `NEW` | `WorldStateHash`, `DigestHex`, and canonical binary SHA-256 `compute_world_state_hash` (§2.4). |
| `crates/sim_core/src/dto.rs` | `NEW` | `codegen`-gated wire DTOs: 4-sub-enum `TurnAction` (`GroundAction`, `EconomyAction`, `CampaignAction`, `NavalAirAction`), `DomainEvent`, `RoleTopology`, and `MemoryEnvelope` with raw-byte SHA-256 digest verification (§2.3). |
| `crates/sim_core/src/state/mod.rs` | `NEW` | `StaticScenario`, `StaticHex`, `NationSlot`, `WorldState` (domain-partitioned `Arc::make_mut` CoW buckets), `TurnMetaState`, `HexDynamicState`, `EntityState`, `EconomyState`, `DiplomacyWeatherState`, `CombatSupportInput`, `WorldDynamicState` checkpoint serde, `from_scenario`, `from_checkpoint`, `try_transact`, and `Stage2StagingTx` (§2.2–§2.3). |
| `crates/sim_core/src/state/mutators.rs` | `NEW` | All `CINV-6`-enforcing mutators (ground/naval/air/attachment/command-tree/faction/shared-field/transient-reveal writes), deterministic `allocate_*_id` allocators, runtime `MinorNation` alignment/spawn with 1:1 `RoleTopology` auto-registration, and `verify_cinv6()` (§2.4). |
| `crates/sim_core/src/spatial.rs` | `NEW` | `ChunkCoord`, `ChunkId`, `HexRect`, `StaticChunkData`, `DynamicChunkEntities`, `ViewportChunkQuery`, `O(1)` `UnitSlot` occupancy, `16x16` chunk rasterization & viewport queries, `odd-q` `hex_distance`, and pure ZOC, airfield-range, sea-zone/port adjacency, and pair-wise `belligerent == true` predicates (§2.4). |
| `crates/sim_core/src/tech.rs` | `NEW` | `ScenarioBundle::tech` (`TechTrackDef::tier_modifiers` + `initial_tech_tiers`) stat-resolution helpers (`EffectiveGroundStats`, `EffectiveNavalStats`, `EffectiveAirStats`, `effective_ic_efficiency_bps`) (§2.4). |
| `crates/xtask/Cargo.toml` | `MODIFY` | Add `sim_core = { path = "../sim_core", features = ["codegen"] }` dependency. |
| `crates/xtask/src/lib.rs` | `MODIFY` | Extend `generate_in_memory()` to export `sim_core` JSON Schemas (`TurnAction`, `DomainEvent`, `MemoryEnvelope`, `RoleTopology`) and ESM TypeScript DTOs alongside preserved `AssetManifest` outputs, updating `ts/index.ts` and `PROTOCOL_ABI_VERSION` (§2.4). |
| `crates/xtask/tests/codegen_and_drift.rs` | `MODIFY` | Extend drift, `PROTOCOL_ABI_VERSION`, Draft 2020-12 schema, zero-`bigint`, and zero-mutation checks (covering both `crates/scenario_schema` and `crates/sim_core`). |
| `packages/protocol-types/generated/schemas/*` | `MODIFY` / `NEW` | Preserve `AssetManifest.schema.json`; emit `TurnAction.schema.json`, `DomainEvent.schema.json`, `MemoryEnvelope.schema.json`, and `RoleTopology.schema.json`. |
| `packages/protocol-types/generated/ts/*` | `MODIFY` / `NEW` | Preserve `AssetManifest` TS files; emit `sim_core` and shared `scenario_schema` ESM `.ts` DTOs (zero `bigint`) plus updated `protocol_abi.ts` and `index.ts`. |
| `crates/sim_core/tests/common/mod.rs` | `NEW` | Synthetic multi-theater `ScenarioBundle` builders (2 playable sides, pre-war neutral MajorPower, unaligned + `spawnable_midgame` minors, convoys/ports/airfields/tech, and scalable grid dimensions). |
| `crates/sim_core/tests/state_and_determinism.rs` | `NEW` | Native (`not(wasm32)`) tests for `WorldState` init, canonical binary SHA-256 `WorldStateHash` parity/sensitivity, `WorldDynamicState` checkpoint round-trips, `MemoryEnvelope` exact-version/unknown-field/digest checks, `SafeI64`, `VeterancyXp`, `MaterialMap`, and checked math. |
| `crates/sim_core/tests/transactions_and_cinv6.rs` | `NEW` | Native (`not(wasm32)`) tests for `try_transact` & `Stage2StagingTx` CoW rollback + zero-hex-clone (`Arc::ptr_eq`), all `CINV-6` conservation mutators, immutable `MajorPower` `Side`, one-way `belligerent`, mid-game `MinorNation` alignment/spawn 1:1 `RoleTopology` + `MAX_THEATERS_PER_POWER` rejection, and pair-wise `belligerent == true` predicates. |
| `crates/sim_core/tests/spatial_and_prng.rs` | `NEW` | Native (`not(wasm32)`) tests for `CINV-8` fixed-viewport `16x16` chunk scaling (`32x32`..`256x256`), `O(1)` occupancy, spanning command-link/convoy chunk lookups, `hex_distance`, pure ZOC/airfield-range/sea-zone predicates, `ScenarioBundle::tech` stat resolution, and SHA-256 counter PRNG collision-freedom/isolation/rejection sampling. |
| `crates/sim_core/tests/wasm_parity.rs` | `NEW` | `wasm32` (`#![cfg(target_arch = "wasm32")]`) `wasm-bindgen-test` parity suite asserting bit-identical `WorldStateHash`, PRNG vectors, CoW rollback, `MemoryEnvelope` verification, and panic-free `SimError` rejections. |

### 4.2 Invariant & Requirement Coverage Table

| Requirement / Invariant | Primary Verification Tier | Target Verification File | Grading / Verification Policy |
| :--- | :--- | :--- | :--- |
| **INV-1 / G-1** (`CINV-1`, §1.3, §2.5) | `unit` | `crates/sim_core/tests/state_and_determinism.rs`, `crates/sim_core/tests/spatial_and_prng.rs`, `crates/sim_core/tests/wasm_parity.rs` | `Deterministic Assertion` |
| **INV-2 / G-2** (`CINV-2`, §1.3, §2.5) | `unit` | `crates/sim_core/tests/transactions_and_cinv6.rs`, `crates/sim_core/tests/spatial_and_prng.rs` | `Deterministic Assertion` |
| **INV-3 / G-2** (`CINV-4`, §1.3, §2.5) | `unit` | `crates/sim_core/tests/transactions_and_cinv6.rs`, `crates/sim_core/tests/wasm_parity.rs` | `Deterministic Assertion` |
| **INV-4 / G-3** (`CINV-6`, §1.3, §2.5) | `unit` | `crates/sim_core/tests/transactions_and_cinv6.rs` | `Deterministic Assertion` |
| **INV-5 / G-4** (`CINV-8`, §1.3, §2.5) | `unit` | `crates/sim_core/tests/spatial_and_prng.rs` | `Deterministic Assertion` |
| **INV-6 / G-5** (`RSK-079`, `RSK-123`, `RSK-126`, §1.3, §2.5) | `linter`, `probe`, `unit` | `crates/sim_core/Cargo.toml`, `crates/sim_core/src/lib.rs`, `crates/sim_core/tests/state_and_determinism.rs`, `crates/sim_core/tests/wasm_parity.rs`, `crates/xtask/tests/codegen_and_drift.rs` | `Deterministic Assertion` |
| **INV-7 / G-5** (Brownfield Preservation, §1.3, §2.5) | `unit`, `probe` | `crates/scenario_schema/tests/*`, `crates/xtask/tests/codegen_and_drift.rs`, `Cargo.toml` | `Deterministic Assertion` |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Hermetic Offline Verification Plan
All verification runs execute offline against pinned `Cargo.lock`, `pnpm-lock.yaml`, and `rust-toolchain.toml` (§2.6) with zero network access:

1. **Native Workspace Build & Unit/Integration Tests (`CINV-1`–`CINV-8`, `INV-7`, `RSK-124`):**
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
   * `cargo test --offline --locked -p xtask`
   * `cargo run --offline --locked -p xtask -- check` (asserting zero drift and zero `bigint` in generated `.ts` DTOs)
   * `pnpm install --offline --frozen-lockfile`
   * `pnpm --filter @open-hex/protocol-types exec tsc -p tsconfig.json`
   * `pnpm --filter @open-hex/protocol-types exec node --input-type=module -e "import { PROTOCOL_ABI_VERSION } from '@open-hex/protocol-types'; import fs from 'node:fs'; for (const s of ['AssetManifest','TurnAction','DomainEvent','MemoryEnvelope','RoleTopology']) { const p = JSON.parse(fs.readFileSync('./generated/schemas/' + s + '.schema.json', 'utf8')); if (p.$schema !== 'https://json-schema.org/draft/2020-12/schema') process.exit(1); } if (!/^[0-9a-f]{64}$/.test(PROTOCOL_ABI_VERSION)) process.exit(1);"`

#### 4.3.2 Behavioral Evaluation Harness Architecture
`Eval Scope: None (Purely Deterministic Cut — Verified 100% via Hermetic Unit Tests and Static Linters)`
