---
sdd_cut_archetype: module
sdd_spec_id: SPEC-fog_of_war
sdd_level: COMPONENT
sdd_implements: fog_of_war
sdd_impl_status: NOT_STARTED
---

# Design Specification: `fog_of_war`

## 1. Overview, Problem Statement & Measurable Goals

### 1.1 Overview
`fog_of_war` (`crates/fog_of_war`) is the pure-Rust visibility, information-hiding, read-only action-validation harness, and session-boundary crate for `open-hex` (split cleanly from `sim_core` per `RSK-071`). It sits immediately above `crates/sim_core` and beneath all gameplay domain cuts (`ground_and_supply`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops`), orchestration cuts (`turn_engine`, `match_protocol`, `wasm_bridge`), and AI/LLM or rendering consumers (`tactical_executor`, `agent_prompts_and_memory`, `llm_orchestrator`, `standard_ai`, `map_renderer`, `web_client`).

At the architectural boundary, `fog_of_war` provides five core capabilities:
* **Per-Side Visibility & Transient Reveals:** Derives persistent per-side visibility from `sim_core::WorldState` (shared across active `Allies` or `Axis` nations and isolated per unaligned neutral minor) alongside turn-cleared transient reconnaissance/contact reveals (`RSK-057`, `RSK-073`, `RSK-075`).
* **Allowlist Projections & Observer Gating:** Constructs strict `Visible To` allowlist projections for full-map views, Stage 2 validation, theater slices, viewport-bounded render chunks, and eagerly filtered per-side event/combat logs while enforcing live terminal vs. read-only replay observer gates in Rust (`RSK-082`, `RSK-122`, `RSK-134`).
* **Per-Side Dirty-Chunk & View Versioning:** Tracks per-side view and per-chunk revisions that advance strictly on viewing-side visible or header deltas without leaking unspotted enemy activity (`RSK-046`, `RSK-100`).
* **Read-Only Validation & Forward-Only Stage 2/3 Coordination:** Enforces zero-clone read-only action validation and a reusable world-owning session coordinator across the staff-cycle stages—Stage 1 (`TurnStart` read-only reporting), Stage 2 (`Stage2Strategic` orders), and Stage 3 (`LiveExecution`)—freezing map visibility during Stage 2 strategic orders, refreshing once before Stage 3, and tracks live visibility expansion (`REV-004`, `RSK-066`, `RSK-068`, `RSK-072`, `RSK-080`).
* **Feature-Gated `testkit` & 12-DTO Protocol Codegen:** Ships a feature-gated reference engine and conformance suite (`RSK-070`, `RSK-088`) and extends `crates/xtask` (`codegen` feature only) to export the 12-root-DTO closure into `packages/protocol-types` (`RSK-079`, `RSK-125`).

### 1.2 Problem Statement
Without a single authoritative Fog-of-War (FoW) and session-boundary crate separating `sim_core::WorldState` from domain validators, AI/LLM controllers, and rendering clients, four systemic failures emerge:

1. **Silent Fog-of-War & Side-Channel Leaks (`CINV-2`, `INV-2`):** Allowing downstream consumers to read `WorldState` directly, exposing internal sequence counters or enemy plans/tech/supply/cargo, advancing revision stamps on unspotted enemy moves, or gating observer mode solely in client UI state leaks hidden opponent information.
2. **Stage 2 Visibility Leakage & Rollback Contradictions (`CINV-4`, `INV-3`):** Refreshing map visibility mid-Stage 2 leaks enemy positions during strategic deployments or war-entry, while validating sequential Stage 2 spends against stale turn-start economy fails valid dependent orders.
3. **Stale Visibility & Viewport Scaling Bottlenecks (`CINV-1`, `CINV-8`, `INV-1`, `INV-4`):** Mixing transient sweeps into persistent visibility corrupts vision on capture/capitulation/decay; scanning the full map on every frame or action creates quadratic overhead and bloats theater context.
4. **Duplicated Session Logic, WASM Contamination & Wire Drift (`INV-5`, `INV-6`):** Re-implementing FoW filters across engines (`RSK-068`), leaking `testkit` or `codegen` crates into `wasm32` builds, panicking across WASM `panic = "abort"` boundaries (`RSK-123`), or emitting `bigint` TypeScript types breaks browser/Node parity and protocol contracts.

### 1.3 Measurable Goals

| Goal ID | Objective | Measurable Acceptance Criterion |
| :--- | :--- | :--- |
| **G-1** | **Deterministic Visibility & Clean Transient Lifecycle (`CINV-1`)** | 100% of visibility derivations, transient reveal sweeps/clears, capitulation/spawn refreshes, and revision stamps produce bit-identical outputs across native `x86_64` and `wasm32-unknown-unknown` (§2.5 `INV-1`). |
| **G-2** | **Airtight Allowlist Isolation & Observer Gating (`CINV-2`)** | 0 occurrences of unspotted enemy IDs, `action_seq`, enemy stockpiles/tech/supply/plans/cargo/fired-events, or unauthorized observer data across all serialized projections, error payloads, and revision stamps (§2.5 `INV-2`). |
| **G-3** | **Read-Only Validation & Forward-Only Stage 2/3 Flow (`CINV-4`)** | 100% of `validate_action` calls run on `&self` with 0 `WorldState` clones/mutations; Stage 2 produces 0 map visibility updates or enemy reveals across `fow_view`/`theater_fow_slice`/`render_slice` until `finish_stage2()` refreshes once; live Stage 3 detects visibility/entity/event expansion with 0 rollbacks; and `testkit` conformance passes 100% (§2.5 `INV-3`). |
| **G-4** | **Viewport-Bounded `RenderSlice` & AO-Bounded `TheaterFowSlice` (`CINV-8`)** | Synced `RenderSlice` queries inspect strictly intersecting `16x16` chunks (`O(viewport_chunks)` across `32x32`..`256x256`+ maps), `RenderSlice` exposes 0 external constructors or `Deserialize` bypasses, and `TheaterFowSlice` bounds context to derived theater Areas of Operations (AOs) (§2.5 `INV-4`). |
| **G-5** | **Clean WASM Build, Synced 12-DTO Protocol & Zero Regression** | 0 `schemars`/`ts-rs`/`testkit`/C `*-sys` crates in `wasm32` normal deps, 0 non-test panic Clippy violations, 0 `xtask -- check` drift across the 12-root-DTO closure, 0 `bigint` TS tokens, clean TS 6.0.3 ESM compilation, and 100% Cut 1–2 test preservation (§2.5 `INV-5`, `INV-6`). |

---

## 2. Architecture, Interface Schemas & System Invariants

### 2.1 High-Level Architecture & Module Topology

```mermaid
flowchart TD
    World["sim_core::WorldState<br/>(Authoritative Ground Truth + transient_reveals)"] --> Derive["Persistent &amp; Effective Visibility Engine<br/>(SideId-keyed Derivation + apply_recon_sweep /<br/>clear_side_transient_reveals)"]
    Derive --> Tracker["FowTracker (Lazy Per-Side Cache,<br/>ScenarioBundleHash Sync, Lazy Chunk &amp;<br/>Header SHA-256 Digests, state_revision / chunk_revision)"]
    World --> Tracker

    Tracker --> Views["Allowlist Projections (Section 3 Visible To)<br/>FowView | Stage2ValidationView | TheaterFowSlice |<br/>Crate-Private RenderSlice | ObserverView |<br/>Filtered TurnEventLog, CombatReport &amp; CombatReportLog"]
    World --> Obs["Observer Projection Gate<br/>Live: victor.is_some() ONLY<br/>Replay: Read-Only ReplayObserverSession"]

    Views --> Harness["Zero-Clone Read-Only validate_action Harness<br/>(ValidationView + DomainActionValidator + CompositeActionValidator)"]
    Tracker --> Session["FowSession (WorldState-Owning Session,<br/>Stage 2 Freeze, Eager Per-Side Event/Combat Buffers,<br/>Guarded Mutation Gates &amp; &amp;self Views)"]
    Session --> Engine["SimulationEngine Trait<br/>(forwards RoleTopology, Stage 2 Freeze, Live Stage 3,<br/>Observer Gate, state_hash)"]
    Engine --> Testkit["Optional Feature: testkit<br/>(ReferenceEngine + Capability-Gated Conformance Suite)"]

    Views --> Xtask["crates/xtask (opt-in codegen) -&gt;<br/>packages/protocol-types (12 Root Wire DTOs)"]
```

**Workspace, Feature Isolation & Brownfield Preservation (`RSK-039`, `RSK-079`, `RSK-124`):**
* Root `Cargo.toml` adds `"crates/fog_of_war"` to both `members` and `default-members`, keeping `crates/xtask` excluded from `default-members` (updating local workspace entries in `Cargo.lock` with zero new external dependencies).
* `crates/fog_of_war/Cargo.toml` defines `default = []` (pure Rust, `wasm32`-clean: depends strictly on `sim_core`, `serde`, `serde_json`, `sha2`, `thiserror`; zero C `*-sys` crates, zero `schemars`/`ts-rs`), opt-in `codegen = ["sim_core/codegen", "dep:schemars", "dep:ts-rs"]` enabled solely by `crates/xtask`, and opt-in `testkit = []` enabled solely in `[dev-dependencies]` of downstream test suites (`RSK-088`).
* `crates/fog_of_war/src/lib.rs` enforces `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]` (`RSK-123`).
* **Additive Brownfield Extensions (`INV-6`):**
  * `crates/scenario_schema` (`feature = "codegen"` only; zero default/`wasm32`/`cli` or `ScenarioBundleHash` changes): add opt-in `schemars::JsonSchema` + `ts_rs::TS` impls to the Cut 3 DTO-referenced types deferred by Cut 2:
    * `types/mod.rs`: `MaterialId` (`ts(as = "String")`, JSON Schema regex `^[a-z][a-z0-9_]{0,31}$`), `WeatherZoneId`, `SeaZoneId`, `AttachmentId` (`ts(as = "String")`, JSON Schema regex `^[a-z][a-z0-9_-]{0,63}$`), and `HexId` (transparent `u32` -> TS `number`, JSON Schema `integer` `0..=4294967295`).
    * `types/factions.rs`: `InitialAlignment`.
    * `types/map.rs`: `TerrainType`, `WeatherState`.
    * `types/oob.rs`: `CommandNodeKind` (strict `"additionalProperties": false` across all three internally tagged variants: `national_high_command`, `theater_branch_command`, `field_hq`).
  * `crates/sim_core` (zero default/`wasm32`/hash/mutator changes):
    * `src/math.rs` (`feature = "codegen"` only): add opt-in `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]` to `VeterancyTier`.
    * `src/types.rs` (`feature = "codegen"` only): add opt-in `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]` to the five Cut 3 DTO-referenced types: `HexRect`, `ActiveConvoyMissionKind`, `ConvoyMissionAssignment`, `ActiveAirDirectiveKind`, and `CommandNodeState`.
    * `src/{lib,state,spatial,static_scenario}.rs`: add read-only borrowed chunk-inspection views (`DynamicChunkRef<'a>` / `WorldState::dynamic_chunk` and `StaticChunkRef<'a>` / `StaticScenario::static_chunk_ref`; §2.2) and re-exports with zero `BTreeSet` clones or `WorldStateHash` impact, allowing `FowTracker` to stream strictly dynamic chunk fields directly into SHA-256.
  * `crates/xtask`: add `fog_of_war = { path = "../fog_of_war", features = ["codegen"] }` and expand `generate_in_memory()` from the Cut 2 5-DTO closure to the Cut 3 **12-root-DTO closure**: `AssetManifest`, `DomainEvent`, `MemoryEnvelope`, `RoleTopology`, `TurnAction`, `FowView`, `TheaterFowSlice`, `RenderSlice`, `ObserverView`, `TurnEventLog`, `CombatReport`, and `CombatReportLog` (`RSK-125`, `RSK-126`, `RSK-136`).

### 2.2 Public Library API, Constants & Error Taxonomies

#### Owned Constants
* `pub const FACILITY_SENSOR_RANGE: u8 = 1;` — persistent sensor radius of owned land hexes containing a city, victory points, port, airfield, or supply depot.
* `pub const FIELD_HQ_SENSOR_RANGE: u8 = 1;` — persistent sensor radius of an on-map `FieldHq`.
* `pub const FIXED_ATTACHMENT_SENSOR_RANGE: u8 = 1;` — persistent sensor radius of an active `FixedAttachmentState`.
* `pub const DEFAULT_THEATER_AO_MARGIN_HEXES: u8 = 4;` — default margin added to subtree anchor sensor ranges when deriving `TheaterFowSlice` dynamic Area of Operations (`RSK-081`).
* `pub const MAX_THEATER_AO_RADIUS: u8 = 16;` — hard ceiling on per-anchor radius during `TheaterFowSlice` AO derivation.
* `pub const MAX_TURN_EVENT_LOG_ENTRIES: usize = 4_096;` — per-side, per-turn drop-newest cap on buffered `TurnEventLog` entries (`RSK-076`).
* `pub const MAX_COMBAT_REPORTS_PER_TURN: usize = 1_024;` — per-side, per-turn drop-newest cap on buffered `CombatReportLog` entries (`RSK-076`).

#### Closed Error Taxonomies (Strictly Non-Reflecting Static Templates)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FowErrorCode {
    UnknownSide,
    InactiveSide,
    UnknownPower,
    UnknownCommandNode,
    InvalidCommandNodeKind,
    OwnershipMismatch,
    ScenarioMismatch,
    OutOfBounds,
    ObserverNotAllowed,
    StageViolation,
    MatchEnded,
    IntegerOverflow,
    SimCoreError,
    SerializationError,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct FowError {
    pub code: FowErrorCode,
    pub message: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ValidationErrorCode {
    MatchEnded,
    NotActivePower,
    WrongTurnPhase,
    DomainNotSupported,
    UnknownVisibleEntity,
    NotOwnedByActivePower,
    BelligerentRequired,
    OutOfBounds,
    InvalidTerrain,
    TargetOccupied,
    InsufficientMovementPoints,
    AlreadyActed,
    InsufficientResources,
    InvalidCommandNode,
    InvalidTarget,
    RuleViolation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[error("[{code:?}] {message}")]
pub struct ValidationError {
    code: ValidationErrorCode,
    message: String, // private; populated strictly from static &'static str templates via ValidationError::new
}
impl ValidationError {
    pub fn new(code: ValidationErrorCode, message: &'static str) -> Self;
    pub const fn code(&self) -> ValidationErrorCode;
    pub fn message(&self) -> &str;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
pub enum ApplyActionError {
    #[error(transparent)]
    Validation(#[from] ValidationError),
    #[error(transparent)]
    Engine(#[from] FowError),
}
```

#### Core Visibility & Transient Reveal Functions
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum HexVisibility {
    Unseen,
    Transient,
    Persistent,
}
impl HexVisibility {
    pub const fn is_visible(self) -> bool; // true for Transient | Persistent
}

pub struct SideVisibility { /* opaque compact per-hex persistent + transient masks */ }
impl SideVisibility {
    pub fn side_id(&self) -> &SideId;
    pub fn map_width(&self) -> u16;
    pub fn map_height(&self) -> u16;
    /// Deterministic out-of-bounds defaults: `false` for `is_*`, `HexVisibility::Unseen` for `visibility_of`.
    pub fn is_persistent(&self, hex: HexId) -> bool;
    pub fn is_transient(&self, hex: HexId) -> bool;
    pub fn is_visible(&self, hex: HexId) -> bool;
    pub fn visibility_of(&self, hex: HexId) -> HexVisibility;
    pub fn visible_hex_count(&self) -> u32;
    pub fn iter_visible_hexes(&self) -> impl Iterator<Item = HexId> + '_;
}

pub fn derive_side_visibility(world: &WorldState, side: &SideId) -> Result<SideVisibility, FowError>;
/// Fails closed atomically with `OutOfBounds` on any out-of-bounds `HexId` in `hexes` (zero partial writes),
/// returning the `u32` count of newly added transient-reveal hexes not previously present for `side`.
pub fn apply_recon_sweep(world: &mut WorldState, side: &SideId, hexes: &[HexId]) -> Result<u32, FowError>;
/// Fails with `OutOfBounds` strictly when `center` is out of bounds; clamps off-map disk hexes cleanly
/// and returns the `u32` count of newly added transient-reveal hexes not previously present for `side`.
pub fn apply_recon_sweep_radius(world: &mut WorldState, side: &SideId, center: HexId, radius: u8) -> Result<u32, FowError>;
pub fn clear_side_transient_reveals(world: &mut WorldState, side: &SideId) -> Result<(), FowError>;
pub fn is_last_active_power_on_side(world: &WorldState, power: &MajorPowerId) -> Result<bool, FowError>;
```

#### Additive `sim_core` Borrowed Chunk Views (`crates/sim_core/src/{lib,state,spatial,static_scenario}.rs`)
```rust
#[derive(Debug, Clone, Copy)]
pub struct DynamicChunkRef<'a> {
    pub ground_units: &'a BTreeSet<UnitId>,
    pub task_forces: &'a BTreeSet<TaskForceId>,
    pub air_wings: &'a BTreeSet<AirWingId>,
    pub port_ships: &'a BTreeSet<ShipId>,
    pub field_hqs: &'a BTreeSet<CommandNodeId>,
    pub fixed_attachments: &'a BTreeSet<AttachmentId>,
    pub command_links: &'a BTreeSet<CommandLinkRef>,
}

#[derive(Debug, Clone, Copy)]
pub struct StaticChunkRef<'a> {
    pub weather_zones: &'a BTreeSet<WeatherZoneId>,
    pub sea_zones: &'a BTreeSet<SeaZoneId>,
    pub convoy_routes: &'a BTreeSet<ConvoyRouteId>,
}

impl WorldState {
    pub fn dynamic_chunk(&self, chunk_id: ChunkId) -> Option<DynamicChunkRef<'_>>;
}

impl StaticScenario {
    pub fn static_chunk_ref(&self, chunk_id: ChunkId) -> Option<StaticChunkRef<'_>>;
}
```

#### Lazy Per-Side Tracker (`FowTracker`)
`FowTracker` tracks a monotonic `world_epoch: u64` (initial `0`, incremented by `1` on every committed `WorldState` mutation or replay snapshot swap) matched against per-side and observer `last_synced_epoch` stamps inside `FowTracker`, delegating `ScenarioBundleHash` validation, lazy dynamic-only SHA-256 hashing, initial revision `1`, fail-closed `&mut self` resyncing, and crate-internal epoch skip-sync to §2.4 #6:
```rust
pub struct FowTracker { /* bundle_hash: ScenarioBundleHash, lazy BTreeMap<SideId, SideTrackerState>, lazy Option<ObserverTrackerState> */ }
impl FowTracker {
    pub fn new(bundle_hash: ScenarioBundleHash) -> Self;
    pub fn allocated_side_count(&self) -> usize;
    pub fn sync_side(&mut self, world: &WorldState, side: &SideId) -> Result<u32, FowError>;
    pub fn side_state_revision(&self, side: &SideId) -> Option<u32>;
    pub fn side_visibility(&mut self, world: &WorldState, side: &SideId) -> Result<&SideVisibility, FowError>;
    pub fn project_fow_view(&mut self, world: &WorldState, side: &SideId) -> Result<FowView, FowError>;
    pub fn project_theater_fow_slice(
        &mut self,
        world: &WorldState,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError>;
    pub fn project_render_slice(
        &mut self,
        world: &WorldState,
        side: &SideId,
        viewport: HexRect,
    ) -> Result<RenderSlice, FowError>;
    pub fn project_live_observer_view(&mut self, world: &WorldState) -> Result<ObserverView, FowError>;
    pub fn project_live_observer_render_slice(
        &mut self,
        world: &WorldState,
        viewport: HexRect,
    ) -> Result<RenderSlice, FowError>;
}
```

#### Read-Only Replay Observer Handle (`ReplayObserverSession`, `RSK-134`)
```rust
pub struct ReplayObserverSession { /* owned immutable WorldState snapshot + std::sync::Mutex<FowTracker>; zero WorldState mutation APIs */ }
impl ReplayObserverSession {
    pub fn from_replay_snapshot(world: WorldState) -> Self;
    /// Replaces the inspected replay snapshot while preserving monotonic revisions (§2.4 #6, #9).
    pub fn load_replay_snapshot(&mut self, world: WorldState) -> Result<(), FowError>;
    pub fn turn(&self) -> u32;
    pub fn active_side(&self) -> PlayableSide;
    pub fn active_power(&self) -> &MajorPowerId;
    pub fn victor(&self) -> Option<PlayableSide>;
    pub fn state_hash(&self) -> WorldStateHash;
    pub fn role_topology(&self) -> &RoleTopology;
    pub fn observer_view(&self) -> Result<ObserverView, FowError>;
    pub fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError>;
    pub fn fow_view(&self, side: &SideId) -> Result<FowView, FowError>;
    pub fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError>;
}
```

#### Zero-Clone Read-Only `validate_action` Harness, `FowSession` & `SimulationEngine` Trait
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum TurnExecutionStage {
    TurnStart,
    Stage2Strategic,
    LiveExecution,
}

pub fn is_stage2_permitted_action(action: &TurnAction) -> bool;

/// Crate-sealed, concrete `Sized` read-only allowlist validation facade (implementing `sim_core::DiplomaticStatusView`)
/// backed by either `&'a FowView` or a crate-internal zero-allocation `(&'a WorldState, &'a SideVisibility)` live borrower.
pub struct ValidationView<'a> { /* crate-sealed inner representation */ }
impl<'a> ValidationView<'a> {
    pub fn from_fow_view(view: &'a FowView) -> Self;
    // Exposes zero-allocation allowlisted read accessors:
    // viewing_side, turn, active_side, active_power, victor, map_width, map_height, weather_state,
    // major_power_view, minor_nation_view, pending_decision_owner, available_ic, fuel, manpower,
    // material_amount, unlocked_tech_tier, tech_progress_ic, production_queue_len, convoy_interdiction_bps,
    // hex_visibility, is_hex_visible, hex_owner, hex_view, friendly_command_node, friendly_ground_unit,
    // friendly_port_ship, friendly_task_force, friendly_air_wing, friendly_fixed_attachment,
    // spotted_ground_unit, spotted_task_force, friendly_ground_unit_at, spotted_ground_unit_at,
    // friendly_port_ship_count, friendly_air_wing_count, is_hex_in_spotted_enemy_zoc.
}
impl sim_core::DiplomaticStatusView for ValidationView<'_> { /* delegates allowlisted diplomacy status */ }

pub trait DomainActionValidator {
    fn validate(
        &self,
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        action: &TurnAction,
    ) -> Result<(), ValidationError>;
}

pub struct CompositeActionValidator { /* owned Option<Box<dyn DomainActionValidator + Send + Sync>> per domain */ }
impl CompositeActionValidator {
    pub fn new() -> Self;
    pub fn with_ground(self, validator: impl DomainActionValidator + Send + Sync + 'static) -> Self;
    pub fn with_economy(self, validator: impl DomainActionValidator + Send + Sync + 'static) -> Self;
    pub fn with_campaign(self, validator: impl DomainActionValidator + Send + Sync + 'static) -> Self;
    pub fn with_naval_air(self, validator: impl DomainActionValidator + Send + Sync + 'static) -> Self;
}
impl Default for CompositeActionValidator { /* delegates to Self::new() */ }
impl DomainActionValidator for CompositeActionValidator { /* routes by TurnAction variant; unmounted -> DomainNotSupported */ }

pub fn validate_stage2_action(
    validator: &dyn DomainActionValidator,
    view: &Stage2ValidationView,
    scenario: &StaticScenario,
    action: &TurnAction,
) -> Result<(), ValidationError>;

pub fn validate_live_action(
    validator: &dyn DomainActionValidator,
    view: &FowView,
    scenario: &StaticScenario,
    action: &TurnAction,
) -> Result<(), ValidationError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventAttribution {
    pub former_facility_owner_side: Option<SideId>,
    pub moving_entity_side: Option<SideId>,
    pub contacted_entity_side: Option<SideId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnotatedDomainEvent {
    pub event: DomainEvent,
    pub attribution: EventAttribution,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyActionResult {
    /// Filtered strictly for `active_side_id`.
    pub events: Vec<FilteredDomainEvent>,
    /// Filtered strictly for `active_side_id`.
    pub combat_reports: Vec<CombatReport>,
    pub visibility_expanded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndTurnResult {
    pub completed_turn: u32,
    pub completed_power: MajorPowerId,
    pub completed_side_id: SideId,
    /// `true` iff the post-`advance_turn` `is_last_active_power_on_side` check ran end-of-side-half reveal clearing.
    pub transient_reveals_cleared: bool,
    /// Snapshot of `completed_side_id`'s filtered turn log (buffer cleared only on end-of-side-half).
    pub turn_event_log: TurnEventLog,
    /// Snapshot of `completed_side_id`'s filtered combat report log (buffer cleared only on end-of-side-half).
    pub combat_reports: CombatReportLog,
    pub next_turn: u32,
    pub next_active_side: PlayableSide,
    pub next_active_power: MajorPowerId,
}

pub struct FowSession { /* owns WorldState, world_epoch: u64, std::sync::Mutex<FowTracker>, TurnExecutionStage, frozen_fow, frozen chunk_revisions & per-chunk entity/command-link buckets, lazy std::sync::OnceLock<FowView> (active_fow_view), lazy std::sync::OnceLock<SideVisibility> (per-world_epoch active_side_id bitset), Stage2ValidationView, and isolated per-side bounded event/combat buffers */ }
impl FowSession {
    pub fn new(world: WorldState) -> Self;
    pub fn world(&self) -> &WorldState;
    pub fn static_scenario(&self) -> &Arc<StaticScenario>;
    pub fn role_topology(&self) -> &RoleTopology;
    pub fn turn(&self) -> u32;
    pub fn active_side(&self) -> PlayableSide;
    pub fn active_side_id(&self) -> &SideId;
    pub fn active_power(&self) -> &MajorPowerId;
    pub fn victor(&self) -> Option<PlayableSide>;
    pub fn stage(&self) -> TurnExecutionStage;
    pub fn state_hash(&self) -> WorldStateHash;
    pub fn world_epoch(&self) -> u64;

    pub fn active_fow_view(&self) -> Result<&FowView, FowError>;
    pub fn fow_view(&self, side: &SideId) -> Result<FowView, FowError>;
    pub fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError>;
    pub fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError>;
    pub fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError>;
    pub fn observer_view(&self) -> Result<ObserverView, FowError>;
    pub fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError>;
    pub fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError>;
    pub fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError>;

    pub fn validate_action(&self, validator: &dyn DomainActionValidator, action: &TurnAction) -> Result<(), ValidationError>;
    pub fn begin_stage2(&mut self) -> Result<(), FowError>;
    pub fn finish_stage2(&mut self) -> Result<FowView, FowError>;

    pub fn execute_action<F>(
        &mut self,
        validator: &dyn DomainActionValidator,
        action: &TurnAction,
        mutate: F,
    ) -> Result<ApplyActionResult, ApplyActionError>
    where
        F: FnOnce(&mut WorldState) -> Result<(Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError>;

    pub fn mutate_world<F, R>(&mut self, mutate: F) -> Result<R, FowError>
    where
        F: FnOnce(&mut WorldState) -> Result<(R, Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError>;

    pub fn apply_recon_sweep(&mut self, side: &SideId, hexes: &[HexId]) -> Result<u32, FowError>;
    pub fn apply_recon_sweep_radius(&mut self, side: &SideId, center: HexId, radius: u8) -> Result<u32, FowError>;
    pub fn clear_side_transient_reveals(&mut self, side: &SideId) -> Result<(), FowError>;

    pub fn complete_turn<F>(&mut self, advance_turn: F) -> Result<EndTurnResult, FowError>
    where
        F: FnOnce(&mut WorldState) -> Result<(Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError>;
}

pub trait SimulationEngine {
    fn static_scenario(&self) -> &Arc<StaticScenario>;
    fn role_topology(&self) -> &RoleTopology;
    fn turn(&self) -> u32;
    fn active_side(&self) -> PlayableSide;
    fn active_side_id(&self) -> &SideId;
    fn active_power(&self) -> &MajorPowerId;
    fn victor(&self) -> Option<PlayableSide>;
    fn stage(&self) -> TurnExecutionStage;
    fn state_hash(&self) -> WorldStateHash;

    fn active_fow_view(&self) -> Result<&FowView, FowError>;
    fn fow_view(&self, side: &SideId) -> Result<FowView, FowError>;
    fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError>;
    fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError>;
    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError>;
    fn observer_view(&self) -> Result<ObserverView, FowError>;
    fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError>;
    fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError>;
    fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError>;

    fn begin_stage2(&mut self) -> Result<(), FowError>;
    fn finish_stage2(&mut self) -> Result<FowView, FowError>;
    fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError>;
    fn apply_action(&mut self, action: &TurnAction) -> Result<ApplyActionResult, ApplyActionError>;
    fn end_turn(&mut self) -> Result<EndTurnResult, FowError>;
}
```
`FowSession` serves as the sole reusable session/FoW coordinator for `testkit::ReferenceEngine`, Cut 4 `GroundSliceEngine`, and Cut 11 `turn_engine` (`RSK-068`). Both `FowSession` and `ReplayObserverSession` back their internal `FowTracker` with `std::sync::Mutex` using `lock().unwrap_or_else(std::sync::PoisonError::into_inner)` so `&self` read projections remain `Send + Sync`, `wasm32`-clean, and panic-free under `#![deny(clippy::unwrap_used, clippy::expect_used)]`.

#### Feature-Gated `testkit` Public API (`#[cfg(feature = "testkit")] pub mod testkit`)
```rust
pub struct EngineCapabilities {
    pub supports_economy: bool,
    pub supports_campaign: bool,
    pub supports_naval_air: bool,
}

pub struct ConformanceFixture {
    pub initial_world: WorldState,
    pub capabilities: EngineCapabilities,
    pub stage2_reassign_action: TurnAction,
    pub stage2_economy_action: Option<TurnAction>,
    pub stage2_campaign_action: Option<TurnAction>,
    pub live_move_action: TurnAction,
    pub live_naval_air_action: Option<TurnAction>,
    pub viewport: HexRect,
}

pub struct ReferenceEngine { /* owns FowSession + CompositeActionValidator */ }
impl ReferenceEngine {
    pub fn new(world: WorldState) -> Self;
    pub fn with_validator(world: WorldState, validator: CompositeActionValidator) -> Self;
    pub fn session(&self) -> &FowSession;
    pub fn world(&self) -> &WorldState;
    pub fn spawn_ground_unit(&mut self, unit: GroundUnitState) -> Result<UnitId, FowError>;
    pub fn remove_ground_unit(&mut self, unit_id: &UnitId) -> Result<(), FowError>;
    pub fn add_port_ship(&mut self, ship: PortShipState) -> Result<ShipId, FowError>;
    pub fn add_air_wing(&mut self, air_wing: AirWingState) -> Result<AirWingId, FowError>;
    pub fn apply_recon_sweep(&mut self, side: &SideId, hexes: &[HexId]) -> Result<u32, FowError>;
    pub fn apply_recon_sweep_radius(&mut self, side: &SideId, center: HexId, radius: u8) -> Result<u32, FowError>;
    pub fn declare_victor(&mut self, victor: PlayableSide) -> Result<(), FowError>;
}
impl SimulationEngine for ReferenceEngine { /* delegates to FowSession */ }

pub fn run_simulation_engine_conformance_suite<E, F>(
    build_engine: F,
    fixture: &ConformanceFixture,
) -> Result<(), String>
where
    E: SimulationEngine,
    F: Fn(&ConformanceFixture) -> E;
```

#### Trust-Boundary & Authorization Contract
* **Untrusted Inputs vs. Trusted Peer-Crate Inputs:** `TurnAction`, wire JSON strings (`from_json_str`), external identifiers (`side`, `major_power_id`, `theater_node_id`), and `viewport: HexRect` are untrusted inputs validated fail-closed with static non-reflecting errors (`ValidationError` / `FowError`). `WorldState`, `AnnotatedDomainEvent`, and `RawCombatReport` are trusted peer-crate inputs produced by `sim_core` and domain cuts.
* **Viewport Clamping (`HexRect`):** `project_render_slice`, `project_live_observer_render_slice`, `SimulationEngine::{render_slice, observer_render_slice}`, and `ReplayObserverSession::{render_slice, observer_render_slice}` perform overflow-safe clamping of `viewport: HexRect` to map bounds, returning empty `chunks: []` for inverted (`min > max`) or completely off-map viewports (matching `sim_core::WorldState::query_viewport_chunks` for smooth edge panning rather than failing with `OutOfBounds`).
* **Caller-to-`SideId` Authorization Delegation:** `SimulationEngine`'s side-parameterized read APIs (`fow_view`, `render_slice`, and `theater_fow_slice`, which retains `side: &SideId` alongside `major_power_id` as a uniform caller-scope authorization check) validate side existence and activity (`UnknownSide` / `InactiveSide` / `StageViolation`) but do not authenticate caller identity; caller-to-`SideId` authorization is enforced by `wasm_bridge` (Cut 14), `web_client` (Cut 16), and `llm_orchestrator` (Cut 7).
* **Live vs. Replay Observer Separation (`RSK-134`):** Live `SimulationEngine` implementations never expose owned or `&mut WorldState` and gate observer views strictly behind `victor.is_some()`. Pre-terminal replay inspection is exposed solely through `ReplayObserverSession`, which Cut 14 `wasm_bridge` binds exclusively to read-only replay handles minted by Cut 12 `match_protocol`.

### 2.3 Allowlist Wire DTOs & Projection Schemas

All wire DTOs enforce strict `#[serde(deny_unknown_fields)]` (with `#[cfg_attr(feature = "codegen", schemars(deny_unknown_fields))]` on `Serialize`-only `RenderSlice` and its `Serialize`-only sub-structs), unit-only `#[serde(rename_all = "snake_case")]` DTO enums (distinct from `SCREAMING_SNAKE_CASE` error-code enums in §2.2), canonical sorted ordering (`BTreeMap`/`BTreeSet` or sorted `Vec`), and **zero `i64`/`u64`/`usize`/`isize` wire fields** (every 64-bit economy integer wraps `sim_core::SafeI64`—validated 53-bit signed integer wrapper serializing to TypeScript `number`, zero `bigint`). Field-level `Visible To`, redaction, and global-exclusion rules are defined authoritatively in §2.4 #4 and #5. Abbreviations: `bps` = basis points (`0..=10_000`), `CAS` = Close Air Support, `IC` = Industrial Capacity, `MP` = Movement Points, `ZOC` = Zone of Control.

#### 1. Shared Entity & Overlay Sub-DTOs (Type-Enforced Own vs. Spotted Redaction)
* **`GroundUnitLocationView`** (`#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]`): `LandHex { coord: HexCoord } | Embarked { task_force_id: TaskForceId }`.
* **`ActiveAirDirectiveView`**: `{ directive: ActiveAirDirectiveKind, target_hex: HexCoord, radius_hexes: u8 }`.
* **`DetailedShipView`**: `{ ship_id: ShipId, unit_type_id: UnitTypeId, owner_nation: NationId, hp_bps: u16, veterancy_xp: u32, veterancy_tier: VeterancyTier, refit_tier: u8 }`.
* **`DetailedGroundUnitView`**: `{ unit_id: UnitId, unit_type_id: UnitTypeId, owner_nation: NationId, command_node_id: CommandNodeId, location: GroundUnitLocationView, strength_bps: u16, veterancy_xp: u32, veterancy_tier: VeterancyTier, entrenchment: u8, movement_points_remaining: u8, has_acted: bool, refit_tier: u8 }`.
* **`DetailedPortShipView`**: `{ ship_id: ShipId, unit_type_id: UnitTypeId, owner_nation: NationId, command_node_id: CommandNodeId, port_hex: HexCoord, hp_bps: u16, veterancy_xp: u32, veterancy_tier: VeterancyTier, refit_tier: u8 }`.
* **`DetailedTaskForceView`**: `{ task_force_id: TaskForceId, owner_nation: NationId, command_node_id: CommandNodeId, sea_hex: HexCoord, ships: Vec<DetailedShipView>, embarked_ground_units: BTreeSet<UnitId>, convoy_mission: Option<ConvoyMissionAssignment>, movement_points_remaining: u8, has_acted: bool }` (`ships` sorted ascending by `ship_id`).
* **`DetailedAirWingView`**: `{ air_wing_id: AirWingId, unit_type_id: UnitTypeId, owner_nation: NationId, command_node_id: CommandNodeId, airfield_hex: HexCoord, strength_bps: u16, veterancy_xp: u32, veterancy_tier: VeterancyTier, refit_tier: u8, directive: Option<ActiveAirDirectiveView>, has_acted: bool }`.
* **`FieldHqView`**: `{ command_node_id: CommandNodeId, major_power_id: MajorPowerId, parent: CommandNodeId, hex: HexCoord }`.
* **`FixedAttachmentView`**: `{ id: AttachmentId, owner_power: MajorPowerId, hex: HexCoord, fort_bonus: u8, aa_rating: u16, coastal_battery: u16 }`.
* **`SpottedShipSummaryView`**: `{ ship_id: ShipId, unit_type_id: UnitTypeId, owner_nation: NationId, hp_bps: u16 }`.
* **`SpottedGroundUnitView`**: `{ unit_id: UnitId, unit_type_id: UnitTypeId, owner_nation: NationId, hex: HexCoord, strength_bps: u16, entrenchment: u8 }`.
* **`SpottedPortShipView`**: `{ ship_id: ShipId, unit_type_id: UnitTypeId, owner_nation: NationId, port_hex: HexCoord, hp_bps: u16 }`.
* **`SpottedTaskForceView`**: `{ task_force_id: TaskForceId, owner_nation: NationId, sea_hex: HexCoord, ship_count: u16, ships: Vec<SpottedShipSummaryView> }`.
* **`SpottedAirWingView`**: `{ air_wing_id: AirWingId, unit_type_id: UnitTypeId, owner_nation: NationId, airfield_hex: HexCoord, strength_bps: u16 }`.
* **`SpottedFieldHqView`**: `{ command_node_id: CommandNodeId, major_power_id: MajorPowerId, hex: HexCoord }`.
* **`CombatSupportView`**: `{ target_hex: HexCoord, attacker_side: PlayableSide, cas_attack_bonus_bps: i32, cas_defense_penalty_bps: i32, shore_bombardment_attack_bonus_bps: i32, shore_bombardment_defense_penalty_bps: i32, supporting_air_wings: BTreeSet<AirWingId>, supporting_task_forces: BTreeSet<TaskForceId> }`.
*(Command tree nodes and commandable entity references reuse/re-export `sim_core::CommandNodeState` and `sim_core::CommandableEntityRef` directly rather than defining redundant view wrappers, preventing `crates/xtask` `TsDtoCollector` type collisions.)*

#### 2. `FowView` (Root Wire DTO; Implements `sim_core::DiplomaticStatusView`)
* **Header:** `viewing_side: SideId`, `turn: u32`, `active_side: PlayableSide`, `active_power: MajorPowerId`, `victor: Option<PlayableSide>`, `state_revision: u32`, `map_width: u16`, `map_height: u16`.
* **Weather:** `weather_zones: BTreeMap<WeatherZoneId, WeatherState>`.
* **Diplomacy (`FowDiplomacyView`):**
  * `major_powers: BTreeMap<MajorPowerId, MajorPowerPublicView>` (`side_id: SideId`, `belligerent: bool`, `capitulated: bool`, `capital_hex: HexCoord`, `morale_bps: Option<u16>`, `mobilization_bps: Option<u16>`).
  * `minor_nations: BTreeMap<MinorNationId, MinorNationPublicView>` (`side_id: SideId`, `controlling_major_power: Option<MajorPowerId>`, `default_command_node_id: Option<CommandNodeId>`, `belligerent: bool`, `capitulated: bool`, `spawned: bool`, `alignment: Option<InitialAlignment>`, `capital_hex: HexCoord`, `morale_bps: Option<u16>`, `mobilization_bps: Option<u16>`).
  * `pending_decisions: BTreeMap<EventId, MajorPowerId>`.
* **Economy (`FowEconomyView`):**
  * `stockpiles: BTreeMap<MajorPowerId, PowerEconomyView>` where `PowerEconomyView` has `{ pub materials: BTreeMap<MaterialId, SafeI64>, pub fuel: SafeI64, pub manpower: SafeI64, pub available_ic: SafeI64, pub last_ic_headroom_bps: u16 }`.
  * `unlocked_tech_tier: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, u8>>`.
  * `tech_progress_ic: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, SafeI64>>`.
  * `production_queue: BTreeMap<MajorPowerId, Vec<ProductionQueueItemView>>` where `ProductionQueueItemView` has `{ pub unit_type_id: UnitTypeId, pub target_hex: HexCoord, pub command_node_id: CommandNodeId, pub owner_nation: NationId, pub remaining_ic: SafeI64, pub total_ic: SafeI64 }`.
  * `convoy_interdiction_bps: BTreeMap<ConvoyRouteId, u16>`.
* **Active Combat Support:** `combat_support: Option<CombatSupportView>`.
* **Sparse Hexes (`hexes: Vec<FowHexView>`, sorted ascending by `hex_id`):** Includes every hex that is either `visibility != HexVisibility::Unseen` OR has `owner.is_some()`. Absent hexes denote `{ visibility: Unseen, owner: None, all dynamic fields: None }`.
  * `FowHexView`: `{ hex_id: HexId, coord: HexCoord, visibility: HexVisibility, owner: Option<NationId>, supply_level: Option<u16>, infra_damage: Option<u16>, air_interdiction: Option<u16>, fort_level: Option<u8>, civilian_factories: Option<u16>, military_factories: Option<u16>, mine_developed: Option<bool> }`.
* **Friendly Entities (per §2.4 #4):** `friendly_command_nodes: BTreeMap<CommandNodeId, CommandNodeState>`, `friendly_ground_units: BTreeMap<UnitId, DetailedGroundUnitView>`, `friendly_port_ships: BTreeMap<ShipId, DetailedPortShipView>`, `friendly_task_forces: BTreeMap<TaskForceId, DetailedTaskForceView>`, `friendly_air_wings: BTreeMap<AirWingId, DetailedAirWingView>`, `friendly_fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>`.
* **Spotted Non-Friendly Entities (per §2.4 #4):** `spotted_ground_units: BTreeMap<UnitId, SpottedGroundUnitView>`, `spotted_port_ships: BTreeMap<ShipId, SpottedPortShipView>`, `spotted_task_forces: BTreeMap<TaskForceId, SpottedTaskForceView>`, `spotted_air_wings: BTreeMap<AirWingId, SpottedAirWingView>`, `spotted_field_hqs: BTreeMap<CommandNodeId, SpottedFieldHqView>`, `spotted_fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>`.
* **Read-Only Lookup Helpers on `FowView`** (`HexId`-to-`HexCoord` conversions use `checked_rem`/`checked_div` returning `None`/`0` when `map_width == 0` or out of bounds):
  * `pub fn hex_view(&self, hex_id: HexId) -> Option<&FowHexView>` (returns `None` when out of bounds or sparsely omitted).
  * `pub fn hex_visibility(&self, hex_id: HexId) -> HexVisibility` (returns `HexVisibility::Unseen` when out of bounds or omitted).
  * `pub fn is_hex_visible(&self, hex_id: HexId) -> bool` (returns `false` when out of bounds or `Unseen`).
  * `pub fn hex_owner(&self, hex_id: HexId) -> Option<&NationId>` (returns `None` when out of bounds or unowned).
  * `pub fn friendly_ground_unit_at(&self, hex_id: HexId) -> Option<&DetailedGroundUnitView>` (land-deployed friendly unit at `hex_id`, ignoring `Embarked`; returns `None` when out of bounds or `map_width == 0`).
  * `pub fn friendly_port_ship_count(&self, hex_id: HexId) -> u16` (returns `0` when out of bounds or `map_width == 0`).
  * `pub fn friendly_air_wing_count(&self, hex_id: HexId) -> u16` (returns `0` when out of bounds or `map_width == 0`).
  * `pub fn is_hex_in_spotted_enemy_zoc(&self, scenario: &StaticScenario, hex_id: HexId, moving_power: &MajorPowerId) -> Result<bool, FowError>` — delegates strictly to `scenario.is_in_enemy_zoc` using `sim_core::can_attack_or_raid(self, moving_power, &unit.owner_nation)` (enforcing pair-wise `belligerent == true` hostility per `RSK-121`; fails closed with `OutOfBounds` / `UnknownPower` on out-of-bounds `hex_id` or unknown `moving_power`).
  * `pub fn from_json_str(raw: &str) -> Result<Self, FowError>` (non-reflecting; fails closed with `FowErrorCode::SerializationError` whenever `map_width == 0 || map_height == 0`, `hexes` violates strictly ascending unique `hex_id` ordering, or any `FowHexView` has `hex_id >= u32::from(map_width) * u32::from(map_height)` or `coord` inconsistent with `hex_id`).

#### 3. `Stage2ValidationView` (Compile-Time Map-Frozen Composite `FowView`; Implements `sim_core::DiplomaticStatusView`)
Newtype `pub struct Stage2ValidationView(FowView)` wrapping a single composite `FowView` (map-frozen and refreshed per §2.4 #8):
* `pub fn as_fow_view(&self) -> &FowView` — composite view wrapped via `ValidationView::from_fow_view` for `DomainActionValidator::validate`.
* `pub fn live_victor(&self) -> Option<PlayableSide>` — current live match victor (`self.0.victor`).
* `impl sim_core::DiplomaticStatusView for Stage2ValidationView` — delegates to `self.0`.

#### 4. `TheaterFowSlice` (Root Wire DTO; Dynamically Bounded per `RSK-047`, `RSK-081`)
* **Header:** `viewing_side: SideId`, `major_power_id: MajorPowerId`, `theater_node_id: CommandNodeId`, `turn: u32`, `active_side: PlayableSide`, `active_power: MajorPowerId`, `victor: Option<PlayableSide>`, `state_revision: u32`, `ao_bounds: Option<HexRect>`.
* **Subtree & AO Content (per §2.4 #5):**
  * `weather_zones: BTreeMap<WeatherZoneId, WeatherState>` (intersecting `hexes`).
  * `diplomacy: FowDiplomacyView`.
  * `subtree_command_nodes: BTreeMap<CommandNodeId, CommandNodeState>` (`theater_node_id` plus direct child `FieldHq`s).
  * `subtree_ground_units: BTreeMap<UnitId, DetailedGroundUnitView>`, `subtree_port_ships: BTreeMap<ShipId, DetailedPortShipView>`, `subtree_task_forces: BTreeMap<TaskForceId, DetailedTaskForceView>`, `subtree_air_wings: BTreeMap<AirWingId, DetailedAirWingView>`.
  * `allied_in_ao_ground_units: BTreeMap<UnitId, DetailedGroundUnitView>`.
  * `friendly_fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>`.
  * `hexes: Vec<FowHexView>` (sorted ascending by `hex_id`).
  * `spotted_ground_units: BTreeMap<UnitId, SpottedGroundUnitView>`, `spotted_port_ships: BTreeMap<ShipId, SpottedPortShipView>`, `spotted_task_forces: BTreeMap<TaskForceId, SpottedTaskForceView>`, `spotted_air_wings: BTreeMap<AirWingId, SpottedAirWingView>`, `spotted_field_hqs: BTreeMap<CommandNodeId, SpottedFieldHqView>`, `spotted_fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>`.
* **Non-Reflecting Wire Parser:** `pub fn from_json_str(raw: &str) -> Result<Self, FowError>` (validates strictly ascending unique `hex_id` ordering across `hexes` and non-inverted `ao_bounds`, failing closed with `FowErrorCode::SerializationError` otherwise).

#### 5. `RenderSlice` (Root Wire DTO; Crate-Private Constructor, `Serialize`-Only, Viewport-Bounded)
`RenderSlice` stores private fields, provides `pub(crate) fn new(...)` (zero public constructor, zero `Deserialize` impl), exposes read-only `pub fn` accessors for every field, and derives `Serialize` plus `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS), schemars(deny_unknown_fields))]`. All `RenderSlice` sub-structs (`RenderSliceChunk`, `RenderHexTile`, `RenderConvoyRouteView`, `RenderCommandLinkView`) declare `pub` fields and enforce Draft 2020-12 `"additionalProperties": false` via `#[cfg_attr(feature = "codegen", schemars(deny_unknown_fields))]` (or `#[serde(deny_unknown_fields)]` if `Deserialize`):
* **Header:** `viewing_side: Option<SideId>` (`Some` in faction mode; `None` in observer mode), `is_observer: bool`, `turn: u32`, `active_side: PlayableSide`, `active_power: MajorPowerId`, `victor: Option<PlayableSide>`, `state_revision: u32`, `viewport: HexRect`.
* **Chunks (`chunks: Vec<RenderSliceChunk>`, row-major matching `world.query_viewport_chunks(viewport)`):**
  * `pub chunk_id: u32`, `pub chunk_x: u16`, `pub chunk_y: u16`, `pub chunk_revision: u32`.
  * `pub hexes: Vec<RenderHexTile>` (in-bounds hexes strictly inside this `16x16` chunk, row-major): `{ pub hex_id: HexId, pub coord: HexCoord, pub terrain: TerrainType, pub weather_zone_id: WeatherZoneId, pub sea_zone_id: Option<SeaZoneId>, pub city_name: Option<String>, pub victory_points: u16, pub port_level: u8, pub airfield_level: u8, pub depot_level: u8, pub rail: bool, pub road: bool, pub river_mask: u8, pub strait_mask: u8, pub has_deposit: bool, pub visibility: HexVisibility, pub owner: Option<NationId>, pub supply_level: Option<u16>, pub infra_damage: Option<u16>, pub air_interdiction: Option<u16>, pub fort_level: Option<u8>, pub civilian_factories: Option<u16>, pub military_factories: Option<u16>, pub mine_developed: Option<bool> }`.
  * Detailed entity `Vec`s (sorted ascending by entity ID; populated per §2.4 #4): `pub detailed_ground_units: Vec<DetailedGroundUnitView>`, `pub detailed_port_ships: Vec<DetailedPortShipView>`, `pub detailed_task_forces: Vec<DetailedTaskForceView>`, `pub detailed_air_wings: Vec<DetailedAirWingView>`, `pub detailed_field_hqs: Vec<FieldHqView>`, `pub detailed_fixed_attachments: Vec<FixedAttachmentView>`.
  * Spotted entity `Vec`s (sorted ascending by entity ID; populated per §2.4 #4): `pub spotted_ground_units: Vec<SpottedGroundUnitView>`, `pub spotted_port_ships: Vec<SpottedPortShipView>`, `pub spotted_task_forces: Vec<SpottedTaskForceView>`, `pub spotted_air_wings: Vec<SpottedAirWingView>`, `pub spotted_field_hqs: Vec<SpottedFieldHqView>`, `pub spotted_fixed_attachments: Vec<FixedAttachmentView>`.
* **Viewport Overlays (strictly intersecting `ViewportChunkQuery`, `sim_core`'s bounded chunk-query result over `viewport`; populated per §2.4 #4):**
  * `weather_zones: BTreeMap<WeatherZoneId, WeatherState>`.
  * `convoy_routes: BTreeMap<ConvoyRouteId, RenderConvoyRouteView>` where `RenderConvoyRouteView` has `{ pub sender: MajorPowerId, pub receiver: MajorPowerId, pub origin_port: HexCoord, pub dest_port: HexCoord, pub sea_zone_path: Vec<SeaZoneId>, pub current_interdiction_bps: u16 }`.
  * `command_links: Vec<RenderCommandLinkView>` where `RenderCommandLinkView` has `{ pub hq_id: CommandNodeId, pub hq_hex: HexCoord, pub subordinate: sim_core::CommandableEntityRef, pub subordinate_hex: HexCoord }`, sorted canonically ascending by `(hq_id, subordinate)`.

#### 6. `ObserverView` (Root Wire DTO; Full-Map Unmasked Projection Gated per `RSK-082`, `RSK-134`)
`ObserverView` derives `Serialize`, `Deserialize`, `#[serde(deny_unknown_fields)]`, and opt-in `codegen` (`schemars::JsonSchema`, `ts_rs::TS`), with `pub fn from_json_str(raw: &str) -> Result<Self, FowError>` (fails closed with `FowErrorCode::SerializationError` whenever `map_width == 0 || map_height == 0`, `hexes` violates strictly ascending unique `hex_id` ordering, or any `FowHexView` has `hex_id >= u32::from(map_width) * u32::from(map_height)` or `coord` inconsistent with `hex_id`):
* `pub turn: u32`, `pub active_side: PlayableSide`, `pub active_power: MajorPowerId`, `pub victor: Option<PlayableSide>`, `pub state_revision: u32`, `pub map_width: u16`, `pub map_height: u16`.
* `pub weather_zones: BTreeMap<WeatherZoneId, WeatherState>`.
* `pub diplomacy: FowDiplomacyView` (all `morale_bps`, `mobilization_bps`, `default_command_node_id`, and `pending_decisions` populated across all sides).
* `pub fired_one_shot_events: BTreeSet<EventId>`, `pub decision_flags: BTreeMap<String, bool>`.
* `pub economy: FowEconomyView` (all `MajorPowerId` stockpiles, tech, queues, and `ConvoyRouteId` interdiction).
* `pub combat_support: Option<CombatSupportView>`.
* `pub hexes: Vec<FowHexView>` (all map hexes sorted ascending by `hex_id`, with `HexVisibility::Persistent` and full dynamic fields).
* `pub command_nodes: BTreeMap<CommandNodeId, CommandNodeState>`, `pub ground_units: BTreeMap<UnitId, DetailedGroundUnitView>`, `pub port_ships: BTreeMap<ShipId, DetailedPortShipView>`, `pub task_forces: BTreeMap<TaskForceId, DetailedTaskForceView>`, `pub air_wings: BTreeMap<AirWingId, DetailedAirWingView>`, `pub fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>`.

#### 7. `TurnEventLog`, `CombatReport` & `CombatReportLog` (Root Wire DTOs; Turn-Cleared & `Side`-Filtered per `RSK-035`, `RSK-076`)
* **`FilteredDomainEvent`** (`#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]`) — mirrors all 10 `sim_core::DomainEvent` variants with `CINV-2` redaction:
  * `HexCaptured { hex: HexCoord, old_owner: Option<NationId>, new_owner: NationId, has_port: bool, has_airfield: bool }`
  * `NationCapitulated { nation: NationId, victor_side: PlayableSide }`
  * `SurpriseEncounter { moving_unit_id: UnitId, halting_hex: Option<HexCoord>, spotted_enemy_hex: HexCoord, spotted_enemy_unit_id: UnitId }`
  * `ZocContact { moving_unit_id: UnitId, halted_hex: HexCoord, contact_hexes: Vec<HexCoord> }`
  * `NonCombatSeaContact { task_force_id: TaskForceId, halted_hex: HexCoord, neutral_hex: HexCoord }`
  * `WarEntered { nation: NationId, side_id: SideId }`
  * `MinorAligned { minor_nation_id: MinorNationId, controlling_major_power: MajorPowerId, command_node_id: Option<CommandNodeId> }`
  * `MinorSpawned { minor_nation_id: MinorNationId, controlling_major_power: MajorPowerId, command_node_id: Option<CommandNodeId> }`
  * `FacilityReconciled { hex: HexCoord, relocated_ships: Vec<ShipId>, destroyed_ships: Vec<ShipId>, relocated_air_wings: Vec<AirWingId>, destroyed_air_wings: Vec<AirWingId> }`
  * `VictoryTriggered { winner: PlayableSide }`
* **`TurnEventEntry`**: `{ pub sequence: u32, pub event: FilteredDomainEvent }` (`sequence` is per-side monotonic 0-based within the side's filtered log).
* **`TurnEventLog`** (root wire DTO, `from_json_str`): `{ pub viewing_side: SideId, pub turn: u32, pub truncated_count: u32, pub entries: Vec<TurnEventEntry> }`.
* **`CombatDomain`** (`#[serde(rename_all = "snake_case")]`): `Ground | SurpriseAmbush | Naval | Amphibious | Air | StrategicBombing`.
* **`CombatParticipantRef`** (`#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]`): `GroundUnit { id: UnitId } | TaskForce { id: TaskForceId } | Ship { id: ShipId } | AirWing { id: AirWingId } | FixedAttachment { id: AttachmentId }`.
* **`RawCombatParticipant`** (trusted Rust input inside `RawCombatReport`): `{ pub participant: CombatParticipantRef, pub owner_nation: NationId, pub hex: HexCoord }`.
* **`RawCombatReport`** (trusted Rust input submitted by domain cuts): `{ pub turn: u32, pub domain: CombatDomain, pub hex: HexCoord, pub attacker_side: SideId, pub defender_side: SideId, pub attacker_nations: BTreeSet<NationId>, pub defender_nations: BTreeSet<NationId>, pub attacker_participants: Vec<RawCombatParticipant>, pub defender_participants: Vec<RawCombatParticipant>, pub attacker_losses_bps: u32, pub defender_losses_bps: u32, pub attacker_destroyed: Vec<RawCombatParticipant>, pub defender_destroyed: Vec<RawCombatParticipant>, pub hex_captured: bool, pub cas_applied: bool, pub shore_bombardment_applied: bool, pub own_combat_support_summary: Option<CombatSupportView>, pub infra_damage_delta: u16 }`.
* **`CombatReport`** (root wire DTO, `from_json_str`; `report_seq` is per-side monotonic 0-based `0, 1, ...` within each side's filtered `CombatReportLog`, matching `TurnEventEntry::sequence`): `{ pub report_seq: u32, pub turn: u32, pub domain: CombatDomain, pub hex: HexCoord, pub attacker_side: SideId, pub defender_side: SideId, pub attacker_nations: BTreeSet<NationId>, pub defender_nations: BTreeSet<NationId>, pub attacker_participants: Vec<CombatParticipantRef>, pub defender_participants: Vec<CombatParticipantRef>, pub attacker_losses_bps: u32, pub defender_losses_bps: u32, pub attacker_destroyed: Vec<CombatParticipantRef>, pub defender_destroyed: Vec<CombatParticipantRef>, pub hex_captured: bool, pub cas_applied: bool, pub shore_bombardment_applied: bool, pub own_combat_support_summary: Option<CombatSupportView>, pub infra_damage_delta: u16 }`.
* **`CombatReportLog`** (root wire DTO, `from_json_str`): `{ pub viewing_side: SideId, pub turn: u32, pub truncated_count: u32, pub reports: Vec<CombatReport> }`.

### 2.4 Behavioral Rules, Filtering Semantics & Operational Constraints

1. **Active Viewing-Side Validity (`RSK-075`):**
   * Declared `SideDef::Playable` sides (`Allies`, `Axis`) are always valid viewing sides.
   * Declared `SideDef::Neutral` sides are valid viewing sides strictly while an unaligned, spawned `MinorNation` occupies that `SideId` (matching `sim_core`'s active reveal side contract). Undeclared sides fail closed with `FowErrorCode::UnknownSide`; unspawned or vacated neutral sides fail closed with `FowErrorCode::InactiveSide`.
2. **Persistent Visibility Derivation Rules (`RSK-071`, `RSK-075`, `RSK-080`):**
   * An **own active nation** for `viewing_side` is a nation with `side_id == viewing_side && spawned && !capitulated`. Excluding capitulated nations guarantees zero orphaned persistent visibility, own-hex dynamic field access, or friendly entity projection upon capitulation (`Allies` and `Axis` share `SideId`-keyed visibility across active nations even while `belligerent == false`).
   * Persistent visibility for `SideId S` is the deterministic union of:
     1. Every land hex owned by a contributing nation on `S` (`hex_distance == 0`).
     2. Every land hex owned by a contributing nation on `S` having `city_name.is_some()`, `victory_points > 0`, `port_level > 0`, `airfield_level > 0`, or `depot_level > 0` within `hex_distance <= FACILITY_SENSOR_RANGE` (`1`).
     3. Every `FixedAttachmentState` owned by a non-capitulated `MajorPower` on `S` within `hex_distance <= FIXED_ATTACHMENT_SENSOR_RANGE` (`1`).
     4. Every `CommandNodeKind::FieldHq { hex }` owned by a non-capitulated `MajorPower` on `S` within `hex_distance <= FIELD_HQ_SENSOR_RANGE` (`1`).
     5. Every land-deployed `GroundUnitState` owned by a contributing nation on `S` within `hex_distance <= StaticScenario::effective_ground_stats(unit_type_id, unit.refit_tier).sensor_range` (`Embarked` ground units contribute no independent vision; their carrying Task Force does).
     6. Every `PortShipState` owned by a contributing nation on `S` within `hex_distance <= StaticScenario::effective_naval_stats(unit_type_id, ship.refit_tier).sensor_range`.
     7. Every `TaskForceState` owned by a contributing nation on `S` within `hex_distance <= max(effective_naval_stats(ship.unit_type_id, ship.refit_tier).sensor_range)` over its conserved `ships`.
     8. Every `AirWingState` owned by a contributing nation on `S` within `hex_distance <= StaticScenario::effective_air_stats(unit_type_id, air_wing.refit_tier).sensor_range`.
   * **Paid-Refit Sensor Gating (Cut 8 Alignment):** Matching `sim_core::WorldState::refresh_power_turn_readiness`, unit/ship/air-wing sensor ranges resolve strictly from `entity.refit_tier` rather than `world.unlocked_tech_tier` directly; advancing `unlocked_tech_tier` expands persistent visibility when new units deploy at the unlocked tier or existing field units complete paid `RefitEntity` upgrades.
   * Effective visibility is `persistent(S) ∪ world.transient_reveals().get(S)`. A hex present in both reports `HexVisibility::Persistent`; a hex present solely in `transient_reveals` reports `HexVisibility::Transient`; all other hexes report `HexVisibility::Unseen`.
3. **Transient Recon/Contact Reveals & End-of-`Side`-Half Clearing (`RSK-057`, `RSK-073`, `RSK-121`):**
   * `apply_recon_sweep` and `apply_recon_sweep_radius` write strictly to `WorldState::apply_transient_reveals` (fail-closed on unknown/inactive sides with zero partial writes) and return the `u32` count of newly added transient-reveal hexes not previously present for `side`. `apply_recon_sweep` fails closed atomically with `FowErrorCode::OutOfBounds` if any `HexId` in `hexes` is out of bounds (zero partial writes), while `apply_recon_sweep_radius` fails with `FowErrorCode::OutOfBounds` strictly when `center` is out of bounds and clamps off-map disk hexes cleanly around an in-bounds `center`.
   * `clear_side_transient_reveals` calls `WorldState::clear_transient_reveals(side)` strictly in the end-of-`Side`-half phase after the last active `MajorPower` on `Side S` completes its turn (evaluated post-`advance_turn` by `FowSession::complete_turn`). `is_last_active_power_on_side(world, power)` returns `Ok(true)` iff no non-capitulated `MajorPowerId` on `power`'s side is lexicographically greater than `power` (`!exists(q on S: !q.capitulated && q > power)`), handling mid-turn self-capitulation and all-capitulated sides cleanly.
4. **Section 3 Allowlist Visibility Matrix (`RSK-069`):**
   * **Public (All Valid Sides):** `zone.weather`, `hex.owner` (political territory borders are public, consistent with WWII frontline map boundaries), `major_powers` / `minor_nations` public status (`side_id`, `belligerent`, `capitulated`, `spawned`, `alignment`, `controlling_major_power`, `capital_hex`).
   * **Own Side Only:** `unlocked_tech_tier`, `tech_progress_ic`, `stockpiles`, `production_queue`, `pending_decisions`, `morale_bps`, `mobilization_bps`, `default_command_node_id`, `route.current_interdiction_bps` / `RenderConvoyRouteView` (`sender` on `viewing_side` in faction mode; all intersecting routes in observer mode), `CombatSupportInput` / `CombatSupportView` (`attacker_side` matches `viewing_side`), `FowGrid` persistent & transient visibility, and `friendly_*` / `RenderSliceChunk::detailed_*` entities (gated strictly on own active nations—`side_id == viewing_side && spawned && !capitulated`—excluding `GroundUnitLocation::Embarked` from `RenderSliceChunk::detailed_ground_units`; all active non-embarked entities in observer mode). Faction-mode `RenderSlice::command_links` is gated strictly to links where both the `FieldHq`'s owning `MajorPower` and the subordinate's `owner_nation` are own active nations (`side_id == viewing_side && spawned && !capitulated`), excluding `GroundUnitLocation::Embarked` (all intersecting non-embarked links in observer mode).
   * **Own Active Hexes Only:** `hex.supply_level` (`None` on all enemy, neutral, sea, and capitulated-nation hexes, even if spotted).
   * **Own Active Hexes OR `HexVisibility::is_visible()` Hexes:** `hex.infra_damage`, `hex.air_interdiction`, `hex.fort_level`, `hex.civilian_factories`, `hex.military_factories`, `hex.mine_developed` (`None` on `Unseen` non-own or capitulated-nation hexes). In observer mode, `RenderHexTile` and `ObserverView::hexes` report `HexVisibility::Persistent` with all dynamic fields populated across all sides.
   * **Spotted Non-Friendly Entities:** Active entities of other sides (`side_id != viewing_side && spawned && !capitulated`) projected strictly on `HexVisibility::is_visible()` hexes via redacted `Spotted*View` schemas (stripping `command_node_id`, `parent`, `refit_tier`, `veterancy`, `embarked_ground_units`, `convoy_mission`, `directive`, `movement_points_remaining`, `has_acted`; excluding `GroundUnitLocation::Embarked`; always empty in `RenderSlice` observer mode).
   * **Observer-Only vs. Globally Excluded (`RSK-122`):** `fired_one_shot_events` and `decision_flags` are excluded from all faction views (including `FowDiplomacyView`) and exposed strictly on `ObserverView`. `WorldState::action_seq`, `next_entity_seq`, and `match_seed` are excluded from all faction views AND `ObserverView`.
5. **`TheaterFowSlice` Dynamic Area of Operations (`RSK-081`):**
   * Retains `side: &SideId` alongside `major_power_id` as a uniform caller-scope authorization check across `fow_view`, `render_slice`, and `theater_fow_slice`, enforcing exact validation precedence: (1) `side` validity per §2.4 #1 (`UnknownSide` / `InactiveSide`) -> (2) `Stage2Strategic` non-active side check (`StageViolation`, on `FowSession`/`SimulationEngine`) -> (3) `major_power_id` existence (`UnknownPower`) -> (4) `major_power_id.side_id == side` (`OwnershipMismatch`) -> (5) `major_power_id` non-capitulated (`InactiveSide`) -> (6) `theater_node_id` checks (`UnknownCommandNode` if missing, `OwnershipMismatch` if unowned by `major_power_id`, `InvalidCommandNodeKind` if not `CommandNodeKind::TheaterBranchCommand`).
   * Collects `subtree_nodes = { theater_node_id } ∪ { FieldHq nodes with parent == Some(theater_node_id) }` (gating `subtree_command_nodes`, `subtree_*`, and `allied_in_ao_ground_units` strictly on own active nations: `side_id == viewing_side && spawned && !capitulated`), and collects anchor `(hex_id, base_radius)` pairs from every active `FieldHq`, ground unit (land hex or carrying Task Force's sea hex), port ship, Task Force, air wing, and queued production `target_hex` (`base_radius = 0`) attached to `subtree_nodes`.
   * Expands each anchor by `base_radius.saturating_add(ao_margin_hexes.unwrap_or(DEFAULT_THEATER_AO_MARGIN_HEXES)).min(MAX_THEATER_AO_RADIUS)` (clamped to map bounds, overflow-safe under `RSK-123`) and unions those hexes to define the theater's dynamic AO; computes `ao_bounds: Option<HexRect>` (`None` when the subtree has zero anchors).
   * `TheaterFowSlice::hexes` applies `FowView`'s sparse hex elision; `friendly_fixed_attachments` includes active friendly attachments inside the derived AO; `allied_in_ao_ground_units` (non-subtree friendly land-deployed ground units inside the derived AO) and `spotted_ground_units` (spotted non-friendly units inside the derived AO) exclude `GroundUnitLocation::Embarked`.
6. **Lazy Per-Side Dirty-Chunk, Non-Chunk Header & `state_revision` Tracking (`RSK-045`, `RSK-046`, `RSK-100`):**
   * `FowTracker` binds to `ScenarioBundleHash` (`ScenarioMismatch` on mismatch), allocates zero per-side state for neutral or unqueried sides until requested, and initializes `state_revision` and synced `chunk_revision`s to `1` on first sync. Standalone public `FowTracker` `&mut self` sync/projection methods always resync fail-closed against `&WorldState`; `world_epoch`-gated `O(viewport_chunks)` skip-sync is strictly crate-internal to `WorldState`-owning `FowSession` and `ReplayObserverSession`.
   * Per-chunk and non-chunk SHA-256 digests are decoupled from `validate_action` and headless `execute_action` and computed lazily inside `FowTracker` strictly on explicit view/sync queries (`active_fow_view` returning `Result<&FowView, FowError>` via lazy `OnceLock<FowView>` invalidated via `.take()` on every `&mut self` mutation and populated fallibly via `FowTracker::project_fow_view` under `Mutex<FowTracker>`, plus `fow_view`, `theater_fow_slice`, `render_slice`, `sync_side`, `finish_stage2`, `observer_view`, and `observer_render_slice`), guaranteeing exact `state_revision` parity across all views.
   * Allowlisted SHA-256 digest input sets streamed over `sim_core::DynamicChunkRef` / `StaticChunkRef` (zero `BTreeSet` clones or immutable `StaticHex`/`String` hashing):
     * **Per-chunk faction digest:** strictly `RenderSliceChunk`-allowlisted dynamic fields for `viewing_side` (effective `HexVisibility`, public `owner`, own-active `supply_level` only, own-active/visible dynamic hex fields, intersecting weather zones' live `WeatherState`, own-active `Detailed*` entities, own-active `command_links`, own convoy routes' `current_interdiction_bps`, and strictly redacted `Spotted*` fields—explicitly excluding non-own `supply_level`, `Embarked` enemies, and all stripped `Spotted*` metadata).
     * **Non-chunk faction digest:** turn header `[turn, active_side, active_power, victor]`, `weather_zones`, own economy, viewing-side diplomacy, own `combat_support`, non-hex `friendly_command_nodes`, and embarked friendly units.
     * **Observer digests (`ObserverTrackerState`):** all-side unmasked per-chunk dynamic fields (including intersecting `WeatherState`) plus non-chunk turn header, `weather_zones`, full diplomacy, `fired_one_shot_events`, `decision_flags`, full economy, `combat_support`, all `command_nodes`, and all embarked ground units.
   * `state_revision` increments by `1` whenever EITHER the canonical viewing-side non-chunk digest OR any per-chunk dynamic viewing-side digest changes; individual `chunk_revision[chunk_idx]` updates to `state_revision` strictly when that chunk's dynamic viewing-side digest changes (preserving WebGL2 chunk caching across economy/turn-only actions, keeping unspotted enemy movement/economy actions within already-owned territory strictly revision-invariant, while public `hex.owner` border changes update affected chunks).
   * Both `FowSession` (across `execute_action`, `mutate_world`, `apply_recon_sweep`, `apply_recon_sweep_radius`, `clear_side_transient_reveals`, and `complete_turn`) and `ReplayObserverSession::load_replay_snapshot` pre-check `state_revision < u32::MAX` (across all tracked sides AND `ObserverTrackerState`) and `world_epoch < u64::MAX` **before** mutating or swapping `WorldState` so `FowErrorCode::IntegerOverflow` fails closed with zero mutation.
   * Complexity bounds: `O(map_chunks)` lazy sync on mutated render/view frames vs. `O(viewport_chunks)` on already-synced panning/idle `render_slice` calls inside `FowSession`/`ReplayObserverSession` (`CINV-8`, zero full-map scans).
7. **Eager Emission-Time `AnnotatedDomainEvent` & `RawCombatReport` Per-Side Filtering (`RSK-035`, `RSK-076`):**
   * `FowSession` owns isolated per-side bounded buffers (`BTreeMap<SideId, ...>`) outside hashed `WorldState` with per-side drop-newest cap enforcement (`MAX_TURN_EVENT_LOG_ENTRIES = 4_096`, `MAX_COMBAT_REPORTS_PER_TURN = 1_024`), isolated per-side `truncated_count` and `next_report_seq: u32` (both advancing via `saturating_add(1)`), and per-side monotonic 0-based `TurnEventEntry::sequence` / `CombatReport::report_seq` (`0, 1, ...`) (`O(1)` `&self` lookups via `turn_event_log` and `combat_reports`). Eager per-side event and combat-report buffer writes target strictly valid active viewing sides per §2.4 #1 (ignoring `None`, undeclared, or inactive/vacated neutral side IDs). Preserves `RSK-045` lazy neutral allocation by evaluating visibility-gated events via an `O(local_chunks)` targeted single-hex visibility probe over `WorldState`—checking `transient_reveals`, own-active-nation ownership, and dynamic entities/facilities within the `16x16` chunks intersecting the map-clamped bounding `HexRect` of radius `max_sensor_range: u8` around `target_hex` (where `max_sensor_range` is precomputed once from `StaticScenario` as `max(FACILITY_SENSOR_RANGE, FIELD_HQ_SENSOR_RANGE, FIXED_ATTACHMENT_SENSOR_RANGE, max effective_*_stats(type_id, tier).sensor_range across all declared unit/ship/air types and tiers)`)—without allocating full neutral map planes or reading `FowTracker` caches.
   * `ApplyActionResult` filters `events` and `combat_reports` strictly for `active_side_id` and always returns the current action's filtered `events` and `combat_reports` (with strictly monotonic `report_seq` via `next_report_seq.saturating_add(1)`) even after accumulated turn-log buffers reach `MAX_TURN_EVENT_LOG_ENTRIES` or `MAX_COMBAT_REPORTS_PER_TURN`.
   * Playable-side buffers persist across co-allied and opposing turns. `FowSession::complete_turn` owns the canonical 8-step sequence: (1) prechecks (`MatchEnded` if `victor.is_some()` -> `StageViolation` if `Stage2Strategic` -> §2.4 #6 overflow pre-checks); (2) capture `(completed_turn, completed_power, completed_side_id)`; (3) run `advance_turn(&mut self.world)` without clearing `transient_reveals`; (4) eagerly filter returned `(events, combat_reports)` into per-side buffers while `completed_side_id`'s transient reveals remain intact; (5) snapshot `completed_side_id`'s `TurnEventLog` and `CombatReportLog` (both stamping `turn: completed_turn`) into `EndTurnResult`; (6) evaluate post-`advance_turn` `is_last_active_power_on_side(&self.world, &completed_power)`—if `true`, clear `completed_side_id`'s transient reveals (setting `transient_reveals_cleared = true`) and clear `completed_side_id`'s event/combat buffers (otherwise keep buffers intact so co-allied powers `US`/`USSR`/`Japan` retain accrued enemy-turn logs and set `transient_reveals_cleared = false`); (7) clear active neutral-side buffers on round rollover (`next_turn > completed_turn`) and prune vacated/inactive neutral buffers on every `complete_turn`; and (8) reset `TurnExecutionStage::TurnStart`, bump `world_epoch`, and invalidate lazy `active_fow_view` and cached `SideVisibility` via `.take()`.
   * Eager emission-time filtering uses pre-mutation `EventAttribution` and emission-time visibility—using `frozen_fow` strictly for `active_side_id` during `Stage2Strategic`, and applying the `O(local_chunks)` targeted single-hex `WorldState` probe (never consulting `FowTracker` caches) uniformly across ALL valid sides outside `Stage2Strategic` (covering `active_side_id` in `TurnStart`/`LiveExecution` `execute_action` and `mutate_world`, and both `completed_side_id` and `next_active_side` in `complete_turn` Step 4) as well as all non-active valid sides during `Stage2Strategic`:
     * `HexCaptured`, `NationCapitulated`, `WarEntered`, `VictoryTriggered`: emitted to all valid sides.
     * `MinorAligned`, `MinorSpawned`: emitted to all valid sides with `command_node_id: Some(...)` strictly for the controlling power's side (`None` for others).
     * `SurpriseEncounter`: emitted strictly to `moving_entity_side` and `contacted_entity_side`, with `halting_hex` set to `Some(hex)` strictly for `moving_entity_side` or when `halting_hex` is visible to `contacted_entity_side` at emission time, and redacted to `None` otherwise.
     * `ZocContact`, `NonCombatSeaContact`: emitted strictly to `moving_entity_side`.
     * `FacilityReconciled`: emitted in full to `former_facility_owner_side`; emitted with `relocated_ships = []` and `relocated_air_wings = []` to any other side for which `hex` is visible at emission time; dropped for all others.
     * `RawCombatReport`: emitted to valid side `S` iff `S == attacker_side`, `S == defender_side`, or `report.hex` is visible to `S` at emission time, keeping own-side `RawCombatParticipant` entries and nations intact (`S == attacker_side` keeps `attacker_*` and full `attacker_nations`; `S == defender_side` keeps `defender_*` and full `defender_nations`). For a combat participant side `S` (`attacker_side` or `defender_side`), a non-own `RawCombatParticipant p` is retained iff (a) `p.hex` is visible to `S` at emission time, OR (b) `p.hex == report.hex`, OR (c) for melee domains (`Ground`, `SurpriseAmbush`, `Amphibious`), `p.participant` is `CombatParticipantRef::GroundUnit` within `hex_distance(p.hex, report.hex) <= 1` when `S` had a `GroundUnit` participant/destroyed entry at `report.hex` or `hex_distance <= 1`; third-party non-participant sides remain strictly gated on `p.hex` emission-time visibility. Filtered non-own `attacker_nations` / `defender_nations` (and both sets for third-party observers) are derived strictly from the `owner_nation` of retained participants/destroyed entries (plus public world hex owner in `defender_nations` when `report.hex`'s owner belongs to `defender_side`). Strips `own_combat_support_summary` to `None` whenever `S != attacker_side`.
8. **Monotonic Per-Turn Stage Machine, Stage 2 Freeze & Validation Precedence (`REV-004`, `RSK-066`, `RSK-072`, `RSK-080`, `RSK-119`):**
   * `TurnExecutionStage` progresses monotonically per turn: `TurnStart -> Stage2Strategic -> LiveExecution`, or `TurnStart -> LiveExecution` on direct live action, resetting to `TurnStart` on `FowSession::complete_turn` / `SimulationEngine::end_turn`. In `TurnStart` and `LiveExecution`, `validate_action` and `execute_action` validate via `ValidationView` backed by `(&WorldState, &SideVisibility)` (using the lazily cached `world_epoch`-scoped active `SideVisibility` bitset and `validate_live_action` precedence); a committed `execute_action` in `TurnStart` transitions `TurnStart -> LiveExecution`, whereas `mutate_world`, `apply_recon_sweep`, `apply_recon_sweep_radius`, `clear_side_transient_reveals`, and rejected `execute_action` calls (validation or closure `Err`) in `TurnStart` preserve `TurnExecutionStage::TurnStart`.
   * `begin_stage2()` succeeds strictly from `TurnStart`; `finish_stage2()` and `stage2_validation_view()` succeed strictly in `Stage2Strategic`; `FowSession::complete_turn` / `SimulationEngine::end_turn` rejects `Stage2Strategic` with `FowErrorCode::StageViolation`. All four check `FowErrorCode::MatchEnded` (`victor.is_some()`) ahead of `FowErrorCode::StageViolation`.
   * All four non-action `FowSession` mutators (`mutate_world`, `apply_recon_sweep`, `apply_recon_sweep_radius`, `clear_side_transient_reveals`) reject with `FowErrorCode::StageViolation` during `Stage2Strategic`, enforce §2.4 #6 pre-mutation overflow pre-checks, increment `world_epoch`, and invalidate lazy `active_fow_view` and cached `SideVisibility` via `.take()`; `mutate_world` additionally rejects with `FowErrorCode::MatchEnded` when `victor.is_some()` prior to invocation and eagerly filters returned `(events, combat_reports)` into per-side buffers.
   * At `begin_stage2()`, `FowSession` captures immutable turn-start `frozen_fow: FowView`, frozen `chunk_revisions`, and frozen per-chunk entity and `command_link` buckets (via `WorldState::dynamic_chunk`), and constructs the composite `Stage2ValidationView`. During `Stage2Strategic`:
     * Active-side `active_fow_view`, `fow_view(active_side)`, `theater_fow_slice(active_side, ...)`, and `render_slice(active_side, viewport)` serve strictly from `frozen_fow` + `StaticScenario` + frozen `chunk_revisions` + frozen per-chunk buckets with zero live `WorldState` map reads, zero `WorldState` clone, zero command-link re-rasterization, and `O(viewport_chunks)` Stage 2 `render_slice` (`CINV-8`).
     * Non-active-side `fow_view`, `theater_fow_slice`, `render_slice`, `turn_event_log`, and `combat_reports` queries fail with `FowErrorCode::StageViolation` whenever `side != active_side_id`.
     * `is_stage2_permitted_action` allows strictly `TurnAction::Economy { .. }`, `TurnAction::Campaign { .. }`, and `TurnAction::Ground { action: GroundAction::ReassignCommand { .. } }`.
     * Stage 2 `execute_action` / `apply_action` validates via `ValidationView::from_fow_view(stage2_validation_view.as_fow_view())`, refreshes `Stage2ValidationView`'s `victor`, `economy`, `diplomacy`, `friendly_command_nodes`, `friendly_*` entities, and: (1) ALL currently own-active hexes (both continuing and newly entering own-active ownership—syncing `owner` and all §2.4 #4 own-active dynamic hex fields while keeping `visibility` frozen to `frozen_fow` and inserting newly owned previously sparsely-omitted hexes in strictly ascending unique `hex_id` order), AND (2) ALL hexes leaving own-active ownership (syncing `owner`, clearing `supply_level` to `None`, redacting dynamic hex fields to `None` wherever `frozen_fow.visibility == Unseen`, and eliding entries where `owner.is_none() && frozen_fow.visibility == Unseen`), keeping `visibility` and `spotted_*` strictly frozen to `frozen_fow` (`DomainActionValidator` checks own-hex eligibility via `hex_owner` + `diplomacy` rather than `is_hex_visible`). Every committed Stage 2 `execute_action` increments `world_epoch` by `1` and calls `active_fow_view.take()` (without affecting Stage 2 frozen active-side reads), never syncs `FowTracker`, always returns `visibility_expanded: false`, and filters `active_side_id`'s visibility-gated events against `frozen_fow`. If a Stage 2 action sets `victor.is_some()`, `FowSession` drops all Stage 2 frozen state (`Stage2ValidationView`, `frozen_fow`, frozen per-chunk buckets, frozen `chunk_revisions`), calls `active_fow_view.take()` and invalidates cached `SideVisibility`, syncs `FowTracker` once for `active_side_id` at the current `world_epoch`, and automatically transitions `Stage2Strategic -> LiveExecution`.
   * **Centralized Ordered Validation Precedence (`validate_stage2_action`, `validate_live_action`, and `FowSession::{validate_action, execute_action}`):**
     1. `victor.is_some()` -> `ValidationErrorCode::MatchEnded`
     2. `active_power` missing, capitulated, or `active_power_view.side_id != view.viewing_side` -> `ValidationErrorCode::NotActivePower`
     3. *(Stage 2 only)* `!is_stage2_permitted_action(action)` -> `ValidationErrorCode::WrongTurnPhase`
     4. Delegate to `DomainActionValidator::validate(&ValidationView<'_>, ...)` (`CompositeActionValidator` returns `ValidationErrorCode::DomainNotSupported` for unmounted domains).
   * Calling `finish_stage2()` drops all Stage 2 frozen state (`Stage2ValidationView`, `frozen_fow`, frozen per-chunk buckets, frozen `chunk_revisions`), calls `active_fow_view.take()` and invalidates cached `SideVisibility`, syncs `FowTracker` once for `active_side_id` at the current `world_epoch`, transitions `Stage2Strategic -> LiveExecution`, and returns the post-Stage-2 `FowView`.
   * During `TurnStart -> LiveExecution` and `LiveExecution`, every committed `execute_action` / `apply_action` applies forward-only, increments `world_epoch` by `1`, invalidates `active_fow_view` and cached `SideVisibility` via `.take()` without eager `FowView` rebuilds or chunk SHA-256 hashing, and computes `visibility_expanded` by diffing compact `SideVisibility` bitsets, spotted-entity summaries, and `!result.events.is_empty() || !result.combat_reports.is_empty()` (`RSK-080`).
9. **Observer Projection Gating (`RSK-082`, `RSK-134`):**
   * `FowTracker::project_live_observer_view`, `FowTracker::project_live_observer_render_slice`, and `SimulationEngine::{observer_view, observer_render_slice}` return `Err(FowErrorCode::ObserverNotAllowed)` whenever `world.turn_meta().victor.is_none()`.
   * Pre-terminal observer projection is accessible strictly through read-only `ReplayObserverSession` (`from_replay_snapshot` and `load_replay_snapshot`, which enforces §2.4 #6 overflow pre-checks and advances its internal `world_epoch` before swapping `self.world` to preserve monotonic revisions across replay scrubs without exposing `&mut WorldState` or reverse dependencies to `match_protocol`).
10. **Feature-Gated `testkit` (`RSK-070`, `RSK-088`):**
    * `testkit::ReferenceEngine` wraps `FowSession` + `CompositeActionValidator` supporting minimal ground movement (1 MP/hex, adjacent land hexes, no combat/ZOC/supply), `MoveFieldHq`, `ReassignCommand`, Stage 2 strategic actions (`InvestResearch`, `QueueProduction`, `DeclareWar`), minimal no-combat naval/air actions (`AssembleTaskForce`, `DisbandTaskForce`, `MoveTaskForce`, `SetConvoyMission`, `RebaseAirWing`, `SetAirDirective`) delegating to `sim_core` mutators and pure airfield-range/sea-zone predicates, the §2.2 staging helpers, and canonical `(PlayableSide, MajorPowerId)` turn advancement invoking `sim_core::WorldState::refresh_power_turn_readiness` for `next_active_power` and failing closed with `FowErrorCode::MatchEnded` when zero non-capitulated playable powers remain.
    * `testkit::run_simulation_engine_conformance_suite` executes the shared verification contract using `GroundAction::ReassignCommand` unconditionally as the universal Stage 2 check across all engines, gates Economy, Campaign, and NavalAir checks behind `fixture.capabilities` (returning `Err(String)` if any enabled `supports_*` capability flag has `None` for its corresponding fixture action, verifying both Stage 2 `WrongTurnPhase` rejection and live Stage 3 execution for `live_naval_air_action`, and asserting `ValidationErrorCode::DomainNotSupported` whenever a `supports_*` flag is `false`).

### 2.5 System Invariants

| Invariant ID | Traceability | Specification |
| :--- | :--- | :--- |
| **INV-1** | `CINV-1`, `RSK-057`, `RSK-070`, `RSK-073`, `RSK-078`, `RSK-121` | Visibility derivation (including `refit_tier` paid-refit gating and own-active-nation filtering), transient reveal sweeps/clears, dynamic chunk/header SHA-256 digests, and DTO serializations use pure integer arithmetic and deterministic ordering (`BTreeMap`/`BTreeSet`/sorted `Vec`), producing bit-identical outputs across native `x86_64` and `wasm32-unknown-unknown`. |
| **INV-2** | `CINV-2`, `RSK-035`, `RSK-069`, `RSK-075`, `RSK-082`, `RSK-100`, `RSK-122`, `RSK-134` | All projections, error templates, and eagerly filtered per-side logs enforce §2.4 #4's `Visible To` allowlists: zero unspotted enemy IDs, zero `action_seq`/`next_entity_seq`/`match_seed`, zero faction `fired_one_shot_events`/`decision_flags`, zero `Embarked` cargo leaks, zero revision bumps on unspotted non-border enemy actions, isolated per-side event/combat truncation buffers, and Rust-enforced `victor.is_some()` live observer gating vs. `ReplayObserverSession`. |
| **INV-3** | `CINV-4`, `REV-004`, `RSK-041`, `RSK-045`, `RSK-066`, `RSK-068`, `RSK-072`, `RSK-080`, `RSK-119` | `validate_action(&self, ...)` runs zero-clone and read-only via unified `DomainActionValidator::validate(&ValidationView<'_>, ...)` (backed by zero-alloc `(&WorldState, &SideVisibility)` live or `&FowView` in Stage 2) with §2.4 #8 guard precedence; `TurnExecutionStage` progresses monotonically per turn (`TurnStart -> Stage2Strategic -> LiveExecution`) with uniform Stage 2 map/slice freeze until `finish_stage2()` refreshes once; live Stage 3 executes forward-only without chunk hashing or `FowView` rebuilds while tracking `visibility_expanded`; and `FowSession` / `testkit` enforce identical semantics across all engines. |
| **INV-4** | `CINV-8`, `RSK-019`, `RSK-046`, `RSK-047`, `RSK-071`, `RSK-081` | `FowTracker` binds to `ScenarioBundleHash`, allocates neutral sides lazily (including single-hex event probes), bounds Stage 2 and synced live `render_slice` calls to intersecting `16x16` chunks (`O(viewport_chunks)`), hides `RenderSlice` behind private fields + `pub(crate) fn new` + `!Deserialize`, and bounds `TheaterFowSlice` to overflow-safe derived theater AOs. |
| **INV-5** | `RSK-076`, `RSK-079`, `RSK-088`, `RSK-123`, `RSK-124`, `RSK-125`, `RSK-126`, `RSK-136` | `crates/fog_of_war` compiles cleanly on `wasm32` without `schemars`/`ts-rs`/`testkit`/C `*-sys` normal deps or non-test panic Clippy violations, pre-checks revision/epoch overflow prior to mutation, and exports the exact 12-root-DTO transitive closure via `crates/xtask` into `packages/protocol-types` with strict Draft 2020-12 objects, zero `bigint` tokens, zero drift, and clean TS 6.0.3 ESM compilation. |
| **INV-6** | Brownfield Preservation | Additive `feature = "codegen"` derives in `scenario_schema`/`sim_core` (`math.rs`, `types.rs`), additive read-only borrowed chunk views (`DynamicChunkRef`, `StaticChunkRef`) in `sim_core/src/{lib,state,spatial,static_scenario}.rs`, `Cargo.toml` workspace entries, and `crates/xtask` 12-root-DTO extensions preserve 100% of Cut 1–2 behavior, `ScenarioBundleHash`, `WorldStateHash`, and existing schema/xtask guarantees. |

### 2.6 External Versions

`fog_of_war` introduces **zero new external dependencies**; all crate and toolchain versions reuse the workspace pins locked in `Cargo.toml`, `rust-toolchain.toml`, and `package.json`:

| Dependency / Tool | Pinned Version / Spec | Purpose & Feature Flags | Official Source URL |
| :--- | :--- | :--- | :--- |
| **Rust Toolchain** | `1.100.1` (Edition `2024`, `wasm32-unknown-unknown`) | Deterministic native + WASM compilation (`CINV-1`) | https://releases.rs/docs/1.100.1/ |
| **`serde`** | `1.0.229` (`features = ["derive"]`) | Strict allowlist wire DTO serialization/deserialization | https://crates.io/crates/serde |
| **`serde_json`** | `1.0.154` | Wire DTO JSON parsing, canary inspection, and schema serialization | https://crates.io/crates/serde_json |
| **`sha2`** | `0.11.1` | Canonical per-chunk and non-chunk SHA-256 digests for `RSK-100` dirty-chunk tracking | https://crates.io/crates/sha2 |
| **`thiserror`** | `2.0.21` | Typed panic-free `FowError`, `ValidationError`, and `ApplyActionError` definitions | https://crates.io/crates/thiserror |
| **`schemars`** | `1.2.3` (opt-in `codegen` feature only) | JSON Schema Draft 2020-12 export for Cut 3 DTOs via `xtask` | https://crates.io/crates/schemars |
| **`ts-rs`** | `12.0.1` (opt-in `codegen` feature only; `with_import_extension(Some("js"))`) | ESM TypeScript DTO export for Cut 3 DTOs via `xtask` | https://crates.io/crates/ts-rs |
| **`wasm-bindgen` / `wasm-bindgen-cli`** | `0.2.130` (dev-dep + CLI lock) | `wasm32-unknown-unknown` test harness bridge | https://crates.io/crates/wasm-bindgen |
| **`wasm-bindgen-test`** | `0.3.80` (dev-dep) | Node 22 LTS `wasm32` visibility/revision parity tests | https://crates.io/crates/wasm-bindgen-test |
| **Node.js** | `22 LTS` *(Maintenance LTS; EOL `2027-04-30`)* | `wasm-bindgen-test-runner` host and `@open-hex/protocol-types` ESM smoke test. Upgrading to Node.js 24 LTS or 26 LTS is tracked as a coordinated workspace-wide baseline upgrade across `architecture_brief.md` and cut specs prior to April 2027. | https://nodejs.org/en/about/previous-releases |
| **`pnpm`** | `12.25.1` | Offline monorepo JS/TS workspace manager | https://pnpm.io/ |
| **TypeScript** | `6.0.3` | Compiles `packages/protocol-types/generated/ts/*.ts` into ESM `dist/` | https://www.typescriptlang.org/ |

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In-Scope vs. Out-of-Scope Boundaries
* **In Scope:** `crates/fog_of_war` visibility/session engine, allowlist projections, `testkit` harness, additive `scenario_schema`/`sim_core` extensions, and `crates/xtask` + `packages/protocol-types` 12-root-DTO codegen updates (see §2.1–§2.4 for complete API and DTO definitions).
* **Out of Scope (Handled by Later Cuts or Post-v1):**
  * Domain gameplay rules & domain `DomainActionValidator` implementations: weather/ground movement/ambush/combat/supply and `GroundSliceEngine` (Cut 4 `ground_and_supply`), economy/R&D/production/refit/convoys (Cut 8 `economy_and_production`), diplomacy/events/spawns (Cut 9 `campaign_and_events`), naval/air ops & `reconcile_captured_facility` (Cut 10 `naval_and_air_ops`), full turn-phase loop (Cut 11 `turn_engine`).
  * Action-only replay container storage and `ReplayObserverSession` minting inside replay scrubbing (Cut 12 `match_protocol`).
  * `wasm-bindgen` FFI handle separation (`LiveMatchHandle` vs. `ReplaySessionHandle`) and optional incremental `FowDelta` transport (Cut 14 `wasm_bridge`).
  * WebGL2 chunk buffer caching & strategic-zoom LOD (Cut 15 `map_renderer`) and UI mode-gated Staff Inspector (Cut 16 `web_client`).

### 3.2 Deferred Options & Architectural Trade-offs

| Option / Item | Status | Rationale & Architectural Alignment Note |
| :--- | :--- | :--- |
| **Incremental `u16` per-hex FoW reference-count tracking with `sim_core` change-sets (`RSK-019`, `RSK-071`, `RSK-080`)** | **Deferred / Optional for v1 (Adopted clean derivation + lazy tracker)** | Clean per-side derivation eliminates off-by-one reference-count drift across captures, capitulations, spawns, and refits while keeping synced `RenderSlice` queries `O(viewport_chunks)` (`CINV-8`). |
| **`16x16` chunked `FowView` revision accessors & incremental `FowDelta` patches (`RSK-047`, `RSK-081`)** | **Deferred to Cut 14 `wasm_bridge` (Optional for v1)** | `RenderSlice` delivers per-chunk revisions for `map_renderer` and `TheaterFowSlice` bounds LLM theater context dynamically; full `FowView` suffices for match init/resync. |
| **Static turn-0 schema AO polygons for `TheaterFowSlice` (`RSK-081`)** | **Rejected (Adopted dynamic subtree-anchor AO derivation)** | Deriving AO dynamically from live subtree anchors adapts automatically as frontlines move without static polygon maintenance. |
| **>2 playable sides & pre-war `MajorPower` FoW isolation (`RSK-075`)** | **Deferred to v2** | v1 models two playable sides (`Allies`, `Axis`) sharing `SideId`-keyed vision even while `belligerent == false`, plus isolated unaligned neutral `MinorNation` `Side`s. |
| **Paid-refit sensor gating (`entity.refit_tier`) vs. passive `unlocked_tech_tier` sensor expansion (`RSK-072`, Cut 8)** | **Adopted paid-refit gating (`entity.refit_tier`)** | Aligns `fog_of_war` with `sim_core::WorldState::refresh_power_turn_readiness`: advancing `unlocked_tech_tier` expands persistent visibility when new units deploy or field units complete paid `RefitEntity` upgrades in Cut 8 (`economy_and_production`), rather than passively upgrading un-refitted field units. |
| **Deriving `Deserialize` on `RenderSlice`** | **Rejected (Adopted `Serialize`-only + `pub(crate)` constructor)** | Enforces `fog_of_war`'s sole `RenderSlice` construction boundary (`RSK-071`) while exporting strict JSON Schema and TS types. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `Cargo.toml` | `probe` |
| [ ] | `Cargo.lock` | `probe` |
| [ ] | `crates/fog_of_war/Cargo.toml` | `linter, probe` |
| [ ] | `crates/fog_of_war/src/lib.rs` | `unit, linter` |
| [ ] | `crates/scenario_schema/src/types/mod.rs` | `unit, linter` |
| [ ] | `crates/scenario_schema/src/types/factions.rs` | `unit, linter` |
| [ ] | `crates/scenario_schema/src/types/map.rs` | `unit, linter` |
| [ ] | `crates/scenario_schema/src/types/oob.rs` | `unit, linter` |
| [ ] | `crates/sim_core/src/lib.rs` | `unit, linter` |
| [ ] | `crates/sim_core/src/math.rs` | `unit, linter` |
| [ ] | `crates/sim_core/src/spatial.rs` | `unit, linter` |
| [ ] | `crates/sim_core/src/state.rs` | `unit, linter` |
| [ ] | `crates/sim_core/src/static_scenario.rs` | `unit, linter` |
| [ ] | `crates/sim_core/src/types.rs` | `unit, linter` |
| [ ] | `crates/xtask/Cargo.toml` | `linter, probe` |
| [ ] | `crates/xtask/src/lib.rs` | `unit, linter` |
| [ ] | `packages/protocol-types/generated/schemas/*` | `unit, probe` |
| [ ] | `packages/protocol-types/generated/ts/*` | `unit, probe` |

### 4.2 Invariant & Requirement Coverage Table

All verification checks in this cut reference §1.3 and §2.5 and use **Deterministic Assertion** policy.

| Requirement / Invariant | Primary Verification Tier | Grading / Verification Policy |
| :--- | :--- | :--- |
| **INV-1 / G-1** (`CINV-1` Visibility, Transient Lifecycle & WASM Parity) | `unit` | `Deterministic Assertion` |
| **INV-2 / G-2** (`CINV-2` Allowlist Isolation, Revision Privacy & Observer Gate) | `unit` | `Deterministic Assertion` |
| **INV-3 / G-3** (`CINV-4` Read-Only Harness, Stage 2 Freeze & `testkit` Conformance) | `unit` | `Deterministic Assertion` |
| **INV-4 / G-4** (`CINV-8` Lazy Tracker, Viewport `RenderSlice` & Dynamic `TheaterFowSlice`) | `unit` | `Deterministic Assertion` |
| **INV-5 / G-5 (Linter)** (`RSK-123` Zero-Panic Clippy & Formatting) | `linter` | `Deterministic Assertion` |
| **INV-5 / G-5 (WASM / Dep / ESM Probe)** (`RSK-079`, `RSK-088`, `RSK-136`) | `probe` | `Deterministic Assertion` |
| **INV-5 / G-5 (12-DTO Codegen / Drift / Bounded Logs)** (`RSK-076`, `RSK-125`, `RSK-126`) | `unit` | `Deterministic Assertion` |
| **INV-6 / G-5 (Cut 1–2 Brownfield Preservation)** | `unit` | `Deterministic Assertion` |
| **INV-6 / G-5 (Workspace Isolation Probe)** | `probe` | `Deterministic Assertion` |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Hermetic Offline Verification Plan
All verification runs execute offline against pinned `Cargo.lock`, `pnpm-lock.yaml`, and `rust-toolchain.toml` (§2.6):

1. **Native Workspace Build, Unit/Integration Tests & `testkit` Conformance (`CINV-1`, `CINV-2`, `CINV-4`, `CINV-8`, `INV-1`–`INV-6`):**
   * `cargo test --offline --locked` (runs workspace `default-members`: `scenario_schema`, `sim_core`, `fog_of_war`, excluding `crates/xtask`)
   * `cargo test --offline --locked -p fog_of_war --features testkit` (runs `ReferenceEngine` and `run_simulation_engine_conformance_suite` tests)
   * `cargo test --offline --locked -p scenario_schema --features cli` (Cut 1 CLI preservation)
2. **`wasm32` Compilation & Dependency Isolation Probes (`RSK-039`, `RSK-079`, `RSK-088`):**
   * `cargo check --offline --locked --target wasm32-unknown-unknown -p fog_of_war`
   * `cargo tree --offline --locked -p fog_of_war --target wasm32-unknown-unknown -e normal` — assert zero occurrences of `schemars`, `ts-rs`, `clap`, or any C `*-sys` crate.
   * `cargo tree --offline --locked -p sim_core --target wasm32-unknown-unknown -e normal` and `cargo tree --offline --locked -p scenario_schema --target wasm32-unknown-unknown -e normal` (`INV-6`).
3. **`wasm32` Determinism & Panic-Free Parity (`CINV-1`, `RSK-070`, `RSK-078`):**
   * `cargo test --offline --locked --target wasm32-unknown-unknown -p fog_of_war --test wasm_parity` (via Node 22 LTS `wasm-bindgen-test-runner`), asserting native-vs-`wasm32` parity across persistent/transient visibility, `FowView` / `RenderSlice` JSON digests, and `state_revision` stamps.
   * `cargo test --offline --locked --target wasm32-unknown-unknown -p sim_core --test wasm_parity` and `cargo test --offline --locked --target wasm32-unknown-unknown -p scenario_schema --test wasm_parity` (`INV-6`).
4. **Static Linters & Formatting (`RSK-123`):**
   * `cargo fmt --all -- --check`
   * `cargo clippy --offline --locked --all-targets -- -D warnings`
   * `cargo clippy --offline --locked --target wasm32-unknown-unknown -p fog_of_war -- -D warnings`
   * `cargo clippy --offline --locked -p fog_of_war --features codegen --all-targets -- -D warnings`
   * `cargo clippy --offline --locked -p fog_of_war --features testkit --all-targets -- -D warnings`
   * `cargo clippy --offline --locked -p sim_core --features codegen --all-targets -- -D warnings`
   * `cargo clippy --offline --locked -p scenario_schema --features codegen --all-targets -- -D warnings`
   * `cargo clippy --offline --locked -p xtask --all-targets -- -D warnings`
5. **12-DTO Codegen Drift Gate, Zero-`bigint` Check, TypeScript 6.0.3 Build & Node 22 ESM Smoke Test (`RSK-125`, `RSK-126`, `RSK-136`):**
   * `cargo test --offline --locked -p xtask`
   * `cargo run --offline --locked -p xtask -- check`
   * `pnpm install --offline --frozen-lockfile`
   * `pnpm --filter @open-hex/protocol-types exec tsc -p tsconfig.json`
   * Offline Node 22 ESM smoke test verifying `PROTOCOL_ABI_VERSION` format (`^[0-9a-f]{64}$`) and Draft 2020-12 `$schema` across all 12 root schemas (`AssetManifest`, `TurnAction`, `DomainEvent`, `MemoryEnvelope`, `RoleTopology`, `FowView`, `TheaterFowSlice`, `RenderSlice`, `ObserverView`, `TurnEventLog`, `CombatReport`, `CombatReportLog`):
     * `node --input-type=module -e "import fs from 'node:fs'; import assert from 'node:assert/strict'; import { PROTOCOL_ABI_VERSION } from './packages/protocol-types/dist/index.js'; assert.match(PROTOCOL_ABI_VERSION, /^[0-9a-f]{64}$/); for (const name of ['AssetManifest','TurnAction','DomainEvent','MemoryEnvelope','RoleTopology','FowView','TheaterFowSlice','RenderSlice','ObserverView','TurnEventLog','CombatReport','CombatReportLog']) { const s = JSON.parse(fs.readFileSync(\`./packages/protocol-types/generated/schemas/\${name}.schema.json\`, 'utf8')); assert.equal(s.\$schema, 'https://json-schema.org/draft/2020-12/schema'); }"`

#### 4.3.2 Behavioral Evaluation Harness Architecture
`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
