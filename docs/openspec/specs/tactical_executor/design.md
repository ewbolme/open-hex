---
sdd_cut_archetype: module
sdd_spec_id: SPEC-tactical_executor
sdd_level: COMPONENT
sdd_implements: tactical_executor
sdd_impl_status: NOT_STARTED
---

# `tactical_executor` Technical Design Specification

## 1. Overview, Problem Statement & Measurable Goals

### 1.1 Overview

`crates/tactical_executor` is the pure-Rust tactical execution layer, canonical Stage 2/3 plan and `EngineTransport` wire Data Transfer Object (DTO) source of truth, and Cuts 1–7 native JSON-lines stdio engine host for Open-Hex. Sitting above `crates/sim_core` (Cut 2), `crates/fog_of_war` (Cut 3), and `crates/ground_and_supply` (Cut 4), it decouples high-level strategic/operational planning from hex-level simulation mechanics through a swappable `TacticalExecutor` trait, enforces Rust-side command-subtree ownership validation and always-legal `FallbackPolicy` degradation, executes validated theater plans live unit-by-unit over Fog of War (FoW)-bounded A* pathfinding and isolated AI pseudorandom number generator (PRNG) streams, exports canonical JSON Schemas, TypeScript DTOs, and dual-emitted `PROTOCOL_ABI_VERSION` fingerprints via `crates/xtask` into `packages/protocol-types`, and exposes a feature-gated native `open-hex-stdio-host` binary implementing the exact `EngineTransport` wire contract shared with Cut 14 `wasm_bridge`.

### 1.2 Problem Statement

With `scenario_schema`, `sim_core`, `fog_of_war`, and `ground_and_supply` verified, Open-Hex can run deterministic land turns in Rust, but TypeScript Cuts 6–7 (`agent_prompts_and_memory`, `llm_orchestrator`) have neither shared schema-validated Stage 2a delta / Stage 3 operational plan / `EngineTransport` wire DTOs in `packages/protocol-types`, nor a deterministic tactical executor translating theater plans into legal `TurnAction`s under Fog of War, nor a native Cuts 1–7 stdio host process to drive `GroundSliceEngine` before `wasm_bridge` lands at Cut 14. Pinning all three contracts in `tactical_executor` now establishes the single cross-language ABI and swappable tactical execution seam reused verbatim by `llm_orchestrator`, `standard_ai`, and `wasm_bridge`.

### 1.3 Measurable Goals

| Goal ID | Measurable Target |
| :--- | :--- |
| **G-1** | `crates/tactical_executor` defines canonical `#[serde(deny_unknown_fields)]`, `bigint`-free Rust wire DTOs for Stage 3 plans (`OperationalPlan`, `AirDirectivePlan`, `NavalMissionPlan`, `TheaterPlanBundle`), Stage 2a own-side deltas (`Stage2aDeltaSummary`), `TacticalExecutor` requests/responses, and the shared `EngineTransport` wire envelope (`EngineTransportRequest`, `EngineTransportResponse`), exported by `crates/xtask` into `packages/protocol-types` alongside dual-emitted Rust/TS `PROTOCOL_ABI_VERSION` passing `cargo run -p xtask -- check` and TypeScript compilation. |
| **G-2** | Rust-side subtree ownership validation uniformly inspects all incoming `OperationalPlan`, `AirDirectivePlan`, and `NavalMissionPlan` DTOs against `FowView` command hierarchies, rejecting or degrading out-of-subtree, foreign, out-of-bounds, or invalid spatial targets; `FallbackPolicy` (`Hold` and `RepeatPriorPlan`) re-validates prior-plan objectives against current `FowView` and subtree ownership, degrading invalid targets deterministically to legal `Hold` with zero errors. |
| **G-3** | `DeterministicTacticalExecutor` executes validated ground theater plans live unit-by-unit via `SimulationEngine::validate_action` and `apply_action` using movement-range-bounded clockwise 6-neighbor A* (`<` `g_score` relaxation, admissible `h_score = hex_distance * 1`, `(f_score, h_score, hex_id)` tie-breaking, exact `ground_and_supply::step_movement_cost_visible` parity, bounded strategic guidance), adapting live to `SurpriseEncounter`/`ZocContact` reveals with zero Stage 3 rollback, combined-arms attack sequencing, at-most-once-per-turn Field HQ positioning, and strictly `AiRngKey`-isolated tie-breaking. |
| **G-4** | `DeterministicTacticalExecutor` executes validated air and naval directives using `sim_core::StaticScenario` airfield-range, port-adjacent sea-zone, convoy-route sea-zone, and sea-zone adjacency predicates and bounded sea-hex A*, verified end-to-end against `fog_of_war::testkit::ReferenceEngine` while gracefully recording degraded notes on land-only `GroundSliceEngine` (`DomainNotSupported`). |
| **G-5** | `compute_stage2a_delta_summary` derives strictly own-side economic, resource, research, production-queue, belligerency, and decision deltas from `(before: &FowView, after: &Stage2ValidationView)` with zero map-visibility or enemy-state leakage (`CINV-2`). |
| **G-6** | The feature-gated native JSON-lines `open-hex-stdio-host` binary (`required-features = ["stdio-host"]`, backed by generic `EngineTransportHost<E: SimulationEngine>`) enforces the exact `PROTOCOL_ABI_VERSION` handshake, loads scenarios via directory path or base64 `.openhex` archive bytes (never raw `ScenarioBundle`), serves live `validate_action`/`apply_action`/`execute_theater_plan`/`end_turn` commands with framing caps and non-reflecting errors, and compiles the core library cleanly to `wasm32-unknown-unknown` with bit-identical execution hashes and zero `codegen`, `testkit`, or native stdio leakage. |

---

## 2. Architecture, Interface Schemas & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TD
    SC[sim_core: StaticScenario, TurnAction, AiRngKey, DiplomaticStatusView]
    FOW[fog_of_war: SimulationEngine, FowView, Stage2ValidationView, ValidationView]
    GAS[ground_and_supply: GroundSliceEngine, step_movement_cost_visible, move_fuel_cost, attack_fuel_cost]
    SCH[scenario_schema: load_from_zip_bytes / native load_from_dir]

    subgraph TE[crates/tactical_executor]
        DTO[Canonical Wire DTOs\nStage 3 Plans, Stage2aDeltaSummary,\nTacticalExecute*, EngineTransport*]
        ABI[Generated PROTOCOL_ABI_VERSION\nsrc/protocol_abi.rs]
        VAL[Subtree Ownership Validator\n& FallbackPolicy Hold / RepeatPriorPlan]
        ASTAR[Bounded Clockwise 6-Neighbor A*\nLand + Sea + Bounded Strategic Guide]
        EXEC[TacticalExecutor Trait &\nDeterministicTacticalExecutor]
        HOST[EngineTransportHost over SimulationEngine\n& feature-gated open-hex-stdio-host bin]
    end

    SC --> DTO
    SC --> VAL
    SC --> ASTAR
    SC --> EXEC
    FOW --> DTO
    FOW --> VAL
    FOW --> ASTAR
    FOW --> EXEC
    FOW --> HOST
    GAS --> ASTAR
    GAS --> EXEC
    GAS --> HOST
    SCH --> HOST

    DTO -. codegen feature .-> XT[crates/xtask]
    XT -. emits TS + JSON Schema .-> PT[packages/protocol-types]
    XT -. emits & drift-checks .-> ABI
    EXEC -. reused by .-> AI[Cut 13: standard_ai]
    HOST -. shared EngineTransport envelope .-> WB[Cut 14: wasm_bridge]
    PT -. consumed by .-> TS[Cuts 6-7: agent_prompts_and_memory & llm_orchestrator]
```

`crates/tactical_executor` adds **zero** modifications to `crates/scenario_schema`, `crates/sim_core`, `crates/fog_of_war`, or `crates/ground_and_supply`. It is added to root `Cargo.toml` `[workspace] members` and `default-members` (`RSK-124`) and enforces the workspace panic-free lint gate `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]` (`RSK-123`). `crates/xtask` (excluded from workspace `default-members`) enables `tactical_executor/codegen` solely during codegen and drift checks (`RSK-079`).

**Imported Contracts & Terminology Key:**
* **Core Invariants (`CINV-*`):** `CINV-1` (cross-platform bit-identical determinism and isolated `AiRngKey` streams), `CINV-2` (strict `FowView`/`Stage2ValidationView` Fog-of-War isolation with zero `action_seq` or hidden enemy leakage), `CINV-4` (read-only pre-validation, zero-mutation rejection, and forward-only Stage 3 execution with zero rollback past FoW reveals), and `CINV-6` (command-tree ownership and single-unit-per-hex integrity).
* **Imported `sim_core` Contracts:** `AiRngKey`, `StaticScenario`, `TurnAction`, `GroundAction`, `NavalAirAction`, `AirDirectiveKind`, `ConvoyMissionKind`, `CommandableEntityRef`, `CommandNodeState`, `CommandNodeKind`, `RoleTopology`, `DigestHex`, `SafeI64`, `WorldStateHash`, `PlayableSide`, `SideId`, `MajorPowerId`, `NationId`, `CommandNodeId`, `RoleId`, `UnitId`, `ShipId`, `TaskForceId`, `AirWingId`, `ConvoyRouteId`, `EventId`, `MaterialId`, `TechTrackId`, `HexCoord`, `HexDir`, `HexId`, `HexRect`, `hex_distance`, `odd_q_neighbors`, `can_attack_or_raid`, `can_share_friendly_access`, `StaticScenario::is_hex_in_airfield_range`, `StaticScenario::port_adjacent_sea_zones`, `StaticScenario::convoy_route_sea_zones`, `StaticScenario::are_sea_zones_adjacent`.
* **Imported `fog_of_war` Contracts:** `SimulationEngine`, `FowView`, `TheaterFowSlice`, `RenderSlice`, `Stage2ValidationView`, `ValidationView`, `TurnExecutionStage`, `TurnEventLog`, `CombatReport`, `CombatReportLog`, `FilteredDomainEvent`, `PowerEconomyView`, `FowError`, `FowErrorCode`, `ValidationError`, `ValidationErrorCode`, `ApplyActionError`, `ApplyActionResult`, `EndTurnResult`, and (strictly under `[dev-dependencies]`, `RSK-088`) `fog_of_war::testkit::ReferenceEngine`.
* **Imported `ground_and_supply` Contracts:** `GroundSliceEngine`, `step_movement_cost_visible`, `move_fuel_cost`, `attack_fuel_cost`, `MAX_ENTRENCHMENT`, `FIELD_HQ_COMMAND_RANGE_HEXES`, `FIELD_HQ_MOVE_RANGE_HEXES`.
* **Imported `scenario_schema` Contracts:** `load_from_zip_bytes` (target-agnostic), `load_from_dir` (native `stdio-host` only). Risk register citations use `RSK-*` / `REV-*`.

### 2.2 Public Rust API, Constants & Canonical Wire DTOs (`crates/tactical_executor`)

#### 2.2.1 Crate Constants & `PROTOCOL_ABI_VERSION`

| Constant | Type / Value | Role |
| :--- | :--- | :--- |
| `PROTOCOL_ABI_VERSION` | `&'static str` (64 lowercase hex chars) | Generated into `crates/tactical_executor/src/protocol_abi.rs` by `crates/xtask` and kept byte-identical to `packages/protocol-types/generated/ts/protocol_abi.ts` (`RSK-126`). |
| `MIN_LAND_STEP_COST` | `u16 = 1` | Minimum admissible land edge MP cost guaranteeing A* admissibility (`h_score = hex_distance * MIN_LAND_STEP_COST`, `RSK-133`). |
| `MAX_STRATEGIC_RADIUS_HEXES` | `u8 = 16` | Hard hex-distance bound for optional cached strategic road/rail guidance (`RSK-059`). |
| `MAX_STRATEGIC_SEARCH_NODES` | `usize = 512` | Hard expanded-node ceiling per bounded strategic search preventing full-map A* scans (`RSK-018`, `RSK-059`). |
| `MAX_PLAN_OBJECTIVES` | `usize = 128` | Per-plan cap on ground, air, or naval objective entries for bounded wire processing. |
| `MAX_PLAN_NOTES_BYTES` | `usize = 2_048` | UTF-8 byte ceiling on optional non-simulation `notes` metadata fields. |
| `MAX_STDIO_LINE_BYTES` | `usize = 32 * 1024 * 1024` | Maximum single JSON-line request length accepted by `open-hex-stdio-host` (32 MiB). |
| `MAX_OPENHEX_BASE64_DECODED_BYTES` | `usize = 24 * 1024 * 1024` | Maximum decoded `.openhex` archive byte size inside an `EngineTransportRequest::InitMatch` base64 envelope (fits within `MAX_STDIO_LINE_BYTES`). |

#### 2.2.2 Canonical Wire DTOs (`#[serde(deny_unknown_fields)]`, `codegen`-Gated, Zero `bigint`)

Every wire DTO derives `Debug, Clone, PartialEq, Eq, Serialize, Deserialize` plus `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]`, uses `#[serde(deny_unknown_fields)]` (with `#[serde(tag = "kind" | "op", rename_all = "snake_case")]` on enums), uses only JSON-safe integers (`u8`, `u16`, `u32`, `SafeI64` — zero `u64`/`i64`/`usize` so `xtask` emits zero `bigint`), and uses deterministic `BTreeMap`/`BTreeSet` collections.

1. **`MatchSeedHex`:** Transparent validated string newtype matching `^[0-9a-f]{16}$` with `from_u64(u64) -> Self` and `to_u64(&self) -> u64`, carrying full 64-bit match seeds losslessly across JSON/TypeScript without `bigint`.
2. **Stage 3 Plan DTOs (`RSK-012`):**
   * **`OperationalPosture`:** `Offensive | Balanced | Defensive | Hold` (`snake_case`).
   * **`GroundObjective`** (tagged `kind`):
     * `CaptureHex { target_hex: HexCoord, priority: u8, assigned_units: Vec<UnitId> }`
     * `HoldHex { target_hex: HexCoord, priority: u8, entrench: bool, assigned_units: Vec<UnitId> }`
     * `AdvanceAxis { waypoints: Vec<HexCoord>, priority: u8, assigned_units: Vec<UnitId> }`
     * `RelocateFieldHq { command_node_id: CommandNodeId, target_hex: HexCoord }`
   * **`OperationalPlan`:** `{ major_power_id: MajorPowerId, theater_command_id: CommandNodeId, role_id: RoleId, turn: u32, posture: OperationalPosture, objectives: Vec<GroundObjective>, notes: Option<String> }`.
   * **`AirWingObjective`:** `{ air_wing_id: AirWingId, directive: AirDirectiveKind, target_hex: HexCoord, radius_hexes: u8, rebase_to_airfield: Option<HexCoord> }`.
   * **`AirDirectivePlan`:** `{ major_power_id: MajorPowerId, command_node_id: CommandNodeId, role_id: RoleId, turn: u32, directives: Vec<AirWingObjective>, notes: Option<String> }`.
   * **`NavalObjective`** (tagged `kind`):
     * `PatrolOrMove { task_force_id: TaskForceId, target_hex: HexCoord }`
     * `ConvoyMission { task_force_id: TaskForceId, route_id: ConvoyRouteId, mission: ConvoyMissionKind }`
     * `NavalStrike { task_force_id: TaskForceId, target_hex: HexCoord }`
     * `AmphibiousLanding { task_force_id: TaskForceId, unit_id: UnitId, target_hex: HexCoord }`
     * `AssembleFleet { port_hex: HexCoord, ship_ids: Vec<ShipId>, sea_hex: HexCoord, owner_nation: NationId }`
     * `ReturnToPort { task_force_id: TaskForceId, port_hex: HexCoord }`
   * **`NavalMissionPlan`:** `{ major_power_id: MajorPowerId, command_node_id: CommandNodeId, role_id: RoleId, turn: u32, missions: Vec<NavalObjective>, notes: Option<String> }`.
   * **`TheaterPlanBundle`:** `{ operational: Option<OperationalPlan>, air: Option<AirDirectivePlan>, naval: Option<NavalMissionPlan> }`.
3. **Stage 2a Own-Side Delta Summary DTO (`RSK-072`, `RSK-125`):**
   * **`Stage2aDeltaSummary`:** `{ major_power_id: MajorPowerId, turn: u32, committed_action_count: u32, economy_before: PowerEconomyView, economy_after: PowerEconomyView, fuel_delta: SafeI64, manpower_delta: SafeI64, available_ic_delta: SafeI64, material_deltas: BTreeMap<MaterialId, SafeI64>, unlocked_tech_tier_changes: BTreeMap<TechTrackId, u8>, newly_queued_production_count: u32, belligerent_changed_to_true: Vec<NationId>, resolved_pending_decisions: Vec<EventId> }`. Contains strictly own-side economy, tech, queue, and diplomatic delta fields — zero map hexes, visibility masks, or enemy data (`CINV-2`).
4. **`TacticalExecutor` Request / Response DTOs (`RSK-037`, `RSK-059`, `RSK-105`):**
   * **`FallbackPolicyMode`:** `Hold | RepeatPriorPlan` (`snake_case`).
   * **`DegradedObjectiveReason`** (`SCREAMING_SNAKE_CASE`): `OutOfSubtree | ForeignOwner | EntityNotFound | OutOfBounds | InvalidSpatialTarget | DuplicateAssignment | DomainNotSupported | ValidationRejected | UnreachableTarget | PlanOwnershipRejected`.
   * **`DegradedObjectiveNote`:** `{ domain: TacticalDomain, objective_index: u32, reason: DegradedObjectiveReason }`, where `TacticalDomain` is `Ground | Air | Naval`.
   * **`TacticalExecuteRequest`:** `{ match_seed: MatchSeedHex, major_power_id: MajorPowerId, role_id: RoleId, theater_command_id: CommandNodeId, plan: TheaterPlanBundle, fallback_mode: FallbackPolicyMode, prior_plan: Option<TheaterPlanBundle> }`.
   * **`TacticalExecuteResponse`:** `{ applied_actions: Vec<TurnAction>, events: Vec<FilteredDomainEvent>, combat_reports: Vec<CombatReport>, fallback_used: bool, degraded_objectives: Vec<DegradedObjectiveNote>, visibility_expanded: bool, ai_steps_executed: u32, final_state_hash: DigestHex }`.
5. **Shared `EngineTransport` Wire Envelope (`RSK-037`, `RSK-087`, `RSK-125`, `RSK-126`, `REV-075`):**
   * **`ScenarioLoadSource`** (tagged `kind`):
     * `DirectoryPath { path: String }` — native `stdio-host` only (`scenario_schema::load_from_dir`); rejected with `EngineTransportErrorCode::UnsupportedOperation` on `wasm32`.
     * `OpenHexArchiveBase64 { openhex_base64: String }` — target-agnostic RFC 4648 base64-encoded `.openhex` zip archive decoded under `MAX_OPENHEX_BASE64_DECODED_BYTES` and loaded via `scenario_schema::load_from_zip_bytes` (never deserializing raw `ScenarioBundle`; `REV-075`, `RSK-128`).
   * **`TurnExecutionStageWire`:** `TurnStart | Stage2Strategic | LiveExecution` (`snake_case`, lossless 1:1 mirror of `fog_of_war::TurnExecutionStage`).
   * **`EngineStateSummary`:** `{ turn: u32, active_side: PlayableSide, active_side_id: SideId, active_power: MajorPowerId, victor: Option<PlayableSide>, stage: TurnExecutionStageWire, state_hash: DigestHex, role_topology: RoleTopology }`.
   * **`ApplyActionWireResult`:** `{ events: Vec<FilteredDomainEvent>, combat_reports: Vec<CombatReport>, visibility_expanded: bool, state_hash: DigestHex }`.
   * **`EndTurnWireResult`:** `{ completed_turn: u32, completed_power: MajorPowerId, completed_side_id: SideId, transient_reveals_cleared: bool, turn_event_log: TurnEventLog, combat_reports: CombatReportLog, next_turn: u32, next_active_side: PlayableSide, next_active_power: MajorPowerId, state_hash: DigestHex }`.
   * **`EngineTransportErrorCode`** (`SCREAMING_SNAKE_CASE`): `AbiMismatch | MatchNotInitialized | InvalidRequest | FramingLimitExceeded | ScenarioLoadFailed | UnsupportedOperation | ValidationFailed | EngineError | TacticalError`.
   * **`EngineTransportError`:** `{ code: EngineTransportErrorCode, validation_error: Option<ValidationError>, fow_error_code: Option<FowErrorCode>, message: String }` (strictly static non-reflecting templates, zero untrusted payload echo).
   * **`EngineTransportRequest`** (tagged `op`, `snake_case`, `deny_unknown_fields`):
     * `AbiVersion`
     * `InitMatch { abi_version: String, source: ScenarioLoadSource, match_seed: MatchSeedHex }`
     * `GetStateSummary`
     * `GetFowView { side_id: Option<SideId> }`
     * `GetTheaterFowSlice { side_id: Option<SideId>, major_power_id: MajorPowerId, theater_node_id: CommandNodeId, ao_margin_hexes: Option<u8> }`
     * `GetRenderSlice { side_id: Option<SideId>, viewport: HexRect }`
     * `GetTurnLogs { side_id: Option<SideId> }`
     * `BeginStage2`
     * `GetStage2DeltaSummary`
     * `FinishStage2`
     * `ValidateAction { action: TurnAction }`
     * `ApplyAction { action: TurnAction }`
     * `ExecuteTheaterPlan { request: TacticalExecuteRequest }`
     * `EndTurn`
     * `Shutdown`
   * **`EngineTransportResponse`** (tagged `kind`, `snake_case`, `deny_unknown_fields`):
     * `AbiVersion { abi_version: String }`
     * `StateSummary { summary: EngineStateSummary }`
     * `FowView { view: FowView }`
     * `TheaterFowSlice { slice: TheaterFowSlice }`
     * `RenderSlice { slice: RenderSlice }`
     * `TurnLogs { turn_event_log: TurnEventLog, combat_reports: CombatReportLog }`
     * `Stage2Started { summary: EngineStateSummary }`
     * `Stage2Delta { delta: Stage2aDeltaSummary }`
     * `Stage2Finished { view: FowView, delta: Stage2aDeltaSummary }`
     * `ValidationOk`
     * `ActionApplied { result: ApplyActionWireResult }`
     * `TheaterPlanExecuted { result: TacticalExecuteResponse }`
     * `TurnEnded { result: EndTurnWireResult }`
     * `ShutdownAck`
     * `Error { error: EngineTransportError }`

#### 2.2.3 Public Rust Error Taxonomy & Entry Points

* **`TacticalErrorCode`** (`SCREAMING_SNAKE_CASE`): `InvalidScope | StageViolation | MatchEnded | Fow(FowErrorCode) | IntegerOverflow | SerializationError | InvalidBase64 | FramingLimitExceeded`.
* **`TacticalError`:** `#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]` exposing `pub code: TacticalErrorCode` and `pub message: &'static str`.
* **Swappable Trait & Default Executor:**
  * `pub trait TacticalExecutor { fn execute_theater_plan<E: SimulationEngine>(&self, engine: &mut E, request: &TacticalExecuteRequest) -> Result<TacticalExecuteResponse, TacticalError>; }`
  * `#[derive(Debug, Clone, Copy, Default)] pub struct DeterministicTacticalExecutor;` implementing `TacticalExecutor`.
* **Public Planning, Validation & Stage 2a Helpers:**
  * `pub fn validate_theater_plan_bundle(view: &FowView, scenario: &StaticScenario, request: &TacticalExecuteRequest) -> Result<ValidatedTheaterPlan, TacticalError>` — validates root `theater_command_id`, collects command subtree, filters/degrades out-of-subtree or invalid-target objectives uniformly across `OperationalPlan`, `AirDirectivePlan`, and `NavalMissionPlan` (`RSK-105`), and resolves `FallbackPolicyMode` (`Hold` / `RepeatPriorPlan`, `RSK-059`).
  * `pub fn find_bounded_land_path(view: &FowView, scenario: &StaticScenario, unit_id: &UnitId, goal: HexCoord) -> Option<Vec<HexCoord>>` — movement-range-bounded clockwise 6-neighbor A* returning the best legal `MoveUnit` path (moving toward `goal` even when `goal` exceeds current-turn MP by selecting the closest reachable legal hex along a bounded strategic guide; `RSK-018`, `RSK-059`, `RSK-133`).
  * `pub fn find_bounded_sea_path(view: &FowView, scenario: &StaticScenario, task_force_id: &TaskForceId, goal: HexCoord) -> Option<Vec<HexCoord>>` — movement-range-bounded clockwise 6-neighbor sea A* (`cost = 1` per sea hex).
  * `pub fn compute_stage2a_delta_summary(before: &FowView, after: &Stage2ValidationView, active_power: &MajorPowerId, committed_action_count: u32) -> Result<Stage2aDeltaSummary, TacticalError>` — pure own-side Stage 2a delta projection (`RSK-072`, `CINV-2`).
  * `pub fn decode_openhex_base64(encoded: &str) -> Result<Vec<u8>, TacticalError>` — pure-Rust zero-dependency strict RFC 4648 base64 decoder bounded by `MAX_OPENHEX_BASE64_DECODED_BYTES`.
* **Generic Transport Host & Native Stdio Binary:**
  * `pub struct EngineTransportHost<E: SimulationEngine>` — stateful transport dispatcher handling `EngineTransportRequest -> EngineTransportResponse` with `InitMatch` `PROTOCOL_ABI_VERSION` enforcement, Stage 2a baseline snapshot tracking, live `ValidateAction`/`ApplyAction`/`ExecuteTheaterPlan`/`EndTurn` dispatch, and `from_engine(engine: E) -> Self` constructor for embedding/testing with `GroundSliceEngine`, `fog_of_war::testkit::ReferenceEngine`, or future `turn_engine`.
  * `#[cfg(feature = "stdio-host")] pub fn run_stdio_host<R: std::io::BufRead, W: std::io::Write>(reader: R, writer: W) -> Result<(), std::io::Error>` — bounded-line (`MAX_STDIO_LINE_BYTES`) JSON-lines loop driving `EngineTransportHost<GroundSliceEngine>`, invoked by thin `src/bin/open_hex_stdio_host.rs` (`open-hex-stdio-host`, supporting `--abi-version` and default stdin/stdout framing; `RSK-088`).

### 2.3 Detailed Behavioral Contracts & Deterministic Rules

#### 2.3.1 Rust-Side Command-Subtree Validation & `FallbackPolicy` (`RSK-059`, `RSK-105`)

1. **Root Scope Check:** Before any unit acts, verify `engine.victor().is_none()` (`MatchEnded`), `engine.stage() != TurnExecutionStage::Stage2Strategic` (`StageViolation`), `request.major_power_id == *engine.active_power()`, and `request.theater_command_id` exists in `view.friendly_command_nodes` with `node.major_power_id == request.major_power_id` and `matches!(node.kind, CommandNodeKind::TheaterBranchCommand)` (failing closed with `TacticalErrorCode::InvalidScope` and zero mutation if the root request scope itself is invalid).
2. **Subtree Derivation:** Build `subtree_nodes: BTreeSet<CommandNodeId>` containing `theater_command_id` plus every node in `view.friendly_command_nodes` whose ancestor chain reaches `theater_command_id` (`FieldHq` children). An entity belongs to the subtree iff it exists in `view`'s friendly entity map, is controlled by `active_power`, and its `command_node_id` is in `subtree_nodes`.
3. **Uniform Plan Sanitization (`RSK-105`):**
   * Reject any sub-plan whose `major_power_id != request.major_power_id`, `role_id != request.role_id`, `turn != view.turn`, `theater_command_id`/`command_node_id != request.theater_command_id`, `objectives/directives/missions.len() > MAX_PLAN_OBJECTIVES`, or `notes` exceeding `MAX_PLAN_NOTES_BYTES` (marking `PlanOwnershipRejected` and triggering fallback for that sub-plan).
   * For every individual objective in `OperationalPlan`, `AirDirectivePlan`, and `NavalMissionPlan`: verify every referenced `UnitId`, `CommandNodeId`, `AirWingId`, `TaskForceId`, and `ShipId` exists in `view` and is attached to `subtree_nodes` (`EntityNotFound` / `ForeignOwner` / `OutOfSubtree`), every `HexCoord` is in scenario bounds (`OutOfBounds`), no entity is double-assigned within the same sub-plan (`DuplicateAssignment`), and domain spatial constraints hold:
     * `OperationalPlan`: land target hexes; `RelocateFieldHq` target node must be an active `FieldHq` in `subtree_nodes`.
     * `AirDirectivePlan`: optional `rebase_to_airfield` must be an in-bounds friendly-access airfield hex; non-`StandDown` directive target must satisfy `scenario.is_hex_in_airfield_range(effective_airfield, target_hex, air_stats.range_hexes)` (`RSK-048`, checking against the wing's `EffectiveAirStats` at `refit_tier`).
     * `NavalMissionPlan`: `PatrolOrMove`/`NavalStrike` targets must be sea hexes; `ConvoyMission` checks `route_id` exists in `scenario.convoy_routes()` and (for `Raid`/`Escort`) that the task force's sea zone intersects or is adjacent to `scenario.convoy_route_sea_zones(route_id)` via `scenario.are_sea_zones_adjacent` (`RSK-048`); `AssembleFleet` checks `port_hex` has `port_level > 0`, `sea_hex` is sea and adjacent to `port_hex` via `scenario.port_adjacent_sea_zones` (`RSK-048`), and every `ship_id` belongs to `subtree_nodes` at `port_hex`; `ReturnToPort` checks `port_hex` is a friendly-access port hex; `AmphibiousLanding` checks `unit_id` is `Embarked` on `task_force_id` and `target_hex` is a coastal land hex adjacent to sea.
   * Any failing objective is stripped and logged as a `DegradedObjectiveNote` without aborting valid sibling objectives; if an entire sub-plan fails root/ownership verification (or yields zero valid objectives when objectives were requested), `FallbackPolicy` activates (`fallback_used = true`).
4. **Always-Legal `FallbackPolicy` (`RSK-059`):**
   * If `fallback_mode == FallbackPolicyMode::RepeatPriorPlan` and `prior_plan` is `Some(prior)`, run the exact same subtree ownership and current-`FowView` sanitization against `prior` (accepting `prior.turn <= view.turn`, ignoring stale turn stamps while enforcing all current-`FowView` entity/hex/spatial checks). Valid surviving objectives execute normally; every invalid prior objective degrades deterministically to `Hold` with a `DegradedObjectiveNote`.
   * If `fallback_mode == FallbackPolicyMode::Hold` or zero valid objectives survive `RepeatPriorPlan`, synthesize a deterministic legal `Hold` plan: entrench idle eligible subtree land ground units (`!has_acted`, `movement_points_remaining > 0`, `entrenchment < MAX_ENTRENCHMENT`) in ascending `UnitId` order, validating every action via `engine.validate_action` so fallback NEVER fails or mutates illegally.

#### 2.3.2 Movement-Range-Bounded Clockwise 6-Neighbor A* & Bounded Strategic Guidance (`RSK-018`, `RSK-059`, `RSK-133`)

1. **Clockwise 6-Neighbor Expansion Order:** Every A* expansion iterates `odd_q_neighbors(current_coord)` in fixed clockwise order `[HexDir::N, HexDir::NE, HexDir::SE, HexDir::S, HexDir::SW, HexDir::NW]`.
2. **Exact Cost & Admissible Heuristic (`RSK-133`):**
   * Land step cost reads `ground_and_supply::step_movement_cost_visible(&validation_view, scenario, from_id, to_id)` verbatim (skipping out-of-bounds, sea, or inaccessible diplomatic territory per `GroundActionValidator::MoveUnit` rules).
   * Admissible heuristic: `h_score = hex_distance(coord, goal) * u32::from(MIN_LAND_STEP_COST)` (`MIN_LAND_STEP_COST = 1`, guaranteed `<=` true shortest path cost because every valid land step costs `>= 1` MP).
   * Sea step cost is `1` per in-bounds sea hex (excluding spotted non-friendly task forces on intermediate steps) with admissible heuristic `h_score = hex_distance(coord, goal)`.
3. **Strict `<` Relaxation & Canonical Tie-Breaking (`RSK-018`, `RSK-059`):**
   * Min-heap pops smallest `(f_score: u32, h_score: u32, hex_id: HexId)` (using exact stale-pop skip when `g_score` no longer matches `best_g[hex_id]`).
   * Relax neighbor `v` iff `tentative_g < best_g[v]` (strict `<`) and `tentative_g <= u32::from(unit.movement_points_remaining)` (movement-range-bounded!).
   * Respect `FowView` legality during expansion: never expand *past* a hex where `view.is_hex_in_spotted_enemy_zoc(scenario, hex_id, active_power)` is `true` (entering spotted enemy ZOC may terminate movement but cannot continue); allow expanding *through* friendly-access-occupied hexes (never selecting a friendly-occupied hex as the terminal destination); skip spotted non-friendly-occupied hexes and same-side non-belligerent-occupied hexes; enforce mechanized fuel budget `move_fuel_cost(stats.fuel_use, tentative_g, stats.movement_points) <= available_fuel`.
4. **Multi-Turn Goal Progress via Bounded Strategic Guidance (`RSK-059`):**
   * If `goal` is directly reachable as a legal terminal hex within `unit.movement_points_remaining`, reconstruct the exact shortest path to `goal`.
   * If `goal` is beyond current-turn MP (or occupied by an enemy to approach), run an optional bounded strategic distance guide from `start` toward `goal` capped strictly at `hex_distance(start, hex) <= u32::from(MAX_STRATEGIC_RADIUS_HEXES)` and `MAX_STRATEGIC_SEARCH_NODES = 512` expanded nodes (using terrain + road/rail base costs without full-map searches, cached per `(theater_command_id, goal)` during the theater turn), and pick the legal reachable terminal hex inside the movement-range A* frontier minimizing `(strategic_distance_to_goal, hex_distance(hex, goal), g_score, hex_id)` (never returning a 0-step path if progress is possible).

#### 2.3.3 Live Unit-by-Unit Execution, Combined-Arms Sequencing, FoW Adaptation & `AiRngKey` (`RSK-043`, `RSK-066`, `RSK-122`)

1. **Isolated `AiRngKey` Stream (`RSK-043`, `RSK-122`):** Instantiate a local step counter `ai_step_seq: u64 = 0` per `execute_theater_plan` call. Whenever a tie-break among equally scored tactical choices invokes randomness (only when deterministic primary/secondary scores tie), draw via `sim_core::AiRngKey { match_seed, turn, major_power_id, role_id, ai_step_seq, draw_idx }` and increment `ai_step_seq` via `checked_add(1)`. Never read `WorldState::action_seq` or call `SimRngKey`.
2. **Canonical Live Execution Order:**
   * **Phase A — Air Directives (`AirDirectivePlan`):** Sort valid directives ascending by `AirWingId`. For each directive: if `rebase_to_airfield` differs from current `airfield_hex`, validate and apply `NavalAirAction::RebaseAirWing`; then validate and apply `NavalAirAction::SetAirDirective`. On `ValidationErrorCode::DomainNotSupported` (such as land-only `GroundSliceEngine`), record `DegradedObjectiveNote { domain: Air, reason: DomainNotSupported }` without failing the turn.
   * **Phase B — Naval Missions (`NavalMissionPlan`):** Execute `AssembleFleet` objectives in objective index order, then task-force missions sorted ascending by `TaskForceId`: `ConvoyMission` -> `SetConvoyMission`; `PatrolOrMove` -> bounded sea A* + `MoveTaskForce`; `NavalStrike` -> move adjacent if needed + `NavalAttack`; `AmphibiousLanding` -> move adjacent sea hex if needed + `AmphibiousAssault`; `ReturnToPort` -> move adjacent to port + `DisbandTaskForce`. Validate every action via `engine.validate_action` before `engine.apply_action`; record `DomainNotSupported` / `ValidationRejected` cleanly as degraded notes.
   * **Phase C — Ground Combined-Arms Execution (`OperationalPlan`):**
     * Assign subtree land units (`!has_acted`) deterministically: explicit `assigned_units` on objectives (in `(priority DESC, objective_index ASC)` order) first, then remaining idle subtree units assigned to the highest-priority compatible objective by nearest `hex_distance` (lowest `UnitId` / lowest `objective_index` tie-break).
     * Execute assigned units in canonical order (units already adjacent to a valid hostile target in `Offensive`/`Balanced` posture execute combined-arms `AttackHex` before rear movers advance into cleared hexes, breaking ties by ascending `UnitId`).
     * Re-read fresh `engine.active_fow_view()?` immediately before each unit acts:
       * If adjacent to a hostile spotted target aligned with an `Offensive`/`Balanced` objective (on `target_hex` or blocking approach) and `validate_action(AttackHex)` succeeds, apply `AttackHex` (checking `attack_fuel_cost`).
       * Otherwise, compute `find_bounded_land_path` toward the objective's `target_hex` (or next unreached `AdvanceAxis` waypoint), validate via `engine.validate_action`, and apply `GroundAction::MoveUnit`.
       * **Live FoW Adaptation (`RSK-066`):** If `apply_action` returns `FilteredDomainEvent::SurpriseEncounter` or `ZocContact`, NEVER roll back or replay prior actions. Inspect the updated `engine.active_fow_view()?`: if the unit halted with `!has_acted` (e.g. spotted terminal ZOC) and an adjacent hostile target is legal in `Offensive`/`Balanced` posture, issue a legal follow-up `AttackHex`; otherwise proceed to the next unit, which immediately sees the newly revealed enemy in `active_fow_view()`.
       * If the unit is on its `HoldHex` target (or `Hold` posture) with `!has_acted`, `movement_points_remaining > 0`, and `entrenchment < MAX_ENTRENCHMENT`, validate and apply `GroundAction::EntrenchUnit`.
   * **Phase D — Field HQ Positioning:** Relocate each active subtree `FieldHq` **at most once per turn** (ascending `CommandNodeId`, honoring Cut 4's per-turn AI planner convention): explicit `RelocateFieldHq` objectives first, then automatic support positioning moving an HQ that is > `FIELD_HQ_COMMAND_RANGE_HEXES` (5) from its commanded ground units' integer centroid toward the nearest safe friendly-access, non-spotted-ZOC land hex within `FIELD_HQ_MOVE_RANGE_HEXES` (6) via `validate_action` + `apply_action` (`GroundAction::MoveFieldHq`).
3. **Committed-Only Action Log (`RSK-066`):** Push a `TurnAction` into `TacticalExecuteResponse::applied_actions` strictly after `engine.apply_action(&action)` returns `Ok(result)`. Aggregate `result.events`, `result.combat_reports`, and `visibility_expanded |= result.visibility_expanded`, and stamp `final_state_hash = engine.state_hash().into()`.

#### 2.3.4 Stage 2a Own-Side Delta Summary & `EngineTransportHost` Protocol (`RSK-072`, `RSK-087`, `RSK-125`, `RSK-126`)

1. **`compute_stage2a_delta_summary`:** Reads strictly `before.economy` / `before.diplomacy` and `after.as_fow_view().economy` / `after.as_fow_view().diplomacy` for `active_power`:
   * Computes checked `SafeI64` deltas for `fuel`, `manpower`, `available_ic`, and every `MaterialId` key in `before ∪ after` with non-zero change (`material_deltas` omits zero-delta entries).
   * Records `unlocked_tech_tier_changes` strictly for tracks whose tier increased.
   * Records `newly_queued_production_count = after_queue.len().saturating_sub(before_queue.len()) as u32`.
   * Records `belligerent_changed_to_true` (ascending `NationId`) for nations that transitioned `belligerent: false -> true`, and `resolved_pending_decisions` (ascending `EventId`) for own-side pending decisions present in `before` and absent in `after`.
   * Never reads `hexes`, `spotted_*`, or enemy fields (`CINV-2`).
2. **`EngineTransportHost<E>` & `open-hex-stdio-host` Framing:**
   * `AbiVersion` succeeds before or after `InitMatch`, returning `PROTOCOL_ABI_VERSION`.
   * `InitMatch` requires exact `request.abi_version == PROTOCOL_ABI_VERSION` (else returns `EngineTransportErrorCode::AbiMismatch` without loading the scenario), loads the scenario via `DirectoryPath` (native only) or `OpenHexArchiveBase64` (`decode_openhex_base64` -> `scenario_schema::load_from_zip_bytes`), initializes `GroundSliceEngine::from_scenario(loaded.bundle, match_seed.to_u64())`, resets any prior match session cleanly, and returns `EngineTransportResponse::StateSummary`.
   * Every match-scoped command invoked before `InitMatch` returns `EngineTransportErrorCode::MatchNotInitialized`.
   * `BeginStage2` snapshots the pre-Stage-2 `FowView` baseline and `stage2_committed_actions = 0` inside `EngineTransportHost`; `ApplyAction` during `Stage2Strategic` increments `stage2_committed_actions`; `GetStage2DeltaSummary` computes `Stage2aDeltaSummary` directly from `(baseline, engine.stage2_validation_view()?)` without projecting a new `FowView` (`RSK-072`); `FinishStage2` computes the final `Stage2aDeltaSummary` before calling `engine.finish_stage2()?` and returns both refreshed `FowView` and `Stage2aDeltaSummary`.
   * `run_stdio_host` reads bounded UTF-8 lines (`<= MAX_STDIO_LINE_BYTES`, rejecting oversized lines with `FramingLimitExceeded` and draining to the next `\n` without unbounded allocation), writes compact single-line JSON + `\n` + `flush()`, exits `0` on `Shutdown` or EOF, and never prints non-protocol logs to stdout.

#### 2.3.5 `crates/xtask` Codegen & Dual `PROTOCOL_ABI_VERSION` Sync (`RSK-079`, `RSK-125`, `RSK-126`)

* `crates/xtask` adds `tactical_executor = { path = "../tactical_executor", features = ["codegen"] }` and exports **21 root wire DTOs** (preserving all 12 Cut 1–3 root DTOs plus 9 Cut 5 root DTOs: `OperationalPlan`, `AirDirectivePlan`, `NavalMissionPlan`, `TheaterPlanBundle`, `Stage2aDeltaSummary`, `TacticalExecuteRequest`, `TacticalExecuteResponse`, `EngineTransportRequest`, `EngineTransportResponse`).
* `crates/xtask` preserves `write_generated(out_dir)` and `check_generated(out_dir)` scoped to `MANAGED_SUBDIRS = &["schemas", "ts"]`, and adds `write_rust_protocol_abi(path)` / `check_rust_protocol_abi(path)` (defaulting to `<workspace_root>/crates/tactical_executor/src/protocol_abi.rs`, enforcing symlink/reparse rejection and LF line endings) invoked by `cargo run -p xtask -- codegen` and `cargo run -p xtask -- check` (with optional `--rust-abi-file <path>` flag, skipped automatically when `--out-dir` targets a custom directory without `--rust-abi-file` so existing temp-dir CLI tests remain green).
* Existing `crates/xtask/tests/fog_of_war_codegen.rs` is migrated from exact-set equality to Cut 3 subset preservation (matching `sim_core_codegen.rs`), while a new `crates/xtask/tests/tactical_executor_codegen.rs` verifies the exact 21-root-DTO Cut 5 closure, Draft 2020-12 strict objects, zero `bigint`, ESM `.js` imports, and Rust/TS `PROTOCOL_ABI_VERSION` parity.

### 2.4 System Invariants

| Invariant ID | Upholds | Rule & Enforcement |
| :--- | :--- | :--- |
| **INV-1** | `CINV-1` | **Cross-Platform Determinism & Isolated AI RNG:** All A* pathfinding, objective prioritization, tie-breaking, and `AiRngKey` draws use pure integer math, clockwise 6-neighbor ordering, strict `<` relaxation with `(f_score, h_score, hex_id)` keys, and `BTreeMap`/`BTreeSet` iteration—never touching `WorldState::action_seq` or `SimRngKey`—producing bit-identical `applied_actions` and `WorldStateHash` across native `x86_64` and `wasm32-unknown-unknown` (`RSK-018`, `RSK-043`, `RSK-059`, `RSK-078`, `RSK-122`, `RSK-133`). |
| **INV-2** | `CINV-2` | **Fog-of-War & Own-Side Delta Isolation:** `tactical_executor` inspects strictly `FowView`, `Stage2ValidationView`, and `StaticScenario`; `compute_stage2a_delta_summary` exposes strictly own-side economic/tech/queue/diplomatic deltas with zero map/enemy visibility data; and `EngineTransportError` uses strictly non-reflecting static templates (`RSK-072`, `RSK-122`). |
| **INV-3** | `CINV-4` | **Pre-Validated Forward-Only Execution & Always-Legal Fallback:** Every emitted `TurnAction` passes `SimulationEngine::validate_action` before `apply_action`; only applied actions enter `applied_actions`; `SurpriseEncounter`/`ZocContact` resolves forward-only with zero Stage 3 rollback; and `FallbackPolicy` (`Hold` / `RepeatPriorPlan`) degrades invalid objectives deterministically to legal actions with zero errors (`RSK-059`, `RSK-066`). |
| **INV-4** | `CINV-6` | **Uniform Rust-Side Subtree Ownership Enforcement:** Every incoming `OperationalPlan`, `AirDirectivePlan`, and `NavalMissionPlan` DTO undergoes Rust-side `FowView` command-subtree and `active_power` ownership validation, preventing cross-theater or foreign entity orders and preserving `WorldState::verify_cinv6()` (`RSK-105`). |
| **INV-5** | Packaging / ABI | **WASM Isolation & Dual Rust/TS ABI Lockstep:** `codegen` (`schemars`, `ts-rs`), `stdio-host` (native binary), and `fog_of_war/testkit` (`[dev-dependencies]`) never leak into `wasm32-unknown-unknown` normal dependencies (`RSK-079`, `RSK-088`, `RSK-124`); `packages/protocol-types` stays `bigint`-free and byte-synced with `crates/tactical_executor/src/protocol_abi.rs` via `cargo run -p xtask -- check` (`RSK-125`, `RSK-126`). |
| **INV-6** | Brownfield | **Upstream Simulation Crate Preservation:** `crates/scenario_schema`, `crates/sim_core`, `crates/fog_of_war`, and `crates/ground_and_supply` undergo zero edits and zero test regressions. |

### 2.5 External Versions

No external HTTP/RPC APIs, third-party model SDKs, or net-new Cargo dependencies are introduced in Cut 5. The workspace runs on `rust-toolchain.toml` (`1.100.1`), `Node 22 LTS`, `pnpm@12.25.1`, and `typescript@6.0.3` (`packages/protocol-types`). `crates/tactical_executor` `[dependencies]` uses workspace-pinned `serde = { workspace = true }` (`1.0.229`), `serde_json = { workspace = true }` (`1.0.154`), `thiserror = { workspace = true }` (`2.0.21`), `scenario_schema`, `sim_core`, `fog_of_war`, `ground_and_supply`, and optional `schemars` (`1.2.3`) + `ts-rs` (`12.0.1`) strictly behind `codegen`; `[dev-dependencies]` adds `fog_of_war` (`features = ["testkit"]`); `[target.'cfg(target_arch = "wasm32")'.dev-dependencies]` uses `wasm-bindgen = { workspace = true }` (`=0.2.130`) and `wasm-bindgen-test = { workspace = true }` (`0.3.80`).

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* `crates/tactical_executor` library crate (workspace `members` and `default-members`) implementing §§2.2–2.3, including optional `codegen` feature and native `open-hex-stdio-host` binary gated behind `required-features = ["stdio-host"]`.
* `crates/xtask` extension adding the 9 Cut 5 root wire DTOs (21 total) and dual Rust/TS `PROTOCOL_ABI_VERSION` emission and drift checking (`crates/tactical_executor/src/protocol_abi.rs` + `packages/protocol-types/generated/**`).

### 3.2 Explicit Non-Goals

* **No LLM prompts, memory banks, or HTTP proxy (`RSK-038`):** Prompt assembly, token packing, memory compaction, provider retries, and the `127.0.0.1` Node launcher/proxy live strictly in Cuts 6–7 (`agent_prompts_and_memory`, `llm_orchestrator`).
* **No full-nation strategic AI (`RSK-036`):** Economy/R&D/diplomacy/production planning and full-turn strategic `FallbackPolicy` live strictly in Cut 13 (`standard_ai`), which will reuse `TacticalExecutor`.
* **No `wasm-bindgen` browser facade (`RSK-037`):** Browser/Node WASM bindings live strictly in Cut 14 (`wasm_bridge`), reusing `tactical_executor`'s `EngineTransport` wire DTOs and `PROTOCOL_ABI_VERSION`.
* **No `stdio-host` supervisor timeouts or Node process spawning (`RSK-131`, `RSK-144`):** Child-process path discovery, per-request watchdog timeouts, and parent-exit cleanup live in Cut 7 `llm_orchestrator`'s Node `EngineTransport`.
* **No direct hex-level LLM tactical execution in v1:** Only the swappable `TacticalExecutor` trait and deterministic CPU implementation ship in v1.

### 3.3 Deferred Options

| Option | Decision | Rationale / Revisit Path |
| :--- | :--- | :--- |
| Full-map flow-field / Dijkstra tactical pathfinding | Rejected (`RSK-018`) | Movement-range-bounded A* + `MAX_STRATEGIC_SEARCH_NODES = 512` bounded guidance runs in microseconds per unit and scales independently of global map size; can tune ceilings later if multi-continent scenarios require deeper strategic corridors. |
| External `base64` crate dependency for `OpenHexArchiveBase64` | Deferred / Avoided | A ~50-line strict RFC 4648 pure-Rust decoder with pre-allocation size cap avoids adding a net-new Cargo dependency while staying panic-free on `wasm32`. |
| Multi-turn end-to-end naval/air combat soak tests | Deferred to Cut 11 (`RSK-070`, `RSK-095`) | Cut 5 verifies naval/air tactical planning and spatial predicates against `fog_of_war::testkit::ReferenceEngine`; full multi-domain combat soaks run once `naval_and_air_ops` and `turn_engine` land. |
| LLM-backed `TacticalExecutor` implementation | Deferred post-v1 | Swappable `TacticalExecutor` trait and wire `TacticalExecuteRequest`/`Response` DTOs keep post-v1 pluggability intact without runtime LLM coupling in Cut 5. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `Cargo.toml` workspace membership for `crates/tactical_executor` | unit, linter |
| [ ] | `crates/tactical_executor` canonical Stage 3 plan, `Stage2aDeltaSummary`, `TacticalExecutor`, and `EngineTransport` wire DTOs (`codegen`-gated) | unit, linter |
| [ ] | `crates/tactical_executor` Rust-side subtree ownership validator and `FallbackPolicy` (`Hold` / `RepeatPriorPlan`) | unit, linter |
| [ ] | `crates/tactical_executor` movement-range-bounded clockwise 6-neighbor A* (land + sea + bounded strategic guidance) and `AiRngKey` tie-breaking | unit, linter |
| [ ] | `crates/tactical_executor` `TacticalExecutor` trait and `DeterministicTacticalExecutor` (ground combined-arms, FoW adaptation, Field HQ positioning, naval/air spatial execution) | unit, linter |
| [ ] | `crates/tactical_executor` `compute_stage2a_delta_summary`, `EngineTransportHost`, and feature-gated `open-hex-stdio-host` binary (`stdio-host`) | unit, linter |
| [ ] | `crates/xtask` 21-root-DTO codegen + dual Rust/TS `PROTOCOL_ABI_VERSION` sync and regenerated `packages/protocol-types/generated/` | unit, linter |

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
| **INV-5** | `linter` | Deterministic Assertion |
| **INV-6** | `linter` | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **Native Unit & Integration Tests (`tactical_executor`):**
   * `cargo test -p tactical_executor` — covers wire DTO serde/strict-field round-trips & `MatchSeedHex`, `compute_stage2a_delta_summary` (own-side deltas + zero FoW leak), Rust-side command-subtree ownership enforcement across `OperationalPlan`/`AirDirectivePlan`/`NavalMissionPlan`, `FallbackPolicy` (`Hold` + `RepeatPriorPlan` current-`FowView` degradation), clockwise 6-neighbor A* tie-breaking / strict `<` relaxation / `step_movement_cost_visible` parity / bounded `MAX_STRATEGIC_SEARCH_NODES` guidance / sea A*, `DeterministicTacticalExecutor` live unit-by-unit execution over `GroundSliceEngine` (combined-arms attacks, `SurpriseEncounter`/`ZocContact` zero-rollback live adaptation, at-most-once-per-turn `FieldHq` repositioning, `AiRngKey` isolation from `WorldState::action_seq`), naval/air planning and `StaticScenario` airfield/port/convoy/sea-zone spatial predicates verified against `fog_of_war::testkit::ReferenceEngine` (and graceful `DomainNotSupported` degradation on `GroundSliceEngine`), and `EngineTransportHost` framing/handshake/lifecycle tests.
   * `cargo test -p tactical_executor --features stdio-host` (`RSK-124`) — spawns the compiled `open-hex-stdio-host` binary end-to-end over stdin/stdout verifying `abi_version` handshake, `AbiMismatch` rejection, `InitMatch` via both `DirectoryPath` and `OpenHexArchiveBase64`, Stage 2 `BeginStage2`/`GetStage2DeltaSummary`/`FinishStage2`, live `ValidateAction`/`ApplyAction`/`ExecuteTheaterPlan`/`EndTurn`, oversized-line `FramingLimitExceeded` recovery, and clean `Shutdown` exit `0`.
2. **WebAssembly Parity & Dependency Isolation:**
   * `cargo check --target wasm32-unknown-unknown -p tactical_executor`
   * `cargo test --target wasm32-unknown-unknown -p tactical_executor --test wasm_parity` — asserts bit-identical `applied_actions`, `WorldStateHash`, A* paths, and `EngineTransportHost` `.openhex` base64 execution between native and `wasm32-unknown-unknown` on Node 22 LTS.
   * `cargo tree --target wasm32-unknown-unknown -e normal -f "{p} {f}" -p tactical_executor` — asserts zero `schemars`, `ts-rs`, `fog_of_war/testkit`, or `stdio-host` leakage into `wasm32` production dependencies.
3. **Codegen, TypeScript & Upstream Preservation:**
   * `cargo run -p xtask -- check` — asserts all 21 root JSON Schemas, TypeScript DTOs, `ts/protocol_abi.ts`, and `crates/tactical_executor/src/protocol_abi.rs` are byte-identical and `bigint`-free.
   * `cargo test -p xtask` (including `tactical_executor_codegen` and Windows NTFS junction checks) and `pnpm --filter @open-hex/protocol-types run build` (`tsc 6.0.3` clean compilation + Node 22 ESM import check).
   * `cargo fmt --all -- --check`, `cargo clippy -p tactical_executor --all-targets -- -D warnings`, `cargo clippy -p tactical_executor --features stdio-host --all-targets -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p tactical_executor -- -D warnings`, `cargo clippy -p xtask --all-targets -- -D warnings`, `cargo test` (workspace `default-members`), and `cargo test -p scenario_schema --features cli`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
