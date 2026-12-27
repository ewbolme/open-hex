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

`crates/tactical_executor` is the pure-Rust tactical execution layer, canonical Stage 2a delta / Stage 3 plan / `EngineTransport` wire Data Transfer Object (DTO) source of truth, and Cuts 1–7 native JSON-lines stdio engine host for Open-Hex (while Stage 2 strategic orders reuse `sim_core::TurnAction` directly; see §§3.2–3.3). Sitting above `crates/sim_core`, `crates/fog_of_war`, and `crates/ground_and_supply`, it decouples high-level theater planning from hex-level simulation via a swappable `TacticalExecutor` trait, enforces Rust-side command-subtree ownership validation and always-legal `FallbackPolicy` degradation, executes validated theater plans live under Fog of War (FoW) with bounded pathfinding and isolated AI pseudorandom number generator (PRNG) streams, exports JSON Schemas, TypeScript DTOs, and dual-emitted `PROTOCOL_ABI_VERSION` Application Binary Interface (ABI) fingerprints via `crates/xtask` into `packages/protocol-types`, and provides the feature-gated `open-hex-stdio-host` binary sharing the `EngineTransport` envelope with Cut 14 `wasm_bridge`.

### 1.2 Problem Statement

With `scenario_schema`, `sim_core`, `fog_of_war`, and `ground_and_supply` verified, Open-Hex can run deterministic land turns in Rust, but TypeScript Cuts 6–7 (`agent_prompts_and_memory`, `llm_orchestrator`) have neither shared schema-validated Stage 2a delta / Stage 3 operational plan / `EngineTransport` wire DTOs in `packages/protocol-types`, nor a deterministic tactical executor translating theater plans into legal `TurnAction`s under Fog of War, nor a native Cuts 1–7 stdio host process to drive `GroundSliceEngine` before `wasm_bridge` lands at Cut 14. Pinning all three contracts in `tactical_executor` now establishes the single cross-language ABI and swappable tactical execution seam reused verbatim by `llm_orchestrator`, `standard_ai`, and `wasm_bridge`.

### 1.3 Measurable Goals

| Goal ID | Measurable Target |
| :--- | :--- |
| **G-1** | `crates/tactical_executor` defines canonical `bigint`-free Rust wire DTOs (§2.2.2) for Stage 3 plans, Stage 2a own-side deltas, `TacticalExecutor` requests/responses, and `EngineTransport` envelopes (with Stage 2 strategic actions reusing `sim_core::TurnAction`), exported by `crates/xtask` into `packages/protocol-types` alongside dual-emitted Rust/TS `PROTOCOL_ABI_VERSION` passing `cargo run -p xtask -- check` and TypeScript compilation. |
| **G-2** | Rust-side `RoleTopology` and `FowView` subtree validation (§2.3.1) uniformly inspects all incoming `OperationalPlan`, `AirDirectivePlan`, and `NavalMissionPlan` DTOs, rejecting invalid root scopes fail-closed and degrading out-of-subtree, foreign, out-of-bounds, or invalid spatial targets; domain-isolated `FallbackPolicy` (`Hold` / `RepeatPriorPlan`) recovers gracefully with zero errors. |
| **G-3** | `DeterministicTacticalExecutor` executes validated ground theater plans live unit-by-unit (§2.3.3) via FoW-bounded land A* and goal-centered bounded strategic guidance (§2.3.2), adapting live to FoW reveals with zero Stage 3 rollback, combined-arms sequencing, at-most-once Field HQ positioning, and `AiRngKey`-isolated tie-breaking. |
| **G-4** | `DeterministicTacticalExecutor` executes validated air and naval directives using `StaticScenario` spatial predicates and bounded sea A* (§§2.3.1–2.3.3), verified end-to-end against `fog_of_war::testkit::ReferenceEngine`'s 6 supported naval/air actions (`AssembleTaskForce`, `DisbandTaskForce`, `MoveTaskForce`, `SetConvoyMission`, `RebaseAirWing`, `SetAirDirective`), while testing `EmbarkGroundUnit`, `DisembarkGroundUnit`, `NavalAttack`, and `AmphibiousAssault` planning, bounded sea approach, and clean `ValidationRejected`/`DomainNotSupported` degradation. |
| **G-5** | `compute_stage2a_delta_summary` (§2.3.4) derives strictly own-side economic, resource, research, production-queue, belligerency, and decision deltas from `(before: &FowView, after: &Stage2ValidationView)` with zero map-visibility or enemy-state leakage (`CINV-2`). |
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
| `MAX_PLAN_OBJECTIVES` | `usize = 128` | Per-plan cap on ground, air, or naval objective entries for bounded wire processing. |
| `MAX_WAYPOINTS_PER_OBJECTIVE` | `usize = 64` | Per-objective cap on `AdvanceAxis::waypoints`. |
| `MAX_ASSIGNED_UNITS_PER_OBJECTIVE` | `usize = 256` | Per-objective cap on `assigned_units` vectors in `GroundObjective`. |
| `MAX_SHIPS_PER_FLEET` | `usize = 128` | Per-objective cap on `AssembleFleet::ship_ids`. |
| `MAX_PLAN_NOTES_BYTES` | `usize = 2_048` | UTF-8 byte ceiling on optional non-simulation `notes` metadata fields. |
| `MAX_STDIO_LINE_BYTES` | `usize = 32 * 1024 * 1024` | Maximum single JSON-line request length accepted by `open-hex-stdio-host` (32 MiB). |
| `MAX_OPENHEX_BASE64_DECODED_BYTES` | `usize = 23 * 1024 * 1024` | Maximum decoded `.openhex` archive byte size (23 MiB, expanding to ~30.67 MiB base64 with >1.3 MiB JSON envelope headroom under `MAX_STDIO_LINE_BYTES`). |

#### 2.2.2 Canonical Wire DTOs (`#[serde(deny_unknown_fields)]`, `codegen`-Gated, Zero `bigint`)

Every wire DTO derives `Debug, Clone, PartialEq, Eq, Serialize, Deserialize` plus `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]`, uses only JSON-safe integers (`u8`, `u16`, `u32`, `SafeI64` — zero `u64`/`i64`/`usize` so `xtask` emits zero `bigint`), and uses deterministic `BTreeMap`/`BTreeSet` collections. Structs and struct-variant enums use `#[serde(deny_unknown_fields)]` (with `#[serde(tag = "kind" | "op", rename_all = "snake_case")]` on struct-variant enums); unit string enums use `#[serde(rename_all = "snake_case")]` (`OperationalPosture`, `FallbackPolicyMode`, `TacticalDomain`) or `#[serde(rename_all = "SCREAMING_SNAKE_CASE")]` (`DegradedObjectiveReason`, `EngineTransportErrorCode`). Every parameterless variant of internally-tagged `EngineTransportRequest` (7 ops: `AbiVersion`, `GetStateSummary`, `BeginStage2`, `GetStage2DeltaSummary`, `FinishStage2`, `EndTurn`, `Shutdown`) and `EngineTransportResponse` (2 kinds: `ValidationOk`, `ShutdownAck`) uses empty-struct `{}` / workspace `EmptyObject` wire deserialization with `#[cfg_attr(feature = "codegen", schemars(deny_unknown_fields))]` to reject unknown fields at runtime (`serde#2294`) and emit strict Draft 2020-12 `additionalProperties: false` object schemas. Theater root fields standardize on `theater_command_id: CommandNodeId` across all plans, `TacticalExecuteRequest`, and `GetTheaterFowSlice` (reserving `command_node_id` strictly for `FieldHq` in `RelocateFieldHq`), while domain item lists retain `objectives` (`OperationalPlan`), `directives` (`AirDirectivePlan`), and `missions` (`NavalMissionPlan`).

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
   * **`Stage2aDeltaSummary`:** `{ major_power_id: MajorPowerId, turn: u32, committed_action_count: u32, economy_before: PowerEconomyView, economy_after: PowerEconomyView, fuel_delta: SafeI64, manpower_delta: SafeI64, available_ic_delta: SafeI64, material_deltas: BTreeMap<MaterialId, SafeI64>, unlocked_tech_tier_changes: BTreeMap<TechTrackId, u8>, newly_queued_production_count: u32, belligerent_changed_to_true: Vec<NationId>, resolved_pending_decisions: Vec<EventId> }`.
4. **`TacticalExecutor` Request / Response DTOs (`RSK-037`, `RSK-059`, `RSK-105`):**
   * **`FallbackPolicyMode`:** `Hold | RepeatPriorPlan` (`snake_case`).
   * **`TacticalDomain`:** `Ground | Air | Naval` (`snake_case`).
   * **`DegradedObjectiveReason`** (`SCREAMING_SNAKE_CASE`): `OutOfSubtree | ForeignOwner | EntityNotFound | OutOfBounds | InvalidSpatialTarget | DuplicateAssignment | DomainNotSupported | ValidationRejected | UnreachableTarget | PlanOwnershipRejected`.
   * **`DegradedObjectiveNote`:** `{ domain: TacticalDomain, objective_index: Option<u32>, reason: DegradedObjectiveReason, from_prior_plan: bool }` (`objective_index` is `None` for whole-plan `PlanOwnershipRejected`, and `from_prior_plan` is `true` when originating from `prior_plan`).
   * **`TacticalExecuteRequest`:** `{ match_seed: MatchSeedHex, major_power_id: MajorPowerId, role_id: RoleId, theater_command_id: CommandNodeId, plan: Option<TheaterPlanBundle>, fallback_mode: FallbackPolicyMode, prior_plan: Option<TheaterPlanBundle> }` (`plan: None` unconditionally triggers full-theater fallback; `match_seed` is retained for direct `TacticalExecutor::execute_theater_plan` callers while `EngineTransportHost` enforces parity with `session_match_seed`).
   * **`TacticalExecuteResponse`:** `{ applied_actions: Vec<TurnAction>, events: Vec<FilteredDomainEvent>, combat_reports: Vec<CombatReport>, fallback_used: bool, degraded_objectives: Vec<DegradedObjectiveNote>, visibility_expanded: bool, ai_steps_executed: u32, final_state_hash: DigestHex, halted_error: Option<TacticalErrorCode> }` (`ai_steps_executed` equals the exact count of `AiRngKey` draws performed; `halted_error` records any mid-execution engine, RNG, or overflow halt while preserving all committed actions).
5. **Shared `EngineTransport` Wire Envelope (`RSK-037`, `RSK-087`, `RSK-125`, `RSK-126`, `REV-075`):**
   * **`ScenarioLoadSource`** (tagged `kind`):
     * `DirectoryPath { path: String }` — native `stdio-host` only; rejected with `EngineTransportErrorCode::UnsupportedOperation` on `wasm32`.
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
     * `GetTheaterFowSlice { side_id: Option<SideId>, major_power_id: MajorPowerId, theater_command_id: CommandNodeId, ao_margin_hexes: Option<u8> }`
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

* **`TacticalErrorCode`:** `InvalidScope | StageViolation | MatchEnded | Fow(FowErrorCode) | IntegerOverflow | SerializationError | InvalidBase64 | FramingLimitExceeded` — derives `Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize` plus `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS), schemars(deny_unknown_fields))]` with `#[serde(rename_all = "SCREAMING_SNAKE_CASE", deny_unknown_fields)]` so `TacticalExecuteResponse::halted_error` exports cleanly under strict object schema checks.
* **`TacticalError`:** `#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]` exposing `pub code: TacticalErrorCode` and `pub message: &'static str`.
* **Validated Plan DTO:** `pub struct ValidatedTheaterPlan { pub operational: Option<OperationalPlan>, pub air: Option<AirDirectivePlan>, pub naval: Option<NavalMissionPlan>, pub ground_hold_fallback: bool, pub fallback_used: bool, pub degraded_objectives: Vec<DegradedObjectiveNote> }`.
* **Swappable Trait & Default Executor:**
  * `pub trait TacticalExecutor { fn execute_theater_plan<E: SimulationEngine>(&self, engine: &mut E, request: &TacticalExecuteRequest) -> Result<TacticalExecuteResponse, TacticalError>; }`
  * `#[derive(Debug, Clone, Copy, Default)] pub struct DeterministicTacticalExecutor;` implementing `TacticalExecutor`.
* **Public Planning, Validation & Stage 2a Helpers:**
  * `pub fn validate_theater_plan_bundle(view: &FowView, scenario: &StaticScenario, role_topology: &RoleTopology, request: &TacticalExecuteRequest) -> Result<ValidatedTheaterPlan, TacticalError>` — root scope, `RoleTopology`, subtree ownership, spatial validation, and domain-isolated `FallbackPolicy` (§2.3.1).
  * `pub fn find_bounded_land_path(view: &FowView, scenario: &StaticScenario, unit_id: &UnitId, goal: HexCoord) -> Option<Vec<HexCoord>>` — stateless movement-range-bounded land A* returning movement steps excluding `start_hex`, or `None` when already at `goal` or no strict progress is possible (§2.3.2); `DeterministicTacticalExecutor` reuses a turn-local goal cache internally.
  * `pub fn find_bounded_sea_path(view: &FowView, scenario: &StaticScenario, task_force_id: &TaskForceId, goal: HexCoord) -> Option<Vec<HexCoord>>` — stateless movement-range-bounded sea A* returning movement steps excluding `start_hex`, or `None` when already at target or no strict progress is possible (§2.3.2).
  * `pub fn compute_stage2a_delta_summary(before: &FowView, after: &Stage2ValidationView, active_power: &MajorPowerId, committed_action_count: u32) -> Result<Stage2aDeltaSummary, TacticalError>` — pure own-side Stage 2a delta projection (§2.3.4 #1).
  * `pub fn decode_openhex_base64(encoded: &str) -> Result<Vec<u8>, TacticalError>` — strict bounded RFC 4648 base64 decoder (§2.3.4 #2).
* **Generic Transport Host & Native Stdio Binary:**
  * `pub trait EngineFactory<E: SimulationEngine> { fn create_engine(&mut self, bundle: ScenarioBundle, match_seed: u64) -> Result<E, TacticalError>; fn supports_init_match(&self) -> bool { true } }`
  * `pub struct GroundSliceEngineFactory;` (constructs `GroundSliceEngine::from_scenario(bundle, match_seed)`), and `pub struct NoEngineFactory;` (`supports_init_match() == false`, returning `EngineTransportErrorCode::UnsupportedOperation` on `InitMatch`).
  * `pub struct EngineTransportHost<E: SimulationEngine, F = GroundSliceEngineFactory, X: TacticalExecutor = DeterministicTacticalExecutor>` — stateful transport dispatcher exposing `new(factory: F) -> Self`, `for_ground_slice()`, `from_engine(engine: E, match_seed: MatchSeedHex) -> EngineTransportHost<E, NoEngineFactory, DeterministicTacticalExecutor>`, `with_executor<X2: TacticalExecutor>(self, executor: X2) -> EngineTransportHost<E, F, X2>`, and `pub fn handle_request(&mut self, request: EngineTransportRequest) -> EngineTransportResponse` (§2.3.4 #2).
  * `#[cfg(feature = "stdio-host")] pub fn run_stdio_host<R: std::io::BufRead, W: std::io::Write>(reader: R, writer: W) -> Result<(), std::io::Error>` — bounded JSON-lines loop invoked by thin `src/bin/open_hex_stdio_host.rs` (`open-hex-stdio-host`, §2.3.4 #3).

### 2.3 Detailed Behavioral Contracts & Deterministic Rules

#### 2.3.1 Rust-Side Command-Subtree Validation & `FallbackPolicy` (`RSK-059`, `RSK-105`)

1. **Zero-Mutation Root Scope & `RoleTopology` Authorization:** Before any unit acts, verify `engine.victor().is_none()` (`MatchEnded`), `engine.stage() != TurnExecutionStage::Stage2Strategic` (`StageViolation`), and `request.major_power_id == *engine.active_power()` (`InvalidScope`). Inside `validate_theater_plan_bundle(view, scenario, role_topology, request)` (passed `engine.role_topology()`), fail closed with `TacticalErrorCode::InvalidScope` unless:
   * `request.major_power_id` is active and non-capitulated via `DiplomaticStatusView`.
   * `request.theater_command_id` exists in `view.friendly_command_nodes` with `node.major_power_id == request.major_power_id` and `matches!(node.kind, CommandNodeKind::TheaterBranchCommand)`.
   * `RoleTopology` binding (`REV-092`): if `role_topology` binds a `TheaterBranchCommander` role to `request.theater_command_id` for `request.major_power_id`, `request.role_id` equals that exact bound `RoleId`; in sparse `power_roles` scenarios lacking a binding for that theater, `request.role_id` is not bound to any other role or theater in `role_topology`.
2. **Cycle-Guarded Subtree Derivation & Entity Control:** Parent walks over `view.friendly_command_nodes` guard against cycles with a visited set (failing closed with `InvalidScope` on cycles) and verify `node.major_power_id == request.major_power_id` on every ancestor node. Build `subtree_nodes: BTreeSet<CommandNodeId>` containing `theater_command_id` plus every `FieldHq` child whose ancestor chain reaches `theater_command_id`. An entity belongs to the subtree iff it exists in `view`'s friendly entity map, its `command_node_id` is in `subtree_nodes`, and its `owner_nation` is active, non-capitulated, and controlled by `request.major_power_id` via `DiplomaticStatusView`.
3. **Uniform Plan Sanitization (`RSK-105`):**
   * If `request.plan` is `None`, unconditionally activate full-theater `FallbackPolicy` (`fallback_used = true`). If `Some(bundle)`, treat `None` sub-plans as intentionally empty domains without triggering fallback.
   * For each present sub-plan, verify `major_power_id == request.major_power_id`, `role_id == request.role_id`, `turn == view.turn`, `theater_command_id == request.theater_command_id`, item count `<= MAX_PLAN_OBJECTIVES`, and `notes` `<= MAX_PLAN_NOTES_BYTES`; otherwise record `PlanOwnershipRejected` (`objective_index: None`) and trigger domain-isolated fallback strictly for that sub-plan.
   * Validate each objective, stripping invalid entries as `DegradedObjectiveNote { domain, objective_index: Some(idx), reason, from_prior_plan }`: verify referenced entities belong to `subtree_nodes` (`EntityNotFound` / `ForeignOwner` / `OutOfSubtree`) and `HexCoord`s lie in bounds (`OutOfBounds`). Deduplicate ground `assigned_units` in `(priority DESC, objective_index ASC)` order and air/naval entity assignments (`air_wing_id`, `task_force_id`, `ship_id`) in ascending `objective_index` order (`DuplicateAssignment`). Enforce non-empty bounded `AdvanceAxis::waypoints` (`<= MAX_WAYPOINTS_PER_OBJECTIVE`), bounded `assigned_units` (`<= MAX_ASSIGNED_UNITS_PER_OBJECTIVE`), and domain spatial rules:
     * **`OperationalPlan`:** Land target hexes; `RelocateFieldHq` target node must be an active `FieldHq` in `subtree_nodes`.
     * **`AirDirectivePlan`:** Optional `rebase_to_airfield` must be an in-bounds friendly-access airfield hex; non-`StandDown` directive targets must satisfy `scenario.is_hex_in_airfield_range(...)` (`RSK-048`, against the wing's `EffectiveAirStats` at `refit_tier`).
     * **`NavalMissionPlan` (`PatrolOrMove` / `NavalStrike`):** `target_hex` must be an in-bounds sea hex.
     * **`NavalMissionPlan` (`ConvoyMission`):** `route_id` must exist in `scenario.convoy_routes()`; for `Raid`/`Escort`, the task force's sea zone must intersect or be adjacent to `scenario.convoy_route_sea_zones(route_id)` via `scenario.are_sea_zones_adjacent` (`RSK-048`).
     * **`NavalMissionPlan` (`EmbarkUnit`):** `task_force_id` and `unit_id` must belong to `subtree_nodes`; `unit_id` must be a land ground unit on a coastal land hex (adjacent to `task_force_id` or a port-adjacent coastal hex).
     * **`NavalMissionPlan` (`DisembarkUnit`):** `task_force_id` and `unit_id` must belong to `subtree_nodes` with `unit_id` `Embarked` on `task_force_id`; `target_hex` must be an in-bounds friendly-access (`can_share_friendly_access`) coastal land hex.
     * **`NavalMissionPlan` (`AmphibiousLanding`):** `task_force_id` and `unit_id` must belong to `subtree_nodes` with `unit_id` `Embarked` on `task_force_id`; `target_hex` must be an in-bounds coastal land hex adjacent to sea.
     * **`NavalMissionPlan` (`AssembleFleet`):** `port_hex` must have `port_level > 0` with friendly diplomatic access (`can_share_friendly_access`); `sea_hex` must be a sea hex with `hex_distance(port_hex, sea_hex) == 1` whose sea zone belongs to `scenario.port_adjacent_sea_zones(port_hex)` (`RSK-048`); `owner_nation` must be active, non-capitulated, and controlled by `request.major_power_id` via `DiplomaticStatusView`; `ship_ids` must be non-empty, deduplicated (`<= MAX_SHIPS_PER_FLEET`), and docked at `port_hex` inside `subtree_nodes`.
     * **`NavalMissionPlan` (`ReturnToPort`):** `port_hex` must be an in-bounds friendly-access port hex (`port_level > 0`).
   * If a present sub-plan fails root/ownership verification or yields zero valid objectives when objectives were requested, domain-isolated `FallbackPolicy` activates (`fallback_used = true`) for that domain alone.
4. **Domain-Isolated `FallbackPolicy` (`RSK-059`):**
   * If `fallback_mode == FallbackPolicyMode::RepeatPriorPlan` and `prior_plan` is `Some(prior)`: enforce `1 <= prior.turn <= view.turn` (failing the domain's prior plan with `PlanOwnershipRejected`, `objective_index: None`, `from_prior_plan: true` if violated). Re-run the exact same subtree ownership and current-`FowView` sanitization strictly for the falling-back domain(s), tagging degraded prior entries with `from_prior_plan: true`.
   * If `fallback_mode == FallbackPolicyMode::Hold` or zero valid objectives survive `RepeatPriorPlan` for a falling-back domain: an `operational` fallback sets `ground_hold_fallback = true` and entrenches idle eligible subtree land units (`!has_acted`, `movement_points_remaining > 0`, `entrenchment < MAX_ENTRENCHMENT`) in ascending `UnitId` order via `validate_action` (with `victor().is_some()` check); `air` and `naval` fallbacks resolve strictly to air/naval no-op without altering ground posture or triggering ground entrenchment.

#### 2.3.2 Movement-Range-Bounded Clockwise 6-Neighbor A* & Bounded Strategic Guidance (`RSK-018`, `RSK-059`, `RSK-133`)

1. **Clockwise 6-Neighbor Expansion Order & Path Convention:** Every A* expansion iterates `odd_q_neighbors` in fixed clockwise order `[HexDir::N, HexDir::NE, HexDir::SE, HexDir::S, HexDir::SW, HexDir::NW]`. Returned `Vec<HexCoord>` paths exclude `start_hex` (movement steps `[next_hex, ..., terminal_hex]`) and return `None` when already at `goal` (or at a sea hex with `hex_distance(hex, goal) == 1` for sea adjacent-to-land goals) or when unable to make strict progress.
2. **Exact Cost & Admissible Heuristic (`RSK-133`):**
   * Land step cost reads `ground_and_supply::step_movement_cost_visible` verbatim (skipping out-of-bounds, sea, or inaccessible diplomatic territory per `GroundActionValidator::MoveUnit` rules), with admissible heuristic `h_score = hex_distance(coord, goal) * u32::from(MIN_LAND_STEP_COST)`.
   * Sea step cost is `1` per in-bounds sea hex (excluding spotted non-friendly task forces on intermediate steps), with movement-range bound read from `view.friendly_task_forces` (`movement_points_remaining`), admissible heuristic `h_score = hex_distance(coord, goal)`, and termination on `goal` (when `goal` is sea) or on a sea hex with `hex_distance(hex, goal) == 1` (when `goal` is coastal land for `ReturnToPort`, `AmphibiousLanding`, `EmbarkUnit`, or `DisembarkUnit`).
3. **Strict `<` Relaxation, Canonical Tie-Breaking & Zone of Control (ZOC) Exemption (`RSK-018`, `RSK-059`):**
   * Min-heap pops smallest `(f_score: u32, h_score: u32, hex_id: HexId)` (skipping stale heap entries whose `g_score` no longer matches `best_g[hex_id]`).
   * Relax neighbor `v` iff `tentative_g < best_g[v]` and `tentative_g <= u32::from(movement_points_remaining)`.
   * Never expand *past* a non-start hex (`current != start_hex`) where `view.is_hex_in_spotted_enemy_zoc(scenario, hex_id, active_power)` is `true` — explicitly exempting `start_hex` from the spotted-enemy-ZOC expansion stop so units starting in spotted ZOC can move out.
   * Allow expanding *through* friendly-access-occupied hexes (never selecting a friendly-occupied hex as the terminal destination), skip spotted non-friendly-occupied and same-side non-belligerent-occupied hexes, and enforce `move_fuel_cost(...) <= available_fuel` for mechanized units.
4. **Goal-Centered Bounded Strategic Guidance (`RSK-059`):**
   * If `goal` (or an adjacent sea hex for coastal land goals) is directly reachable as a legal terminal hex within current `movement_points_remaining`, reconstruct the exact shortest path.
   * Otherwise, compute a **goal-centered backward Dijkstra** rooted at `goal` (or sea hexes with `hex_distance(hex, goal) == 1` for coastal land goals), bounded strictly by `hex_distance(goal, hex) <= u32::from(MAX_STRATEGIC_RADIUS_HEXES)` and `<= MAX_STRATEGIC_SEARCH_NODES` expanded nodes using static land terrain and road/rail base costs (or sea step cost `1`), assigning `u32::MAX` outside the ball. Public `find_bounded_land_path` and `find_bounded_sea_path` execute statelessly, while `DeterministicTacticalExecutor` caches these backward tables strictly by `goal` per domain during a theater execution call.
   * Select the legal reachable non-start hex inside the movement-range frontier minimizing `(strategic_distance_to_goal, hex_distance(hex, goal), g_score, hex_id)`, returning `None` unless a legal reachable non-start hex strictly improves `(strategic_distance_to_goal, hex_distance(hex, goal))` over `start_hex`.

#### 2.3.3 Live Unit-by-Unit Execution, Combined-Arms Sequencing, FoW Adaptation & `AiRngKey` (`RSK-043`, `RSK-066`, `RSK-122`)

1. **Isolated `AiRngKey` Stream & Call Site (`RSK-043`, `RSK-122`):** Instantiate `ai_step_seq: u64 = 0` per `execute_theater_plan` call. When a ground unit in Phase C has 2 or more legal adjacent hostile `AttackHex` targets tied on primary score `(is_objective_target DESC, defender.strength_bps ASC, defender.entrenchment ASC)`, sort tied candidates ascending by `HexId` and select via `sim_core::AiRngKey::draw_bounded_u64(tied.len() as u64, &mut draw_idx)` (with `draw_idx = 0u32`, incrementing `ai_step_seq` via `checked_add(1)`). Never read `WorldState::action_seq` or call `SimRngKey`. `TacticalExecuteResponse::ai_steps_executed` equals the exact count of `AiRngKey` draws performed (`u32::try_from(ai_step_seq)`).
2. **Canonical Live Execution Order & Partial-Commit Safety:** Check `engine.victor().is_some()` before every action across Phases A–D (and `FallbackPolicy::Hold`), short-circuiting cleanly with `Ok(TacticalExecuteResponse)` and `halted_error: None`. On any mid-execution `FowError`, unexpected `apply_action` error, or `IntegerOverflow` (`ai_step_seq.checked_add(1)` or `u32::try_from`), halt remaining phases immediately and return `Ok(TacticalExecuteResponse)` with `halted_error: Some(code)` and all committed actions, events, combat reports, and `final_state_hash` intact (whereas `ValidationErrorCode::DomainNotSupported` / `ValidationRejected` from `validate_action` logs a `DegradedObjectiveNote` and continues).
   * **Phase A — Air Directives (`AirDirectivePlan`):** Sort valid directives ascending by `AirWingId`. If `rebase_to_airfield` differs from current `airfield_hex`, validate and apply `NavalAirAction::RebaseAirWing`, then re-read `engine.active_fow_view()?` and emit `NavalAirAction::SetAirDirective` only when `!wing.has_acted` (treating a rebase that consumes `has_acted` as clean partial-turn completion without emitting `ValidationRejected`). Record `DomainNotSupported` / `ValidationRejected` cleanly as degraded notes.
   * **Phase B — Naval Missions (`NavalMissionPlan`):** Execute `AssembleFleet` objectives in objective index order (`NavalAirAction::AssembleTaskForce` with `command_node_id = request.theater_command_id`), then task-force missions sorted ascending by `TaskForceId`:
     * `PatrolOrMove`: `find_bounded_sea_path` + `MoveTaskForce`.
     * `ConvoyMission` (`Raid` or `Escort`): if in an adjacent sea zone rather than inside `convoy_route_sea_zones(route_id)`, move via `find_bounded_sea_path` toward the nearest hex inside `convoy_route_sea_zones(route_id)` first; re-read `active_fow_view()?` and issue `SetConvoyMission` only when on-route with `!task_force.has_acted`.
     * `EmbarkUnit` / `DisembarkUnit`: move adjacent to the unit's coastal hex (`EmbarkUnit`) or `target_hex` (`DisembarkUnit`) via `find_bounded_sea_path` if needed, re-read `active_fow_view()?`, and emit `NavalAirAction::EmbarkGroundUnit` / `DisembarkGroundUnit` only when `!task_force.has_acted`.
     * `NavalStrike` / `AmphibiousLanding` / `ReturnToPort`: move adjacent via `find_bounded_sea_path` if needed, re-read `active_fow_view()?`, and gate post-move `NavalAttack` / `AmphibiousAssault` / `DisbandTaskForce` strictly on fresh `!task_force.has_acted` (treating move-consumed `has_acted` as clean partial-turn completion).
   * **Phase C — Ground Combined-Arms Execution (`OperationalPlan`):**
     * Assign subtree land units (`!has_acted`) deterministically: explicit `assigned_units` (in `(priority DESC, objective_index ASC)` order) first, then remaining idle units assigned to the highest-priority compatible objective by nearest `hex_distance` (`UnitId` / `objective_index` tie-break).
     * Execute assigned units in canonical order (units already adjacent to a legal hostile target in `Offensive`/`Balanced` posture execute combined-arms `AttackHex` before rear movers advance, breaking ties by ascending `UnitId`).
     * Re-read fresh `engine.active_fow_view()?` before each unit acts:
       * Posture targeting: `Offensive`/`Balanced` advance toward `target_hex` or the active `AdvanceAxis` waypoint (the first waypoint not controlled by an active friendly-access nation, or the final waypoint if all are friendly-owned) and attack adjacent spotted hostiles aligned with the objective; `Defensive` moves toward assigned objectives and entrenches on `HoldHex` or stationary defense, attacking spotted hostiles only when occupying or directly blocking an assigned `HoldHex`/`CaptureHex`; `Hold` stays stationary and entrenches when eligible.
       * When a legal adjacent hostile target satisfies posture rules and `attack_fuel_cost`, apply `AttackHex` (selecting among equal-score ties via `AiRngKey::draw_bounded_u64`).
       * Otherwise, compute `find_bounded_land_path`, validate via `engine.validate_action`, and apply `GroundAction::MoveUnit`.
       * **Live FoW Adaptation (`RSK-066`):** After any committed `MoveUnit`, unconditionally re-read `engine.active_fow_view()?`; if the unit still exists and `!unit.has_acted`, evaluate legal follow-up `AttackHex` (in `Offensive`/`Balanced` posture, or `Defensive` when occupying/blocking an assigned `HoldHex`/`CaptureHex`) or `EntrenchUnit` (when on `HoldHex` with `entrench == true`, or in `Hold`/`Defensive` stationary posture with `movement_points_remaining > 0` and `entrenchment < MAX_ENTRENCHMENT`). When `SurpriseEncounter` or `ZocContact` sets `has_acted == true`, never roll back and proceed immediately to the next unit, which sees the freshly revealed enemy.
   * **Phase D — Field HQ Positioning:** Relocate each active subtree `FieldHq` **at most once per turn** (ascending `CommandNodeId`): treat `RelocateFieldHq` with `target_hex == current_hex` as a satisfied no-op, clamp explicit moves beyond `FIELD_HQ_MOVE_RANGE_HEXES` toward the nearest legal safe friendly-access, non-spotted-ZOC land hex within radius 6, skip automatic HQ relocation when 0 land units are commanded, and otherwise relocate HQs > `FIELD_HQ_COMMAND_RANGE_HEXES` from their commanded units' integer centroid within radius 6. Tie-break equidistant safe HQ hexes by `(hex_distance(cand, target), hex_distance(cand, current), cand_hex_id)`.
3. **Committed-Only Action Log (`RSK-066`):** Push a `TurnAction` into `TacticalExecuteResponse::applied_actions` strictly after `engine.apply_action(&action)` returns `Ok(result)`. Aggregate `result.events`, `result.combat_reports`, and `visibility_expanded |= result.visibility_expanded`, and stamp `final_state_hash` from `engine.state_hash()`.

#### 2.3.4 Stage 2a Own-Side Delta Summary, `EngineTransportHost` & Stdio CLI (`RSK-072`, `RSK-087`, `RSK-125`, `RSK-126`)

1. **`compute_stage2a_delta_summary`:** Validate upfront that `before.viewing_side == after.as_fow_view().viewing_side`, `before.turn == after.as_fow_view().turn`, `before.active_power == *active_power`, `after.as_fow_view().active_power == *active_power`, and `active_power` exists in both `economy.stockpiles` maps (else `TacticalErrorCode::InvalidScope`). Read strictly `before`/`after` `economy` and `diplomacy` for `active_power`:
   * Compute checked `SafeI64` deltas for `fuel`, `manpower`, Industrial Capacity (`available_ic`), and every `MaterialId` key in `before ∪ after` with non-zero change (`material_deltas` omits zero-delta entries).
   * Record `unlocked_tech_tier_changes` strictly for tracks whose tier increased.
   * Record `newly_queued_production_count` via `u32::try_from(after_queue.len().saturating_sub(before_queue.len()))` (returning `TacticalErrorCode::IntegerOverflow` on overflow).
   * Record `belligerent_changed_to_true` (ascending `NationId`) for `false -> true` transitions, and `resolved_pending_decisions` (ascending `EventId`) filtered strictly to `owner == *active_power` present in `before` and absent in `after`.
   * Never read `hexes`, `spotted_*`, or enemy fields (`CINV-2`).
2. **`EngineTransportHost<E, F, X>` Lifecycle & Atomic `InitMatch`:**
   * `AbiVersion` succeeds before or after `InitMatch`, returning `PROTOCOL_ABI_VERSION`; every match-scoped command before `InitMatch` returns `EngineTransportErrorCode::MatchNotInitialized`.
   * `InitMatch` verifies `factory.supports_init_match()` (else `UnsupportedOperation`) and exact `request.abi_version == PROTOCOL_ABI_VERSION` (else `AbiMismatch` before loading), validates `DirectoryPath` (native only, non-empty and NUL-free) or decodes `OpenHexArchiveBase64` (`decode_openhex_base64` requires pre-allocation encoded-length validation against `MAX_OPENHEX_BASE64_DECODED_BYTES` and RFC 4648 §3.5 canonical zero-padding-bit validation), and constructs the new engine via `factory.create_engine(bundle, match_seed.to_u64())` *before* replacing any active engine session and `session_match_seed` (atomic on failure).
   * `session_match_seed: MatchSeedHex` (set on `InitMatch` and `from_engine(engine, match_seed)`) rejects `ExecuteTheaterPlan` requests where `request.match_seed != session_match_seed` with `EngineTransportErrorCode::InvalidRequest`.
   * `EngineTransportHost` keeps zero duplicate cloned `FowView` baseline: `GetStage2DeltaSummary` and `FinishStage2` compute `Stage2aDeltaSummary` directly from `(engine.active_fow_view()?, engine.stage2_validation_view()?)` leveraging `FowSession`'s frozen Stage 2 view (`RSK-072`), tracking only `stage2_committed_actions: u32` (reset on `InitMatch`, `BeginStage2`, `FinishStage2`, `EndTurn`, `from_engine`, or whenever `engine.stage() != TurnExecutionStage::Stage2Strategic` after a victory auto-exit).
   * `ExecuteTheaterPlan` returns `EngineTransportResponse::TheaterPlanExecuted { result }` whenever `execute_theater_plan` returns `Ok(result)` (including when `result.halted_error.is_some()`), and `EngineTransportResponse::Error` on zero-mutation pre-validation failures (`Err(TacticalError)`).
3. **`open-hex-stdio-host` Framing & CLI Contract:**
   * `run_stdio_host` performs bounded byte-level incremental reads (`<= MAX_STDIO_LINE_BYTES`), strips optional `\r\n` or `\n` endings, returns `InvalidRequest` on invalid UTF-8 or blank lines without aborting, drains oversized lines to the next `\n` or EOF (emitting `FramingLimitExceeded` even when EOF terminates an oversized-line drain), writes compact single-line JSON + `\n` + `flush()`, exits `0` on `Shutdown` or EOF, and never prints non-protocol logs to stdout.
   * CLI flags & exit codes: `open-hex-stdio-host --abi-version` writes exact `<64-hex>\n` (`PROTOCOL_ABI_VERSION` + LF) to stdout and exits `0`; invalid CLI arguments exit `2` with a static stderr usage error; fatal stdin/stdout I/O errors exit `1` with a static stderr error.
4. **Trust Model, Wire Defaults & Static Error Mapping:**
   * **Caller Scope & Credential Boundary:** `open-hex-stdio-host` is strictly invoked by a trusted same-user local parent process over private stdio pipes (never network-exposed), with zero `CINV-3` LLM credentials crossing `tactical_executor`. `DirectoryPath` is a trusted local-parent input; `TheaterPlanBundle` and `TurnAction` are untrusted inputs validated fail-closed.
   * **Wire Defaults & `CINV-2` Split:** `side_id: None` defaults to `engine.active_side_id()` on `GetFowView`, `GetTheaterFowSlice`, and `GetTurnLogs`; `ao_margin_hexes: None` forwards to `engine.theater_fow_slice`'s default. `EngineTransportHost` delegates side-scoped FoW queries to `SimulationEngine`, while the trusted parent coordinator enforces caller-side `CINV-2` isolation across side-specific LLM agents.
   * **Static Non-Reflecting Error Mapping** (zero path, base64, or raw JSON reflection): framing > `MAX_STDIO_LINE_BYTES` -> `FramingLimitExceeded`; `serde_json::Error` / non-UTF-8 / blank line / `match_seed` mismatch / empty or NUL `DirectoryPath` -> `InvalidRequest`; ABI mismatch -> `AbiMismatch`; uninitialized session -> `MatchNotInitialized`; `DirectoryPath` on `wasm32` / `NoEngineFactory` `InitMatch` -> `UnsupportedOperation`; `ScenarioError` / `InvalidBase64` -> `ScenarioLoadFailed`; `ValidationError` -> `ValidationFailed` (`validation_error: Some`); `FowError` -> `EngineError` (`fow_error_code: Some`); `TacticalError` -> `TacticalError` (`fow_error_code` if `Fow(code)`).

#### 2.3.5 `crates/xtask` Codegen & Dual `PROTOCOL_ABI_VERSION` Sync (`RSK-079`, `RSK-125`, `RSK-126`)

* `crates/xtask` adds `tactical_executor = { path = "../tactical_executor", features = ["codegen"] }` and exports **21 root wire DTOs** (preserving all 12 Cut 1–3 root DTOs plus 9 Cut 5 root DTOs: `OperationalPlan`, `AirDirectivePlan`, `NavalMissionPlan`, `TheaterPlanBundle`, `Stage2aDeltaSummary`, `TacticalExecuteRequest`, `TacticalExecuteResponse`, `EngineTransportRequest`, `EngineTransportResponse`).
* `crates/xtask` preserves `write_generated(out_dir)` and `check_generated(out_dir)` scoped to `MANAGED_SUBDIRS = &["schemas", "ts"]`, and adds `write_rust_protocol_abi(path)` and `check_rust_protocol_abi(path)` defaulting to `<workspace_root>/crates/tactical_executor/src/protocol_abi.rs`. Root `.gitattributes` pins `crates/tactical_executor/src/protocol_abi.rs text eol=lf` to prevent Windows CRLF checkout drift.
* **Dual-Target Safety & Frame Conditions:** `write_rust_protocol_abi` enforces single-file-only write semantics (never scanning, modifying, or pruning sibling `.rs` files in `path.parent()`). Both `write_rust_protocol_abi` and `check_rust_protocol_abi` apply `normalize_path_for_lstat` plus symlink/reparse and non-regular-file rejection on both `path.parent()` and `path`. `codegen` pre-validates both `out_dir` (plus `MANAGED_SUBDIRS`) and `rust_abi_file` (plus its parent) before performing any disk write to avoid split-brain updates, excludes `protocol_abi.rs` from `GeneratedBundle::canonical_hash_inputs` to avoid circular hashing, and skips Rust ABI sync automatically when `--out-dir` targets a custom directory without `--rust-abi-file`.
* **CLI Contract & Tests:** `cargo run -p xtask -- check` reports missing, modified, CRLF, or non-file drift symmetrically in `check_rust_protocol_abi` and exits non-zero on drift or policy violation with stderr naming the drifting artifact (`crates/tactical_executor/src/protocol_abi.rs` or `packages/protocol-types`) and remediation command (`cargo run -p xtask -- codegen`). Existing `crates/xtask/tests/fog_of_war_codegen.rs` migrates to Cut 3 subset preservation, and new `crates/xtask/tests/tactical_executor_codegen.rs` verifies the 21-root-DTO Cut 5 closure, Draft 2020-12 strict objects, zero `bigint`, ECMAScript Modules (ESM) `.js` imports, and Rust/TS `PROTOCOL_ABI_VERSION` parity.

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

* **Toolchain:** `rust-toolchain.toml` (`1.100.1`), `Node 22 LTS`, `pnpm@12.25.1`, and `typescript@6.0.3` (`packages/protocol-types`); no external HTTP/RPC APIs or net-new Cargo dependencies are introduced in Cut 5.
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

* **No Stage 2 Strategic-Order Wire DTO Wrappers in Cut 5 (`RSK-012` boundary clarification):** Stage 2 strategic actions reuse `sim_core::TurnAction` (`EconomyAction`, `CampaignAction`, `GroundAction::ReassignCommand`, already exported in `packages/protocol-types`) directly. Cut 5 limits its Stage 2 wire DTO ownership to `Stage2aDeltaSummary`, while Cut 6 `agent_prompts_and_memory` owns LLM-only Stage 2 response wrappers (standing directives, rationales, memory deltas, and write-disjoint schema partitions).
* **No LLM prompts, memory banks, or HTTP proxy (`RSK-038`):** Prompt assembly, token packing, memory compaction, provider retries, and the `127.0.0.1` Node launcher/proxy live strictly in Cuts 6–7 (`agent_prompts_and_memory`, `llm_orchestrator`).
* **No full-nation strategic AI (`RSK-036`):** Economy/R&D/diplomacy/production planning and full-turn strategic `FallbackPolicy` live strictly in Cut 13 (`standard_ai`), which will reuse `TacticalExecutor`.
* **No `wasm-bindgen` browser facade or `RenderSlice` transport (`RSK-037`):** Browser/Node WASM bindings live strictly in Cut 14 (`wasm_bridge`), which reuses `tactical_executor`'s `EngineTransport` wire DTOs and `PROTOCOL_ABI_VERSION` while serving `fog_of_war::RenderSlice` directly to Cut 15 `map_renderer` (omitting `GetRenderSlice`/`RenderSlice` from Cut 5's transport envelope).
* **No `stdio-host` supervisor timeouts or Node process spawning (`RSK-131`, `RSK-144`):** Child-process path discovery, per-request watchdog timeouts, and parent-exit cleanup live in Cut 7 `llm_orchestrator`'s Node `EngineTransport`.
* **No direct hex-level LLM tactical execution in v1:** Only the swappable `TacticalExecutor` trait and deterministic CPU implementation ship in v1.

### 3.3 Deferred Options

| Option | Decision | Rationale / Revisit Path |
| :--- | :--- | :--- |
| Dedicated Cut 5 Stage 2 strategic-order DTOs (`RSK-012`) | Deferred / Reused `sim_core::TurnAction` | Stage 2 strategic orders reuse `sim_core::TurnAction` (`EconomyAction`, `CampaignAction`, `GroundAction::ReassignCommand`) directly in `packages/protocol-types`, leaving Cut 5 Stage 2 wire ownership to `Stage2aDeltaSummary` and LLM-only Stage 2 response wrappers to Cut 6 `agent_prompts_and_memory`. |
| Full-map flow-field / Dijkstra tactical pathfinding | Rejected (`RSK-018`) | Movement-range-bounded A* + `MAX_STRATEGIC_SEARCH_NODES = 512` bounded guidance runs in microseconds per unit and scales independently of global map size; can tune ceilings later if multi-continent scenarios require deeper strategic corridors. |
| External `base64` crate dependency for `OpenHexArchiveBase64` | Deferred / Avoided | A ~50-line strict RFC 4648 pure-Rust decoder with pre-allocation size cap avoids adding a net-new Cargo dependency while staying panic-free on `wasm32`. |
| Multi-turn end-to-end naval/air combat soak tests | Deferred to Cut 11 (`RSK-070`, `RSK-095`) | Cut 5 verifies naval/air planning and `ReferenceEngine`'s 6 supported actions (plus clean degradation on unsupported actions); full multi-domain combat soaks run once `naval_and_air_ops` and `turn_engine` land. |
| LLM-backed `TacticalExecutor` implementation | Deferred post-v1 | Swappable `TacticalExecutor` trait and wire `TacticalExecuteRequest`/`Response` DTOs keep post-v1 pluggability intact without runtime LLM coupling in Cut 5. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `Cargo.toml` workspace membership for `crates/tactical_executor` | unit, linter |
| [ ] | Root `.gitattributes` LF rule for `crates/tactical_executor/src/protocol_abi.rs` (`text eol=lf`) | linter |
| [ ] | `crates/tactical_executor` canonical Stage 3 plan, `Stage2aDeltaSummary`, `TacticalExecutor`, and `EngineTransport` wire DTOs (`codegen`-gated) | unit, linter |
| [ ] | `crates/tactical_executor` Rust-side `RoleTopology` / subtree ownership validator and domain-isolated `FallbackPolicy` (`Hold` / `RepeatPriorPlan`) | unit, linter |
| [ ] | `crates/tactical_executor` movement-range-bounded clockwise 6-neighbor A* (land + sea + goal-centered bounded strategic guidance) and `AiRngKey` tie-breaking | unit, linter |
| [ ] | `crates/tactical_executor` `TacticalExecutor` trait and `DeterministicTacticalExecutor` (ground combined-arms, live FoW adaptation, Field HQ positioning, naval/air spatial execution) | unit, linter |
| [ ] | `crates/tactical_executor` `compute_stage2a_delta_summary`, `EngineTransportHost` (`EngineFactory`), and feature-gated `open-hex-stdio-host` binary (`stdio-host`) | unit, linter |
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
| **INV-6** | `unit` | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **Native Unit & Integration Tests (`tactical_executor`):**
   * `cargo test -p tactical_executor` — covers wire DTO `Serialize`/`Deserialize` round-trips (including `EngineTransportResponse`, parameterless variant unknown-field rejection, `MatchSeedHex`, and strict `decode_openhex_base64` RFC 4648 padding), `compute_stage2a_delta_summary` (preconditions, own-side deltas, zero FoW leak), Rust-side `RoleTopology` / cycle-guarded `FowView` / `DiplomaticStatusView` ownership validation, domain-isolated `FallbackPolicy` (`Option<TheaterPlanBundle>`, `Hold`, `RepeatPriorPlan`), clockwise 6-neighbor land/sea A* (strict `<` relaxation, `start_hex` ZOC exemption, goal-centered bounded backward Dijkstra, coastal adjacent-to-land sea termination), `DeterministicTacticalExecutor` live execution over `GroundSliceEngine` (`victor().is_some()` short-circuit, `halted_error` partial-commit retention, `Offensive`/`Balanced`/`Defensive`/`Hold` postures, unconditional post-move FoW adaptation, `FieldHq` edge rules, `AiRngKey` equal-score tie-breaking), `ReferenceEngine` end-to-end execution of its 6 supported naval/air actions (`AssembleTaskForce`, `DisbandTaskForce`, `MoveTaskForce`, `SetConvoyMission`, `RebaseAirWing`, `SetAirDirective`) alongside `EmbarkGroundUnit`/`DisembarkGroundUnit`/`NavalAttack`/`AmphibiousAssault` planning, bounded sea approach, and clean `ValidationRejected`/`DomainNotSupported` degradation, plus `EngineTransportHost` atomic `InitMatch`, `session_match_seed` parity, and Stage 2 lifecycle tests.
   * `cargo test -p tactical_executor --features stdio-host` (`RSK-124`) — tests `--abi-version` stdout + exit `0`, invalid CLI flag exit `2`, fatal I/O exit `1`, and spawns `open-hex-stdio-host` end-to-end over stdin/stdout verifying handshake, `AbiMismatch`, `InitMatch` via `DirectoryPath` and `OpenHexArchiveBase64`, Stage 2 lifecycle, live `ValidateAction`/`ApplyAction`/`ExecuteTheaterPlan`/`EndTurn`, CRLF/blank/invalid-UTF-8/`FramingLimitExceeded` (including EOF mid-drain) recovery, and clean `Shutdown` exit `0`.
2. **WebAssembly Parity & Dependency Isolation:**
   * `cargo check --target wasm32-unknown-unknown -p tactical_executor`
   * `cargo test --target wasm32-unknown-unknown -p tactical_executor --test wasm_parity` — asserts bit-identical `applied_actions`, `WorldStateHash`, A* paths, and `EngineTransportHost` `.openhex` base64 execution between native and `wasm32-unknown-unknown` on Node 22 LTS.
   * `cargo tree --target wasm32-unknown-unknown -e normal -f "{p} {f}" -p tactical_executor` — asserts zero `schemars`, `ts-rs`, `fog_of_war/testkit`, or `stdio-host` leakage into `wasm32` production dependencies.
3. **Codegen, TypeScript & Upstream Preservation:**
   * `cargo run -p xtask -- check` — asserts all 21 root JSON Schemas, TypeScript DTOs, `ts/protocol_abi.ts`, and `crates/tactical_executor/src/protocol_abi.rs` are byte-identical, LF-normalized, and `bigint`-free (with symmetric drift exit/stderr diagnostics).
   * `cargo test -p xtask` (including `tactical_executor_codegen`, dual-target pre-validation, sibling `.rs` preservation, and Windows NTFS junction checks) and `pnpm --filter @open-hex/protocol-types run build` (`tsc 6.0.3` clean compilation + Node 22 ESM import check).
   * `cargo fmt --all -- --check`, `cargo clippy -p tactical_executor --all-targets -- -D warnings`, `cargo clippy -p tactical_executor --features codegen --all-targets -- -D warnings`, `cargo clippy -p tactical_executor --features stdio-host --all-targets -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p tactical_executor -- -D warnings`, `cargo clippy -p xtask --all-targets -- -D warnings`, `cargo test` (workspace `default-members`), and `cargo test -p scenario_schema --features cli`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
