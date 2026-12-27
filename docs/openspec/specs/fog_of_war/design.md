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
`fog_of_war` (`crates/fog_of_war`) is the pure-Rust visibility, information-hiding, read-only action-validation harness, and `SimulationEngine` contract layer for `open-hex` (split cleanly from `sim_core` per `RSK-071`). It sits immediately above `crates/sim_core` and beneath all gameplay domain cuts (`ground_and_supply`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops`), orchestration cuts (`turn_engine`, `match_protocol`, `wasm_bridge`), and AI/LLM consumers (`tactical_executor`, `agent_prompts_and_memory`, `llm_orchestrator`, `standard_ai`, `map_renderer`, `web_client`).

In the finished product, `fog_of_war` delivers five core capabilities:
* **Authoritative Per-Side Visibility Derivation & Transient Reveals:** Derives persistent per-`SideId` visibility cleanly from `sim_core::WorldState` (shared across all non-capitulated `MajorPower`s and aligned minors on `Allies` or `Axis`, including pre-war `belligerent == false` powers, while keeping unaligned neutral `MinorNation` `Side`s isolated per `RSK-075`), and maintains the separate turn-cleared transient recon/contact reveal set stored on `WorldState` via `apply_recon_sweep` and end-of-`Side`-half clearing (`RSK-057`, `RSK-073`, `RSK-121`).
* **Strict Allowlist Projections & Observer Gating:** Constructs allowlisted `FowView`, map-frozen `Stage2ValidationView`, dynamically bounded `TheaterFowSlice`, crate-private viewport-culled `RenderSlice`, and `Side`-filtered `TurnEventLog`/`CombatReport` projections driven strictly by `architecture_brief.md` Section 3's `Visible To` column—excluding `WorldState::action_seq` (`RSK-122`) and enforcing terminal live-match vs. read-only replay observer preconditions directly in Rust (`RSK-082`, `RSK-134`).
* **Per-Side Dirty-Chunk Versioning:** Tracks per-side `state_revision` and per-chunk `chunk_revision` stamps that increment if and only if a `RenderSlice`-visible chunk datum changes for the viewing side (`RSK-046`, `RSK-100`), enabling viewport-bounded WebGL2 chunk caching (`CINV-8`) without leaking unspotted enemy actions (`CINV-2`).
* **Zero-Clone Read-Only `validate_action` Harness & `SimulationEngine` Trait:** Defines the `DomainActionValidator` and `SimulationEngine` contracts enforcing compile-time `FowView`/`Stage2ValidationView`-only read-only validation (`RSK-045`, `RSK-066`, `RSK-119`), forwarding `sim_core`'s coordinate-free `RoleTopology` (`RSK-033`, `RSK-041`), freezing map visibility across forward-only Stage 2 strategic actions with a single `FowView` refresh before Stage 3 (`REV-004`, `RSK-072`), and reporting effective visibility/exposure expansion during live Stage 3 execution (`RSK-080`).
* **Reusable `testkit` & Cross-Language Protocol Codegen:** Ships a feature-gated `testkit` (`ReferenceEngine` + reusable `SimulationEngine` conformance test suite; `RSK-070`, `RSK-088`) and extends `crates/xtask` (`codegen` feature only; `RSK-079`) to export `FowView`, `TheaterFowSlice`, `RenderSlice`, `TurnEventLog`, and `CombatReport` into `packages/protocol-types` (`RSK-125`).

### 1.2 Problem Statement
Without a single authoritative Fog-of-War and session-boundary crate separating `sim_core::WorldState` from domain validators, AI/LLM controllers, and rendering clients, four systemic failures emerge:

1. **Silent Fog-of-War & Side-Channel Leaks (`CINV-2`, `INV-2`):** Allowing validators, AI planners, or UI clients to read `WorldState` directly, exposing `WorldState::action_seq` or enemy plans/tech/supply/cargo on spotted counters, bumping `state_revision` on unspotted enemy moves, or gating full-map observer mode solely in client UI state leaks hidden opponent information.
2. **Stage 2 Visibility Leakage & Rollback Contradictions (`CINV-4`, `INV-3`):** Refreshing `FowView` mid-Stage 2 leaks enemy positions during strategic deployments/war-entry, while validating sequential Stage 2 spends against stale turn-start economy fails valid dependent orders.
3. **Stale Visibility & Viewport Scaling Bottlenecks (`CINV-1`, `CINV-8`, `INV-1`, `INV-4`):** Mixing transient recon sweeps into persistent visibility causes phantom vision or blindness on capture/capitulation/decay; iterating the entire map on every `RenderSlice` call or projecting unbounded theater slices violates viewport scaling and bloats LLM prompts.
4. **Duplicated Session Logic, WASM Contamination & Wire Drift (`INV-5`, `INV-6`):** Re-implementing FoW filters in `turn_engine` (`RSK-068`), leaking `testkit` or `codegen` crates into `wasm32` builds, panicking across WASM `panic = "abort"` boundaries (`RSK-123`), or emitting `bigint` TypeScript types breaks browser/Node parity and protocol contracts.

### 1.3 Measurable Goals

| Goal ID | Objective | Measurable Acceptance Criterion |
| :--- | :--- | :--- |
| **G-1** | **Deterministic Visibility & Clean Transient Lifecycle (`CINV-1`)** | 100% of persistent visibility derivations, `apply_recon_sweep` / `clear_side_transient_reveals` transitions, capitulation/spawn refreshes, and revision stamps produce bit-identical outputs across native `x86_64` and `wasm32-unknown-unknown` (§2.5 `INV-1`). |
| **G-2** | **Airtight Allowlist Isolation & Observer Gating (`CINV-2`)** | 0 occurrences of unspotted sentinel enemy IDs, `action_seq`, enemy stockpiles/tech/supply/plans/cargo, or unauthorized observer data across serialized `FowView`, `TheaterFowSlice`, `RenderSlice`, `TurnEventLog`, `CombatReport`, `ValidationError`, and `state_revision` stamps (§2.5 `INV-2`). |
| **G-3** | **Read-Only Validation & Forward-Only Stage 2/3 Flow (`CINV-4`)** | 100% of `validate_action` calls run on `&self` with zero `WorldState` clone/mutation; Stage 2 emits 0 map visibility updates or enemy reveals while reflecting sequential own-side updates via `Stage2ValidationView`; `finish_stage2` refreshes `FowView` once; Stage 3 detects effective visibility/entity/event expansion cleanly with zero rollback; and `testkit` conformance suite passes 100% (§2.5 `INV-3`). |
| **G-4** | **Viewport-Bounded `RenderSlice` & AO-Bounded `TheaterFowSlice` (`CINV-8`)** | Fixed-viewport `RenderSlice` queries inspect strictly intersecting `16x16` chunks across scaling map sizes (`32x32`..`256x256`+), `RenderSlice` has no external Rust constructor or `Deserialize` bypass, and `TheaterFowSlice` excludes distant unrelated theaters (§2.5 `INV-4`). |
| **G-5** | **Clean WASM Build, Synced 10-DTO Protocol & Zero Regression** | 0 `schemars`/`ts-rs`/`testkit`/C `*-sys` crates in `wasm32` normal deps, 0 non-test panic Clippy violations, 0 `xtask -- check` drift across the 10-root-DTO closure, 0 `bigint` TS tokens, clean TS 6.0.3 ESM compilation, and 100% Cut 1–2 test preservation (§2.5 `INV-5`, `INV-6`). |

---

## 2. Architecture, Interface Schemas & System Invariants

### 2.1 High-Level Architecture & Module Topology

```mermaid
flowchart TD
    World["sim_core::WorldState<br/>(Authoritative Ground Truth + transient_reveals)"] --> Derive["Persistent &amp; Effective Visibility Engine<br/>(SideId-keyed Derivation + apply_recon_sweep /<br/>clear_side_transient_reveals)"]
    Derive --> Tracker["FowTracker (Lazy Per-Side Cache,<br/>world_epoch Sync, Per-Chunk Canonical Digest &amp;<br/>state_revision / chunk_revision Stamps)"]
    World --> Tracker

    Tracker --> Views["Allowlist Projections (Section 3 Visible To)<br/>FowView | Stage2ValidationView | TheaterFowSlice |<br/>Crate-Private RenderSlice | Filtered TurnEventLog &amp; CombatReport"]
    World --> Obs["Observer Projection Gate<br/>Live: victor.is_some() ONLY<br/>Replay: Read-Only ReplayObserverSession"]

    Views --> Harness["Zero-Clone Read-Only validate_action Harness<br/>(DomainActionValidator + CompositeActionValidator)"]
    Tracker --> Session["FowSession (Reusable Turn-Stage, Visibility-Delta,<br/>Event/Combat Buffer &amp; Revision Coordinator)"]
    Session --> Engine["SimulationEngine Trait<br/>(forwards RoleTopology, Stage 2 Freeze, Live Stage 3,<br/>Observer Gate, state_hash)"]
    Engine --> Testkit["Optional Feature: testkit<br/>(ReferenceEngine + Conformance Suite)"]

    Views --> Xtask["crates/xtask (opt-in codegen) -&gt;<br/>packages/protocol-types (10 Root Wire DTOs)"]
```

**Workspace, Feature Isolation & Brownfield Preservation (`RSK-039`, `RSK-079`, `RSK-124`):**
* Root `Cargo.toml` adds `"crates/fog_of_war"` to both `members` and `default-members`, keeping `crates/xtask` excluded from `default-members`.
* `crates/fog_of_war/Cargo.toml` defines `default = []` (pure Rust, `wasm32`-clean: depends strictly on `sim_core`, `serde`, `serde_json`, `sha2`, `thiserror`; zero C `*-sys` crates, zero `schemars`/`ts-rs`), opt-in `codegen = ["sim_core/codegen", "dep:schemars", "dep:ts-rs"]` enabled solely by `crates/xtask`, and opt-in `testkit = []` enabled solely in `[dev-dependencies]` of downstream test suites (`RSK-088`).
* `crates/fog_of_war/src/lib.rs` enforces `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]` (`RSK-123`).
* **Additive Brownfield Extensions (`INV-6`):**
  * `crates/scenario_schema` (`feature = "codegen"` only; zero default/`wasm32`/`cli` or `ScenarioBundleHash` changes): add opt-in `schemars::JsonSchema` + `ts_rs::TS` impls to the Cut 3 DTO-referenced types deferred by Cut 2:
    * `types/mod.rs`: `MaterialId` (`ts(as = "String")`, JSON Schema regex `^[a-z][a-z0-9_]{0,31}$`), `WeatherZoneId`, `SeaZoneId`, `AttachmentId` (`ts(as = "String")`, JSON Schema regex `^[a-z][a-z0-9_-]{0,63}$`), and `HexId` (transparent `u32` -> TS `number`, JSON Schema `integer` `0..=4294967295`).
    * `types/factions.rs`: `InitialAlignment`.
    * `types/map.rs`: `TerrainType`, `WeatherState`.
    * `types/oob.rs`: `CommandNodeKind` (strict `"additionalProperties": false` across all three internally tagged variants: `national_high_command`, `theater_branch_command`, `field_hq`).
  * `crates/sim_core` (`feature = "codegen"` only; zero default/`wasm32`/hash/mutator changes): add opt-in `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]` to the five Cut 3 DTO-referenced types: `VeterancyTier`, `HexRect`, `ActiveConvoyMissionKind`, `ConvoyMissionAssignment`, and `ActiveAirDirectiveKind`.
  * `crates/xtask`: add `fog_of_war = { path = "../fog_of_war", features = ["codegen"] }` and expand `generate_in_memory()` from the Cut 2 5-DTO closure to the Cut 3 **10-root-DTO closure**: `AssetManifest`, `DomainEvent`, `MemoryEnvelope`, `RoleTopology`, `TurnAction`, `FowView`, `TheaterFowSlice`, `RenderSlice`, `TurnEventLog`, and `CombatReport` (`RSK-125`, `RSK-126`, `RSK-136`).

### 2.2 Public Library API, Constants & Error Taxonomies

#### Owned Constants
* `pub const FACILITY_SENSOR_RANGE: u8 = 1;` — persistent sensor radius of owned land hexes containing a city, victory points, port, airfield, or supply depot.
* `pub const FIELD_HQ_SENSOR_RANGE: u8 = 1;` — persistent sensor radius of an on-map `FieldHq`.
* `pub const FIXED_ATTACHMENT_SENSOR_RANGE: u8 = 1;` — persistent sensor radius of an active `FixedAttachmentState`.
* `pub const DEFAULT_THEATER_AO_MARGIN_HEXES: u8 = 4;` — default margin added to subtree anchor sensor ranges when deriving `TheaterFowSlice` dynamic Area of Operations (`RSK-081`).
* `pub const MAX_THEATER_AO_RADIUS: u8 = 16;` — hard ceiling on per-anchor radius during `TheaterFowSlice` AO derivation.
* `pub const MAX_TURN_EVENT_LOG_ENTRIES: usize = 4_096;` — per-turn cap on buffered `TurnEventLog` entries (`RSK-076`).
* `pub const MAX_COMBAT_REPORTS_PER_TURN: usize = 1_024;` — per-turn cap on buffered `CombatReport` entries (`RSK-076`).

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
    OwnershipMismatch,
    OutOfBounds,
    ObserverNotAllowed,
    StageViolation,
    MatchEnded,
    IntegerOverflow,
    SimCoreError,
    SerializationError,
    ValidationRejected,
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
    pub code: ValidationErrorCode,
    pub message: String, // populated strictly from static &'static str templates via ValidationError::new(code, &'static str); zero WorldState/untrusted reflection
}
```
*(Constructing `ValidationError` uses `ValidationError::new(code: ValidationErrorCode, message: &'static str) -> Self` so production callers never interpolate dynamic ground-truth IDs or unvalidated input into error strings.)*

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
    pub fn is_persistent(&self, hex: HexId) -> bool;
    pub fn is_transient(&self, hex: HexId) -> bool;
    pub fn is_visible(&self, hex: HexId) -> bool;
    pub fn visibility_of(&self, hex: HexId) -> HexVisibility;
    pub fn visible_hex_count(&self) -> u32;
    pub fn iter_visible_hexes(&self) -> impl Iterator<Item = HexId> + '_;
}

pub fn derive_side_visibility(world: &WorldState, side: &SideId) -> Result<SideVisibility, FowError>;
pub fn apply_recon_sweep(world: &mut WorldState, side: &SideId, hexes: &[HexId]) -> Result<(), FowError>;
pub fn apply_recon_sweep_radius(world: &mut WorldState, side: &SideId, center: HexId, radius: u8) -> Result<u32, FowError>;
pub fn clear_side_transient_reveals(world: &mut WorldState, side: &SideId) -> Result<(), FowError>;
pub fn is_last_active_power_on_side(world: &WorldState, power: &MajorPowerId) -> Result<bool, FowError>;
```

#### Lazy Per-Side Tracker (`FowTracker`)
```rust
pub struct FowTracker { /* lazy BTreeMap<SideId, SideTrackerState> + lazy Option<ObserverTrackerState> + world_epoch: u64 */ }
impl FowTracker {
    pub fn new() -> Self;
    pub fn mark_world_changed(&mut self);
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
    pub fn project_live_observer_view(&self, world: &WorldState) -> Result<ObserverView, FowError>;
    pub fn project_live_observer_render_slice(
        &mut self,
        world: &WorldState,
        viewport: HexRect,
    ) -> Result<RenderSlice, FowError>;
}
```

#### Read-Only Replay Observer Handle (`ReplayObserverSession`, `RSK-134`)
```rust
pub struct ReplayObserverSession { /* owned immutable WorldState snapshot + lazy FowTracker; zero mutation APIs */ }
impl ReplayObserverSession {
    /// Minted strictly by read-only replay drivers (e.g., Cut 12 `match_protocol`); never exposes `&mut WorldState`.
    pub fn from_replay_snapshot(world: WorldState) -> Self;
    pub fn turn(&self) -> u32;
    pub fn active_side(&self) -> PlayableSide;
    pub fn active_power(&self) -> &MajorPowerId;
    pub fn victor(&self) -> Option<PlayableSide>;
    pub fn state_hash(&self) -> WorldStateHash;
    pub fn role_topology(&self) -> &RoleTopology;
    pub fn observer_view(&self) -> Result<ObserverView, FowError>;
    pub fn observer_render_slice(&mut self, viewport: HexRect) -> Result<RenderSlice, FowError>;
    pub fn fow_view(&mut self, side: &SideId) -> Result<FowView, FowError>;
    pub fn render_slice(&mut self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError>;
}
```

#### Zero-Clone Read-Only `validate_action` Harness & `SimulationEngine` Trait
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum TurnExecutionStage {
    Stage2Strategic,
    LiveExecution,
}

pub fn is_stage2_permitted_action(action: &TurnAction) -> bool;

pub trait DomainActionValidator {
    fn validate_stage2(
        &self,
        view: &Stage2ValidationView,
        scenario: &StaticScenario,
        action: &TurnAction,
    ) -> Result<(), ValidationError>;

    fn validate_live(
        &self,
        view: &FowView,
        scenario: &StaticScenario,
        action: &TurnAction,
    ) -> Result<(), ValidationError>;
}

pub struct CompositeActionValidator<'a> { /* optional per-domain validators: ground, economy, campaign, naval_air */ }
impl<'a> CompositeActionValidator<'a> {
    pub fn new() -> Self;
    pub fn with_ground(self, validator: &'a dyn DomainActionValidator) -> Self;
    pub fn with_economy(self, validator: &'a dyn DomainActionValidator) -> Self;
    pub fn with_campaign(self, validator: &'a dyn DomainActionValidator) -> Self;
    pub fn with_naval_air(self, validator: &'a dyn DomainActionValidator) -> Self;
}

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
pub struct ApplyActionResult {
    pub events: Vec<FilteredDomainEvent>,
    pub combat_reports: Vec<CombatReport>,
    pub visibility_expanded: bool,
    pub state_revision: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndTurnResult {
    pub completed_turn: u32,
    pub completed_power: MajorPowerId,
    pub completed_side_id: SideId,
    pub transient_reveals_cleared: bool,
    pub turn_event_log: TurnEventLog,
    pub combat_reports: Vec<CombatReport>,
    pub next_turn: u32,
    pub next_active_side: PlayableSide,
    pub next_active_power: MajorPowerId,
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

    fn active_fow_view(&self) -> &FowView;
    fn fow_view(&mut self, side: &SideId) -> Result<FowView, FowError>;
    fn theater_fow_slice(
        &mut self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError>;
    fn render_slice(&mut self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError>;
    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError>;
    fn observer_view(&self) -> Result<ObserverView, FowError>;
    fn observer_render_slice(&mut self, viewport: HexRect) -> Result<RenderSlice, FowError>;
    fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError>;
    fn combat_reports(&self, side: &SideId) -> Result<Vec<CombatReport>, FowError>;

    fn begin_stage2(&mut self) -> Result<(), FowError>;
    fn finish_stage2(&mut self) -> Result<FowView, FowError>;
    fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError>;
    fn apply_action(&mut self, action: &TurnAction) -> Result<ApplyActionResult, FowError>;
    fn end_turn(&mut self) -> Result<EndTurnResult, FowError>;
}
```
`fog_of_war` also exports **`FowSession`**, a reusable coordinator struct encapsulating `FowTracker`, `TurnExecutionStage`, active-side `FowView`, optional `Stage2ValidationView`, before/after visibility-delta tracking, and bounded per-turn raw event & combat-report buffers, so `testkit::ReferenceEngine`, Cut 4 `GroundSliceEngine`, and Cut 11 `turn_engine` share one single FoW/session implementation with zero duplicated filtering logic (`RSK-068`).

### 2.3 Allowlist Wire DTOs & Projection Schemas

All wire DTOs enforce strict `#[serde(deny_unknown_fields)]` (with `#[cfg_attr(feature = "codegen", schemars(deny_unknown_fields))]` on `Serialize`-only `RenderSlice`), unit-only `#[serde(rename_all = "snake_case")]` enums, canonical sorted ordering (`BTreeMap`/`BTreeSet` or row-major sorted `Vec`), and **zero `i64`/`u64`/`usize`/`isize` wire fields** (every 64-bit economy integer wraps `sim_core::SafeI64` -> TypeScript `number`, zero `bigint`).

#### 1. Shared Entity & Overlay Sub-DTOs (Type-Enforced Own vs. Spotted Redaction)
* **`GroundUnitLocationView`** (`#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]`): `LandHex { coord: HexCoord } | Embarked { task_force_id: TaskForceId }`.
* **`ActiveAirDirectiveView`**: `{ directive: ActiveAirDirectiveKind, target_hex: HexCoord, radius_hexes: u8 }`.
* **`DetailedShipView`**: `{ ship_id: ShipId, unit_type_id: UnitTypeId, owner_nation: NationId, hp_bps: u16, veterancy_xp: u32, veterancy_tier: VeterancyTier, refit_tier: u8 }`.
* **`DetailedGroundUnitView`**: `{ unit_id: UnitId, unit_type_id: UnitTypeId, owner_nation: NationId, command_node_id: CommandNodeId, location: GroundUnitLocationView, strength_bps: u16, veterancy_xp: u32, veterancy_tier: VeterancyTier, entrenchment: u8, movement_points_remaining: u8, has_acted: bool, refit_tier: u8 }`.
* **`DetailedPortShipView`**: `{ ship_id: ShipId, unit_type_id: UnitTypeId, owner_nation: NationId, command_node_id: CommandNodeId, port_hex: HexCoord, hp_bps: u16, veterancy_xp: u32, veterancy_tier: VeterancyTier, refit_tier: u8 }`.
* **`DetailedTaskForceView`**: `{ task_force_id: TaskForceId, owner_nation: NationId, command_node_id: CommandNodeId, sea_hex: HexCoord, ships: Vec<DetailedShipView>, embarked_ground_units: BTreeSet<UnitId>, convoy_mission: Option<ConvoyMissionAssignment>, movement_points_remaining: u8, has_acted: bool }` (`ships` sorted by `ship_id`).
* **`DetailedAirWingView`**: `{ air_wing_id: AirWingId, unit_type_id: UnitTypeId, owner_nation: NationId, command_node_id: CommandNodeId, airfield_hex: HexCoord, strength_bps: u16, veterancy_xp: u32, veterancy_tier: VeterancyTier, refit_tier: u8, directive: Option<ActiveAirDirectiveView>, has_acted: bool }`.
* **`FieldHqView`**: `{ command_node_id: CommandNodeId, major_power_id: MajorPowerId, parent: CommandNodeId, hex: HexCoord }`.
* **`FixedAttachmentView`**: `{ id: AttachmentId, owner_power: MajorPowerId, hex: HexCoord, fort_bonus: u8, aa_rating: u16, coastal_battery: u16 }`.
* **`SpottedShipSummaryView`** *(strips `refit_tier`, `veterancy_xp`, `veterancy_tier`)*: `{ ship_id: ShipId, unit_type_id: UnitTypeId, owner_nation: NationId, hp_bps: u16 }`.
* **`SpottedGroundUnitView`** *(strips `command_node_id`, `movement_points_remaining`, `has_acted`, `refit_tier`, `veterancy`)*: `{ unit_id: UnitId, unit_type_id: UnitTypeId, owner_nation: NationId, hex: HexCoord, strength_bps: u16, entrenchment: u8 }`.
* **`SpottedPortShipView`** *(strips `command_node_id`, `refit_tier`, `veterancy`)*: `{ ship_id: ShipId, unit_type_id: UnitTypeId, owner_nation: NationId, port_hex: HexCoord, hp_bps: u16 }`.
* **`SpottedTaskForceView`** *(strips `command_node_id`, `embarked_ground_units`, `convoy_mission`, `movement_points_remaining`, `has_acted`, `refit_tier`)*: `{ task_force_id: TaskForceId, owner_nation: NationId, sea_hex: HexCoord, ship_count: u16, ships: Vec<SpottedShipSummaryView> }`.
* **`SpottedAirWingView`** *(strips `command_node_id`, `directive`, `has_acted`, `refit_tier`, `veterancy`)*: `{ air_wing_id: AirWingId, unit_type_id: UnitTypeId, owner_nation: NationId, airfield_hex: HexCoord, strength_bps: u16 }`.
* **`SpottedFieldHqView`** *(strips `parent` command-tree link)*: `{ command_node_id: CommandNodeId, major_power_id: MajorPowerId, hex: HexCoord }`.
* **`CommandNodeView`**: `{ major_power_id: MajorPowerId, parent: Option<CommandNodeId>, kind: CommandNodeKind }`.
* **`CombatSupportView`**: `{ target_hex: HexCoord, attacker_side: PlayableSide, cas_attack_bonus_bps: i32, cas_defense_penalty_bps: i32, shore_bombardment_attack_bonus_bps: i32, shore_bombardment_defense_penalty_bps: i32, supporting_air_wings: BTreeSet<AirWingId>, supporting_task_forces: BTreeSet<TaskForceId> }`.

#### 2. `FowView` (Root Wire DTO; Implements `sim_core::DiplomaticStatusView`)
* **Header:** `viewing_side: SideId`, `turn: u32`, `active_side: PlayableSide`, `active_power: MajorPowerId`, `victor: Option<PlayableSide>`, `state_revision: u32`, `map_width: u16`, `map_height: u16`. *(Explicitly omits `action_seq`, `next_entity_seq`, and `match_seed`.)*
* **Public Weather (`RSK-069`):** `weather_zones: BTreeMap<WeatherZoneId, WeatherState>`.
* **Diplomacy (`FowDiplomacyView`):**
  * `major_powers: BTreeMap<MajorPowerId, MajorPowerPublicView>` (`side_id`, `belligerent`, `capitulated`, `capital_hex: HexCoord`, `morale_bps: Option<u16>` [own side only], `mobilization_bps: Option<u16>` [own side only]).
  * `minor_nations: BTreeMap<MinorNationId, MinorNationPublicView>` (`side_id`, `controlling_major_power`, `default_command_node_id` [own side only], `belligerent`, `capitulated`, `spawned`, `alignment: Option<InitialAlignment>`, `capital_hex: HexCoord`, `morale_bps: Option<u16>` [own side only], `mobilization_bps: Option<u16>` [own side only]).
  * `fired_one_shot_events: BTreeSet<EventId>`.
  * `pending_decisions: BTreeMap<EventId, MajorPowerId>` (filtered strictly to powers on `viewing_side`).
* **Own-Side Economy (`FowEconomyView`, strictly powers/routes on `viewing_side`):**
  * `stockpiles: BTreeMap<MajorPowerId, PowerEconomyView>` (`materials: BTreeMap<MaterialId, SafeI64>`, `fuel: SafeI64`, `manpower: SafeI64`, `available_ic: SafeI64`, `last_ic_headroom_bps: u16`).
  * `unlocked_tech_tier: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, u8>>`.
  * `tech_progress_ic: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, SafeI64>>`.
  * `production_queue: BTreeMap<MajorPowerId, Vec<ProductionQueueItemView>>` (`unit_type_id`, `target_hex: HexCoord`, `command_node_id`, `owner_nation`, `remaining_ic: SafeI64`, `total_ic: SafeI64`).
  * `convoy_interdiction_bps: BTreeMap<ConvoyRouteId, u16>` (filtered strictly to routes whose `sender` belongs to `viewing_side`).
* **Own-Side Active Combat Support:** `combat_support: Option<CombatSupportView>` (`Some` strictly when active `attacker_side` matches `viewing_side`'s `PlayableSide`).
* **Sparse Hexes (`hexes: Vec<FowHexView>`, sorted ascending by `hex_id`):** Includes every hex that is either `visibility != HexVisibility::Unseen` OR has `owner.is_some()`. Absent hexes denote `{ visibility: Unseen, owner: None, all dynamic fields: None }`.
  * `FowHexView`: `{ hex_id: HexId, coord: HexCoord, visibility: HexVisibility, owner: Option<NationId>, supply_level: Option<u16> [own hex only], infra_damage: Option<u16> [own or visible], air_interdiction: Option<u16> [own or visible], fort_level: Option<u8> [own or visible], civilian_factories: Option<u16> [own or visible], military_factories: Option<u16> [own or visible], mine_developed: Option<bool> [own or visible] }`.
* **Friendly Entities (all entities owned by nations on `viewing_side`):** `friendly_command_nodes: BTreeMap<CommandNodeId, CommandNodeView>`, `friendly_ground_units: BTreeMap<UnitId, DetailedGroundUnitView>`, `friendly_port_ships: BTreeMap<ShipId, DetailedPortShipView>`, `friendly_task_forces: BTreeMap<TaskForceId, DetailedTaskForceView>`, `friendly_air_wings: BTreeMap<AirWingId, DetailedAirWingView>`, `friendly_fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>`.
* **Spotted Non-Friendly Entities (strictly entities on `visibility != Unseen` hexes):** `spotted_ground_units: BTreeMap<UnitId, SpottedGroundUnitView>`, `spotted_port_ships: BTreeMap<ShipId, SpottedPortShipView>`, `spotted_task_forces: BTreeMap<TaskForceId, SpottedTaskForceView>`, `spotted_air_wings: BTreeMap<AirWingId, SpottedAirWingView>`, `spotted_field_hqs: BTreeMap<CommandNodeId, SpottedFieldHqView>`, `spotted_fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>`.
* **Read-Only Lookup Helpers on `FowView`:** `hex_view(hex_id) -> Option<&FowHexView>`, `hex_visibility(hex_id) -> HexVisibility`, `is_hex_visible(hex_id) -> bool`, `hex_owner(hex_id) -> Option<&NationId>`, `is_hex_in_spotted_enemy_zoc(scenario, hex_id, moving_power) -> Result<bool, FowError>`, plus `FowView::from_json_str(raw: &str) -> Result<Self, FowError>` (non-reflecting).

#### 3. `Stage2ValidationView` (Rust Map-Frozen Own-Side Overlay; Implements `sim_core::DiplomaticStatusView`)
Constructed at `begin_stage2()` by capturing the turn-start `FowView` and refreshed after each committed Stage 2 action strictly on own-side slices (zero map visibility changes, zero enemy reveals):
* `frozen_fow(&self) -> &FowView` — immutable turn-start map visibility, hexes, and enemy sightings.
* `live_economy(&self) -> &FowEconomyView` — current own-side stockpiles, `available_ic`, `unlocked_tech_tier`, `tech_progress_ic`, `production_queue`, own convoy interdiction.
* `live_diplomacy(&self) -> &FowDiplomacyView` — current public + own-side diplomatic/`belligerent`/spawn/alignment/`pending_decisions` state (backing `DiplomaticStatusView`).
* `live_own_command_nodes(&self) -> &BTreeMap<CommandNodeId, CommandNodeView>` — current own-side command hierarchy.
* `live_own_hex_slots(&self) -> &BTreeMap<HexId, OwnHexStage2State>` — strictly currently owned viewing-side land hexes (`coord`, `owner`, `supply_level`, `infra_damage`, `fort_level`, `civilian_factories`, `military_factories`, `mine_developed`, `has_friendly_ground_unit: bool`, `friendly_port_ship_count: u16`, `friendly_air_wing_count: u16`).
* `live_own_ground_units(&self) -> &BTreeMap<UnitId, DetailedGroundUnitView>`, `live_own_port_ships(&self) -> &BTreeMap<ShipId, DetailedPortShipView>`, `live_own_task_forces(&self) -> &BTreeMap<TaskForceId, DetailedTaskForceView>`, `live_own_air_wings(&self) -> &BTreeMap<AirWingId, DetailedAirWingView>`, `live_own_fixed_attachments(&self) -> &BTreeMap<AttachmentId, FixedAttachmentView>`.

#### 4. `TheaterFowSlice` (Root Wire DTO; Dynamically Bounded per `RSK-047`, `RSK-081`)
* **Header:** `viewing_side: SideId`, `major_power_id: MajorPowerId`, `theater_node_id: CommandNodeId`, `turn: u32`, `active_side: PlayableSide`, `active_power: MajorPowerId`, `victor: Option<PlayableSide>`, `state_revision: u32`, `ao_bounds: Option<HexRect>`.
* **Subtree & AO Content:**
  * `weather_zones: BTreeMap<WeatherZoneId, WeatherState>` (filtered strictly to weather zones intersecting `hexes`).
  * `diplomacy: FowDiplomacyView` (needed for belligerency/friendly-access validation).
  * `subtree_command_nodes: BTreeMap<CommandNodeId, CommandNodeView>` (`theater_node_id` plus direct child `FieldHq`s).
  * `subtree_ground_units`, `subtree_port_ships`, `subtree_task_forces`, `subtree_air_wings` (strictly entities attached to `subtree_command_nodes`).
  * `allied_in_ao_ground_units: BTreeMap<UnitId, DetailedGroundUnitView>` (non-subtree friendly ground units currently located inside the derived AO, preventing friendly hex-stacking collisions).
  * `hexes: Vec<FowHexView>` (strictly hexes inside the dynamic AO, sorted ascending by `hex_id`).
  * `spotted_ground_units`, `spotted_port_ships`, `spotted_task_forces`, `spotted_air_wings`, `spotted_field_hqs`, `spotted_fixed_attachments` (strictly spotted non-friendly entities inside the dynamic AO).
* **Non-Reflecting Wire Parser:** `TheaterFowSlice::from_json_str(raw: &str) -> Result<Self, FowError>`.

#### 5. `RenderSlice` (Root Wire DTO; Crate-Private Constructor, `Serialize`-Only, Viewport-Bounded)
`RenderSlice` stores private fields, provides `pub(crate) fn new(...)` (zero public constructor, zero `Deserialize` impl so external crates cannot forge instances), exposes read-only `pub fn` accessors for every field, and derives `Serialize` plus `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS), schemars(deny_unknown_fields))]`:
* **Header:** `viewing_side: Option<SideId>` (`Some` in faction mode; `None` in observer mode), `is_observer: bool`, `turn: u32`, `active_side: PlayableSide`, `active_power: MajorPowerId`, `victor: Option<PlayableSide>`, `state_revision: u32`, `viewport: HexRect`.
* **Chunks (`chunks: Vec<RenderSliceChunk>`, row-major matching `world.query_viewport_chunks(viewport)`):**
  * `chunk_id: u32`, `chunk_x: u16`, `chunk_y: u16`, `chunk_revision: u32`.
  * `hexes: Vec<RenderHexTile>` (in-bounds hexes strictly inside this `16x16` chunk, row-major): `{ hex_id: HexId, coord: HexCoord, terrain: TerrainType, weather_zone_id: WeatherZoneId, sea_zone_id: Option<SeaZoneId>, city_name: Option<String>, victory_points: u16, port_level: u8, airfield_level: u8, depot_level: u8, rail: bool, road: bool, river_mask: u8, strait_mask: u8, has_deposit: bool, visibility: HexVisibility, owner: Option<NationId>, supply_level: Option<u16>, infra_damage: Option<u16>, air_interdiction: Option<u16>, fort_level: Option<u8>, civilian_factories: Option<u16>, military_factories: Option<u16>, mine_developed: Option<bool> }`.
  * `detailed_ground_units: Vec<DetailedGroundUnitView>` (non-embarked), `detailed_port_ships: Vec<DetailedPortShipView>`, `detailed_task_forces: Vec<DetailedTaskForceView>`, `detailed_air_wings: Vec<DetailedAirWingView>`, `detailed_field_hqs: Vec<FieldHqView>`, `detailed_fixed_attachments: Vec<FixedAttachmentView>` (own-side entities in faction mode; all entities in observer mode).
  * `spotted_ground_units: Vec<SpottedGroundUnitView>`, `spotted_port_ships: Vec<SpottedPortShipView>`, `spotted_task_forces: Vec<SpottedTaskForceView>`, `spotted_air_wings: Vec<SpottedAirWingView>`, `spotted_field_hqs: Vec<SpottedFieldHqView>`, `spotted_fixed_attachments: Vec<FixedAttachmentView>` (spotted non-friendly entities in faction mode; always empty in observer mode).
* **Viewport Overlays (strictly intersecting `ViewportChunkQuery`):**
  * `weather_zones: BTreeMap<WeatherZoneId, WeatherState>`.
  * `convoy_routes: BTreeMap<ConvoyRouteId, RenderConvoyRouteView>` (`sender`, `receiver`, `origin_port`, `dest_port`, `sea_zone_path`, `current_interdiction_bps` — own-side routes only in faction mode; all intersecting routes in observer mode).
  * `command_links: Vec<RenderCommandLinkView>` (`hq_id`, `hq_hex`, `subordinate: CommandableEntityRef`, `subordinate_hex` — own-side links only in faction mode; all intersecting links in observer mode).

#### 6. `ObserverView` (Rust Full-Map Unmasked Projection; Gated per `RSK-082`, `RSK-134`)
Contains full unmasked `turn`, `active_side`, `active_power`, `victor`, `map_width`, `map_height`, `weather_zones`, full diplomacy (all `morale_bps`/`mobilization_bps`/`default_command_node_id`/`pending_decisions`), full economy (all powers & convoy routes), active `combat_support`, all hexes (`HexVisibility::Persistent` with full `supply_level`, `infra_damage`, `air_interdiction`, `fort_level`, factories, `mine_developed`), and all active command nodes/units/ships/task forces/air wings/attachments across all sides (still omitting `action_seq`, `next_entity_seq`, and `match_seed`).

#### 7. `TurnEventLog` & `CombatReport` (Root Wire DTOs; Turn-Cleared & `Side`-Filtered per `RSK-035`, `RSK-076`)
* **`FilteredDomainEvent`** (`#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]`): mirrors `sim_core::DomainEvent` with `CINV-2` redaction: `MinorAligned` and `MinorSpawned` expose `command_node_id: Option<CommandNodeId>` (`Some` strictly for own side), and `FacilityReconciled` redacts `relocated_ships` and `relocated_air_wings` to empty for non-owner sides while dropping unseen non-involved events.
* **`TurnEventEntry`**: `{ sequence: u32, event: FilteredDomainEvent }` (`sequence` is per-side monotonic 0-based within the filtered log—never `WorldState::action_seq`).
* **`TurnEventLog`**: `{ viewing_side: SideId, turn: u32, truncated_count: u32, entries: Vec<TurnEventEntry> }` (plus non-reflecting `TurnEventLog::from_json_str`).
* **`CombatDomain`** (`#[serde(rename_all = "snake_case")]`): `Ground | SurpriseAmbush | Naval | Amphibious | Air | StrategicBombing`.
* **`CombatParticipantRef`** (`#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]`): `GroundUnit { id: UnitId } | TaskForce { id: TaskForceId } | Ship { id: ShipId } | AirWing { id: AirWingId } | FixedAttachment { id: AttachmentId }`.
* **`RawCombatReport`**: authoritative pre-filter combat record submitted by domain cuts (`ground_and_supply`, `naval_and_air_ops`) carrying `turn`, `domain`, `hex`, `attacker_side`, `defender_side`, participant/loss/destruction sets, `hex_captured`, `cas_applied`, `shore_bombardment_applied`, `own_combat_support_summary: Option<CombatSupportView>`, and `infra_damage_delta`.
* **`CombatReport`** (root wire DTO): `Side`-filtered output carrying `report_seq: u32` (per-side monotonic within turn), `turn`, `domain`, `hex`, `attacker_side`, `defender_side`, `attacker_nations`, `defender_nations`, `attacker_participants`, `defender_participants`, `attacker_losses_bps`, `defender_losses_bps`, `attacker_destroyed`, `defender_destroyed`, `hex_captured`, `cas_applied`, `shore_bombardment_applied`, `own_combat_support_summary: Option<CombatSupportView>` (strictly `Some` only when `viewing_side == attacker_side`), and `infra_damage_delta` (plus non-reflecting `CombatReport::from_json_str`).

### 2.4 Behavioral Rules, Filtering Semantics & Operational Constraints

1. **Active Viewing-Side Validity (`RSK-075`):**
   * Declared `SideDef::Playable` sides (`Allies`, `Axis`) are always valid viewing sides.
   * Declared `SideDef::Neutral` sides are valid viewing sides strictly while an unaligned, spawned `MinorNation` occupies that `SideId` (matching `sim_core`'s active reveal side contract). Undeclared sides fail closed with `FowErrorCode::UnknownSide`; unspawned or vacated neutral sides fail closed with `FowErrorCode::InactiveSide`.
2. **Persistent Visibility Derivation Rules (`RSK-071`, `RSK-075`, `RSK-080`):**
   * A nation contributes persistent visibility to `SideId S` iff its `side_id == S`, it is spawned, and **`!capitulated`** (excluding capitulated powers/minors guarantees zero orphaned visibility upon capitulation). All non-capitulated `MajorPower`s and aligned minors on `Allies` or `Axis` share `SideId`-keyed visibility even while `belligerent == false`.
   * Persistent visibility for `SideId S` is the deterministic union of:
     1. Every land hex owned by a contributing nation on `S` (`hex_distance == 0`).
     2. Every land hex owned by a contributing nation on `S` having `city_name.is_some()`, `victory_points > 0`, `port_level > 0`, `airfield_level > 0`, or `depot_level > 0` within `hex_distance <= FACILITY_SENSOR_RANGE` (`1`).
     3. Every `FixedAttachmentState` owned by a non-capitulated `MajorPower` on `S` within `hex_distance <= FIXED_ATTACHMENT_SENSOR_RANGE` (`1`).
     4. Every `CommandNodeKind::FieldHq { hex }` owned by a non-capitulated `MajorPower` on `S` within `hex_distance <= FIELD_HQ_SENSOR_RANGE` (`1`).
     5. Every land-deployed `GroundUnitState` owned by a contributing nation on `S` within `hex_distance <= StaticScenario::effective_ground_stats(unit_type_id, unit.refit_tier).sensor_range` (`Embarked` ground units contribute no independent vision; their carrying Task Force does).
     6. Every `PortShipState` owned by a contributing nation on `S` within `hex_distance <= StaticScenario::effective_naval_stats(unit_type_id, ship.refit_tier).sensor_range`.
     7. Every `TaskForceState` owned by a contributing nation on `S` within `hex_distance <= max(effective_naval_stats(ship.unit_type_id, ship.refit_tier).sensor_range)` over its conserved `ships`.
     8. Every `AirWingState` owned by a contributing nation on `S` within `hex_distance <= StaticScenario::effective_air_stats(unit_type_id, air_wing.refit_tier).sensor_range`.
   * Effective visibility is `persistent(S) ∪ world.transient_reveals().get(S)`. A hex present in both reports `HexVisibility::Persistent`; a hex present solely in `transient_reveals` reports `HexVisibility::Transient`; all other hexes report `HexVisibility::Unseen`.
3. **Transient Recon/Contact Reveals & End-of-`Side`-Half Clearing (`RSK-057`, `RSK-073`, `RSK-121`):**
   * `apply_recon_sweep` and `apply_recon_sweep_radius` write strictly to `WorldState::apply_transient_reveals` (fail-closed on unknown/inactive sides or out-of-bounds hexes with zero partial writes).
   * `clear_side_transient_reveals` calls `WorldState::clear_transient_reveals(side)` strictly when invoked in the dedicated end-of-`Side`-half phase after the last active (non-capitulated) `MajorPower` on `Side S` completes its turn (identified deterministically by `is_last_active_power_on_side(world, power)` comparing `power` against the lexicographically greatest non-capitulated `MajorPowerId` on `Side S`).
4. **Section 3 Allowlist Visibility Matrix (`RSK-069`):**
   * `zone.weather`: Public.
   * `unlocked_tech_tier`, `tech_progress_ic`, `stockpiles`, `production_queue`, `pending_decisions`, `morale_bps`, `mobilization_bps`, `default_command_node_id`, `command_links`: Own side only.
   * `hex.supply_level`: Own-side-owned hexes only (`None` on all enemy/neutral/sea hexes, even if spotted).
   * `hex.infra_damage`, `hex.air_interdiction`, `hex.fort_level`, `hex.civilian_factories`, `hex.military_factories`, `hex.mine_developed`: Own-side-owned hexes OR `HexVisibility::is_visible()` hexes (`None` on `Unseen` non-own hexes).
   * `route.current_interdiction_bps` and `RenderConvoyRouteView`: Own-side routes only (`sender` belongs to `viewing_side`).
   * `CombatSupportInput` (`CombatSupportView`): Active battle / own side only (`attacker_side` matches `viewing_side`).
   * `FowGrid` persistent & transient visibility: Own side only.
   * `WorldState::action_seq`, `next_entity_seq`, `match_seed`, `decision_flags`: Excluded from all faction views (`RSK-122`).
5. **`TheaterFowSlice` Dynamic Area of Operations (`RSK-081`):**
   * Requires `major_power_id` on `viewing_side` and `theater_node_id` to be an existing `CommandNodeKind::TheaterBranchCommand` owned by `major_power_id`.
   * Collects `subtree_nodes = { theater_node_id } ∪ { FieldHq nodes with parent == Some(theater_node_id) }`, and collects anchor `(hex_id, base_radius)` pairs from every `FieldHq`, ground unit (land hex or carrying Task Force's sea hex), port ship, Task Force, air wing, and queued production `target_hex` attached to `subtree_nodes`.
   * Expands each anchor by `min(base_radius + ao_margin_hexes.unwrap_or(DEFAULT_THEATER_AO_MARGIN_HEXES), MAX_THEATER_AO_RADIUS)` (clamped to map bounds) and unions those hexes to define the theater's dynamic AO; computes `ao_bounds: Option<HexRect>` as the minimal bounding box of resulting hexes (`None` when the subtree has zero anchors).
6. **Per-Side Dirty-Chunk & `state_revision` Tracking (`RSK-045`, `RSK-046`, `RSK-100`):**
   * `FowTracker` allocates zero per-side state for neutral or unqueried sides until requested.
   * Upon `sync_side` (when `world_epoch` advances), `FowTracker` derives `SideVisibility` and computes a canonical SHA-256 digest of every chunk's projected viewing-side `RenderSliceChunk` datum (including hexes, detailed/spotted entities, weather zones, own convoy routes, and own command links touching that chunk).
   * If one or more chunk digests differ from the side's prior synced digests, `state_revision` increments by `1` (checked `u32`, failing with `FowErrorCode::IntegerOverflow` on `u32::MAX`) and every changed chunk updates `chunk_revision = state_revision`; unchanged chunks retain their prior `chunk_revision`.
   * If zero chunk digests differ (e.g., unspotted enemy movement, unspotted enemy factory/research/production actions, or `action_seq` increment), `state_revision` and all `chunk_revision`s remain strictly unchanged.
   * `project_render_slice` on an already-synced `world_epoch` (panning / idle frames) queries strictly `world.query_viewport_chunks(viewport)` and touches ONLY intersecting `16x16` chunks (`CINV-8`, zero full-map scans).
7. **DomainEvent & CombatReport Per-Side Filtering (`RSK-035`, `RSK-076`):**
   * `TurnEventLog` and `CombatReport` buffers live solely on `FowSession` (outside `sim_core::WorldState` and its SHA-256 hash), cap at `MAX_TURN_EVENT_LOG_ENTRIES` / `MAX_COMBAT_REPORTS_PER_TURN` (tracking `truncated_count`), and clear on `end_turn()`.
   * Filtering rules per `DomainEvent` variant:
     * `NationCapitulated`, `WarEntered`, `VictoryTriggered`: emitted to all valid sides.
     * `MinorAligned`, `MinorSpawned`: emitted to all valid sides with `command_node_id: Some(...)` strictly for the controlling power's side (`None` for others).
     * `HexCaptured`: emitted to `S` iff `old_owner` belongs to `S`, `new_owner` belongs to `S`, or `hex` is visible to `S`.
     * `SurpriseEncounter`: emitted strictly to the moving unit's side and the spotted enemy unit's side.
     * `ZocContact`, `NonCombatSeaContact`: emitted strictly to the moving entity's side.
     * `FacilityReconciled`: emitted in full to the former facility owner's side; emitted with `relocated_ships = []` and `relocated_air_wings = []` to any other side for which `hex` is visible; dropped for all others.
   * `RawCombatReport` is emitted to `S` iff `S == attacker_side`, `S == defender_side`, or `hex` is visible to `S`, stripping `own_combat_support_summary` to `None` whenever `S != attacker_side`.
8. **Three-Step Forward-Only Turn Execution & Validation Harness (`REV-004`, `RSK-066`, `RSK-072`, `RSK-080`, `RSK-119`):**
   * Every turn begins in `TurnExecutionStage::LiveExecution` (`has_live_actions == false`). Calling `begin_stage2()` (valid only before any live action while `victor.is_none()`) freezes the active side's turn-start `FowView` into `Stage2ValidationView` and enters `Stage2Strategic`.
   * During `Stage2Strategic`: `is_stage2_permitted_action` allows strictly `TurnAction::Economy(_)`, `TurnAction::Campaign(_)`, and `TurnAction::Ground(GroundAction::ReassignCommand { .. })`, rejecting all unit/HQ/naval/air movement or mission actions with `ValidationErrorCode::WrongTurnPhase`; `validate_action(&self, ...)` runs strictly read-only against `&Stage2ValidationView` + `&StaticScenario`; committed actions apply forward-only and refresh ONLY `Stage2ValidationView`'s own-side slices while `fow_view(active_side)` and `render_slice(active_side, viewport)` remain strictly frozen to turn-start map visibility and enemy sightings; `end_turn()` fails with `FowErrorCode::StageViolation`.
   * Calling `finish_stage2()` drops `Stage2ValidationView`, refreshes `FowTracker` and `active_fow_view` ONCE from current `WorldState`, and transitions to `LiveExecution`.
   * During `LiveExecution`: `validate_action(&self, ...)` runs strictly read-only against `&FowView` + `&StaticScenario`; `apply_action` applies forward-only (zero rollback), refreshes `FowTracker` and `active_fow_view`, and sets `visibility_expanded = true` iff effective visibility (`persistent ∪ transient_reveals`) gained at least one newly visible hex, OR at least one spotted non-friendly entity appeared or changed state, OR at least one new viewing-side `TurnEventLog` entry or `CombatReport` was emitted (`RSK-080`).
9. **Observer Projection Gating (`RSK-082`, `RSK-134`):**
   * `FowTracker::project_live_observer_view`, `FowTracker::project_live_observer_render_slice`, and `SimulationEngine::{observer_view, observer_render_slice}` return `Err(FowErrorCode::ObserverNotAllowed)` whenever `world.turn_meta().victor.is_none()`.
   * Pre-terminal observer projection is accessible strictly through read-only `ReplayObserverSession` (constructed from a replay `WorldState` snapshot by downstream Cut 12 `match_protocol`, with zero reverse dependency from `fog_of_war` to `match_protocol`).
10. **Feature-Gated `testkit` (`RSK-070`, `RSK-088`):**
    * `testkit::ReferenceEngine` implements `SimulationEngine` over `WorldState` + `FowSession` supporting minimal ground movement (1 MP/hex, adjacent land hexes, no combat/ZOC/supply), `MoveFieldHq`, `ReassignCommand`, Stage 2 strategic actions (`InvestResearch`, `QueueProduction`, `DeclareWar`), test staging helpers (`spawn_ground_unit`, `remove_ground_unit`, `apply_recon_sweep`, `declare_victor`), and canonical `(PlayableSide, MajorPowerId)` turn advancement with end-of-`Side`-half transient reveal clearing.
    * `testkit::run_simulation_engine_conformance_suite` executes the shared verification contract (`role_topology()`, `&self` read-only `validate_action`, Stage 2 map freeze & sequential own-side validation, single `finish_stage2` refresh, live `visibility_expanded` tracking, `CINV-2` canary & revision-isolation checks, live pre-terminal `ObserverNotAllowed` gate, and `CINV-8` viewport bounding) against any `SimulationEngine` implementation.

### 2.5 System Invariants

| Invariant ID | Traceability | Specification |
| :--- | :--- | :--- |
| **INV-1** | `CINV-1`, `RSK-057`, `RSK-070`, `RSK-073`, `RSK-078`, `RSK-121` | Persistent visibility derivation (including `refit_tier`-adjusted unit/ship/wing sensor ranges and capitulated-nation exclusion), `apply_recon_sweep` / `clear_side_transient_reveals` end-of-`Side`-half lifecycle, `FowTracker` canonical chunk digests/revisions, and all DTO serializations use pure integer arithmetic and deterministic ordering (`BTreeMap`/`BTreeSet`/sorted `Vec`), producing bit-identical results across Windows `x86_64`, Linux `x86_64`, and `wasm32-unknown-unknown`. |
| **INV-2** | `CINV-2`, `RSK-035`, `RSK-069`, `RSK-075`, `RSK-082`, `RSK-100`, `RSK-122`, `RSK-134` | `FowView`, `Stage2ValidationView`, `TheaterFowSlice`, `RenderSlice`, `TurnEventLog`, `CombatReport`, and `ValidationError` act strictly as allowlists enforcing Section 3 `Visible To` rules: zero unspotted enemy entities, zero `WorldState::action_seq`/`next_entity_seq`/`match_seed`, zero enemy stockpiles/tech/supply/plans/cargo/command-links/convoy-interdiction, zero revision increments on unspotted enemy-only changes, shared `SideId`-keyed vision across `Allies`/`Axis` (even while `belligerent == false`) with isolated neutral `MinorNation` `Side`s, clean post-capitulation/spawn refreshes, and Rust-enforced `victor.is_some()` live observer gating vs. read-only `ReplayObserverSession`. |
| **INV-3** | `CINV-4`, `REV-004`, `RSK-041`, `RSK-045`, `RSK-066`, `RSK-068`, `RSK-072`, `RSK-080`, `RSK-119` | `validate_action(&self, ...)` is strictly zero-clone, read-only, and receives only `&FowView` or `&Stage2ValidationView` plus `&StaticScenario` (never `&WorldState`); Stage 2 rejects movement/combat/naval/air actions with `WrongTurnPhase`, updates only `Stage2ValidationView`'s own-side slices with zero map visibility updates or enemy reveals until `finish_stage2()` refreshes `FowView` once before Stage 3; live Stage 3 executes forward-only with zero rollback and reports before/after effective visibility (`persistent ∪ transient_reveals`) + newly exposed entity/event expansion; `SimulationEngine::role_topology()` forwards `sim_core`'s coordinate-free topology; and `FowSession` / `testkit` conformance suite enforce identical behavior across all engines. |
| **INV-4** | `CINV-8`, `RSK-019`, `RSK-046`, `RSK-047`, `RSK-071`, `RSK-081` | `FowTracker` allocates per-side visibility lazily on demand; synced `RenderSlice` queries inspect strictly `16x16` chunks returned by `WorldState::query_viewport_chunks(viewport)` (constant work for fixed viewport as map size grows); `RenderSlice` has strictly private fields, crate-private constructor, and no `Deserialize` impl; and `TheaterFowSlice` bounds hexes, weather, and sightings dynamically to the theater's command subtree anchors and `ao_margin_hexes` (capped by `MAX_THEATER_AO_RADIUS`). |
| **INV-5** | `RSK-076`, `RSK-079`, `RSK-088`, `RSK-123`, `RSK-124`, `RSK-125`, `RSK-126`, `RSK-136` | `crates/fog_of_war` builds cleanly on `wasm32-unknown-unknown` with zero `schemars`/`ts-rs`/`testkit`/C `*-sys` crates in normal deps and zero non-test panic Clippy violations; `TurnEventLog` and `CombatReport` remain turn-cleared and entry-capped outside hashed `WorldState`; and `crates/xtask` exports the exact 10-root-DTO transitive closure into `packages/protocol-types` with Draft 2020-12 strict objects (`additionalProperties: false` on every fixed-property object and tagged variant, including `CommandNodeKind` and `RenderSlice`), zero `bigint` tokens, zero `xtask -- check` drift, and clean TypeScript 6.0.3 ESM compilation. |
| **INV-6** | Brownfield Preservation | Additive `feature = "codegen"` derives in `crates/scenario_schema` and `crates/sim_core`, workspace updates in `Cargo.toml`, and `crates/xtask` 10-root-DTO extensions preserve 100% of existing Cut 1 (`scenario_schema`) and Cut 2 (`sim_core`) default/`wasm32`/`cli` behavior, `ScenarioBundleHash`, `WorldStateHash`, `AssetManifest`/`TurnAction`/`DomainEvent`/`MemoryEnvelope`/`RoleTopology` schema compatibility, `xtask` symlink/junction/CRLF guards, and `crates/xtask` exclusion from `default-members`. |

### 2.6 External Versions

`fog_of_war` introduces **zero new external dependencies**; all crate and toolchain versions reuse the workspace pins locked in `Cargo.toml`, `rust-toolchain.toml`, and `package.json`:

| Dependency / Tool | Pinned Version / Spec | Purpose & Feature Flags | Official Source URL |
| :--- | :--- | :--- | :--- |
| **Rust Toolchain** | `1.100.1` (Edition `2024`, `wasm32-unknown-unknown`) | Deterministic native + WASM compilation (`CINV-1`) | https://releases.rs/docs/1.100.1/ |
| **`serde`** | `1.0.229` (`features = ["derive"]`) | Strict allowlist wire DTO serialization/deserialization | https://crates.io/crates/serde |
| **`serde_json`** | `1.0.154` | Wire DTO JSON parsing, canary inspection, and schema serialization | https://crates.io/crates/serde_json |
| **`sha2`** | `0.11.1` | Canonical per-chunk viewing-side SHA-256 digests for `RSK-100` dirty-chunk tracking | https://crates.io/crates/sha2 |
| **`thiserror`** | `2.0.21` | Typed panic-free `FowError` and `ValidationError` definitions | https://crates.io/crates/thiserror |
| **`schemars`** | `1.2.3` (opt-in `codegen` feature only) | JSON Schema Draft 2020-12 export for Cut 3 DTOs via `xtask` | https://crates.io/crates/schemars |
| **`ts-rs`** | `12.0.1` (opt-in `codegen` feature only; `with_import_extension(Some("js"))`) | ESM TypeScript DTO export for Cut 3 DTOs via `xtask` | https://crates.io/crates/ts-rs |
| **`wasm-bindgen` / `wasm-bindgen-cli`** | `0.2.130` (dev-dep + CLI lock) | `wasm32-unknown-unknown` test harness bridge | https://crates.io/crates/wasm-bindgen |
| **`wasm-bindgen-test`** | `0.3.80` (dev-dep) | Node 22 LTS `wasm32` visibility/revision parity tests | https://crates.io/crates/wasm-bindgen-test |
| **Node.js** | `22 LTS` | `wasm-bindgen-test-runner` host and `@open-hex/protocol-types` ESM smoke test | https://nodejs.org/en/about/previous-releases |
| **`pnpm`** | `12.25.1` | Offline monorepo JS/TS workspace manager | https://pnpm.io/ |
| **TypeScript** | `6.0.3` | Compiles `packages/protocol-types/generated/ts/*.ts` into ESM `dist/` | https://www.typescriptlang.org/ |

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In-Scope vs. Out-of-Scope Boundaries
* **In Scope:** `crates/fog_of_war` visibility derivation, transient recon/contact reveal helpers, `FowTracker`, allowlist projections (`FowView`, `Stage2ValidationView`, `TheaterFowSlice`, crate-private `RenderSlice`, `ObserverView`, `ReplayObserverSession`, `TurnEventLog`, `CombatReport`), read-only `validate_action` harness, `SimulationEngine` trait + `FowSession`, feature-gated `testkit`, additive `codegen` derives on referenced `scenario_schema`/`sim_core` types, and `crates/xtask` + `packages/protocol-types` 10-root-DTO codegen updates.
* **Out of Scope (Handled by Later Cuts or Post-v1):**
  * Domain gameplay rules & domain `DomainActionValidator` implementations: weather/ground movement/ambush/combat/supply and `GroundSliceEngine` (Cut 4 `ground_and_supply`), economy/R&D/production/refit/convoys (Cut 8 `economy_and_production`), diplomacy/events/spawns (Cut 9 `campaign_and_events`), naval/air ops & `reconcile_captured_facility` (Cut 10 `naval_and_air_ops`), full turn-phase loop (Cut 11 `turn_engine`).
  * Action-only replay container storage and `ReplayObserverSession` minting inside replay scrubbing (Cut 12 `match_protocol`).
  * `wasm-bindgen` FFI handle separation (`LiveMatchHandle` vs. `ReplaySessionHandle`) and optional incremental `FowDelta` transport (Cut 14 `wasm_bridge`).
  * WebGL2 chunk buffer caching & strategic-zoom LOD (Cut 15 `map_renderer`) and UI mode-gated Staff Inspector (Cut 16 `web_client`).

### 3.2 Deferred Options & Architectural Trade-offs

| Option / Item | Status | Rationale & Architectural Alignment Note |
| :--- | :--- | :--- |
| **Incremental `u16` per-hex FoW reference-count tracking with `sim_core` change-sets (`RSK-019`, `RSK-071`, `RSK-080`)** | **Deferred / Optional for v1 (Adopted clean derivation + `world_epoch` lazy per-side cache)** | Re-deriving persistent visibility per active side strictly on `world_epoch` mutation eliminates off-by-one reference-count drift across captures, capitulations, spawns, and refits while keeping panning `RenderSlice` queries strictly `O(viewport_chunks)` (`CINV-8`). |
| **`16x16` chunked `FowView` revision accessors & incremental `FowDelta` patches (`RSK-047`, `RSK-081`)** | **Deferred to Cut 14 `wasm_bridge` (Optional for v1)** | `RenderSlice` already delivers per-chunk `chunk_revision` + `state_revision` stamps for `map_renderer`, while `TheaterFowSlice` bounds LLM theater context dynamically; full `FowView` remains simple for match init/resync. |
| **Static turn-0 schema AO polygons for `TheaterFowSlice` (`RSK-081`)** | **Rejected (Adopted dynamic subtree-anchor AO derivation)** | WWII frontlines move hundreds of miles over a campaign; deriving AO dynamically from each theater's live `FieldHq`s, units, ships, wings, and queued targets adapts automatically without static polygon maintenance. |
| **>2 playable sides & pre-war `MajorPower` FoW isolation (`RSK-075`)** | **Deferred to v2** | v1 models strictly two playable sides (`Allies`, `Axis`) sharing `SideId`-keyed `FowView` and transient reveals even while `belligerent == false`, plus isolated unaligned neutral `MinorNation` `Side`s. |
| **Deriving `Deserialize` on `RenderSlice`** | **Rejected (Adopted `Serialize`-only + private fields + `pub(crate)` constructor)** | Eliminates any bypass of `fog_of_war`'s sole `RenderSlice` construction boundary (`RSK-071`) while still emitting strict Draft 2020-12 JSON Schema (`schemars(deny_unknown_fields)`) and TypeScript DTOs for `map_renderer`. |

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
| [ ] | `crates/sim_core/src/math.rs` | `unit, linter` |
| [ ] | `crates/sim_core/src/types.rs` | `unit, linter` |
| [ ] | `crates/xtask/Cargo.toml` | `linter, probe` |
| [ ] | `crates/xtask/src/lib.rs` | `unit, linter` |
| [ ] | `packages/protocol-types/generated/schemas/*` | `unit, probe` |
| [ ] | `packages/protocol-types/generated/ts/*` | `unit, probe` |

### 4.2 Invariant & Requirement Coverage Table

All verification checks in this cut reference §1.3 and §2.5 and use **Deterministic Assertion** policy (§4.3.2).

| Requirement / Invariant | Primary Verification Tier | Grading / Verification Policy |
| :--- | :--- | :--- |
| **INV-1 / G-1** (`CINV-1` Visibility, Transient Lifecycle & WASM Parity) | `unit` | `Deterministic Assertion` |
| **INV-2 / G-2** (`CINV-2` Allowlist Isolation, Revision Privacy & Observer Gate) | `unit` | `Deterministic Assertion` |
| **INV-3 / G-3** (`CINV-4` Read-Only Harness, Stage 2 Freeze & `testkit` Conformance) | `unit` | `Deterministic Assertion` |
| **INV-4 / G-4** (`CINV-8` Lazy Tracker, Viewport `RenderSlice` & Dynamic `TheaterFowSlice`) | `unit` | `Deterministic Assertion` |
| **INV-5 / G-5 (Linter)** (`RSK-123` Zero-Panic Clippy & Formatting) | `linter` | `Deterministic Assertion` |
| **INV-5 / G-5 (WASM / Dep / ESM Probe)** (`RSK-079`, `RSK-088`, `RSK-136`) | `probe` | `Deterministic Assertion` |
| **INV-5 / G-5 (10-DTO Codegen / Drift / Bounded Logs)** (`RSK-076`, `RSK-125`, `RSK-126`) | `unit` | `Deterministic Assertion` |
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
5. **10-DTO Codegen Drift Gate, Zero-`bigint` Check, TypeScript 6.0.3 Build & Node 22 ESM Smoke Test (`RSK-125`, `RSK-126`, `RSK-136`):**
   * `cargo test --offline --locked -p xtask`
   * `cargo run --offline --locked -p xtask -- check`
   * `pnpm install --offline --frozen-lockfile`
   * `pnpm --filter @open-hex/protocol-types exec tsc -p tsconfig.json`
   * Node 22 ESM smoke test verifying `PROTOCOL_ABI_VERSION` format (`^[0-9a-f]{64}$`) and Draft 2020-12 `$schema` across all 10 root schemas (`AssetManifest`, `TurnAction`, `DomainEvent`, `MemoryEnvelope`, `RoleTopology`, `FowView`, `TheaterFowSlice`, `RenderSlice`, `TurnEventLog`, `CombatReport`).

#### 4.3.2 Behavioral Evaluation Harness Architecture
`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
