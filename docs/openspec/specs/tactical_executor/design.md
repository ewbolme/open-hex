---
sdd_cut_archetype: module
sdd_spec_id: SPEC-tactical_executor
sdd_level: COMPONENT
sdd_implements: tactical_executor
sdd_impl_status: VERIFIED
---

# `tactical_executor` Technical Design Specification

## 1. Overview, Problem Statement & Measurable Goals

### 1.1 Overview

`crates/tactical_executor` is the pure-Rust tactical execution layer, canonical Stage 2a delta / Stage 3 plan / `EngineTransport` wire Data Transfer Object (DTO) source of truth, and Cuts 1–7 native JSON-lines stdio engine host for Open-Hex (while Stage 2 strategic orders reuse `sim_core::TurnAction` directly; see §§3.2–3.3). Sitting above `crates/sim_core`, `crates/fog_of_war`, and `crates/ground_and_supply`, it decouples high-level theater planning from hex-level simulation via a swappable `TacticalExecutor` trait, enforces Rust-side command-subtree ownership validation and always-legal `FallbackPolicy` degradation, executes validated theater plans live under Fog of War (FoW) with bounded pathfinding and isolated AI pseudorandom number generator (PRNG) streams, exports JSON Schemas, TypeScript DTOs, and dual-emitted `PROTOCOL_ABI_VERSION` Application Binary Interface (ABI) fingerprints via `crates/xtask` into `packages/protocol-types`, and provides the feature-gated `open-hex-stdio-host` binary sharing the `EngineTransport` envelope with Cut 14 `wasm_bridge`.

### 1.2 Problem Statement

With `scenario_schema`, `sim_core`, `fog_of_war`, and `ground_and_supply` verified, Open-Hex can run deterministic land turns in Rust, but TypeScript Cuts 6–7 (`agent_prompts_and_memory`, `llm_orchestrator`) lack a shared cross-language wire ABI in `packages/protocol-types`, a FoW-safe deterministic theater execution bridge in Rust, and a native Cuts 1–7 stdio host process before `wasm_bridge` lands at Cut 14. Pinning all three contracts in `tactical_executor` now establishes the single ABI and swappable tactical execution seam reused verbatim by `llm_orchestrator`, `standard_ai`, and `wasm_bridge`.

### 1.3 Measurable Goals

| Goal ID | Measurable Target |
| :--- | :--- |
| **G-1** | `crates/tactical_executor` defines canonical `bigint`-free Rust wire DTOs (§2.2.2) for Stage 3 plans, Stage 2a own-side deltas, `TacticalExecutor` requests/responses, and `EngineTransport` envelopes (with Stage 2 strategic actions reusing `sim_core::TurnAction`), exported by `crates/xtask` into `packages/protocol-types` alongside dual-emitted Rust/TS `PROTOCOL_ABI_VERSION` passing `cargo run -p xtask -- check` and TypeScript compilation. |
| **G-2** | Rust-side `RoleTopology` and `FowView` subtree validation (§2.3.1) uniformly inspects all incoming `OperationalPlan`, `AirDirectivePlan`, and `NavalMissionPlan` DTOs, rejecting invalid root scopes fail-closed and degrading out-of-subtree, foreign, out-of-bounds, or invalid spatial targets; domain-isolated `FallbackPolicy` (`Hold` / `RepeatPriorPlan`) recovers gracefully with zero errors. |
| **G-3** | `DeterministicTacticalExecutor` executes validated ground theater plans live unit-by-unit (§2.3.3) via FoW-bounded land A* and goal-centered bounded strategic guidance (§2.3.2), adapting live to FoW reveals with zero Stage 3 rollback, combined-arms sequencing, at-most-once Field HQ positioning, and `AiRngKey`-isolated tie-breaking. |
| **G-4** | `DeterministicTacticalExecutor` executes validated air and naval directives using `StaticScenario` spatial predicates and bounded sea A* (§§2.3.1–2.3.3), verified end-to-end against `fog_of_war::testkit::ReferenceEngine`'s 6 supported naval/air actions (`AssembleTaskForce`, `DisbandTaskForce`, `MoveTaskForce`, `SetConvoyMission`, `RebaseAirWing`, `SetAirDirective`), while testing `EmbarkGroundUnit`, `DisembarkGroundUnit`, `NavalAttack`, and `AmphibiousAssault` planning, bounded sea approach, and clean `ValidationRejected`/`DomainNotSupported` degradation. |
| **G-5** | `compute_stage2a_delta_summary` (§2.3.4) derives strictly own-side economic, resource, research, production-queue, belligerency, and decision deltas from `(before: &FowView, after: &Stage2ValidationView)` with zero map-visibility or enemy-state leakage (Core Invariant 2, `CINV-2`). |
| **G-6** | Generic `EngineTransportHost` and the feature-gated native JSON-lines `open-hex-stdio-host` binary (§2.3.4) enforce `PROTOCOL_ABI_VERSION`, atomic scenario loading, framing caps, and non-reflecting errors while keeping the core library cleanly compilable to `wasm32-unknown-unknown` with bit-identical execution hashes and zero `codegen`/`testkit`/`stdio-host` leakage. |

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

`crates/tactical_executor` adds **zero** modifications to `crates/scenario_schema`, `crates/sim_core`, `crates/fog_of_war`, or `crates/ground_and_supply` (see §2.5 and `INV-5`/`INV-6` for workspace packaging and feature-isolation rules). Note on staff-cycle stages and build cuts: Open-Hex's staff cycle runs Stage 2a (Civilian/Intelligence) and Stage 2b (High Command) during `TurnExecutionStage::Stage2Strategic`—hence `Stage2aDeltaSummary`—before Stage 3 theater plans execute during `TurnExecutionStage::LiveExecution`; numbered `Cut` milestones (`Cut 1`–`Cut 15`) denote the repository's sequential vertical build slices, with Cuts 1–7 exercising the land slice over `open-hex-stdio-host` before browser/Node `wasm_bridge` lands at Cut 14.

* **Upstream Traceability & Citations:** `tactical_executor` introduces a direct acyclic dependency on `scenario_schema` (required by `REV-075` and `RSK-128` for `.openhex` loading; tracked for upstream `architecture_brief.md` synchronization). Throughout this document, `RSK-*` denotes risk-register items and `REV-*` denotes spec/architecture review findings.

### 2.2 Public Rust API, Constants & Canonical Wire DTOs (`crates/tactical_executor`)

#### 2.2.1 Crate Constants & `PROTOCOL_ABI_VERSION`

| Constant | Type / Value | Role |
| :--- | :--- | :--- |
| `PROTOCOL_ABI_VERSION` | `&'static str` (64 lowercase hex chars) | Generated into `crates/tactical_executor/src/protocol_abi.rs` by `crates/xtask` and kept byte-identical to `packages/protocol-types/generated/ts/protocol_abi.ts` (`RSK-126`). |
| `MIN_LAND_STEP_COST` | `u16 = 1` | Minimum admissible land edge Movement Points (MP) cost guaranteeing A* admissibility (`h_score = hex_distance * MIN_LAND_STEP_COST`, `RSK-133`). |
| `MAX_STRATEGIC_RADIUS_HEXES` | `u8 = 16` | Hard hex-distance bound for goal-centered bounded strategic guidance (`RSK-059`). |
| `MAX_STRATEGIC_SEARCH_NODES` | `usize = 512` | Hard expanded-node ceiling per bounded strategic search preventing full-map A* scans (`RSK-018`, `RSK-059`). |
| `MAX_FORWARD_ASTAR_NODES` | `usize = 2_048` | Hard expanded-node ceiling (excluding stale pops) per forward land/sea A* search bounding high-MP units/Task Forces (`RSK-018`). |
| `MAX_PLAN_OBJECTIVES` | `usize = 128` | Per-plan cap on ground, air, or naval objective entries for bounded wire processing. |
| `MAX_WAYPOINTS_PER_OBJECTIVE` | `usize = 64` | Per-objective cap on `AdvanceAxis::waypoints`. |
| `MAX_ASSIGNED_UNITS_PER_OBJECTIVE` | `usize = 256` | Per-objective cap on `assigned_units` vectors in `GroundObjective`. |
| `MAX_SHIPS_PER_FLEET` | `usize = 128` | Per-objective cap on `AssembleFleet::ship_ids`. |
| `MAX_PLAN_NOTES_BYTES` | `usize = 2_048` | UTF-8 byte ceiling on optional non-simulation `notes` metadata fields. |
| `MAX_STDIO_LINE_BYTES` | `usize = 32 * 1024 * 1024` | Maximum single JSON-line request length accepted by `open-hex-stdio-host` (32 MiB). |
| `MAX_OPENHEX_BASE64_DECODED_BYTES` | `usize = 23 * 1024 * 1024` | Maximum decoded `.openhex` archive byte size (23 MiB, expanding to ~30.67 MiB base64 with >1.3 MiB JSON envelope headroom under `MAX_STDIO_LINE_BYTES`). |

#### 2.2.2 Canonical Wire DTOs (`#[serde(deny_unknown_fields)]`, `codegen`-Gated, Zero `bigint`)

Every wire DTO derives `Debug, Clone, PartialEq, Eq, Serialize, Deserialize` plus `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]`, uses only JSON-safe integers (`u8`, `u16`, `u32`, `SafeI64` — zero `u64`/`i64`/`usize` so `xtask` emits zero `bigint`), and uses deterministic `BTreeMap`/`BTreeSet` collections. Structs and struct-variant enums use `#[serde(deny_unknown_fields)]` (with `#[serde(tag = "kind" | "op", rename_all = "snake_case")]` on struct-variant enums); unit string enums use `#[serde(rename_all = "snake_case")]` (`OperationalPosture`, `FallbackPolicyMode`, `TacticalDomain`) or `#[serde(rename_all = "SCREAMING_SNAKE_CASE")]` (`DegradedObjectiveReason`, `TacticalHaltCode`, `EngineTransportErrorCode`). Every parameterless variant marked `EmptyObject` in #5 below (`EngineTransportRequest` and `EngineTransportResponse`) uses empty-struct `{}` / workspace `EmptyObject` wire deserialization with `#[cfg_attr(feature = "codegen", schemars(deny_unknown_fields))]` to reject unknown fields at runtime (`serde#2294`) and emit strict Draft 2020-12 `additionalProperties: false` object schemas. Theater root fields standardize on `theater_command_id: CommandNodeId` across all plans, `TacticalExecuteRequest`, and `GetTheaterFowSlice` (reserving `command_node_id` strictly for `FieldHq` in `RelocateFieldHq`), while domain item lists retain `objectives` (`OperationalPlan`), `directives` (`AirDirectivePlan`), and `missions` (`NavalMissionPlan`).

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
   * **`AirDirectivePlan`:** `{ major_power_id: MajorPowerId, theater_command_id: CommandNodeId, role_id: RoleId, turn: u32, directives: Vec<AirWingObjective>, notes: Option<String> }`.
   * **`NavalObjective`** (tagged `kind`):
     * `PatrolOrMove { task_force_id: TaskForceId, target_hex: HexCoord }`
     * `ConvoyMission { task_force_id: TaskForceId, route_id: ConvoyRouteId, mission: ConvoyMissionKind }`
     * `NavalStrike { task_force_id: TaskForceId, target_hex: HexCoord }`
     * `EmbarkUnit { task_force_id: TaskForceId, unit_id: UnitId }`
     * `DisembarkUnit { task_force_id: TaskForceId, unit_id: UnitId, target_hex: HexCoord }`
     * `AmphibiousLanding { task_force_id: TaskForceId, unit_id: UnitId, target_hex: HexCoord }`
     * `AssembleFleet { port_hex: HexCoord, ship_ids: Vec<ShipId>, sea_hex: HexCoord, owner_nation: NationId }`
     * `ReturnToPort { task_force_id: TaskForceId, port_hex: HexCoord }`
   * **`NavalMissionPlan`:** `{ major_power_id: MajorPowerId, theater_command_id: CommandNodeId, role_id: RoleId, turn: u32, missions: Vec<NavalObjective>, notes: Option<String> }`.
   * **`TheaterPlanBundle`:** `{ operational: Option<OperationalPlan>, air: Option<AirDirectivePlan>, naval: Option<NavalMissionPlan> }`.
3. **Stage 2a Own-Side Delta Summary DTO (`RSK-072`, `RSK-125`):**
   * **`Stage2aDeltaSummary`:** `{ major_power_id: MajorPowerId, turn: u32, committed_action_count: u32, economy_before: PowerEconomyView, economy_after: PowerEconomyView, fuel_delta: SafeI64, manpower_delta: SafeI64, available_ic_delta: SafeI64, material_deltas: BTreeMap<MaterialId, SafeI64>, unlocked_tech_tier_changes: BTreeMap<TechTrackId, u8>, newly_queued_production_count: u32, belligerent_changed_to_true: Vec<NationId>, resolved_pending_decisions: Vec<EventId> }` (`available_ic_delta` tracks available Industrial Capacity (IC) delta, and `unlocked_tech_tier_changes` maps each increased `TechTrackId` strictly to its new unlocked tier `after_tier`; see §2.3.4 #1).
4. **`TacticalExecutor` Request / Response DTOs (`RSK-037`, `RSK-059`, `RSK-105`):**
   * **`FallbackPolicyMode`:** `Hold | RepeatPriorPlan` (`snake_case`).
   * **`TacticalDomain`:** `Ground | Air | Naval` (`snake_case`).
   * **`DegradedObjectiveReason`** (`SCREAMING_SNAKE_CASE`): `OutOfSubtree | ForeignOwner | EntityNotFound | OutOfBounds | InvalidSpatialTarget | DuplicateAssignment | DomainNotSupported | ValidationRejected | UnreachableTarget | PlanOwnershipRejected`.
   * **`DegradedObjectiveNote`:** `{ domain: TacticalDomain, objective_index: Option<u32>, reason: DegradedObjectiveReason, from_prior_plan: bool }` (`objective_index` is `None` for whole-plan `PlanOwnershipRejected`, and `from_prior_plan` is `true` when originating from `prior_plan`).
   * **`TacticalHaltCode`** (`SCREAMING_SNAKE_CASE`): `FowError | IntegerOverflow | UnexpectedValidationFailure`.
   * **`TacticalHaltError`:** `{ code: TacticalHaltCode, fow_error_code: Option<FowErrorCode> }`.
   * **`TacticalExecuteRequest`:** `{ match_seed: MatchSeedHex, major_power_id: MajorPowerId, role_id: RoleId, theater_command_id: CommandNodeId, plan: Option<TheaterPlanBundle>, fallback_mode: FallbackPolicyMode, prior_plan: Option<TheaterPlanBundle> }` (see §§2.3.1, 2.3.4 #2 for `plan: None` fallback and `match_seed` parity).
   * **`TacticalExecuteResponse`:** `{ applied_actions: Vec<TurnAction>, events: Vec<FilteredDomainEvent>, combat_reports: Vec<CombatReport>, fallback_used: bool, degraded_objectives: Vec<DegradedObjectiveNote>, visibility_expanded: bool, ai_steps_executed: u32, final_state_hash: DigestHex, halted_error: Option<TacticalHaltError> }` (see §2.3.3 for `ai_steps_executed` and `halted_error` partial-commit semantics).
5. **Shared `EngineTransport` Wire Envelope (`RSK-037`, `RSK-087`, `RSK-125`, `RSK-126`, `REV-075`):**
   * **`ScenarioLoadSource`** (tagged `kind`):
     * `DirectoryPath { path: String }` — defined unconditionally across all compilation targets (preserving single cross-target wire ABI parity); handled natively via `scenario_schema::load_from_dir` and rejected with `UnsupportedOperation` on `wasm32` (see §2.3.4 #2).
     * `OpenHexArchiveBase64 { openhex_base64: String }` — target-agnostic base64-encoded `.openhex` zip archive loaded via `scenario_schema::load_from_zip_bytes` (never raw `ScenarioBundle`; `REV-075`, `RSK-128`).
   * **`EngineStateSummary`:** `{ turn: u32, active_side: PlayableSide, active_side_id: SideId, active_power: MajorPowerId, victor: Option<PlayableSide>, stage: fog_of_war::TurnExecutionStage, scenario_bundle_hash: DigestHex, state_hash: DigestHex, role_topology: RoleTopology }` (`scenario_bundle_hash` populated from `engine.static_scenario().bundle_hash()`).
   * **`ApplyActionWireResult`:** `{ events: Vec<FilteredDomainEvent>, combat_reports: Vec<CombatReport>, visibility_expanded: bool, state_hash: DigestHex }`.
   * **`EndTurnWireResult`:** `{ completed_turn: u32, completed_power: MajorPowerId, completed_side_id: SideId, transient_reveals_cleared: bool, turn_event_log: TurnEventLog, combat_reports: CombatReportLog, next_turn: u32, next_active_side: PlayableSide, next_active_power: MajorPowerId, state_hash: DigestHex }`.
   * **`EngineTransportErrorCode`** (`SCREAMING_SNAKE_CASE`): `AbiMismatch | MatchNotInitialized | InvalidRequest | FramingLimitExceeded | ScenarioLoadFailed | UnsupportedOperation | ValidationFailed | EngineError | TacticalError`.
   * **`EngineTransportError`:** `{ code: EngineTransportErrorCode, validation_error: Option<ValidationError>, fow_error_code: Option<FowErrorCode>, message: String }` (static non-reflecting templates, zero untrusted payload echo).
   * **`EngineTransportRequest`** (tagged `op`, `snake_case`, `deny_unknown_fields`):
     * `AbiVersion` (`{}` / `EmptyObject`)
     * `InitMatch { abi_version: String, source: ScenarioLoadSource, match_seed: MatchSeedHex }`
     * `GetStateSummary` (`{}` / `EmptyObject`)
     * `GetFowView { side_id: Option<SideId> }`
     * `GetTheaterFowSlice { side_id: Option<SideId>, major_power_id: MajorPowerId, theater_command_id: CommandNodeId, ao_margin_hexes: Option<u8> }` (`ao_margin_hexes` configures the Area of Operations (AO) margin in hexes)
     * `GetTurnLogs { side_id: Option<SideId> }`
     * `BeginStage2` (`{}` / `EmptyObject`)
     * `GetStage2DeltaSummary` (`{}` / `EmptyObject`)
     * `FinishStage2` (`{}` / `EmptyObject`)
     * `ValidateAction { action: TurnAction }`
     * `ApplyAction { action: TurnAction }`
     * `ExecuteTheaterPlan { request: TacticalExecuteRequest }`
     * `EndTurn` (`{}` / `EmptyObject`)
     * `Shutdown` (`{}` / `EmptyObject`)
   * **`EngineTransportResponse`** (tagged `kind`, `snake_case`, `deny_unknown_fields`):
     * `AbiVersion { abi_version: String }`
     * `StateSummary { summary: EngineStateSummary }`
     * `FowView { view: FowView }`
     * `TheaterFowSlice { slice: TheaterFowSlice }`
     * `TurnLogs { turn_event_log: TurnEventLog, combat_reports: CombatReportLog }`
     * `Stage2Started { summary: EngineStateSummary }`
     * `Stage2Delta { delta: Stage2aDeltaSummary }`
     * `Stage2Finished { view: FowView, delta: Stage2aDeltaSummary }`
     * `ValidationOk` (`{}` / `EmptyObject`)
     * `ActionApplied { result: ApplyActionWireResult }`
     * `TheaterPlanExecuted { result: TacticalExecuteResponse }`
     * `TurnEnded { result: EndTurnWireResult }`
     * `ShutdownAck` (`{}` / `EmptyObject`)
     * `Error { error: EngineTransportError }`

#### 2.2.3 Public Rust Error Taxonomy & Entry Points

* **`TacticalErrorCode`:** `InvalidScope | StageViolation | MatchEnded | Fow(FowErrorCode) | IntegerOverflow | InvalidBase64 | FramingLimitExceeded` — internal Rust error enum (`#[derive(Debug, Clone, Copy, PartialEq, Eq)]`, non-wire-exported; mid-execution wire halts map to `TacticalHaltError` / `TacticalHaltCode`).
* **`TacticalError`:** `#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]` exposing `pub code: TacticalErrorCode` and `pub message: &'static str`.
* **Sea Pathfinding Mode:** `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum SeaGoalMode { ExactHex, AdjacentSeaHex }`.
* **Validated Plan DTO:** `pub struct ValidatedTheaterPlan { pub operational: Option<OperationalPlan>, pub air: Option<AirDirectivePlan>, pub naval: Option<NavalMissionPlan>, pub ground_hold_fallback: bool, pub fallback_used: bool, pub degraded_objectives: Vec<DegradedObjectiveNote> }`.
* **Swappable Trait & Default Executor:**
  * `pub trait TacticalExecutor { fn execute_theater_plan<E: SimulationEngine>(&self, engine: &mut E, request: &TacticalExecuteRequest) -> Result<TacticalExecuteResponse, TacticalError>; }`
  * `#[derive(Debug, Clone, Copy, Default)] pub struct DeterministicTacticalExecutor;` implementing `TacticalExecutor`.
* **Public Planning, Validation & Stage 2a Helpers:**
  * `pub fn validate_theater_plan_bundle(view: &FowView, scenario: &StaticScenario, role_topology: &RoleTopology, request: &TacticalExecuteRequest) -> Result<ValidatedTheaterPlan, TacticalError>` — root scope, `RoleTopology`, subtree ownership, spatial validation, and domain-isolated `FallbackPolicy` (§2.3.1).
  * `pub fn find_bounded_land_path(view: &FowView, scenario: &StaticScenario, unit_id: &UnitId, goal: HexCoord) -> Option<Vec<HexCoord>>` — stateless movement-range-bounded land A* returning movement steps excluding `start_hex`, or `None` when already at `goal` or no strict progress is possible (§2.3.2); `DeterministicTacticalExecutor` reuses a per-`state_revision` backward Dijkstra cache and spatial index internally.
  * `pub fn find_bounded_sea_path(view: &FowView, scenario: &StaticScenario, task_force_id: &TaskForceId, goal: HexCoord, mode: SeaGoalMode) -> Option<Vec<HexCoord>>` — stateless movement-range-bounded sea A* returning movement steps excluding `start_hex`, or `None` when already at `goal` (or adjacent sea hex in `AdjacentSeaHex` mode) or no strict progress is possible (§2.3.2).
  * `pub fn compute_stage2a_delta_summary(before: &FowView, after: &Stage2ValidationView, active_power: &MajorPowerId, committed_action_count: u32) -> Result<Stage2aDeltaSummary, TacticalError>` — pure own-side Stage 2a delta projection (§2.3.4 #1).
  * `pub fn decode_openhex_base64(encoded: &str) -> Result<Vec<u8>, TacticalError>` — strict bounded RFC 4648 base64 decoder (§2.3.4 #2).
* **Generic Transport Host & Native Stdio Binary:**
  * `pub trait EngineFactory<E: SimulationEngine> { fn create_engine(&mut self, bundle: ScenarioBundle, match_seed: u64) -> Result<E, TacticalError>; fn supports_init_match(&self) -> bool { true } }`
  * `pub struct GroundSliceEngineFactory;` (constructs `GroundSliceEngine::from_scenario(bundle, match_seed)`), and `pub struct NoEngineFactory;` (`supports_init_match() == false`, returning `EngineTransportErrorCode::UnsupportedOperation` on `InitMatch`).
  * `pub struct EngineTransportHost<E: SimulationEngine, F = GroundSliceEngineFactory, X: TacticalExecutor = DeterministicTacticalExecutor>` — stateful transport dispatcher exposing `new(factory: F) -> Self`, `for_ground_slice() -> EngineTransportHost<GroundSliceEngine, GroundSliceEngineFactory, DeterministicTacticalExecutor>`, `from_engine(engine: E, match_seed: MatchSeedHex) -> EngineTransportHost<E, NoEngineFactory, DeterministicTacticalExecutor>`, `with_executor<X2: TacticalExecutor>(self, executor: X2) -> EngineTransportHost<E, F, X2>`, `pub fn engine(&self) -> Option<&E>`, and `pub fn handle_request(&mut self, request: EngineTransportRequest) -> EngineTransportResponse` (§2.3.4 #2).
  * `#[cfg(feature = "stdio-host")] pub fn run_stdio_host<R: std::io::BufRead, W: std::io::Write>(reader: R, writer: W) -> Result<(), std::io::Error>` — bounded JSON-lines loop invoked by thin `src/bin/open_hex_stdio_host.rs` (`open-hex-stdio-host`, §2.3.4 #3).
  * Added by Cut 14 (`wasm_bridge`), all additive:
    * `EngineTransportHost::from_engine_with_stage2_actions(engine: E, match_seed: MatchSeedHex, stage2_committed_actions: u32)` — as `from_engine`, for a caller that makes a host anew for each request and so keeps the count of actions applied since the engine entered `Stage2Strategic` itself (`0` outside that stage). `from_engine` is the same with a count of `0`.
    * `#[cfg(feature = "stdio-host")] pub fn run_json_lines_loop<R: std::io::BufRead, W: std::io::Write>(reader: R, writer: W, answer_line: impl FnMut(&str) -> std::io::Result<JsonLineAnswer>) -> std::io::Result<()>` with `pub struct JsonLineAnswer { pub response_json: String, pub ends_session: bool }` — the bounded JSON-lines loop of `run_stdio_host` with the line handler as a parameter, so that another host program (`open-hex-match-host` of `wasm_bridge`) frames its lines the same way. Blank, non-UTF-8 and oversized lines are answered by the loop and never reach the handler; `run_stdio_host` is this loop over an `EngineTransportHost`.
    * `#[cfg(feature = "stdio-host")] pub fn host_program_mode(arguments: &[OsString]) -> Option<HostProgramMode>` with `pub enum HostProgramMode { ServeRequests, PrintAbiVersion }`, and `#[cfg(feature = "stdio-host")] pub fn write_abi_version<W: std::io::Write>(writer: W) -> std::io::Result<()>` — the reading of a host program's arguments (none serves requests, `--abi-version` alone prints the version, anything else is `None`) and the `--abi-version` answer, which `open-hex-stdio-host` and the host program of `wasm_bridge` share. The behaviour and the messages of `open-hex-stdio-host` do not change.

### 2.3 Detailed Behavioral Contracts & Deterministic Rules

#### 2.3.1 Rust-Side Command-Subtree Validation & `FallbackPolicy` (`RSK-059`, `RSK-105`)

1. **Zero-Mutation Root Scope & `RoleTopology` Authorization:** `execute_theater_plan` first verifies `engine.stage() != TurnExecutionStage::Stage2Strategic` (`StageViolation`). Inside `validate_theater_plan_bundle(view, scenario, role_topology, request)` (passed `engine.active_fow_view()?`, `engine.static_scenario()`, and `engine.role_topology()`), verify `view.victor.is_none()` (`MatchEnded`), and fail closed with `TacticalErrorCode::InvalidScope` unless:
   * `request.major_power_id == view.active_power`, `request.major_power_id` is active and non-capitulated via `DiplomaticStatusView`, and `power_view.side_id == view.viewing_side`.
   * `request.major_power_id` exists in `role_topology.major_powers` with `power_topology.side_id == view.viewing_side`.
   * `request.theater_command_id` exists in `view.friendly_command_nodes` with `node.major_power_id == request.major_power_id` and `matches!(node.kind, CommandNodeKind::TheaterBranchCommand)`.
   * `RoleTopology` binding (`REV-092` and per-power `RoleId` scoping): if `role_topology` binds a `TheaterBranchCommander` role to `request.theater_command_id` for `request.major_power_id`, `request.role_id` equals that exact bound `RoleId`; in sparse `power_roles` scenarios lacking a binding for that theater, `!role_topology.major_powers[&request.major_power_id].roles.contains_key(&request.role_id)` (scoped strictly per-power rather than globally across allied powers).
2. **Cycle-Guarded Subtree Derivation & Entity Control:** Verify `request.theater_command_id`'s own ancestor chain in `view.friendly_command_nodes` is acyclic (visited set) and remains strictly within `request.major_power_id` (else `InvalidScope`). During `FieldHq` subtree discovery, inspect only nodes with `node.major_power_id == request.major_power_id` (skipping unrelated allied major powers' command trees present in Side-scoped `FowView`), guarding each ancestor walk with a visited set and failing closed with `InvalidScope` if any walked chain cycles or crosses a `major_power_id` boundary en route to `theater_command_id`. Build `subtree_nodes: BTreeSet<CommandNodeId>` containing `theater_command_id` plus every qualifying `FieldHq` child whose ancestor chain reaches `theater_command_id`. An entity belongs to the subtree iff it exists in `view`'s friendly entity map, its `command_node_id` is in `subtree_nodes`, and its `owner_nation` is active, non-capitulated, and controlled by `request.major_power_id` via `DiplomaticStatusView`.
3. **Uniform Plan Sanitization (`RSK-105`):**
   * If `request.plan` is `None`, unconditionally activate full-theater `FallbackPolicy` (`fallback_used = true`). If `Some(bundle)`, treat `None` sub-plans as intentionally empty domains without triggering fallback.
   * For each present sub-plan, verify `major_power_id == request.major_power_id`, `role_id == request.role_id`, `turn == view.turn`, `theater_command_id == request.theater_command_id`, item count `<= MAX_PLAN_OBJECTIVES`, and `notes` `<= MAX_PLAN_NOTES_BYTES`; otherwise record `PlanOwnershipRejected` (`objective_index: None`) and trigger domain-isolated fallback strictly for that sub-plan.
   * Validate each objective, stripping invalid entries as `DegradedObjectiveNote { domain, objective_index: Some(idx), reason, from_prior_plan }`: strictly before any per-entry iteration or stripping, enforce O(1) nested-vector length and emptiness cap checks (`1 <= waypoints.len() <= MAX_WAYPOINTS_PER_OBJECTIVE`, `assigned_units.len() <= MAX_ASSIGNED_UNITS_PER_OBJECTIVE`, `1 <= ship_ids.len() <= MAX_SHIPS_PER_FLEET`), dropping any violating objective with a single `DegradedObjectiveReason::ValidationRejected` note; verify referenced entities belong to `subtree_nodes` (`EntityNotFound` / `ForeignOwner` / `OutOfSubtree`), verify `HexCoord`s lie in bounds (`OutOfBounds`), and enforce whole-objective domain spatial rules below. Record entity deduplication claims (`assigned_units` in `(priority DESC, objective_index ASC)` order, `RelocateFieldHq::command_node_id` in ascending `objective_index` order, and air/naval entity assignments—`air_wing_id`, `task_force_id`, `ship_id`, and naval `unit_id` across `EmbarkUnit`, `DisembarkUnit`, and `AmphibiousLanding`—in ascending `objective_index` order; `DuplicateAssignment`) strictly **after** whole-objective bounds, cap, and domain spatial validation succeeds, so spatially rejected objectives never consume deduplication slots or block subsequent valid objectives for the same entity:
     * **`OperationalPlan`:** Land target hexes; exclude `GroundUnitLocationView::Embarked` units from `OperationalPlan` land assignments. Strip invalid, `Embarked`, or duplicate `UnitId` entries individually from `GroundObjective::assigned_units` (emitting one `DegradedObjectiveNote` per stripped entry, using `InvalidSpatialTarget` for `Embarked` units or the corresponding ownership/duplicate reason), dropping the objective only if `assigned_units` was originally non-empty and zero valid land units survive (preserving explicit empty `assigned_units: []` objectives for idle-unit auto-assignment). `RelocateFieldHq` target node must be an active `FieldHq` in `subtree_nodes`.
     * **`AirDirectivePlan`:** Optional `rebase_to_airfield` must be an in-bounds friendly-access airfield hex; non-`StandDown` directive targets must satisfy `scenario.is_hex_in_airfield_range(...)` (`RSK-048`, against the wing's `EffectiveAirStats` at `refit_tier`).
     * **`NavalMissionPlan` (`PatrolOrMove` / `NavalStrike`):** `target_hex` must be an in-bounds sea hex.
     * **`NavalMissionPlan` (`ConvoyMission`):** `route_id` must exist in `scenario.convoy_routes()`; for `Raid`/`Escort`, the task force's sea zone must intersect or be adjacent to `scenario.convoy_route_sea_zones(route_id)` via `scenario.are_sea_zones_adjacent` (`RSK-048`).
     * **`NavalMissionPlan` (`EmbarkUnit`):** `task_force_id` and `unit_id` must belong to `subtree_nodes`; `unit_id` must be a non-`Embarked` land ground unit on an in-bounds coastal land hex adjacent to sea (explicitly including port hexes with `port_level > 0`).
     * **`NavalMissionPlan` (`DisembarkUnit`):** `task_force_id` and `unit_id` must belong to `subtree_nodes` with `unit_id` `Embarked` on `task_force_id`; `target_hex` must be an in-bounds friendly-access (`can_share_friendly_access`) coastal land hex.
     * **`NavalMissionPlan` (`AmphibiousLanding`):** `task_force_id` and `unit_id` must belong to `subtree_nodes` with `unit_id` `Embarked` on `task_force_id`; `target_hex` must be an in-bounds coastal land hex adjacent to sea.
     * **`NavalMissionPlan` (`AssembleFleet`):** `port_hex` must have `port_level > 0` with friendly diplomatic access (`can_share_friendly_access`); `sea_hex` must be a sea hex with `hex_distance(port_hex, sea_hex) == 1` whose sea zone belongs to `scenario.port_adjacent_sea_zones(port_hex)` (`RSK-048`); `owner_nation` must be active, non-capitulated, and controlled by `request.major_power_id` via `DiplomaticStatusView`; after passing the O(1) `1 <= ship_ids.len() <= MAX_SHIPS_PER_FLEET` check, strip invalid, non-docked-at-`port_hex`, out-of-subtree, or duplicate `ShipId` entries individually from `ship_ids` (emitting one `DegradedObjectiveNote` per stripped entry), dropping the objective if zero valid ships remain.
     * **`NavalMissionPlan` (`ReturnToPort`):** `port_hex` must be an in-bounds friendly-access port hex (`port_level > 0`).
   * If a present sub-plan fails root/ownership verification or yields zero valid objectives when objectives were requested, domain-isolated `FallbackPolicy` activates (`fallback_used = true`) for that domain alone; for `OperationalPlan`, evaluate fallback activation against unit-compatible objectives (`CaptureHex`, `HoldHex`, `AdvanceAxis`) separately from `RelocateFieldHq` whenever unit-compatible objectives were requested so a surviving `RelocateFieldHq` never suppresses fallback when all requested combat objectives degraded, and `operational` fallback activation is domain-atomic—replacing the entire current `OperationalPlan` (discarding any surviving current-turn `RelocateFieldHq` in favor of the fallback outcome).
4. **Domain-Isolated `FallbackPolicy` (`RSK-059`):**
   * If `fallback_mode == FallbackPolicyMode::RepeatPriorPlan` and `prior_plan` is `Some(prior)`: for each falling-back domain, if that domain's slot in `prior` (`prior.operational`, `prior.air`, or `prior.naval`) is `None`, zero objectives survive and the domain falls straight through to `Hold` / no-op below without emitting `PlanOwnershipRejected`; if `Some(sub_plan)`, enforce `1 <= sub_plan.turn <= view.turn` in place of §2.3.1 #3's `turn == view.turn` check (failing that domain's prior sub-plan with `PlanOwnershipRejected`, `objective_index: None`, `from_prior_plan: true` if violated) before running §2.3.1 #3's remaining root ownership and current-`FowView` sanitization strictly for that domain, tagging degraded prior entries with `from_prior_plan: true`.
   * If `fallback_mode == FallbackPolicyMode::Hold` or zero valid objectives survive `RepeatPriorPlan` for a falling-back domain: an `operational` fallback sets `operational = None` and `ground_hold_fallback = true` and entrenches idle eligible subtree land units (`!has_acted`, `movement_points_remaining > 0`, `entrenchment < MAX_ENTRENCHMENT`) in ascending `UnitId` order via `validate_action` (with `victor().is_some()` check); `air` and `naval` fallbacks set their domain plan to `None` (air/naval no-op) without altering ground posture or triggering ground entrenchment.

#### 2.3.2 Movement-Range-Bounded Clockwise 6-Neighbor A* & Bounded Strategic Guidance (`RSK-018`, `RSK-059`, `RSK-133`)

1. **Clockwise 6-Neighbor Expansion Order, Spatial Index & Path Convention:** Every A* expansion iterates `odd_q_neighbors` in fixed clockwise order `[HexDir::N, HexDir::NE, HexDir::SE, HexDir::S, HexDir::SW, HexDir::NW]`. To avoid `O(|units|)` linear scans per step over immutable `FowView`, A* operates over a deterministic `BTreeMap`/`BTreeSet` spatial lookup index for friendly/spotted ground units, spotted Task Forces, and spotted-hostile Zone of Control (ZOC) hexes (built once per public `find_bounded_*_path` call and cached/invalidated inside `DeterministicTacticalExecutor` per execution session strictly on `view.state_revision` changes, with zero `fog_of_war` edits). Returned `Vec<HexCoord>` paths exclude `start_hex` (movement steps `[next_hex, ..., terminal_hex]`) and return `None` when already at `goal` (or at a legal sea hex with `hex_distance(hex, goal) == 1` in `SeaGoalMode::AdjacentSeaHex` mode) or when unable to make strict progress.
2. **Exact Cost & Admissible Heuristic (`RSK-133`):**
   * Land step cost reads `ground_and_supply::step_movement_cost_visible` verbatim (skipping out-of-bounds, sea, or inaccessible diplomatic territory per `GroundActionValidator::MoveUnit` rules), with admissible heuristic `h_score = hex_distance(coord, goal) * u32::from(MIN_LAND_STEP_COST)`.
   * Sea step cost is `1` per in-bounds sea hex (excluding spotted non-friendly Task Forces on **all** sea steps, both intermediate and terminal, in sea A* and sea backward Dijkstra), with movement-range bound read from `view.friendly_task_forces` (`movement_points_remaining`). In `SeaGoalMode::ExactHex` mode (`PatrolOrMove` and `ConvoyMission` on-route sea hexes), terminate on `goal` with admissible heuristic `h_score = hex_distance(coord, goal)`. In `SeaGoalMode::AdjacentSeaHex` mode (`NavalStrike`, `ReturnToPort`, `AmphibiousLanding`, `EmbarkUnit`, `DisembarkUnit`), terminate on any legal sea hex with `hex_distance(hex, goal) == 1` and use strictly admissible heuristic `h_score = hex_distance(coord, goal).saturating_sub(1)`.
3. **Strict `<` Relaxation, Canonical Tie-Breaking, Node Cap & ZOC Exemption (`RSK-018`, `RSK-059`):**
   * Min-heap pops smallest `(f_score: u32, h_score: u32, hex_id: HexId)` (skipping stale heap entries whose `g_score` no longer matches `best_g[hex_id]` before incrementing the expanded-node counter), halting forward expansion once `MAX_FORWARD_ASTAR_NODES` non-stale nodes have been expanded (bounding modded high-MP searches).
   * Relax neighbor `v` iff `tentative_g < best_g[v]` and `tentative_g <= u32::from(movement_points_remaining)`.
   * Never expand *past* a non-start hex (`current != start_hex`) where the spotted-enemy ZOC index marks `hex_id` in ZOC for `active_power` — explicitly exempting `start_hex` from the spotted-enemy-ZOC expansion stop so units starting in spotted ZOC can move out.
   * Allow expanding *through* friendly-access-occupied hexes (never selecting a friendly-occupied hex as the terminal destination), skip spotted non-friendly-occupied and same-side non-belligerent-occupied hexes (e.g., pre-war `belligerent == false` same-side powers), and enforce `move_fuel_cost(...) <= available_fuel` for mechanized units.
4. **Goal-Centered Bounded Strategic Guidance (`RSK-059`):**
   * If `goal` (or any legal sea hex with `hex_distance(hex, goal) == 1` in `SeaGoalMode::AdjacentSeaHex` mode) is directly reachable as a legal terminal hex within current `movement_points_remaining`, reconstruct the exact shortest path.
   * Otherwise, compute a **goal-centered backward Dijkstra** rooted at `goal` (or in `SeaGoalMode::AdjacentSeaHex` mode, seeded with traversable sea neighbors of `goal` excluding spotted non-friendly Task Forces in ascending `HexId` order), bounded strictly by `hex_distance(goal, hex) <= u32::from(MAX_STRATEGIC_RADIUS_HEXES)` and `<= MAX_STRATEGIC_SEARCH_NODES` non-stale expanded nodes, ordering the backward min-heap strictly by `(dist: u32, hex_id: HexId)`, skipping stale heap pops before incrementing the expanded-node counter, and assigning `u32::MAX` outside the ball:
     * For land backward Dijkstra, filter non-root land predecessors `u` by the `MoveUnit` diplomatic territory access predicate (`owner == None`, `can_share_friendly_access`, or `can_attack_or_raid` for `active_power`), and evaluate forward step cost `cost(u -> v)` via `ground_and_supply::step_movement_cost_visible` for the querying unit's `(unit_type_id, refit_tier)` when relaxing `u` from settled vertex `v` (skipping edges where it returns `None`).
     * For sea backward Dijkstra, use step cost `1` excluding spotted non-friendly Task Forces on all steps per §2.3.2 #2.
     * Public `find_bounded_land_path` and `find_bounded_sea_path` execute statelessly, while `DeterministicTacticalExecutor` invalidates (clears) both land and sea backward Dijkstra caches whenever `view.state_revision` changes (locked to §2.3.2 #1's spatial index lifecycle), keying land backward caches by `(goal, unit_type_id, refit_tier)` and sea backward caches by `(goal, SeaGoalMode)`.
   * Select the legal reachable non-start hex inside the movement-range frontier minimizing `(strategic_distance_to_goal, hex_distance(hex, goal), g_score, hex_id)`, returning `None` unless a legal reachable non-start hex strictly improves `(strategic_distance_to_goal, hex_distance(hex, goal))` over `start_hex`.

#### 2.3.3 Live Unit-by-Unit Execution, Combined-Arms Sequencing, FoW Adaptation & `AiRngKey` (`RSK-043`, `RSK-066`, `RSK-122`)

1. **Isolated `AiRngKey` Stream & Call Site (`RSK-043`, `RSK-122`):** Instantiate `ai_step_seq: u64 = 0` per `execute_theater_plan` call. When a ground unit in Phase C has 2 or more legal adjacent hostile `AttackHex` targets tied on primary score `(is_objective_target DESC, defender.strength_bps ASC /* basis points */, defender.entrenchment ASC)`, sort tied candidates ascending by `HexId` and select via `sim_core::AiRngKey::draw_bounded_u64(tied.len() as u64, &mut draw_idx)` (with `draw_idx = 0u32`, incrementing `ai_step_seq` via `checked_add(1)`). Never read `WorldState::action_seq` or call `SimRngKey`. `TacticalExecuteResponse::ai_steps_executed` equals the exact count of `AiRngKey` draws performed (`u32::try_from(ai_step_seq)`).
2. **Canonical Live Execution Order, `UnreachableTarget` & Partial-Commit Safety:** Check `engine.victor().is_some()` before every action across Phases A–D (and `FallbackPolicy::Hold`), short-circuiting cleanly with `Ok(TacticalExecuteResponse)` and `halted_error: None`. On any mid-execution `FowError`, unexpected `ApplyActionError::Validation`, or `IntegerOverflow` (`ai_step_seq.checked_add(1)` or `u32::try_from`), halt remaining phases immediately and return `Ok(TacticalExecuteResponse)` with `halted_error: Some(TacticalHaltError { ... })` (`TacticalHaltCode::FowError` with `fow_error_code: Some(code)`, `UnexpectedValidationFailure`, or `IntegerOverflow`) and all committed actions, events, combat reports, and `final_state_hash` intact. Runtime `DegradedObjectiveNote::objective_index` emitted during Phases A–D preserves the original submitted-plan objective indices (tracked internally by `DeterministicTacticalExecutor` without changing `ValidatedTheaterPlan`'s public fields). Whenever `engine.validate_action` rejects a failed planned-objective action during Phases A–D, map `fog_of_war::ValidationErrorCode::DomainNotSupported` to `DegradedObjectiveReason::DomainNotSupported` and every other `ValidationErrorCode` variant (including `RuleViolation`, `InvalidTarget`, `InsufficientResources`, `BelligerentRequired`) to `DegradedObjectiveReason::ValidationRejected`, logging a `DegradedObjectiveNote` and continuing—never emitting `DegradedObjectiveNote` for speculative candidate-filter probes (Phase C adjacent-hostile screening, Phase D candidate-hex scanning), automatic centroid HQ moves, or `FallbackPolicy::Hold` entrenchment, and emitting at most one `DegradedObjectiveNote` if an explicit `RelocateFieldHq` (`target_hex != current_hex`) finds zero legal safe candidates. Emit `DegradedObjectiveReason::UnreachableTarget` once per non-satisfied planned objective (naval objectives and explicitly `assigned_units` ground objectives, never idle auto-assigned units) when an assigned ready entity (`!has_acted`) is not already at its target or adjacent destination, cannot legally attack or act from its current hex, and bounded A* returns `None` (no legal path progress possible).
   * **Phase A — Air Directives (`AirDirectivePlan`):** Sort valid directives ascending by `AirWingId`. If `rebase_to_airfield` differs from current `airfield_hex`, validate and apply `NavalAirAction::RebaseAirWing`, then re-read `engine.active_fow_view()?` and emit `NavalAirAction::SetAirDirective` only when `!wing.has_acted` (treating a rebase that consumes `has_acted` as clean partial-turn completion without emitting `ValidationRejected`).
   * **Phase B — Naval Missions (`NavalMissionPlan`):** Execute `AssembleFleet` objectives in objective index order (`NavalAirAction::AssembleTaskForce` with `command_node_id = request.theater_command_id`), then task-force missions sorted ascending by `TaskForceId`:
     * `PatrolOrMove`: `find_bounded_sea_path(..., SeaGoalMode::ExactHex)` + `MoveTaskForce`.
     * `ConvoyMission`: for `ConvoyMissionKind::Clear`, skip route-zone approach and issue `NavalAirAction::SetConvoyMission` directly whenever `!task_force.has_acted` (without requiring on-route presence); for `Raid` and `Escort`, if not already inside `convoy_route_sea_zones(route_id)`, first check whether any unblocked sea hex (not occupied by a spotted non-friendly Task Force) inside `convoy_route_sea_zones(route_id)` is directly reachable within the Task Force's current `movement_points_remaining` frontier (under `MAX_FORWARD_ASTAR_NODES`); if so, move to the reachable on-route hex minimizing `(g_score, hex_id)`. Otherwise, select the unblocked sea hex inside `convoy_route_sea_zones(route_id)` minimizing `(hex_distance(task_force_hex, hex), hex_id)` and invoke `find_bounded_sea_path(..., candidate, SeaGoalMode::ExactHex)` (emitting `UnreachableTarget` if all route-zone hexes are blocked or unreachable), re-read `active_fow_view()?`, and issue `SetConvoyMission` only when on-route with `!task_force.has_acted`.
     * `EmbarkUnit` / `DisembarkUnit`: for `EmbarkUnit`, re-verify `unit_id` is still `GroundUnitLocationView::Land` in fresh `active_fow_view()?` before moving or embarking; move adjacent to the unit's coastal hex (`EmbarkUnit`) or `target_hex` (`DisembarkUnit`) via `find_bounded_sea_path(..., SeaGoalMode::AdjacentSeaHex)` if needed, re-read `active_fow_view()?`, and emit `NavalAirAction::EmbarkGroundUnit` / `DisembarkGroundUnit` only when `!task_force.has_acted`.
     * `NavalStrike` / `AmphibiousLanding` / `ReturnToPort`: move adjacent via `find_bounded_sea_path(..., SeaGoalMode::AdjacentSeaHex)` if needed, re-read `active_fow_view()?`, and gate post-move `NavalAttack` / `AmphibiousAssault` / `DisbandTaskForce` strictly on fresh `!task_force.has_acted` (treating move-consumed `has_acted` as clean partial-turn completion).
   * **Phase C — Ground Combined-Arms Execution (`OperationalPlan`):**
     * Evaluate `validated.ground_hold_fallback` before `validated.operational`: whenever `validated.ground_hold_fallback` is `true`, or `validated.operational` has `posture == Hold` (or `Defensive` with zero surviving unit-compatible objectives), entrench all idle eligible subtree land units (`!has_acted`, not `Embarked`, `movement_points_remaining > 0`, `entrenchment < MAX_ENTRENCHMENT`) in ascending `UnitId` order.
     * Otherwise, assign eligible subtree land units (`!has_acted`, not `Embarked`) deterministically: explicit `assigned_units` (in `(priority DESC, objective_index ASC)` order) first, then remaining idle units (excluding `unit_id`s claimed by surviving Phase B `EmbarkUnit` objectives, which hold in place during Phase C if still un-embarked after Phase B) iterated in ascending `UnitId` order and assigned strictly to unit-compatible objectives whose `assigned_units` is empty (`assigned_units.is_empty()`), minimizing `(Reverse(priority), hex_distance(unit_hex, target_or_active_waypoint), objective_index)` (measuring `AdvanceAxis` distance to its active waypoint); if no empty-`assigned_units` unit-compatible objective exists, idle unassigned units never hijack non-empty explicit taskings (holding in reserve under `Offensive`/`Balanced`, or entrenching if eligible under `Defensive`/`Hold`).
     * Execute assigned units in canonical order (units already adjacent to a legal hostile target in `Offensive`/`Balanced` posture execute combined-arms `AttackHex` before rear movers advance, breaking ties by ascending `UnitId`).
     * Re-read fresh `engine.active_fow_view()?` before each unit acts:
       * Posture targeting: `Offensive`/`Balanced` advance toward `target_hex` or the active `AdvanceAxis` waypoint (the first waypoint not controlled by an active friendly-access nation, or the final waypoint if all are friendly-owned) and allow attacking any legal adjacent spotted hostile ranked by §2.3.3 #1's `(is_objective_target DESC, defender.strength_bps ASC, defender.entrenchment ASC)` score; `Defensive` moves toward assigned objectives and entrenches on `HoldHex` or stationary defense, attacking legal adjacent spotted hostiles only when occupying the unit's assigned `HoldHex`/`CaptureHex` or strictly closer to that target hex than the unit (directly blocking); `Hold` stays stationary and entrenches when eligible.
       * When a legal adjacent hostile target satisfies posture rules and `attack_fuel_cost`, apply `AttackHex` (selecting among equal-score ties via `AiRngKey::draw_bounded_u64`).
       * Otherwise, compute `find_bounded_land_path`, validate via `engine.validate_action`, and apply `GroundAction::MoveUnit`.
       * **Live FoW Adaptation & Stationary Entrenchment (`RSK-066`):** After any committed `MoveUnit`, unconditionally re-read `engine.active_fow_view()?`; if the unit still exists and `!unit.has_acted`, evaluate legal follow-up `AttackHex` (in `Offensive`/`Balanced` posture, or `Defensive` when occupying/blocking an assigned `HoldHex`/`CaptureHex`) or `EntrenchUnit` (when on its assigned `HoldHex` with `entrench == true`, or in `Hold`/`Defensive` stationary posture with `movement_points_remaining > 0` and `entrenchment < MAX_ENTRENCHMENT`). Whenever a ready unit neither attacks nor commits a `MoveUnit` (already at goal, `find_bounded_land_path` returned `None`, or `MoveUnit` was rejected by `validate_action`) and `!unit.has_acted`, still evaluate `EntrenchUnit` if the unit occupies its assigned `HoldHex` with `entrench == true` (any posture) or is in stationary `Defensive` posture (`movement_points_remaining > 0` and `entrenchment < MAX_ENTRENCHMENT`). When `SurpriseEncounter` or `ZocContact` sets `has_acted == true`, never roll back and proceed immediately to the next unit, which sees the freshly revealed enemy.
   * **Phase D — Field HQ Positioning:** Relocate each active subtree `FieldHq` **at most once per turn** (ascending `CommandNodeId`), re-reading `engine.active_fow_view()?` before evaluating each `FieldHq` so subsequent HQs observe newly revealed enemies or ZOC, citing `ground_and_supply::{FIELD_HQ_MOVE_RANGE_HEXES, FIELD_HQ_COMMAND_RANGE_HEXES}`:
     * Any `FieldHq` targeted by an explicit surviving `RelocateFieldHq` objective (including `target_hex == current_hex` no-op) is marked as handled so automatic centroid relocation never overrides it; treat `target_hex == current_hex` as a satisfied no-op without emitting `MoveFieldHq`.
     * Exclude `GroundUnitLocationView::Embarked` commanded units from both the 0-land-unit skip check and the integer centroid calculation; skip automatic HQ relocation when 0 land units are commanded, and otherwise trigger relocation toward the commanded land units' integer centroid only when distance exceeds `FIELD_HQ_COMMAND_RANGE_HEXES`.
     * Legal safe candidates `cand` must satisfy `hex_distance(current_hex, cand) <= FIELD_HQ_MOVE_RANGE_HEXES`, `cand != current_hex`, `hex_distance(cand, target) < hex_distance(current_hex, target)` (strict progress preventing oscillation), in-bounds friendly-access land hex, non-spotted-ZOC, not occupied by a non-friendly unit, and accepted by `engine.validate_action`.
     * Select among qualifying legal safe candidates minimizing `(hex_distance(cand, target), hex_distance(cand, current_hex), cand_hex_id)` and emit `MoveFieldHq` only if such a candidate exists (emitting at most one `DegradedObjectiveNote` if an explicit `RelocateFieldHq` with `target_hex != current_hex` finds zero legal safe candidates).
3. **Committed-Only Action Log (`RSK-066`):** Push a `TurnAction` into `TacticalExecuteResponse::applied_actions` strictly after `engine.apply_action(&action)` returns `Ok(result)`. Aggregate `result.events`, `result.combat_reports`, and `visibility_expanded |= result.visibility_expanded`, and stamp `final_state_hash` from `engine.state_hash()`.

#### 2.3.4 Stage 2a Own-Side Delta Summary, `EngineTransportHost` & Stdio CLI (`RSK-072`, `RSK-087`, `RSK-125`, `RSK-126`)

1. **`compute_stage2a_delta_summary`:** Validate upfront that `before.viewing_side == after.as_fow_view().viewing_side`, `before.turn == after.as_fow_view().turn`, `before.active_power == *active_power`, `after.as_fow_view().active_power == *active_power`, and `active_power` exists in both `economy.stockpiles` maps (else `TacticalErrorCode::InvalidScope`). Read strictly own-side `before`/`after` `economy` for `active_power` plus public diplomatic flags:
   * Compute checked `SafeI64` deltas for `fuel`, `manpower`, Industrial Capacity (`available_ic`), and every `MaterialId` key in `before ∪ after` with non-zero change (`material_deltas` omits zero-delta entries).
   * Record `unlocked_tech_tier_changes` strictly for tracks where `after_tier > before_tier`, mapping each increased `TechTrackId` to its new unlocked tier (`after_tier`).
   * Record `newly_queued_production_count` via `u32::try_from(after_queue.len().saturating_sub(before_queue.len()))` (returning `TacticalErrorCode::IntegerOverflow` on overflow).
   * Record `belligerent_changed_to_true` (ascending `NationId`) by inspecting the public `belligerent` boolean across all nations in `before`/`after` `diplomacy.major_powers` and `diplomacy.minor_nations` (`false -> true` transitions), and `resolved_pending_decisions` (ascending `EventId`) filtered strictly to `owner == *active_power` present in `before` and absent in `after`.
   * Never read `hexes`, `spotted_*`, non-own-side economy, or private diplomatic fields (`morale_bps`, `mobilization_bps`) (`CINV-2`).
2. **`EngineTransportHost<E, F, X>` Lifecycle & Atomic `InitMatch`:**
   * `AbiVersion` succeeds before or after `InitMatch`, returning `PROTOCOL_ABI_VERSION`; every match-scoped command before `InitMatch` returns `EngineTransportErrorCode::MatchNotInitialized`.
   * `InitMatch` verifies `factory.supports_init_match()` (else `UnsupportedOperation`) and exact `request.abi_version == PROTOCOL_ABI_VERSION` (else `AbiMismatch` before loading), handles `DirectoryPath` via a target-gated dispatch split (under `#[cfg(not(target_arch = "wasm32"))]`, validates non-empty and NUL-free path and calls `scenario_schema::load_from_dir`; under `#[cfg(target_arch = "wasm32")]`, returns `EngineTransportErrorCode::UnsupportedOperation`) or decodes `OpenHexArchiveBase64` (`decode_openhex_base64` requires pre-allocation encoded-length validation against `MAX_OPENHEX_BASE64_DECODED_BYTES` and RFC 4648 §3.5 canonical zero-padding-bit validation), and constructs the new engine via `factory.create_engine(bundle, match_seed.to_u64())` *before* replacing any active engine session and `session_match_seed` (atomic on failure), returning `EngineTransportResponse::StateSummary { summary }` on success.
   * `session_match_seed: MatchSeedHex` (set on `InitMatch` and `from_engine(engine, match_seed)`) rejects `ExecuteTheaterPlan` requests where `request.match_seed != session_match_seed` with `EngineTransportErrorCode::InvalidRequest`.
   * `EngineTransportHost` keeps zero duplicate cloned `FowView` baseline: `GetStage2DeltaSummary` and `FinishStage2` compute `Stage2aDeltaSummary` directly from `(engine.active_fow_view()?, engine.stage2_validation_view()?)` leveraging `FowSession`'s frozen Stage 2 view (`RSK-072`), tracking only `stage2_committed_actions: u32` (initialized to `0` on `InitMatch` and `from_engine`, reset to `0` strictly after `Ok(...)` engine lifecycle transitions—`InitMatch`, `BeginStage2`, `FinishStage2`, `EndTurn`—or after an `Ok` `ApplyAction` victory auto-exit where `engine.stage() != TurnExecutionStage::Stage2Strategic`, and incremented via `saturating_add(1)` strictly after an `Ok` `ApplyAction` while remaining in `Stage2Strategic`).
   * `ExecuteTheaterPlan` returns `EngineTransportResponse::TheaterPlanExecuted { result }` whenever `execute_theater_plan` returns `Ok(result)` (including when `result.halted_error.is_some()`), and `EngineTransportResponse::Error` on zero-mutation pre-validation failures (`Err(TacticalError)`). Amended by Cut 14 (`wasm_bridge`): when that failure is `TacticalErrorCode::MatchEnded`, the error carries `EngineTransportErrorCode::TacticalError` with `fow_error_code: MATCH_ENDED`, as the other requests that would change an ended match already do, so that a client can tell a victory inside the turn from a fault; before, `fow_error_code` was `null` in this one case.
3. **`open-hex-stdio-host` Framing & CLI Contract:**
   * `run_stdio_host` performs bounded byte-level incremental reads (`<= MAX_STDIO_LINE_BYTES`), strips optional `\r\n` or `\n` endings, returns `InvalidRequest` on invalid UTF-8 or blank lines without aborting, drains oversized lines to the next `\n` or EOF (emitting `FramingLimitExceeded` even when EOF terminates an oversized-line drain), writes compact single-line JSON + `\n` + `flush()`, exits `0` on `Shutdown` or EOF, and never prints non-protocol logs to stdout.
   * CLI flags, exit codes & developer/operator stderr diagnostics: `open-hex-stdio-host --abi-version` writes exact `<64-hex>\n` (`PROTOCOL_ABI_VERSION` + LF) to stdout and exits `0`; invalid CLI arguments exit `2` with a static stderr usage diagnostic naming the invalid usage and valid invocation forms (`--abi-version` or no arguments for JSON-lines stdio mode); fatal stdin/stdout I/O errors exit `1` with a static stderr diagnostic identifying the I/O failure cause and stream (`stdin`/`stdout`). Illustrative stderr examples for the developer/operator:
     * Usage error (exit `2`): `open-hex-stdio-host: invalid arguments; usage: open-hex-stdio-host [--abi-version]`
     * Fatal I/O error (exit `1`): `open-hex-stdio-host: fatal stdio I/O failure while reading stdin`
4. **Trust Model, Wire Defaults & Static Error Mapping:**
   * **Caller Scope & Credential Boundary:** `open-hex-stdio-host` is strictly invoked by a trusted same-user local parent process over private stdio pipes (never network-exposed), with zero runtime-only LLM API credentials (`CINV-3`) crossing `tactical_executor`. `DirectoryPath` is a trusted local-parent input; `TheaterPlanBundle` and `TurnAction` are untrusted inputs validated fail-closed.
   * **Wire Defaults & `CINV-2` Split:** `side_id: None` defaults to `engine.active_side_id()` on `GetFowView`, `GetTheaterFowSlice`, and `GetTurnLogs`; `ao_margin_hexes: None` forwards to `engine.theater_fow_slice`'s default. `EngineTransportHost` delegates side-scoped FoW queries to `SimulationEngine`, while the trusted parent coordinator enforces caller-side `CINV-2` isolation across side-specific LLM agents.
   * **Static Non-Reflecting Error Mapping** (zero path, base64, or raw JSON reflection): framing > `MAX_STDIO_LINE_BYTES` or `decode_openhex_base64` `TacticalErrorCode::FramingLimitExceeded` -> `FramingLimitExceeded`; `serde_json::Error` / non-UTF-8 / blank line / `match_seed` mismatch / empty or NUL `DirectoryPath` -> `InvalidRequest`; ABI mismatch -> `AbiMismatch`; uninitialized session -> `MatchNotInitialized`; `DirectoryPath` on `wasm32` / `NoEngineFactory` `InitMatch` -> `UnsupportedOperation`; `ScenarioError` / `InvalidBase64` -> `ScenarioLoadFailed`; `ValidationError` -> `ValidationFailed` (`validation_error: Some`); `FowError` -> `EngineError` (`fow_error_code: Some`); remaining `TacticalError` variants -> `TacticalError` (`fow_error_code` if `Fow(code)`).

#### 2.3.5 `crates/xtask` Codegen & Dual `PROTOCOL_ABI_VERSION` Sync (`RSK-079`, `RSK-125`, `RSK-126`)

* `crates/xtask` adds `tactical_executor = { path = "../tactical_executor", features = ["codegen"] }` and exports **21 root wire DTOs** (preserving all 12 Cut 1–3 root DTOs plus 9 Cut 5 root DTOs: `OperationalPlan`, `AirDirectivePlan`, `NavalMissionPlan`, `TheaterPlanBundle`, `Stage2aDeltaSummary`, `TacticalExecuteRequest`, `TacticalExecuteResponse`, `EngineTransportRequest`, `EngineTransportResponse`).
* `crates/xtask` preserves `write_generated(out_dir)` and `check_generated(out_dir)` scoped to `MANAGED_SUBDIRS = &["schemas", "ts"]`, and adds `write_rust_protocol_abi(path)` and `check_rust_protocol_abi(path)` defaulting to `<workspace_root>/crates/tactical_executor/src/protocol_abi.rs`. Root `.gitattributes` pins `crates/tactical_executor/src/protocol_abi.rs text eol=lf` to prevent Windows CRLF checkout drift.
* **Dual-Target Safety, Path Validation & Symmetric CLI Matrix:** `write_rust_protocol_abi` enforces single-file-only write semantics (never scanning, modifying, or pruning sibling `.rs` files in `path.parent()`). Both `write_rust_protocol_abi` and `check_rust_protocol_abi` apply `normalize_path_for_lstat` and symlink/reparse rejection: `path.parent()` must be an existing non-symlink/non-reparse **directory**, while `path` (when present) must be a non-symlink/non-reparse **regular file**. `codegen` pre-validates both active targets (`out_dir` plus `MANAGED_SUBDIRS`, and `rust_abi_file` plus its parent) before performing any disk write to avoid split-brain updates, and excludes `protocol_abi.rs` from `GeneratedBundle::canonical_hash_inputs` to avoid circular hashing. Both `codegen` and `check` share a symmetric CLI matrix for `--out-dir <DIR>` and `--rust-abi-file <FILE>`:
  * Neither flag: processes default `packages/protocol-types/generated` and default `crates/tactical_executor/src/protocol_abi.rs`.
  * `--out-dir <DIR>` only: processes custom `out_dir` and skips the Rust ABI file.
  * `--rust-abi-file <FILE>` only: processes default `packages/protocol-types/generated` and the custom Rust ABI file.
  * Both flags: processes both custom targets.
* **CLI Diagnostics & Tests:** `cargo run -p xtask -- check` and `cargo run -p xtask -- codegen` report human-readable stderr diagnostics to the developer/CI operator naming the failure cause, offending artifact or path, and remediation (`cargo run -p xtask -- codegen` for drift, or removing/fixing symlink/non-regular-file/non-directory targets for policy errors). `check` reports missing, modified, CRLF, or non-file drift symmetrically in `check_rust_protocol_abi` and exits non-zero on drift or policy violation. Illustrative stderr examples:
  * Drift (`check`): `xtask check failed: crates/tactical_executor/src/protocol_abi.rs is out of sync with packages/protocol-types; run \`cargo run -p xtask -- codegen\` to regenerate.`
  * Policy (`codegen`/`check`): `xtask policy error: refusing to access symlink or non-regular target crates/tactical_executor/src/protocol_abi.rs; restore a regular file under a non-symlink directory.`
  Existing `crates/xtask/tests/fog_of_war_codegen.rs` migrates to Cut 3 subset preservation, and new `crates/xtask/tests/tactical_executor_codegen.rs` verifies the 21-root-DTO Cut 5 closure, Draft 2020-12 strict objects, zero `bigint`, ECMAScript Modules (ESM) `.js` imports, and Rust/TS `PROTOCOL_ABI_VERSION` parity.

### 2.4 System Invariants

| Invariant ID | Upholds | Rule & Enforcement |
| :--- | :--- | :--- |
| **INV-1** | `CINV-1` | **Cross-Platform Determinism & Isolated AI RNG:** All pathfinding, prioritization, and `AiRngKey` draws use deterministic integer math, `BTreeMap`/`BTreeSet` iteration, and isolated step counters (§§2.3.2–2.3.3)—never touching `WorldState::action_seq` or `SimRngKey`—producing bit-identical results across `x86_64` and `wasm32`. |
| **INV-2** | `CINV-2` | **Fog-of-War & Own-Side Delta Isolation:** `tactical_executor` inspects strictly `FowView`, `Stage2ValidationView`, and `StaticScenario`; `compute_stage2a_delta_summary` exposes strictly own-side deltas; and `EngineTransportError` uses strictly non-reflecting static templates (§2.3.4). |
| **INV-3** | `CINV-4` | **Pre-Validated Forward-Only Execution & Always-Legal Fallback:** Pre-validation fails with zero mutations; every emitted `TurnAction` passes `validate_action` before `apply_action`; live FoW reveals resolve forward-only with partial commits preserved on mid-execution halts; and domain-isolated `FallbackPolicy` degrades deterministically to legal actions (§§2.3.1, 2.3.3). |
| **INV-4** | `CINV-6` | **Uniform Rust-Side Subtree Ownership Enforcement:** Every incoming plan undergoes `RoleTopology`, cycle-guarded `FowView` subtree, and `DiplomaticStatusView` control validation, preventing cross-theater or foreign entity orders (§2.3.1). |
| **INV-5** | Packaging / ABI | **WASM Isolation & Dual Rust/TS ABI Lockstep:** `codegen`, `stdio-host`, and `fog_of_war/testkit` never leak into `wasm32` normal dependencies (§2.5); `packages/protocol-types` stays `bigint`-free and byte-synced with `crates/tactical_executor/src/protocol_abi.rs` (§2.3.5). |
| **INV-6** | Brownfield | **Upstream Simulation Crate Preservation:** `crates/scenario_schema`, `crates/sim_core`, `crates/fog_of_war`, and `crates/ground_and_supply` undergo zero edits and zero test regressions. |

### 2.5 External Versions

* **Toolchain:** `rust-toolchain.toml` (`1.100.1`), `Node 22 LTS`, `pnpm@12.25.1`, `typescript@6.0.3` (`packages/protocol-types`), and `wasm-bindgen-cli@0.2.130` (matching `wasm-bindgen = "=0.2.130"` per `RSK-078`); no external HTTP/RPC APIs or net-new Cargo dependencies are introduced in Cut 5.
* **Cargo Dependencies (`crates/tactical_executor`):**
  * `[dependencies]`: workspace-pinned `serde = { workspace = true }` (`1.0.229`), `serde_json = { workspace = true }` (`1.0.154`), `thiserror = { workspace = true }` (`2.0.21`), `scenario_schema`, `sim_core`, `fog_of_war`, `ground_and_supply`, plus optional `schemars` (`1.2.3`) and `ts-rs` (`12.0.1`) strictly behind `codegen`. Added to root `Cargo.toml` `[workspace] members` and `default-members` (`RSK-124`), enforcing the workspace panic-free lint gate (`RSK-123`).
  * `[dev-dependencies]`: `fog_of_war` (`features = ["testkit"]`, `RSK-088`); `[target.'cfg(target_arch = "wasm32")'.dev-dependencies]`: `wasm-bindgen = { workspace = true }` (`=0.2.130`), `wasm-bindgen-test = { workspace = true }` (`0.3.80`).
  * `crates/xtask` (excluded from workspace `default-members`) enables `tactical_executor/codegen` solely during codegen and drift checks (`RSK-079`).

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* `crates/tactical_executor` library crate (workspace `members` and `default-members`) implementing §§2.2–2.3, including optional `codegen` feature and native `open-hex-stdio-host` binary gated behind `required-features = ["stdio-host"]`.
* `crates/xtask` extension adding the 9 Cut 5 root wire DTOs (21 total) and dual Rust/TS `PROTOCOL_ABI_VERSION` emission and drift checking (`crates/tactical_executor/src/protocol_abi.rs` + `packages/protocol-types/generated/**`), plus root `.gitattributes` LF rule `crates/tactical_executor/src/protocol_abi.rs text eol=lf`.

### 3.2 Explicit Non-Goals

* **No Stage 2 Strategic-Order Wire DTO Wrappers in Cut 5 (`RSK-012` boundary clarification):** Stage 2 strategic actions reuse `sim_core::TurnAction` directly, limiting Cut 5 Stage 2 DTO ownership to `Stage2aDeltaSummary` (see §3.3).
* **No LLM prompts, memory banks, or HTTP proxy (`RSK-038`):** Prompt assembly, token packing, memory compaction, provider retries, and the `127.0.0.1` Node launcher/proxy live strictly in Cuts 6–7 (`agent_prompts_and_memory`, `llm_orchestrator`).
* **No full-nation strategic AI (`RSK-036`):** Economy/R&D/diplomacy/production planning and full-turn strategic `FallbackPolicy` live strictly in Cut 13 (`standard_ai`), which will reuse `TacticalExecutor`.
* **No `wasm-bindgen` browser facade or `RenderSlice` transport (`RSK-037`):** Browser/Node WASM bindings live strictly in Cut 14 (`wasm_bridge`), which reuses `tactical_executor`'s `EngineTransport` wire DTOs and `PROTOCOL_ABI_VERSION` while serving `fog_of_war::RenderSlice` directly to Cut 15 `map_renderer` (omitting `GetRenderSlice`/`RenderSlice` from Cut 5's transport envelope).
* **No `stdio-host` supervisor timeouts or Node process spawning (`RSK-131`, `RSK-144`):** Child-process path discovery, per-request watchdog timeouts, and parent-exit cleanup live in Cut 7 `llm_orchestrator`'s Node `EngineTransport`.
* **No direct hex-level LLM tactical execution in v1:** Only the swappable `TacticalExecutor` trait and deterministic CPU implementation ship in v1 (see §3.3).

### 3.3 Deferred Options

| Option | Decision | Rationale / Revisit Path |
| :--- | :--- | :--- |
| Dedicated Cut 5 Stage 2 strategic-order DTOs (`RSK-012`) | Deferred / Reused `sim_core::TurnAction` | Stage 2 strategic orders reuse `sim_core::TurnAction` (`EconomyAction`, `CampaignAction`, `GroundAction::ReassignCommand`) directly in `packages/protocol-types`, leaving Cut 5 Stage 2 wire ownership to `Stage2aDeltaSummary` and LLM-only Stage 2 response wrappers to Cut 6 `agent_prompts_and_memory`. |
| Full-map flow-field / Dijkstra tactical pathfinding | Rejected (`RSK-018`) | Movement-range-bounded A* (`MAX_FORWARD_ASTAR_NODES = 2_048`) + `MAX_STRATEGIC_SEARCH_NODES = 512` bounded guidance runs in indexed `O(N_nodes * log N_nodes)` time per search using a per-`state_revision` `BTreeMap`/`BTreeSet` spatial index, scaling independently of global map size; ceilings can be tuned later if multi-continent scenarios require deeper strategic corridors. |
| External `base64` crate dependency for `OpenHexArchiveBase64` | Deferred / Avoided | A ~50-line strict RFC 4648 pure-Rust decoder with pre-allocation size cap avoids adding a net-new Cargo dependency while staying panic-free on `wasm32`. |
| Multi-turn end-to-end naval/air combat soak tests | Deferred to Cut 11 (`RSK-070`, `RSK-095`) | Cut 5 verifies naval/air planning and `ReferenceEngine`'s 6 supported actions (plus clean degradation on unsupported actions); full multi-domain combat soaks run once `naval_and_air_ops` and `turn_engine` land. |
| LLM-backed `TacticalExecutor` implementation | Deferred post-v1 | Swappable `TacticalExecutor` trait and wire `TacticalExecuteRequest`/`Response` DTOs keep post-v1 pluggability intact without runtime LLM coupling in Cut 5. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [x] | `Cargo.toml` workspace membership for `crates/tactical_executor` | unit, linter |
| [x] | Root `.gitattributes` LF rule for `crates/tactical_executor/src/protocol_abi.rs` (`text eol=lf`) | linter |
| [x] | `crates/tactical_executor` canonical Stage 3 plan, `Stage2aDeltaSummary`, `TacticalExecutor`, and `EngineTransport` wire DTOs (`codegen`-gated) | unit, linter |
| [x] | `crates/tactical_executor` Rust-side `RoleTopology` / subtree ownership validator and domain-isolated `FallbackPolicy` (`Hold` / `RepeatPriorPlan`) | unit, linter |
| [x] | `crates/tactical_executor` movement-range-bounded clockwise 6-neighbor A* (land + sea + goal-centered bounded strategic guidance) and `AiRngKey` tie-breaking | unit, linter |
| [x] | `crates/tactical_executor` `TacticalExecutor` trait and `DeterministicTacticalExecutor` (ground combined-arms, live FoW adaptation, Field HQ positioning, naval/air spatial execution) | unit, linter |
| [x] | `crates/tactical_executor` `compute_stage2a_delta_summary`, `EngineTransportHost` (`EngineFactory`), and feature-gated `open-hex-stdio-host` binary (`stdio-host`) | unit, linter |
| [x] | `crates/xtask` 21-root-DTO codegen + dual Rust/TS `PROTOCOL_ABI_VERSION` sync and regenerated `packages/protocol-types/generated/` | unit, linter |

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
| **INV-6** | `unit` | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **Native Unit & Integration Tests (`tactical_executor`):**
   * `cargo test -p tactical_executor` — covers wire DTO `Serialize`/`Deserialize` round-trips (including `EngineTransportResponse`, `TacticalHaltError`/`TacticalHaltCode`, parameterless variant unknown-field rejection, `MatchSeedHex`, and strict `decode_openhex_base64` RFC 4648 padding), `compute_stage2a_delta_summary` (preconditions, own-side deltas, `unlocked_tech_tier_changes` `after_tier`, `belligerent_changed_to_true`, zero FoW/private leakage), Rust-side `RoleTopology` (per-power sparse roles) / cycle-guarded `FowView` / `DiplomaticStatusView` ownership validation, domain-isolated `FallbackPolicy` (`Option<TheaterPlanBundle>`, `Hold`, `RepeatPriorPlan` with `None` slots and `1 <= sub_plan.turn <= view.turn`, domain-atomic `RelocateFieldHq`-only fallback replacement, `Embarked` exclusion, O(1) pre-strip nested-vector caps, & per-ID stripping), clockwise 6-neighbor land/sea A* (strict `<` relaxation, `MAX_FORWARD_ASTAR_NODES` cap, `start_hex` ZOC exemption, diplomatic-filtered land backward Dijkstra with `step_movement_cost_visible`, `SeaGoalMode::ExactHex`/`AdjacentSeaHex` termination, spotted non-friendly Task Force exclusion on all sea steps), `DeterministicTacticalExecutor` parity against stateless `find_bounded_land_path` and `find_bounded_sea_path` across mid-Phase-B Task Force reveals/removals and mixed Infantry plus Armor combined-arms objectives, live execution over `GroundSliceEngine` (`victor().is_some()` short-circuit, `TacticalHaltError` partial-commit retention including `UnexpectedValidationFailure`, `Offensive`/`Balanced`/`Defensive`/`Hold` postures, `ground_hold_fallback` precedence, stationary `EntrenchUnit` decoupling, `UnreachableTarget` and original `objective_index` scoping with zero probe noise, unconditional post-move FoW adaptation, `FieldHq` edge rules with per-HQ `active_fow_view` refresh and `Embarked` exclusion, `AiRngKey` equal-score tie-breaking), `ReferenceEngine` end-to-end execution of its 6 supported naval/air actions (`AssembleTaskForce`, `DisbandTaskForce`, `MoveTaskForce`, `SetConvoyMission` including `Clear` off-route and `Raid`/`Escort` unblocked-hex approach, `RebaseAirWing`, `SetAirDirective`) alongside `EmbarkGroundUnit` (coastal/port & Phase C exclusion)/`DisembarkGroundUnit`/`NavalAttack`/`AmphibiousAssault` planning, bounded sea approach, and clean `ValidationRejected`/`DomainNotSupported` degradation, plus `EngineTransportHost` atomic `InitMatch` (`StateSummary`), `FramingLimitExceeded` base64 mapping, `session_match_seed` parity, `engine()` accessor, and `stage2_committed_actions` lifecycle tests.
   * `cargo test -p tactical_executor --features stdio-host` (`RSK-124`) — tests `--abi-version` stdout + exit `0`, invalid CLI flag exit `2` + stderr usage diagnostic, fatal I/O exit `1` + stderr diagnostic, and spawns `open-hex-stdio-host` end-to-end over stdin/stdout verifying handshake, `AbiMismatch`, `InitMatch` via `DirectoryPath` and `OpenHexArchiveBase64`, Stage 2 lifecycle, live `ValidateAction`/`ApplyAction`/`ExecuteTheaterPlan`/`EndTurn`, CRLF/blank/invalid-UTF-8/`FramingLimitExceeded` (including EOF mid-drain) recovery, and clean `Shutdown` exit `0`.
2. **WebAssembly Parity & Dependency Isolation:**
   * `cargo check --target wasm32-unknown-unknown -p tactical_executor`
   * `cargo test --target wasm32-unknown-unknown -p tactical_executor --test wasm_parity` — asserts bit-identical `applied_actions`, `WorldStateHash`, A* paths, and `EngineTransportHost` `.openhex` base64 execution (plus `DirectoryPath` `UnsupportedOperation` rejection) between native and `wasm32-unknown-unknown` on Node 22 LTS.
   * `cargo tree --target wasm32-unknown-unknown -e normal -f "{p} {f}" -p tactical_executor` — asserts zero `schemars`, `ts-rs`, `fog_of_war/testkit`, or `stdio-host` leakage into `wasm32` production dependencies.
3. **Codegen, TypeScript & Upstream Preservation:**
   * `cargo run -p xtask -- check` — asserts all 21 root JSON Schemas, TypeScript DTOs, `ts/protocol_abi.ts`, and `crates/tactical_executor/src/protocol_abi.rs` are byte-identical, LF-normalized, and `bigint`-free (with symmetric `--out-dir`/`--rust-abi-file` matrix and drift/policy stderr diagnostics).
   * `cargo test -p xtask` (including `tactical_executor_codegen`, symmetric `--out-dir`/`--rust-abi-file` `codegen`/`check`, dual-target pre-validation, sibling `.rs` preservation, and Windows NTFS junction checks), `pnpm --filter @open-hex/protocol-types run build` (`tsc 6.0.3` clean compilation), and `node --input-type=module -e "import { PROTOCOL_ABI_VERSION } from './packages/protocol-types/dist/index.js'; if (!/^[0-9a-f]{64}$/.test(PROTOCOL_ABI_VERSION)) process.exit(1);"` (offline Node 22 LTS ESM import smoke-check).
   * `cargo fmt --all -- --check`, `cargo clippy -p tactical_executor --all-targets -- -D warnings`, `cargo clippy -p tactical_executor --features codegen --all-targets -- -D warnings`, `cargo clippy -p tactical_executor --features stdio-host --all-targets -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p tactical_executor -- -D warnings`, `cargo clippy -p xtask --all-targets -- -D warnings`, `cargo test` (workspace `default-members`), and `cargo test -p scenario_schema --features cli`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
