---
sdd_cut_archetype: module
sdd_spec_id: SPEC-agent_prompts_and_memory
sdd_level: COMPONENT
sdd_implements: agent_prompts_and_memory
sdd_impl_status: VERIFIED
---

# `agent_prompts_and_memory` Technical Design Specification

## 1. Overview, Problem Statement & Measurable Goals

### 1.1 Overview

`packages/agent-prompts-and-memory` (`@open-hex/agent-prompts-and-memory`) provides the browser-safe, zero-dependency, offline prompt-assembly, structured-output schema validation, Stage 2 strategic-action translation, pre-move Stage 3 subtree validation, and dual-layer persistent memory layer for Open-Hex. It consumes strictly the Rust-generated JSON Schemas, TypeScript DTOs, and `PROTOCOL_ABI_VERSION` exported by `@open-hex/protocol-types` (Cut 5), enabling Cut 7 (`llm_orchestrator`) to execute deterministic, Fog-of-War-safe staff cycles in both Node >=22 LTS CLI and browser environments.

### 1.2 Problem Statement

With Cuts 1–5 (`scenario_schema`, `sim_core`, `fog_of_war`, `ground_and_supply`, `tactical_executor`) verified in Rust and exposed via `@open-hex/protocol-types`, TypeScript currently lacks deterministic staff-cycle prompt assembly, Draft 2020-12 output validation, write-disjoint Stage 2 action partitioning, pre-move Stage 3 subtree verification, and bounded SHA-256-sealed persistent memory. Defining these contracts cleanly in `agent_prompts_and_memory` unblocks Cut 7 (`llm_orchestrator`) and the playable CLI land-only vertical slice.

### 1.3 Measurable Goals

| Goal ID | Measurable Target |
| :--- | :--- |
| **G-1** | Deliver `@open-hex/agent-prompts-and-memory` as a strict ESM package targeting Node >=22 LTS and browsers with zero `node:*` imports, zero third-party runtime dependencies, zero network I/O, and verified `PROTOCOL_ABI_VERSION` alignment. |
| **G-2** | Deliver topology-generic, static-prefix-first prompt builders with native/compact schema options, front/theater national aggregates, and priority-bucketed token packing preserving high-priority directives and engaged frontline context. |
| **G-3** | Deliver Draft 2020-12 role schemas, provider structured-output projections, a Content Security Policy (CSP)-safe validator, and Stage 1–2 parsers enforcing Intelligence Office read-only isolation and write-disjoint Stage 2 action partitioning. |
| **G-4** | Deliver pre-move Stage 3 `TheaterPlanBundle` parsing and subtree ownership verification aligned with Cut 5 `tactical_executor` and `FowView`/`TheaterFowSlice` semantics. |
| **G-5** | Deliver dual-layer `IntelMemoryBank` and `StrategicMemoryBank` compaction (with deterministic fallback directive synthesis) and raw-byte SHA-256 `MemoryEnvelope` sealing/unsealing bit-identical to `sim_core::MemoryEnvelope`. |
| **G-6** | Enforce strict Fog-of-War (`CINV-2`) and cross-faction isolation across every prompt builder, validator, and memory operation via depth-guarded allowlist auditing and non-reflecting diagnostics. |

---

## 2. Architecture, Interface Schemas & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TD
    PT["@open-hex/protocol-types<br/>(Runtime Schemas: TurnAction, TheaterPlanBundle, MemoryEnvelope;<br/>TS DTOs, PROTOCOL_ABI_VERSION)"]

    subgraph APM["packages/agent-prompts-and-memory (Browser-Safe, Zero node:*, Zero Network I/O)"]
        SCH["Role Output Schemas, Provider Projections & Draft 2020-12 Validator<br/>(3 Runtime Wire Schemas + Role Wrappers)"]
        TOP["Staff-Cycle & Write-Disjoint Stage 2 Partitioner<br/>(RoleTopology Validation + Role Action Subsets)"]
        MEM["Dual-Layer Memory & Envelope Codec<br/>(IntelMemoryBank Sightings + Analytical, StrategicMemoryBank,<br/>UTF-8 Compaction, Pure-TS SHA-256 MemoryEnvelope)"]
        PRM["Static-Prefix-First Prompt Builders & Priority Packer<br/>(National Aggregates, Theater Slices, Bucketed Token Budgets,<br/>CINV-2 Allowlist Hygiene & Non-Reflecting Retry Diffs)"]
        VAL["Stage 1–3 Output Parsers & Subtree Validator<br/>(Report Parser, Intel Zero-Action Guard, Stage 2 Translator,<br/>Pre-Move Stage 3 Subtree Ownership Check)"]
    end

    ORCH["Cut 7: packages/llm-orchestrator<br/>(Browser Coordinator + Node CLI / 127.0.0.1 Proxy)"]

    PT --> SCH
    PT --> TOP
    PT --> MEM
    PT --> PRM
    PT --> VAL
    SCH --> PRM
    SCH --> VAL
    TOP --> PRM
    TOP --> VAL
    MEM --> PRM
    PRM --> ORCH
    VAL --> ORCH
    MEM --> ORCH
```

### 2.2 Package Coordinates, Constants & Data Models

#### 2.2.1 Workspace Package Coordinates & Compatibility

* **Workspace Path & Name:** `packages/agent-prompts-and-memory` (`@open-hex/agent-prompts-and-memory`, `"type": "module"`, `"private": true`), auto-discovered via `pnpm-workspace.yaml` (`packages/*`).
* **Entrypoint Exports:** `"exports": { ".": { "types": "./dist/index.d.ts", "import": "./dist/index.js" } }`.
* **Runtime Boundary:** Zero `node:*` imports in production source (`src/**/*.ts` and compiled `dist/**/*.js`), zero `eval` / `new Function` dynamic code generation (browser CSP safe), zero network or filesystem I/O, and zero third-party runtime npm dependencies (only `"@open-hex/protocol-types": "workspace:*"`, consuming Rust-generated schemas and TypeScript types per `RSK-037`, `RSK-039`, `RSK-079`).
* **ABI Re-Export:** Re-exports `PROTOCOL_ABI_VERSION` from `@open-hex/protocol-types` alongside `verifyProtocolAbiVersion(expectedAbiVersion: string): PromptMemoryResult<void>` so callers verify exact ABI alignment without throwing.

#### 2.2.2 Normative Constants

| Constant | Value | Purpose |
| :--- | :--- | :--- |
| `MEMORY_SCHEMA_VERSION` | `"1.0"` | Exact supported `MemoryEnvelope.memory_schema_version` matching `sim_core` (`RSK-077`). |
| `MAX_MEMORY_PAYLOAD_BYTES` | `4_194_304` (4 MiB) | Hard UTF-8 byte ceiling on `MemoryEnvelope.payload_utf8` matching `sim_core`. |
| `MAX_RAW_LLM_OUTPUT_BYTES` | `262_144` (256 KiB) | Pre-`JSON.parse` UTF-8 byte ceiling across all Stage 1–3 `parse*` entrypoints. |
| `MAX_JSON_DEPTH` | `32` | Maximum nesting depth across Draft 2020-12 schema validation, allowlist taint auditing, and canonical serialization. |
| `MAX_STAGE2_ACTIONS_PER_ROLE` | `64` | Hard `maxItems` bound on `strategic_actions` per Stage 2 strategic role output. |
| `MAX_STAFF_STAGES` | `16` | Maximum sequential waves permitted in `RoleTopology.staff_cycle`. |
| `MAX_THEATERS_PER_POWER` | `32` | Maximum `TheaterBranchCommand` nodes permitted per major power. |
| `DEFAULT_MAX_INTEL_BANK_BYTES` | `65_536` (64 KiB) | Default compacted per-bank UTF-8 byte cap for `IntelMemoryBank` (`RSK-101`). |
| `DEFAULT_MAX_INTEL_SIGHTINGS_BYTES` | `32_768` (32 KiB) | Default disjoint Layer 1 (`sightings`) UTF-8 byte cap within `IntelMemoryBank`. |
| `DEFAULT_MAX_INTEL_ANALYTICAL_BYTES` | `30_720` (30 KiB) | Default disjoint Layer 2 (`analytical`) UTF-8 byte cap within `IntelMemoryBank`. |
| `INTEL_BANK_FRAMING_RESERVE_BYTES` | `2_048` (2 KiB) | Mandatory metadata and JSON framing reserve inside `IntelMemoryBank` (`maxIntelSightingsBytes + maxIntelAnalyticalBytes + INTEL_BANK_FRAMING_RESERVE_BYTES <= maxIntelBankBytes`). |
| `DEFAULT_MAX_STRATEGIC_BANK_BYTES` | `65_536` (64 KiB) | Default compacted per-bank UTF-8 byte cap for `StrategicMemoryBank`. |
| `MIN_INTEL_SIGHTINGS_BYTES` | `256` | Minimum `MemoryCompactionConfig.maxIntelSightingsBytes` floor (`INVALID_CONFIGURATION` below floor). |
| `MIN_INTEL_ANALYTICAL_BYTES` | `512` | Minimum `MemoryCompactionConfig.maxIntelAnalyticalBytes` floor (`INVALID_CONFIGURATION` below floor). |
| `MIN_STRATEGIC_BANK_BYTES` | `8_192` (8 KiB) | Minimum `MemoryCompactionConfig.maxStrategicBankBytes` floor covering bank framing plus `MAX_THEATERS_PER_POWER` worst-case 64-byte-ID minimal `TheaterDirectiveEntry` headers so compaction always terminates. |
| `DEFAULT_MAX_SIGHTING_ENTRIES` | `256` | Default maximum entries in `IntelMemoryBank.sightings`. |
| `DEFAULT_MAX_ANALYTICAL_ENTRIES` | `64` | Default maximum entries per analytical array (`estimated_whereabouts`, `sector_assessments`, `inferred_enemy_priorities`, `sector_briefs`). |
| `DEFAULT_MAX_STRATEGIC_ENTRIES` | `64` | Default maximum entries in `StrategicMemoryBank.strategic_notes`. |
| `DEFAULT_MAX_DIRECTIVE_HISTORY_ENTRIES` | `8` | Default maximum archived prior-turn standing directive snapshots in `StrategicMemoryBank.directive_history`. |
| `DEFAULT_MAX_ENTRY_TEXT_BYTES` | `1_024` | Default maximum UTF-8 byte length per single free-text memory entry or scalar narrative field. |
| `DEFAULT_MAX_STAGE1_REPORT_BYTES` | `4_096` | Default maximum UTF-8 byte cap per serialized Stage 1 theater staff report (`RSK-020`). |
| `DEFAULT_MAX_STAGE1_REPORTS_TOTAL_BYTES` | `16_384` | Default combined UTF-8 byte cap for all Stage 1 reports injected into a Stage 2 prompt. |
| `DEFAULT_MAX_PROMPT_TOKENS` | `16_384` | Default per-role `maxPromptTokens` ceiling when no role-specific override is passed. |
| `DEFAULT_RETRY_RESERVE_TOKENS` | `512` | Default fixed retry-feedback token headroom reserved upfront on Attempt 1 and retries. |
| `DEFAULT_MAX_SIGHTING_STALENESS_TURNS` | `12` | Default turn-age threshold beyond which stale sightings are pruned during sightings sync. |
| `DEFAULT_FRONTLINE_DISTANCE_HEXES` | `3` | Hex-distance threshold classifying friendly units and spotted enemy entities as frontline/engaged for priority bucketing and sighting proximity scoring. |
| `MAX_PLAN_OBJECTIVES` / `MAX_WAYPOINTS_PER_OBJECTIVE` / `MAX_ASSIGNED_UNITS_PER_OBJECTIVE` / `MAX_SHIPS_PER_FLEET` / `MAX_PLAN_NOTES_BYTES` | `128` / `64` / `256` / `128` / `2_048` | Stage 3 plan bounds mirrored verbatim from Cut 5 `tactical_executor`. |

#### 2.2.3 Result & Error Contracts

All fallible library entrypoints return a pure discriminated union `PromptMemoryResult<T> = { readonly ok: true; readonly value: T } | { readonly ok: false; readonly error: PromptMemoryError }` (never throwing untyped exceptions on caller/LLM input validation faults).

* `PromptMemoryError`: `{ readonly code: PromptMemoryErrorCode; readonly message: string; readonly details: readonly PromptMemoryErrorDetail[] }`
* `PromptMemoryErrorDetail`: `{ readonly path: string; readonly code: string; readonly summary: string }` — strictly `FowView`-only, non-secret, and safe to feed back into `llm_orchestrator` retry prompts.
* **Non-Reflecting Diagnostics Rule:** Neither `PromptMemoryError.message`, `PromptMemoryErrorDetail.summary`, nor `PromptMemoryErrorDetail.path` may ever interpolate raw string values or unknown/tainted/prototype-polluting key names from LLM outputs, tainted views, or cross-faction inputs; `PromptMemoryErrorDetail.path` emits strictly schema-defined canonical property names and numeric array indices, reporting unknown, non-allowlisted, or prototype-polluting keys strictly at the enclosing container path.
* `PromptMemoryErrorCode` (flat `SCREAMING_SNAKE_CASE` union):
  * `ABI_VERSION_MISMATCH`: Supplied ABI version does not match `PROTOCOL_ABI_VERSION`.
  * `PAYLOAD_TOO_LARGE`: Raw LLM output text exceeds `MAX_RAW_LLM_OUTPUT_BYTES` (checked pre-`JSON.parse`).
  * `STAGE1_REPORT_TOO_LARGE`: Stage 1 theater staff report exceeds `maxStage1ReportBytes` on canonical minified UTF-8 bytes.
  * `INVALID_JSON`: Raw text is non-well-formed UTF-16 (`!text.isWellFormed()`), not valid JSON, or not a JSON object.
  * `SCHEMA_VALIDATION_FAILED`: Parsed JSON violates the role's Draft 2020-12 output schema (unknown keys, prototype-polluting keys, depth `> MAX_JSON_DEPTH`, missing required fields, type/bound/pattern mismatches, `oneOf` ambiguity, turn mismatch, or duplicate `theater_command_id`).
  * `UNKNOWN_ROLE_OR_POWER`: Requested or referenced `major_power_id`, `role_id`, or `theater_command_id` is absent from `RoleTopology` or violates the `RoleArchetype` / `TheaterBranchCommand` bijection.
  * `INVALID_STAFF_STAGE`: `RoleTopology.staff_cycle` or `(archetype, phase)` selection violates §2.3.1–§2.3.3 stage, wave, or phase-archetype compatibility rules.
  * `INVALID_ACTION_PARTITION`: Custom Stage 2 action partition violates §2.3.2 catalog, role-disjointness, or non-strategic empty-set rules.
  * `INTELLIGENCE_ACTION_FORBIDDEN`: Intelligence Office output contains or attempts to emit any `TurnAction` (`RSK-013`).
  * `DISALLOWED_ACTION_FOR_ROLE`: Stage 2 strategic output emits a `TurnAction` outside the role's write-disjoint partition (including any tactical Stage 3 ground/naval/air action).
  * `SUBTREE_OWNERSHIP_VIOLATION`: Stage 3 `TheaterPlanBundle` fails root preconditions, targets a foreign-owned, missing, out-of-subtree, non-`FieldHq`, or cap-violating entity/objective, or prompt/Stage 3 command-subtree resolution encounters a corrupted `FieldHq` parent cycle or invalid subtree binding.
  * `CROSS_FACTION_ISOLATION_VIOLATION`: Any input view, log, delta, Stage 1 report, `intelligenceOutput`, standing directive, scoped intel brief, memory bank, or retry feedback belongs to a different `side_id` or `major_power_id` than the active target role (§2.3.3–§2.3.5).
  * `TAINTED_GROUND_TRUTH_FIELD`: Input view, log, delta, or Cut 6 serialized prompt input fails §2.3.3's allowlist key or semantic `CINV-2` isolation audit.
  * `INCOMPATIBLE_MEMORY_SCHEMA_VERSION`: `MemoryEnvelope.memory_schema_version !== MEMORY_SCHEMA_VERSION`.
  * `MEMORY_DIGEST_MISMATCH`: `MemoryEnvelope.payload_digest` does not equal lowercase SHA-256 over raw UTF-8 bytes of `payload_utf8`.
  * `MEMORY_PAYLOAD_TOO_LARGE`: `payload_utf8` exceeds `MAX_MEMORY_PAYLOAD_BYTES` or configured hard envelope limit.
  * `MEMORY_SCOPE_MISMATCH`: `MemoryEnvelope` `side_id`, `major_power_id`, or `bank_kind` does not match the requested faction/bank scope or embedded payload scope.
  * `PROMPT_BUDGET_INSUFFICIENT`: Configured `maxPromptTokens` is smaller than `staticPrefix` plus compact mandatory Bucket 1 plus `retryReserveTokens`.
  * `INVALID_CONFIGURATION`: Invalid compaction, budget, view-presence/bounds, schema-projection, or Draft 2020-12 validator configuration or callback output (§2.3.1–§2.3.5).

#### 2.2.4 Structured LLM Output Wrapper DTOs (Cut 6 Owned)

Every LLM role outputs strictly one JSON object conforming to a Draft 2020-12 schema with `additionalProperties: false`, explicit owning-scope headers (`side_id`, `major_power_id`, `role_id`, `turn`), and bounded `maxItems` / `maxLength` ceilings (`DEFAULT_MAX_ENTRY_TEXT_BYTES` on scalar text strings unless narrower):

| Role Output DTO | Phase & Archetype | Normative Fields & Bounds |
| :--- | :--- | :--- |
| `TheaterStaffReportOutput` | `report` / `theater_branch_commander` | `side_id`, `major_power_id`, `theater_command_id`, `role_id`, `turn`, `sector_status` (`"advancing" \| "holding" \| "pressured" \| "critical" \| "inactive"`), `frontline_assessment`, `logistics_and_supply_summary`, `enemy_activity_summary`, `recommended_priorities: readonly string[]` (`maxItems: 8`), `resource_requests: readonly string[]` (`maxItems: 8`). Serialized UTF-8 size bounded by `maxStage1ReportBytes`. |
| `IntelligenceOfficeOutput` | `strategic` / `intelligence_office` | `side_id`, `major_power_id`, `role_id`, `turn`, `strategic_intel_summary`, `estimated_enemy_spare_resources`, `inferred_enemy_priorities: readonly string[]` (`maxItems: 16`), `estimated_whereabouts: readonly EstimatedWhereaboutsEntry[]` (`maxItems: 32`), `sector_assessments: readonly SectorAssessmentEntry[]` (`maxItems: 32`), `sector_briefs: readonly TheaterSectorBrief[]` (`maxItems: 32`). Strictly **zero** `TurnAction` fields permitted (`additionalProperties: false` + explicit prohibition). |
| `CivilianLeadershipOutput` | `strategic` / `civilian_leadership` | `side_id`, `major_power_id`, `role_id`, `turn`, `strategic_actions: readonly TurnAction[]` (`maxItems: MAX_STAGE2_ACTIONS_PER_ROLE`; embeds canonical `TurnAction` variants filtered strictly to Civilian Leadership's partition), `policy_summary`, `industrial_outlook`, `strategic_notes: readonly StrategicMemoryNoteInput[]` (`maxItems: 16`). |
| `HighCommandOutput` | `strategic` / `high_command` | `side_id`, `major_power_id`, `role_id`, `turn`, `strategic_actions: readonly TurnAction[]` (`maxItems: MAX_STAGE2_ACTIONS_PER_ROLE`; embeds canonical `TurnAction` variants filtered strictly to High Command's partition), `standing_directives: StandingDirectivesInput` (`national_intent`, `theater_directives: readonly TheaterDirectiveEntry[]`, `maxItems: MAX_THEATERS_PER_POWER`), `strategic_notes: readonly StrategicMemoryNoteInput[]` (`maxItems: 16`). |
| `TheaterOperationalOutput` | `operational` / `theater_branch_commander` | `side_id`, `major_power_id`, `theater_command_id`, `role_id`, `turn`, `plan_bundle: TheaterPlanBundle` (embedding canonical `OperationalPlan`, `AirDirectivePlan`, and `NavalMissionPlan` schemas from `@open-hex/protocol-types`), `commander_summary: string \| null`. |

* Supporting sub-record schemas (all `additionalProperties: false`, scalar strings capped at `DEFAULT_MAX_ENTRY_TEXT_BYTES` unless narrower):
  * `EstimatedWhereaboutsEntry`: `{ entity_label, estimated_region, estimated_hex: HexCoord | null, confidence: "low" | "medium" | "high", rationale }`
  * `SectorAssessmentEntry`: `{ sector_id, threat_level: "low" | "moderate" | "high" | "critical", strategic_importance: "low" | "moderate" | "high" | "critical", assessment }`
  * `TheaterSectorBrief`: `{ theater_command_id: CommandNodeId, threat_summary, priority_targets: readonly string[] (maxItems: 8), suspected_enemy_intent }`
  * `TheaterDirectiveEntry`: `{ theater_command_id: CommandNodeId, posture_guidance: OperationalPosture (@open-hex/protocol-types), priority: number (1..=5), objectives_summary, constraints: readonly string[] (maxItems: 8, maxLength: 256) }`
  * `StandingDirectivesInput`: `{ national_intent: string, theater_directives: readonly TheaterDirectiveEntry[] }`
  * `StrategicMemoryNoteInput`: `{ topic, priority: number (1..=5), summary }`

#### 2.2.5 Dual-Layer Persistent Memory Models (`IntelMemoryBank` & `StrategicMemoryBank`)

1. **`IntelMemoryBank` (`bank_kind: "intel"`, `RSK-008`, `RSK-053`, `RSK-092`):**
   * Top-level metadata: `bank_kind: "intel"`, `side_id: SideId`, `major_power_id: MajorPowerId`, `last_updated_turn: number`, `last_sightings_sync_turn: number`.
   * **Layer 1 — `sightings: readonly SightingLedgerEntry[]` (Deterministic Code-Tracked Only; LLM-Immutable):**
     * Derived exclusively from committed `FowView` spotted enemy entities (`spotted_ground_units`, `spotted_task_forces`, `spotted_air_wings`, `spotted_port_ships`, `spotted_field_hqs`) keyed by composite `(entity_kind, entity_id)`.
     * Fields: `entity_kind` (`"ground_unit" | "task_force" | "air_wing" | "port_ship" | "field_hq"`), `entity_id: string`, `owner_nation: NationId`, `unit_type_id: UnitTypeId | null` (`null` for task forces / Field HQs), `ship_count: number | null` (populated strictly for task forces), `last_seen_hex: HexCoord`, `first_seen_turn: number`, `last_seen_turn: number`, `strength_bps: number | null` (`basis points, 0..=10_000`; `null` for `task_force` / `field_hq`; see §2.3.5 for `field_hq` and `port_ship` mapping), `entrenchment: number | null` (ground units only), `priority_score: number` (deterministic integer composite score).
   * **Layer 2 — `analytical: IntelAnalyticalLayer` (Separable LLM-Writable Layer):**
     * Fields: `last_analytical_turn: number`, `strategic_intel_summary: string`, `estimated_enemy_spare_resources: string`, `inferred_enemy_priorities: readonly string[]`, `estimated_whereabouts: readonly EstimatedWhereaboutsEntry[]`, `sector_assessments: readonly SectorAssessmentEntry[]`, `sector_briefs: readonly TheaterSectorBrief[]`.
     * Because `sightings` and `analytical` reside in disjoint byte budgets and are updated via pure functions returning new immutable bank objects, Cut 7 (`llm_orchestrator`) can discard/rollback `analytical` on Stage 1/2 failure while retaining unconditional `syncIntelSightingsFromFowView` updates cleanly.
2. **`StrategicMemoryBank` (`bank_kind: "strategic"`):**
   * Top-level metadata: `bank_kind: "strategic"`, `side_id: SideId`, `major_power_id: MajorPowerId`, `last_updated_turn: number`.
   * Fields:
     * `active_standing_directives: StandingDirectivesSnapshot | null` — `{ side_id: SideId, major_power_id: MajorPowerId, turn: number, source: "high_command" | "carried_forward" | "fallback_synthesized", fallback_reason: string | null, national_intent: string, theater_directives: readonly TheaterDirectiveEntry[] }`.
     * `directive_history: readonly StandingDirectivesSnapshot[]` — bounded chronological archive of prior standing directives (newest retained under `maxDirectiveHistoryEntries`).
     * `strategic_notes: readonly StrategicMemoryNote[]` — `{ id: string, turn_recorded: number, author_archetype: "civilian_leadership" | "high_command", topic: string, priority: number, summary: string }`.
3. **No Unused Theater/Branch Memory Bank:** Theater/Branch Commanders are stateless across turns in v1 and receive prior-turn standing directives from `StrategicMemoryBank` plus scoped sector briefs from `IntelMemoryBank`; no Theater/Branch persistent memory toggle exists (`RSK-020`).

#### 2.2.6 Public Input, Output & Configuration Contracts

All exported TypeScript DTOs and configuration interfaces use immutable `readonly` fields and consume generated primitives (`SideId`, `MajorPowerId`, `CommandNodeId`, `RoleId`, `RoleArchetype`, `StaffStagePhase`, `StageId`, `TurnAction`, `TheaterPlanBundle`, `FowView`, `TheaterFowSlice`, `TurnEventLog`, `CombatReportLog`, `Stage2aDeltaSummary`, `RoleTopology`, `MemoryBankKind`, `MemoryEnvelope`, `ValidationErrorCode`) from `@open-hex/protocol-types`:

```ts
export type JsonSchemaObject = { readonly [keyword: string]: unknown };

export type Stage2ActionKind =
  | "economy:convert_civilian_factory"
  | "economy:build_military_factory"
  | "economy:develop_mine"
  | "economy:repair_infra"
  | "economy:invest_research"
  | "economy:queue_production"
  | "economy:reinforce_ground_unit"
  | "economy:repair_port_ship"
  | "economy:reinforce_air_wing"
  | "economy:refit_entity"
  | "campaign:declare_war"
  | "campaign:influence_minor"
  | "campaign:respond_decision"
  | "ground:reassign_command";

export type Stage2ActionPartition = Readonly<Record<RoleArchetype, readonly Stage2ActionKind[]>>;

export interface ValidatedStage2ActionPartition {
  readonly byArchetype: Readonly<Record<RoleArchetype, readonly Stage2ActionKind[]>>;
  readonly ownerByActionKind: Readonly<Record<Stage2ActionKind, "civilian_leadership" | "high_command">>;
}

export interface ResolvedStaffSeat {
  readonly roleId: RoleId;
  readonly archetype: RoleArchetype;
  readonly commandNodeId: CommandNodeId;
  readonly allowedStage2Actions: readonly Stage2ActionKind[];
}

export interface ResolvedStaffStage {
  readonly stageId: StageId;
  readonly phase: StaffStagePhase;
  readonly seats: readonly ResolvedStaffSeat[];
}

export interface ResolvedStaffCyclePlan {
  readonly majorPowerId: MajorPowerId;
  readonly sideId: SideId;
  readonly nationalHighCommandId: CommandNodeId;
  readonly stages: readonly ResolvedStaffStage[];
  readonly partition: ValidatedStage2ActionPartition;
}

export interface PromptBudgetConfig {
  readonly maxPromptTokens?: number;
  readonly retryReserveTokens?: number;
  readonly schemaInPrompt?: "omit" | "compact";
  readonly maxStage1ReportBytes?: number;
  readonly maxStage1ReportsTotalBytes?: number;
  readonly frontlineDistanceHexes?: number;
  readonly estimateTokens?: (text: string) => number;
}

export interface PromptBudgetReport {
  readonly maxPromptTokens: number;
  readonly retryReserveTokens: number;
  readonly estimatedStaticPrefixTokens: number;
  readonly estimatedDynamicTokens: number;
  readonly estimatedTotalTokens: number;
  readonly bucketTokens: {
    readonly bucket1: number;
    readonly bucket2: number;
    readonly bucket3: number;
    readonly bucket4: number;
    readonly retryFeedback: number;
  };
  readonly truncatedBuckets: readonly ("bucket2" | "bucket3" | "bucket4" | "retryFeedback")[];
}

export interface RetryErrorItem {
  readonly code: PromptMemoryErrorCode | ValidationErrorCode;
  readonly path: string;
  readonly summary: string;
}

export interface RetryErrorFeedback {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly role_id: RoleId;
  readonly turn: number;
  readonly phase: StaffStagePhase;
  readonly theater_command_id: CommandNodeId | null;
  readonly errors: readonly RetryErrorItem[];
}

export interface ScopedTheaterSectorBrief {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly turn: number;
  readonly brief: TheaterSectorBrief;
}

export interface BuildRolePromptInput {
  readonly roleTopology: RoleTopology;
  readonly majorPowerId: MajorPowerId;
  readonly roleId: RoleId;
  readonly stageId: StageId;
  readonly fowView?: FowView;
  readonly theaterSlice?: TheaterFowSlice;
  readonly stage1Reports?: readonly TheaterStaffReportOutput[];
  readonly intelligenceOutput?: IntelligenceOfficeOutput | null;
  readonly sectorBrief?: ScopedTheaterSectorBrief | null;
  readonly standingDirectives?: StandingDirectivesSnapshot | null;
  readonly intelBank?: IntelMemoryBank | null;
  readonly strategicBank?: StrategicMemoryBank | null;
  readonly priorStage2Delta?: Stage2aDeltaSummary | null;
  readonly turnEventLog?: TurnEventLog | null;
  readonly combatReportLog?: CombatReportLog | null;
  readonly retryFeedback?: RetryErrorFeedback | null;
  readonly actionPartition?: Stage2ActionPartition;
  readonly budgetConfig?: PromptBudgetConfig;
}

export interface AssembledPrompt {
  readonly staticPrefix: string;
  readonly dynamicContext: string;
  readonly outputSchema: JsonSchemaObject;
  readonly providerOutputSchema: JsonSchemaObject;
  readonly budgetReport: PromptBudgetReport;
}

export interface TheaterRoleScope {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly theater_command_id: CommandNodeId;
  readonly role_id: RoleId;
  readonly turn: number;
}

export interface NationalRoleScope {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly role_id: RoleId;
  readonly turn: number;
}

export interface StrategicRoleScope extends NationalRoleScope {
  readonly archetype: "civilian_leadership" | "high_command";
}

export interface ReportLimitsConfig {
  readonly maxStage1ReportBytes?: number;
}

export interface TranslatedStage2Output {
  readonly archetype: "civilian_leadership" | "high_command";
  readonly actions: readonly TurnAction[];
  readonly summary: string;
  readonly industrialOutlook?: string;
  readonly standingDirectives?: StandingDirectivesInput;
  readonly strategicNotes: readonly StrategicMemoryNoteInput[];
}

export interface Stage3ValidationContext {
  readonly roleTopology: RoleTopology;
  readonly expectedScope: TheaterRoleScope;
  readonly fowView?: FowView;
  readonly theaterSlice?: TheaterFowSlice;
  readonly mapBounds?: { readonly map_width: number; readonly map_height: number };
}

export interface MemoryCompactionConfig {
  readonly maxIntelBankBytes?: number;
  readonly maxIntelSightingsBytes?: number;
  readonly maxIntelAnalyticalBytes?: number;
  readonly maxStrategicBankBytes?: number;
  readonly maxSightingEntries?: number;
  readonly maxAnalyticalEntries?: number;
  readonly maxStrategicEntries?: number;
  readonly maxDirectiveHistoryEntries?: number;
  readonly maxEntryTextBytes?: number;
  readonly maxSightingStalenessTurns?: number;
  readonly frontlineDistanceHexes?: number;
}

export interface StrategicMemoryUpdateInput {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly turn: number;
  readonly roleTopology?: RoleTopology;
  readonly standingDirectives?: StandingDirectivesSnapshot;
  readonly highCommandDirectives?: StandingDirectivesInput;
  readonly strategicNotes?: readonly {
    readonly author_archetype: "civilian_leadership" | "high_command";
    readonly note: StrategicMemoryNoteInput;
  }[];
}

export interface MemoryEnvelopeScope<K extends MemoryBankKind = MemoryBankKind> {
  readonly side_id: SideId;
  readonly major_power_id: MajorPowerId;
  readonly bank_kind: K;
  readonly maxTurn?: number;
}
```

### 2.3 Public Functional Contracts & Behavioral Rules

#### 2.3.1 Schema Registry, Provider Projections & Pure-TS Draft 2020-12 Schema Validator

* **Minimal Static Schema Imports:** Production code statically imports **only** the 3 canonical `@open-hex/protocol-types/schemas/*.schema.json` schemas actively validated or embedded at runtime (`TurnAction.schema.json`, `TheaterPlanBundle.schema.json`, `MemoryEnvelope.schema.json`). No generic 21-schema registry is exported from production code.
* `getRoleOutputSchema(archetype: RoleArchetype, phase: StaffStagePhase, partition?: Stage2ActionPartition): PromptMemoryResult<JsonSchemaObject>`: Returns Cut 6's authoritative, deep-frozen (or defensive-cloned) local Draft 2020-12 post-parse validation schema for `(archetype, phase)` (preserving `oneOf`, `pattern`, `minimum`/`maximum`, and integer `format` annotations) with all unreachable `$defs` pruned transitively from the root schema. Returns `INVALID_STAFF_STAGE` for incompatible `(archetype, phase)` pairs and `INVALID_ACTION_PARTITION` for invalid custom partitions.
  * For `strategic` roles (`civilian_leadership`, `high_command`), embeds canonical `TurnAction` sub-variants filtered strictly by `partition`: each `Stage2ActionKind` (`"domain:kind"`) maps onto `TurnAction.schema.json`'s 4-domain `oneOf` union by selecting the branch whose `properties.domain.const === domain` and retaining strictly the nested `action.$ref` variant(s) whose `properties.kind.const === kind`. When a custom partition grants zero actions to a strategic archetype, `strategic_actions` emits `{ "type": "array", "maxItems": 0 }` (never `"oneOf": []`) in `outputSchema`.
  * For `intelligence_office`, emits a closed schema with zero `TurnAction` properties.
* `projectProviderStructuredOutputSchema(schema: JsonSchemaObject): PromptMemoryResult<JsonSchemaObject>`: Returns a deep-frozen (or defensive-cloned), deterministic common-denominator structured-output projection accepted by both OpenAI Structured Outputs (`strict: true`) and Anthropic Claude (`output_config.format`): (1) prunes all unreachable `$defs` transitively from the root schema and strips all sibling keywords (`description`, `title`) from every `$ref` object so `$ref` is its sole key; (2) strips root `$schema` and unsupported/annotation constraint keywords (`default`, `format`, `minimum`, `maximum`, `minItems`, `maxItems`, `uniqueItems`, `minLength`, `maxLength`, `pattern`), optionally preserving constraint hints in non-`$ref` `description` text while keeping Cut 6's local `outputSchema` and validator authoritative post-parse; (3) collapses string-`const`-only `oneOf` unions into `{ "type": "string", "enum": [...] }`, converts tagged object `oneOf` unions to `anyOf` while rewriting single-value `"const": v` into `"enum": [v]` and hoisting each branch's single-value literal discriminator property (`"domain"` / `"kind"`) to the first key of `properties` and `required` followed by remaining keys in deterministic sorted order; (4) enforces `additionalProperties: false` and includes every property key in `required` (typing optional fields nullable), failing closed with `INVALID_CONFIGURATION` on schema-valued `additionalProperties` or `propertyNames`; and (5) projects zero-action custom strategic partitions to `{ "type": "array", "items": { "type": "string" }, "description": "Must be an empty array []." }` while keeping `{ "type": "array", "maxItems": 0 }` in `outputSchema`. Fails closed with `INVALID_CONFIGURATION` on unsupported Draft 2020-12 keywords, malformed `$ref`, or unprojectable non-`const`-tagged `oneOf`.
* `validateAgainstJsonSchema(schema: JsonSchemaObject, candidate: unknown): PromptMemoryResult<void>`: Pure-TypeScript, CSP-safe (zero `eval`/`new Function`) Draft 2020-12 validator bounded by `MAX_JSON_DEPTH` (never throwing `RangeError`) with prototype-safe key lookups (`Object.hasOwn` / `Map` / `Object.create(null)`), explicitly rejecting `"__proto__"`, `"constructor"`, and `"prototype"` under closed schemas and map lookups. Accepts non-asserting Draft 2020-12 annotation keywords (`$schema`, `title`, `description`, `default`) and supports `schemars 1.2.3` and Cut 6 wrapper keywords (`$defs`, local `#/$defs/...` `$ref` with cycle guard, array-valued `type` such as `["string", "null"]`, `properties`, `required`, boolean or schema-valued `additionalProperties`, `propertyNames`, `oneOf` requiring exactly 1 matching branch, `anyOf`, `const`, `enum`, `items`, `uniqueItems`, `minItems`, `maxItems`, `minimum`, `maximum`, `minLength`, `maxLength`, `pattern`, and integer `format` bounds `uint8`/`uint16`/`uint32`/`int32`/`int64` (`SafeI64` safe-integer range `-9_007_199_254_740_991..=9_007_199_254_740_991`), where `int64`/`int32`/`propertyNames`/`uniqueItems` support both runtime schemas and unit-tested `@open-hex/protocol-types` schemas). Fails closed (`INVALID_CONFIGURATION`) on unsupported Draft 2020-12 keywords (`allOf`, `not`, `if`/`then`/`else`, `exclusiveMinimum`, `multipleOf`, external `$ref`) or unknown `format`.

#### 2.3.2 Configurable Staff-Cycle Resolution & Write-Disjoint Stage 2 Partitioning

* **Legal Stage 2 Strategic Action Catalog (`14` `"domain:kind"` variants; zero unit moves, attacks, or tactical naval/air actions):**
  * Default `civilian_leadership` partition (`8` kinds): `economy:convert_civilian_factory`, `economy:build_military_factory`, `economy:develop_mine`, `economy:repair_infra`, `economy:invest_research`, `campaign:declare_war`, `campaign:influence_minor`, `campaign:respond_decision`.
  * Default `high_command` partition (`6` kinds): `economy:queue_production`, `economy:reinforce_ground_unit`, `economy:repair_port_ship`, `economy:reinforce_air_wing`, `economy:refit_entity`, `ground:reassign_command`.
  * `intelligence_office` partition: strictly `[]` (empty — read-only).
  * `theater_branch_commander` Stage 2 partition: strictly `[]` (empty — operates in `report` and `operational` phases only).
  * Strictly excluded from ALL Stage 2 partitions: `ground:move_unit`, `ground:attack_hex`, `ground:entrench_unit`, `ground:move_field_hq`, and all `naval_air:*` actions.
* `validateStage2ActionPartition(partition: Stage2ActionPartition): PromptMemoryResult<ValidatedStage2ActionPartition>`: Fails closed (`INVALID_ACTION_PARTITION`) if `partition` is missing any of the four required `RoleArchetype` keys or contains unknown archetype keys, any entry outside the 14-kind Stage 2 catalog, intra-archetype duplicate action kinds, any action on `intelligence_office` or `theater_branch_commander`, or any `(domain, kind)` shared across strategic archetypes (`RSK-041`).
* `resolveStaffCyclePlan(roleTopology: RoleTopology, majorPowerId: MajorPowerId, partition?: Stage2ActionPartition): PromptMemoryResult<ResolvedStaffCyclePlan>`:
  * Resolves `powerTopology = roleTopology.major_powers[majorPowerId]` (prototype-safe lookup; `UNKNOWN_ROLE_OR_POWER` if absent), and validates `roleTopology.staff_cycle` (`INVALID_STAFF_STAGE`) for: (1) non-empty length `<= MAX_STAFF_STAGES`, unique `stage_id`s, and monotonic phases (`report <= strategic <= operational`); (2) non-empty deduplicated `StaffStageDef.roles`; (3) phase-to-archetype compatibility (`report` and `operational` permit only `theater_branch_commander`; `strategic` permits only national archetypes); (4) `(phase, archetype)` uniqueness across waves; and (5) active theater count `<= MAX_THEATERS_PER_POWER`.
  * Validates `powerTopology.roles` and `powerTopology.command_tree` (`UNKNOWN_ROLE_OR_POWER` on violations): `powerTopology.command_tree` acyclicity and `national_high_command` root integrity (`kind === "national_high_command"`, `parent === null`), 1:1 `theater_branch_commander <-> TheaterBranchCommand` bijection, `0..=1` cardinality for national archetypes, and `command_tree` binding integrity requiring every national role (`civilian_leadership`, `intelligence_office`, `high_command`) to bind strictly to `powerTopology.national_high_command`.
  * Resolves each configured `StaffStageDef` wave to its active `ResolvedStaffSeat`s sorted ascending by `roleId` in UTF-16 code-point order (`<`/`>`) present in `powerTopology.roles` (skipping archetypes absent under sparse `power_roles`), attaching each strategic seat's write-disjoint allowed action set without hard-coding stage counts or stage IDs (`CINV-7`).

#### 2.3.3 Static-Prefix-First Prompt Builders, Priority-Bucketed Token Packing & Prompt Hygiene

* `buildRolePrompt(input: BuildRolePromptInput): PromptMemoryResult<AssembledPrompt>` and typed phase entrypoints:
  * `buildReportPrompt(input: Omit<BuildRolePromptInput, "stage1Reports" | "intelligenceOutput" | "sectorBrief" | "priorStage2Delta" | "actionPartition" | "intelBank">): PromptMemoryResult<AssembledPrompt>`
  * `buildIntelligencePrompt(input: Omit<BuildRolePromptInput, "theaterSlice" | "intelligenceOutput" | "sectorBrief" | "standingDirectives" | "strategicBank" | "actionPartition">): PromptMemoryResult<AssembledPrompt>`
  * `buildCivilianLeadershipPrompt(input: Omit<BuildRolePromptInput, "theaterSlice" | "sectorBrief">): PromptMemoryResult<AssembledPrompt>`
  * `buildHighCommandPrompt(input: Omit<BuildRolePromptInput, "theaterSlice" | "sectorBrief">): PromptMemoryResult<AssembledPrompt>`
  * `buildOperationalPrompt(input: Omit<BuildRolePromptInput, "stage1Reports" | "intelligenceOutput" | "priorStage2Delta" | "actionPartition">): PromptMemoryResult<AssembledPrompt>`
  * Returns `UNKNOWN_ROLE_OR_POWER` if `majorPowerId` or `roleId` is absent from `roleTopology`; `INVALID_STAFF_STAGE` if `stageId` is absent/invalid or (on typed wrappers) the target `stageId` phase or resolved `roleId` archetype disagrees with the invoked helper; and `INVALID_CONFIGURATION` if any phase-inappropriate optional input is supplied on `buildRolePrompt`.
  * **View Presence, Parity & Source Precedence:** National prompt builders require `fowView` and reject `theaterSlice` (`INVALID_CONFIGURATION`). Theater prompt builders require at least one of `fowView` or `theaterSlice` (`INVALID_CONFIGURATION` if both absent); when both are supplied, both are audited, exact `(viewing_side, active_side, turn, active_power, victor, state_revision)` parity is enforced (`CROSS_FACTION_ISOLATION_VIOLATION` on `viewing_side`, `SCHEMA_VALIDATION_FAILED` on the rest), and `theaterSlice` drives theater prompt projection. When both an explicit scoped object (`standingDirectives` / `sectorBrief`) and the corresponding memory bank (`strategicBank` / `intelBank`) are supplied, both pass scope/taint auditing and the explicit scoped object overrides bank extraction.
* **Static-Prefix-First Layout (`RSK-142`):**
  * `AssembledPrompt` exposes both `outputSchema: JsonSchemaObject` (local Draft 2020-12) and `providerOutputSchema: JsonSchemaObject` (strict provider projection).
  * `AssembledPrompt.staticPrefix` contains strictly (1) static role doctrine & output contract instructions for `(archetype, phase)` and (2) when `budgetConfig.schemaInPrompt === "compact"`, the deterministically canonicalized JSON Schema (sorted keys, unused `$defs` pruned, verbose `description` annotations stripped). Default `schemaInPrompt` is `"omit"` for native structured-output providers.
  * `staticPrefix` MUST be byte-for-byte identical across turns, scenarios, theaters of the same archetype/partition, memory updates, and retries, enabling LLM KV-cache prefix hits in Cut 7.
  * `AssembledPrompt.dynamicContext` serializes strictly structured JSON data blocks in deterministic serialization order (`Bucket 1 core -> Bucket 2 -> Bucket 3 -> Bucket 4 -> optional retryFeedback` tail block), so retries reuse both `staticPrefix` and the Buckets 1–4 turn-context prefix.
* **National Front/Theater Aggregate Summarization (`RSK-020`, `RSK-075`):**
  * National roles (`civilian_leadership`, `intelligence_office`, `high_command`) receive compact deterministic aggregates derived from `FowView` rather than raw map hex arrays:
    * Dedicated `own_power` JSON block containing strictly `majorPowerId`'s own `economy` (`stockpiles`, `unlocked_tech_tier`, `tech_progress_ic` (`Industrial Capacity`), `production_queue`), `diplomacy.pending_decisions` filtered strictly to entries owned by `majorPowerId`, and per-`TheaterBranchCommand` aggregates for `powerTopology`'s theaters (counts of ground units, total/average strength, frontline unit counts, Field HQ counts/positions, air wing counts, task force & port ship counts, spotted enemy entity counts near each theater, and supply-level distribution).
    * Clearly labeled read-only `side_convoy_interdiction_bps` block (projected from `economy.convoy_interdiction_bps`) and `allied_powers_read_only` summary block containing visible status/economy summaries for any same-side allied powers, alongside `weather_zones` and compact diplomacy status.
    * All national strategic roles (`intelligence_office`, `civilian_leadership`, `high_command`) may receive capped Stage 1 `TheaterStaffReportOutput` summaries in Bucket 2 and optional `priorStage2Delta` (`Stage2aDeltaSummary`), while strictly `civilian_leadership` and `high_command` additionally receive the current turn's `IntelligenceOfficeOutput` strategic intel summary.
    * Stage 1 reports injected into Stage 2 prompts are deterministically capped per report (`maxStage1ReportBytes`) and combined (`maxStage1ReportsTotalBytes`, truncating secondary fields/lists safely on UTF-8 boundaries while preserving `theater_command_id`, `sector_status`, and `frontline_assessment` before omitting low-priority trailing detail).
* **Priority-Bucketed Token Packing (`RSK-055`):**
  * Token estimation uses an injectable `estimateTokens?: (text: string) => number`, defaulting to deterministic `Math.ceil(utf8ByteLength(text) / 4)`. Any non-finite, negative, or non-integer return or thrown exception from `estimateTokens` fails closed with `INVALID_CONFIGURATION`.
  * **Budget-Reservation vs. Serialization Order:** Budget reservation allocates `staticPrefix` + compact mandatory Bucket 1 + fixed `retryReserveTokens` (default `DEFAULT_RETRY_RESERVE_TOKENS`, bounding top-K `RetryErrorItem`s) upfront on **both** Attempt 1 and retries, failing closed (`PROMPT_BUDGET_INSUFFICIENT`) if `maxPromptTokens` cannot fit those three reserves. Serialization always appends `retryFeedback` strictly at the tail of `dynamicContext` after Bucket 4, capping serialized `retryFeedback` strictly within `retryReserveTokens` (truncating trailing `RetryErrorItem`s and clamping per-item text on UTF-8 code-point boundaries so retries never shrink Buckets 2–4 or invalidate Attempt 2's KV-cache prefix, and failing closed with `INVALID_CONFIGURATION` when `retryFeedback` is non-null while `retryReserveTokens` cannot fit the minimal feedback framing floor).
  * Remaining dynamic token budget is allocated strictly in descending priority bucket order, accounting for JSON framing and omission-marker bytes upfront:
    * **Bucket 1 (Mandatory Command & Directives):** Minimal turn/power/side header, `majorPowerId`'s own `pending_decisions`, compact own-war major-power diplomacy summary, Stage 2 `civilian_leadership` and `high_command` full current `StandingDirectivesSnapshot` (from explicit `standingDirectives` or bank-extracted `strategicBank.active_standing_directives` via explicit-over-bank precedence), Stage 1 and Stage 3 prior-turn standing High Command directives scoped strictly to `{ national_intent, source, turn }` plus **strictly the target theater's** `TheaterDirectiveEntry`, Stage 3 target theater's `ScopedTheaterSectorBrief` (from `sectorBrief` or extracted from `intelBank.analytical.sector_briefs` projected with `turn: intelBank.analytical.last_analytical_turn`), and `priorStage2Delta` (when provided to strategic roles).
    * **Bucket 2 (Engaged Frontline Forces & Immediate Threats):** For theater roles (`TheaterFowSlice`, or `FowView`-derived subtree when `theaterSlice` is omitted), subtree ground units within `frontlineDistanceHexes` of any spotted enemy entity or with `strength_bps < 10_000` (damaged/engaged), active subtree `FieldHq`s, and spotted enemy ground units / task forces / air wings / Field HQs sorted by proximity & priority. For national roles, per-theater frontline aggregates, Stage 1 reports (sorted by `sector_status` severity then `theater_command_id` ASC), and top-priority `IntelMemoryBank.sightings`.
    * **Bucket 3 (Logistics, Economy, Air & Naval Aggregates):** `own_power` economy/tech/production summary, `side_convoy_interdiction_bps`, full `diplomacy.minor_nations` and `allied_powers_read_only` tables, weather zones, supply summaries, subtree air wings, naval task forces, docked port ships, and allied-in-AO (Area of Operations) unit summary.
    * **Bucket 4 (Rear Reserves, Analytical Memory & Recent Logs):** Non-frontline rear subtree units, secondary/older sightings, archetype-partitioned memory blocks (`intelligence_office` -> `intelBank.analytical`; `civilian_leadership`/`high_command` -> `strategicBank.strategic_notes` and `strategicBank.directive_history`; `theater_branch_commander` -> strictly zero Bucket 4 memory blocks), sparse hex terrain/supply details, and recent `TurnEventLog` / `CombatReportLog` entries. Excess items are dropped from lowest priority upward and replaced with a deterministic `{ omitted_count, truncation_reason: "max_prompt_tokens" }` marker.
  * After serialization, verifies `estimateTokens(staticPrefix + "\n" + dynamicContext) <= maxPromptTokens` (dropping trailing lowest-priority Bucket 4/3/2 items in a bounded loop if a non-additive tokenizer overshoots, and failing closed with `PROMPT_BUDGET_INSUFFICIENT` if `estimatedTotalTokens > maxPromptTokens` persists after Buckets 4, 3, and 2 are exhausted). `AssembledPrompt.budgetReport` reports `{ maxPromptTokens, retryReserveTokens, estimatedStaticPrefixTokens, estimatedDynamicTokens, estimatedTotalTokens, bucketTokens: { bucket1, bucket2, bucket3, bucket4, retryFeedback }, truncatedBuckets }` with `truncatedBuckets: readonly ("bucket2" | "bucket3" | "bucket4" | "retryFeedback")[]`.
* **Prompt Hygiene & Cross-Faction Isolation (`CINV-2`):**
  * Let `roleBinding = powerTopology.roles[roleId]` (`UNKNOWN_ROLE_OR_POWER` if absent). Validates `view.diplomacy.major_powers[majorPowerId]?.side_id === powerTopology.side_id` (`CROSS_FACTION_ISOLATION_VIOLATION`), `fowView.viewing_side === powerTopology.side_id`, and for `theaterSlice`: `theaterSlice.viewing_side === powerTopology.side_id`, `theaterSlice.major_power_id === majorPowerId`, and `theaterSlice.theater_node_id === roleBinding.command_node_id`. Prompt projection (national per-theater aggregates and `FowView`-only/`TheaterFowSlice` theater projection) uses the same shared cycle-guarded command-subtree resolver as §2.3.4, failing closed with `SUBTREE_OWNERSHIP_VIOLATION` on any `FieldHq` `parent`-ID cycle, requiring `parent === powerTopology.national_high_command` on the theater root in both `FowView` and `TheaterFowSlice`, and requiring `major_power_id === majorPowerId` on every traversed descendant `FieldHq`.
  * **Allowlist Key & Semantic `CINV-2` Audit:** Runs a cycle- and depth-guarded (`MAX_JSON_DEPTH`) allowlist key audit + semantic side audit across `FowView`, `TheaterFowSlice`, `TurnEventLog`, `CombatReportLog`, `Stage2aDeltaSummary`, and all Cut 6 inputs serialized into `dynamicContext` (`stage1Reports`, `intelligenceOutput`, `sectorBrief`, `standingDirectives`, `intelBank`, `strategicBank`, `retryFeedback`):
    * Rejects (`TAINTED_GROUND_TRUTH_FIELD`) any non-allowlisted key (including `action_seq`, `fired_one_shot_events`, `decision_flags`, `ObserverView` keys, unredacted fields on `spotted_*` records, and non-allowlisted keys on serialized Cut 6 inputs).
    * Semantically verifies (`TAINTED_GROUND_TRUTH_FIELD`): all keys of the four power-keyed `FowEconomyView` maps (`economy.stockpiles`, `economy.unlocked_tech_tier`, `economy.tech_progress_ic`, `economy.production_queue`), `FowView.economy.production_queue[*][*].owner_nation`, and `diplomacy.pending_decisions` owners belong to `viewing_side`, while `economy.convoy_interdiction_bps` satisfies structural validation (`ConvoyRouteId` key pattern and `0..=10_000` integer values); `morale_bps`, `mobilization_bps`, and `default_command_node_id` are `null`/absent on **all** non-`viewing_side` nations (including unaligned neutral `MinorNation`s, not only opposing-side nations); resolves `viewingPlayableSide` deterministically and fail-closed from whichever active view (`fowView` or `theaterSlice`) is present by looking up `activePowerSide = view.diplomacy.major_powers[view.active_power]?.side_id` (failing closed with `TAINTED_GROUND_TRUTH_FIELD` if absent) and computing `viewingPlayableSide = activePowerSide === view.viewing_side ? view.active_side : (view.active_side === "allies" ? "axis" : "allies")`; when `fowView.combat_support !== null`, `fowView.diplomacy.major_powers[fowView.active_power]?.side_id === fowView.viewing_side` and `fowView.combat_support.attacker_side === fowView.active_side` (`PlayableSide`, never comparing `PlayableSide` directly to `SideId`); for every `CombatReport` with `own_combat_support_summary !== null`, enforces **both** `report.attacker_side === viewing_side` (`SideId`) **and** `report.own_combat_support_summary.attacker_side === viewingPlayableSide` (`PlayableSide`); `command_node_id === null` on `TurnEventLog` `minor_aligned`/`minor_spawned` events whose `controlling_major_power` is not on `viewing_side`; `allied_in_ao_ground_units[*].owner_nation`, `friendly_fixed_attachments[*].owner_power`, `friendly_task_forces[*].ships[*].owner_nation`, `friendly_command_nodes[*].major_power_id` (plus other `friendly_*` entities) belong to `viewing_side`, while `subtree_command_nodes[*].major_power_id` equals `theaterSlice.major_power_id` and `subtree_ground_units[*].owner_nation`, `subtree_port_ships[*].owner_nation`, `subtree_task_forces[*].owner_nation`, `subtree_task_forces[*].ships[*].owner_nation`, and `subtree_air_wings[*].owner_nation` belong to `viewing_side` and are controlled by `theaterSlice.major_power_id`; and on `FowView.hexes[*]` / `TheaterFowSlice.hexes[*]`, `supply_level` is `null` on any non-friendly hex and visibility-gated fields (`infra_damage`, `air_interdiction`, `fort_level`, `civilian_factories`, `military_factories`, `mine_developed`) are `null` on non-friendly `visibility === "unseen"` hexes.
  * **Upstream & Handoff Scope Alignment:** Validates `TurnEventLog.viewing_side === powerTopology.side_id`, `CombatReportLog.viewing_side === powerTopology.side_id` (`CombatReportLog` is `@open-hex/protocol-types`'s per-side wrapper around `CombatReport`), `Stage2aDeltaSummary.major_power_id === majorPowerId`, and `intelligenceOutput.(side_id, major_power_id, turn)` (`CROSS_FACTION_ISOLATION_VIOLATION` on `side_id`/`major_power_id`), every `stage1Reports[*].(theater_command_id, role_id)` against `powerTopology`'s active `theater_branch_commander` bindings (`UNKNOWN_ROLE_OR_POWER`) with zero duplicate `theater_command_id` entries (`SCHEMA_VALIDATION_FAILED`), `sectorBrief.brief.theater_command_id === roleBinding.command_node_id` (`UNKNOWN_ROLE_OR_POWER`), `retryFeedback` `(side_id, major_power_id, role_id, phase, turn, theater_command_id)` seat parity (`CROSS_FACTION_ISOLATION_VIOLATION` on `side_id`/`major_power_id`, `UNKNOWN_ROLE_OR_POWER` on `role_id`/`theater_command_id`, `INVALID_STAFF_STAGE` on `phase`, `SCHEMA_VALIDATION_FAILED` on `turn`), handoff `turn` parity across `stage1Reports`, `intelligenceOutput`, `sectorBrief`, and `priorStage2Delta` against the active view's `turn` (`SCHEMA_VALIDATION_FAILED`), and the shared fail-closed `StrategicMemoryBank` nested scope check verifying `active_standing_directives` (when non-null) and every `directive_history[*]` entry match `(strategicBank.side_id, strategicBank.major_power_id)` (`CROSS_FACTION_ISOLATION_VIOLATION`), rejecting any mismatched memory bank, Stage 1 report, standing directive, scoped intel brief, log, delta summary, `intelligenceOutput`, or `retryFeedback` with `CROSS_FACTION_ISOLATION_VIOLATION` on faction mismatch.

#### 2.3.4 Stage 1–3 Parsing, Stage 2 Translation & Pre-Move Stage 3 Subtree Validation

All `parse*` entrypoints reject `!rawJson.isWellFormed()` (`INVALID_JSON`) and `utf8ByteLength(rawJson) > MAX_RAW_LLM_OUTPUT_BYTES` (`PAYLOAD_TOO_LARGE`) **before** calling `JSON.parse`. Scope mismatches map deterministically: `side_id` / `major_power_id` -> `CROSS_FACTION_ISOLATION_VIOLATION`; `role_id` / `theater_command_id` (including unknown or foreign-power theater references) -> `UNKNOWN_ROLE_OR_POWER`; `turn` -> `SCHEMA_VALIDATION_FAILED`.

* `parseTheaterStaffReport(rawJson: string, expectedScope: TheaterRoleScope, config?: ReportLimitsConfig): PromptMemoryResult<TheaterStaffReportOutput>`: Applies §2.3.4's shared pre-parse `MAX_RAW_LLM_OUTPUT_BYTES` ceiling, enforces `maxStage1ReportBytes` strictly on canonical minified UTF-8 serialization post-parse (`STAGE1_REPORT_TOO_LARGE`), validates against `TheaterStaffReportOutput` schema, and verifies `expectedScope`.
* `parseIntelligenceOfficeOutput(rawJson: string, expectedScope: NationalRoleScope, roleTopology: RoleTopology): PromptMemoryResult<IntelligenceOfficeOutput>`: Verifies `expectedScope.(side_id, major_power_id, role_id)` against `roleTopology` upfront (`CROSS_FACTION_ISOLATION_VIOLATION` on `side_id` mismatch; `UNKNOWN_ROLE_OR_POWER` if power/role is absent, not bound to `national_high_command`, or seat archetype is not `"intelligence_office"`), parses JSON, explicitly rejects any `strategic_actions` / `actions` / `turn_actions` keys with `INTELLIGENCE_ACTION_FORBIDDEN`, validates against `IntelligenceOfficeOutput` schema, verifies `expectedScope`, and validates every `sector_briefs[*].theater_command_id` against `roleTopology.major_powers[expectedScope.major_power_id]`'s active theaters (rejecting unknown/foreign IDs with `UNKNOWN_ROLE_OR_POWER` and duplicate IDs with `SCHEMA_VALIDATION_FAILED`; omitted active theaters are permitted and receive `null` brief).
* `parseAndTranslateStage2Output(rawJson: string, expectedScope: StrategicRoleScope, roleTopology: RoleTopology, partition?: Stage2ActionPartition): PromptMemoryResult<TranslatedStage2Output>`:
  * Verifies `expectedScope.(side_id, major_power_id, role_id)` against `roleTopology` upfront (`CROSS_FACTION_ISOLATION_VIOLATION` on `side_id` mismatch; `UNKNOWN_ROLE_OR_POWER` if power/role is absent, not bound to `national_high_command`, or `expectedScope.archetype` disagrees with a strategic seat's topology archetype; `INTELLIGENCE_ACTION_FORBIDDEN` for `intelligence_office`; `DISALLOWED_ACTION_FOR_ROLE` for `theater_branch_commander`).
  * Stage 2 LLM outputs embed canonical `TurnAction` variants directly (no intermediate Stage 2 action DTO). Parses JSON, verifies `expectedScope`, enforces `Array.isArray(strategic_actions) && strategic_actions.length <= MAX_STAGE2_ACTIONS_PER_ROLE` (`SCHEMA_VALIDATION_FAILED`) **before** running per-element `TurnAction` schema/partition checks, checks every element of `strategic_actions` against canonical `TurnAction.schema.json` and the role's write-disjoint partition **before** partition-filtered schema rejection so well-formed out-of-partition or tactical actions deterministically return `DISALLOWED_ACTION_FOR_ROLE` (`RSK-012`), validates against the role's schema, maps `TranslatedStage2Output.summary` from `CivilianLeadershipOutput.policy_summary` (`"civilian_leadership"`) or `HighCommandOutput.standing_directives.national_intent` (`"high_command"`), and for `high_command` validates `standing_directives.theater_directives[*].theater_command_id` against active `roleTopology` theaters (rejecting unknown/foreign IDs with `UNKNOWN_ROLE_OR_POWER` and duplicate IDs with `SCHEMA_VALIDATION_FAILED`; omitted active theaters are permitted and carry forward prior directives or receive default defensive directives during `applyStrategicMemoryUpdate`).
* `parseAndValidateTheaterOperationalOutput(rawJson: string, context: Stage3ValidationContext): PromptMemoryResult<TheaterOperationalOutput>`:
  * Applies §2.3.3's View Presence, Parity & Source Precedence (for theater entrypoints, including `active_side` parity) and allowlist taint + semantic `CINV-2` audit on every supplied view, using `theaterSlice` for subtree traversal when both are supplied.
  * Parses JSON, validates against `TheaterOperationalOutput` schema (embedding canonical `TheaterPlanBundle`, `OperationalPlan`, `AirDirectivePlan`, and `NavalMissionPlan` schemas), normalizes omitted optional nullable fields (`operational`, `air`, `naval`, `notes`, `rebase_to_airfield`) to `null`, and verifies `RoleTopology` 1:1 `theater_branch_commander <-> theater_command_id` bijection plus `view.viewing_side === expectedScope.side_id === powerTopology.side_id` (`theaterSlice.major_power_id === expectedScope.major_power_id`, `theaterSlice.theater_node_id === expectedScope.theater_command_id` when `theaterSlice` is supplied) and exact `(major_power_id, theater_command_id, role_id, turn)` parity across the outer wrapper, every non-null inner sub-plan (`operational`, `air`, `naval`), and `view.turn`.
  * Enforces root preconditions (`view.victor === null`, `view.active_power === expectedScope.major_power_id`, non-capitulated active power in `diplomacy.major_powers`) uniformly on both `FowView` and `TheaterFowSlice`; validates `mapBounds.map_width` and `mapBounds.map_height` (when supplied) as safe integers in `1..=65_535` (`INVALID_CONFIGURATION`), and runs full map-edge bounds (`0 <= x < map_width && 0 <= y < map_height`) whenever `fowView` or `mapBounds` is supplied (asserting parity if both are supplied with `INVALID_CONFIGURATION` on mismatch), while `theaterSlice`-only calls without `mapBounds` rely on `HexCoord` `uint16` schema validation plus Cut 5 bounds enforcement.
  * Computes the owned command subtree using §2.3.3's shared cycle-guarded command-subtree resolver (corrupted `FieldHq` `parent`-ID cycles fail with `SUBTREE_OWNERSHIP_VIOLATION`, requiring `parent === powerTopology.national_high_command` on the theater root in both `FowView` and `TheaterFowSlice` and `major_power_id === expectedScope.major_power_id` on every traversed descendant `FieldHq`):
    * On `FowView`: verifies `friendly_command_nodes[theater_command_id]` has `kind.kind === "theater_branch_command"`, `major_power_id === expectedScope.major_power_id`, and `parent === powerTopology.national_high_command` and collects `{ theater_command_id } ∪` active `FieldHq`s whose `major_power_id === expectedScope.major_power_id` and parent chain terminates at `theater_command_id`.
    * On `TheaterFowSlice`: validates `subtree_command_nodes[theater_command_id]` has `kind.kind === "theater_branch_command"`, `major_power_id === expectedScope.major_power_id`, and `parent === powerTopology.national_high_command`, stops `FieldHq` ancestor walks at `theater_command_id` (verifying `major_power_id === expectedScope.major_power_id` on every traversed `FieldHq`), and strictly excludes `allied_in_ao_ground_units` from owned subtree units.
  * Validates every sub-plan against §2.2.2 bounds and ownership (`SUBTREE_OWNERSHIP_VIOLATION` with non-reflecting `FowView`-only details, `RSK-013`):
    * `OperationalPlan`: `objectives.length <= MAX_PLAN_OBJECTIVES`, `waypoints` `1..=MAX_WAYPOINTS_PER_OBJECTIVE`, `assigned_units <= MAX_ASSIGNED_UNITS_PER_OBJECTIVE`, `notes <= MAX_PLAN_NOTES_BYTES` UTF-8 bytes; every `assigned_units` entry owned by a power-controlled nation, attached to the subtree, and `location.kind === "land_hex"`; every `"relocate_field_hq"` targeting an in-subtree `FieldHq`.
    * `AirDirectivePlan`: `directives.length <= MAX_PLAN_OBJECTIVES`, `notes <= MAX_PLAN_NOTES_BYTES`; every `air_wing_id` owned and in subtree.
    * `NavalMissionPlan`: `missions.length <= MAX_PLAN_OBJECTIVES`, `notes <= MAX_PLAN_NOTES_BYTES`; validates all 8 `NavalObjective` variants matching Cut 5 — `patrol_or_move`, `convoy_mission`, `naval_strike`, and `return_to_port` require owned in-subtree `task_force_id`; `embark_unit` requires owned in-subtree `task_force_id` plus owned in-subtree `unit_id` with `location.kind === "land_hex"`; `disembark_unit` and `amphibious_landing` require owned in-subtree `task_force_id` plus owned in-subtree `unit_id` with `location.kind === "embarked" && location.task_force_id === task_force_id`; `"assemble_fleet"` requires `owner_nation` controlled by `major_power_id`, `ship_ids` length `1..=MAX_SHIPS_PER_FLEET` with zero duplicate `ship_ids`, and every `ship_id` owned, in subtree, and stationed at `ship.port_hex === assemble_fleet.port_hex`.

#### 2.3.5 Dual-Layer Memory Updates, Composite-Priority Eviction, Fallback Synthesis & Envelope Codec

* `createEmptyIntelMemoryBank(sideId: SideId, majorPowerId: MajorPowerId, turn: number): PromptMemoryResult<IntelMemoryBank>` and `createEmptyStrategicMemoryBank(sideId: SideId, majorPowerId: MajorPowerId, turn: number): PromptMemoryResult<StrategicMemoryBank>`: Validate IDs and safe `uint32` `turn` (`INVALID_CONFIGURATION` on invalid IDs or `turn`), returning zero-entry banks scoped to `(sideId, majorPowerId)` (initializing `last_updated_turn = turn`, and for `IntelMemoryBank` initializing `last_sightings_sync_turn = turn` and `analytical.last_analytical_turn = turn`).
* `syncIntelSightingsFromFowView(bank: IntelMemoryBank, fowView: FowView, config?: MemoryCompactionConfig): PromptMemoryResult<IntelMemoryBank>`:
  * Runs §2.3.3 allowlist taint + semantic `CINV-2` audit on `fowView`, enforces `bank.side_id === fowView.viewing_side` and `bank.major_power_id` on `fowView.viewing_side` (`CROSS_FACTION_ISOLATION_VIOLATION`), and validates safe `uint32` monotonic turns (`fowView.turn >= bank.last_sightings_sync_turn`, `fowView.turn >= bank.last_updated_turn`, and `first_seen_turn <= last_seen_turn <= fowView.turn`), updating `last_sightings_sync_turn = fowView.turn` and `last_updated_turn = Math.max(bank.last_updated_turn, fowView.turn)`.
  * Upserts all currently spotted enemy entities (`spotted_ground_units`, `spotted_task_forces`, `spotted_air_wings`, `spotted_port_ships`, `spotted_field_hqs`) by composite `(entity_kind, entity_id)` key (mapping `SpottedFieldHqView` to `owner_nation = { kind: "major", id: hq.major_power_id }` and storing `hp_bps` in `strength_bps` for `port_ship`), prunes entries with `fowView.turn - last_seen_turn > maxSightingStalenessTurns`, and leaves `bank.analytical` completely unchanged.
  * Computes each sighting's deterministic integer `priority_score` (`RSK-055`):
    * `tierWeight`: `task_force` = `500`, `field_hq` = `450`, `ground_unit` = `400 + Math.floor((strength_bps ?? 0) / 100)`, `air_wing` = `350 + Math.floor((strength_bps ?? 0) / 200)`, `port_ship` = `250 + Math.floor((strength_bps ?? 0) / 200)`.
    * `proximityWeight`: let `nearestFriendlyHexDist` be the minimum `odd-q` hex distance from `last_seen_hex` to any friendly land unit, Field HQ, task force, air wing, or friendly-owned hex in `fowView` (clamped at `20` when none exist); `proximityWeight = (20 - Math.min(20, nearestFriendlyHexDist)) * 20`.
    * `stalenessPenalty`: `Math.max(0, fowView.turn - last_seen_turn) * 35`.
    * `priority_score = Math.max(0, tierWeight + proximityWeight - stalenessPenalty)`.
  * Sorts deterministically using UTF-16 code-point `<`/`>` comparisons (explicitly banning `localeCompare`) by `(priority_score DESC, last_seen_turn DESC, entity_kind ASC, entity_id ASC)`, trims to `maxSightingEntries`, and compacts `bank.sightings` strictly within `maxIntelSightingsBytes` without touching `bank.analytical`.
* `applyIntelligenceAnalyticalUpdate(bank: IntelMemoryBank, output: IntelligenceOfficeOutput, config?: MemoryCompactionConfig): PromptMemoryResult<IntelMemoryBank>`:
  * Validates exact `(side_id, major_power_id)` match, rejects non-allowlisted keys on Cut 6 memory inputs (`TAINTED_GROUND_TRUTH_FIELD`), rejects `!isWellFormed()` strings (`INVALID_JSON`), enforces safe `uint32` turn monotonicity (`output.turn >= bank.last_updated_turn` alongside `output.turn >= bank.analytical.last_analytical_turn`), updates `analytical.last_analytical_turn = output.turn` and `last_updated_turn = Math.max(bank.last_updated_turn, output.turn)`, updates **strictly** `bank.analytical` (never mutating or evicting `bank.sightings`!), truncates scalar and per-entry strings safely on UTF-8 code-point boundaries to `maxEntryTextBytes`, caps each analytical array to `maxAnalyticalEntries`, and compacts `bank.analytical` strictly within `maxIntelAnalyticalBytes` via the locked deterministic cascade: (1) evict trailing `inferred_enemy_priorities`; (2) evict `estimated_whereabouts` sorted by `confidence` ascending (`"low" < "medium" < "high"`), then reverse array order; (3) evict `sector_assessments` sorted by `(threat_level, strategic_importance)` ascending (`"low" < "moderate" < "high" < "critical"`), then reverse `sector_id` code-point order; (4) trim `sector_briefs[*].priority_targets` and truncate `suspected_enemy_intent`/`threat_summary` on UTF-8 code-point boundaries before dropping `sector_briefs` in reverse `theater_command_id` code-point order; and (5) truncate `estimated_enemy_spare_resources`, then `strategic_intel_summary` on UTF-8 code-point boundaries.
* `applyStrategicMemoryUpdate(bank: StrategicMemoryBank, update: StrategicMemoryUpdateInput, config?: MemoryCompactionConfig): PromptMemoryResult<StrategicMemoryBank>`:
  * Rejects non-allowlisted keys on Cut 6 memory inputs (`TAINTED_GROUND_TRUTH_FIELD`), validates exact `(side_id, major_power_id)` match and runs the shared fail-closed `StrategicMemoryBank` nested scope check verifying `bank.active_standing_directives` (when non-null) and every `bank.directive_history[*]` entry match `(bank.side_id, bank.major_power_id)` (`CROSS_FACTION_ISOLATION_VIOLATION`), validates pre-existing bank structural bounds (`bank.active_standing_directives.theater_directives.length <= MAX_THEATERS_PER_POWER` and unique `theater_command_id`s -> `SCHEMA_VALIDATION_FAILED`) before reconciliation or compaction, rejects `!isWellFormed()` strings (`INVALID_JSON`), enforces safe `uint32` turn monotonicity (`update.turn >= bank.last_updated_turn`) and updates `last_updated_turn = Math.max(bank.last_updated_turn, update.turn)`. Whenever `update.roleTopology` is supplied, validates it via `resolveStaffCyclePlan` (`<= MAX_THEATERS_PER_POWER`, `command_tree` acyclicity, and bijection -> `UNKNOWN_ROLE_OR_POWER` / `INVALID_STAFF_STAGE`) and asserts `powerTopology.side_id === bank.side_id` (`CROSS_FACTION_ISOLATION_VIOLATION`).
  * Declares `standingDirectives` and `highCommandDirectives` mutually exclusive (`INVALID_CONFIGURATION`). When `standingDirectives` is supplied, validates `standingDirectives.(side_id, major_power_id)` (`CROSS_FACTION_ISOLATION_VIOLATION`), `standingDirectives.turn === update.turn` (`SCHEMA_VALIDATION_FAILED`), unique `theater_command_id`s, and `theater_directives.length <= MAX_THEATERS_PER_POWER` (`SCHEMA_VALIDATION_FAILED`). When `highCommandDirectives` is supplied, requires `update.roleTopology` (`INVALID_CONFIGURATION` if omitted), validates incoming `theater_command_id`s against `roleTopology`'s active theaters (`UNKNOWN_ROLE_OR_POWER` on unknown/foreign, `SCHEMA_VALIDATION_FAILED` on duplicate or `> MAX_THEATERS_PER_POWER`), carries forward prior directives from `bank.active_standing_directives` for omitted active theaters, synthesizes the deterministic default defensive directive below when no prior directive exists, and prunes defunct/inactive theaters.
  * Archives any replaced `active_standing_directives` into `directive_history` (capped at `maxDirectiveHistoryEntries`), truncates directive and note strings safely on UTF-8 code-point boundaries to `maxEntryTextBytes` **before** deriving deterministic `StrategicMemoryNote.id` (`t${turn}_${author_archetype}_${sha256(truncatedTopic + "\0" + truncatedSummary).slice(0, 12)}`) and deterministically deduplicating entries sharing the same derived `id` (retaining highest `priority`, then newest `turn_recorded`), sorts `strategic_notes` by `(priority DESC, turn_recorded DESC, id ASC)` via code-point `<`/`>` order (capped at `maxStrategicEntries`), sorts `theater_directives` ascending by `theater_command_id` (UTF-16 code-point order), and reconciles partial-update frame conditions with an update-mode-aware, guaranteed-terminating `maxStrategicBankBytes` compaction cascade: (1) on **notes-only** updates, preserve `active_standing_directives` and `directive_history` pre-compaction and evict lowest-priority `strategic_notes` first so `active_standing_directives` and `directive_history` remain strictly verbatim unless pre-existing directives/history alone exceed a lowered `maxStrategicBankBytes` (falling through to the guaranteed-terminating cascade strictly to uphold `INV-5`); (2) on **directives-only** updates, preserve `strategic_notes` pre-compaction and compact `directive_history` and non-header directive text (`constraints`, `objectives_summary`, `national_intent`, `fallback_reason`) before evicting lowest-priority `strategic_notes` as a last-resort cap-overflow safeguard; and (3) on **combined** updates (and `sealMemoryEnvelope`), retain the `directive_history -> strategic_notes -> constraints -> summaries` cascade (`objectives_summary`, `national_intent`, `fallback_reason` on UTF-8 code-point boundaries while preserving `theater_command_id`, `posture_guidance`, and `priority`).
* `MemoryCompactionConfig` validation rejects (`INVALID_CONFIGURATION`) any negative, non-integer, or non-finite cap, `maxIntelSightingsBytes < MIN_INTEL_SIGHTINGS_BYTES`, `maxIntelAnalyticalBytes < MIN_INTEL_ANALYTICAL_BYTES`, `maxStrategicBankBytes < MIN_STRATEGIC_BANK_BYTES`, `maxIntelSightingsBytes + maxIntelAnalyticalBytes + INTEL_BANK_FRAMING_RESERVE_BYTES > maxIntelBankBytes`, or `maxBankBytes > MAX_MEMORY_PAYLOAD_BYTES`, ensuring compaction always terminates within budget for every valid config.
* `synthesizeFallbackStandingDirectives(strategicBank: StrategicMemoryBank, fowView: FowView, roleTopology: RoleTopology, majorPowerId: MajorPowerId, fallbackReason: string): PromptMemoryResult<StandingDirectivesSnapshot>`:
  * Runs §2.3.3 allowlist taint + semantic `CINV-2` audit on `fowView`, rejects non-allowlisted keys on Cut 6 memory inputs (`TAINTED_GROUND_TRUTH_FIELD`), validates `roleTopology` unconditionally via `resolveStaffCyclePlan` (`UNKNOWN_ROLE_OR_POWER` / `INVALID_STAFF_STAGE`) and `powerTopology.side_id === strategicBank.side_id` (`CROSS_FACTION_ISOLATION_VIOLATION`), runs the shared fail-closed `StrategicMemoryBank` nested scope check on `active_standing_directives` and `directive_history[*]` (`CROSS_FACTION_ISOLATION_VIOLATION`), validates `!fallbackReason.isWellFormed()` (`INVALID_JSON`), and produces a deterministic `StandingDirectivesSnapshot` for `fowView.turn`: if `strategicBank.active_standing_directives` exists, carries forward its `national_intent` and theater directives (pruned to active `TheaterBranchCommand`s in `roleTopology`, assigning newly added theaters the default directive below) tagged `source: "carried_forward"`; if none exists, synthesizes `source: "fallback_synthesized"` using `national_intent: "Maintain defensive posture and preserve force integrity under fallback policy."` and, for every active `TheaterBranchCommand`, `posture_guidance: "defensive"` (`OperationalPosture` from `@open-hex/protocol-types`), `priority: 3`, `objectives_summary: "Hold current positions and defend assigned theater sector."`, and `constraints: []` (`CINV-7`).
* `computeSha256Hex(utf8Text: string): PromptMemoryResult<string>`: Rejects `!utf8Text.isWellFormed()` (`INVALID_JSON`), and executes pure-TypeScript, zero-dependency, synchronous FIPS 180-4 SHA-256 over `TextEncoder.encode(utf8Text)` returning an unprefixed lowercase 64-char hex digest.
* `sealMemoryEnvelope(bank: IntelMemoryBank | StrategicMemoryBank, turnUpdated: number, config?: MemoryCompactionConfig): PromptMemoryResult<MemoryEnvelope>`:
  * Rejects non-allowlisted keys on `bank` (`TAINTED_GROUND_TRUTH_FIELD`), validates `bank` structurally (including internal turn-ordering invariants—`IntelMemoryBank`: `last_sightings_sync_turn <= last_updated_turn`, `analytical.last_analytical_turn <= last_updated_turn`, `sightings[*].first_seen_turn <= last_seen_turn <= last_sightings_sync_turn`; `StrategicMemoryBank`: `active_standing_directives.turn <= last_updated_turn`, `directive_history[*].turn <= last_updated_turn`, `strategic_notes[*].turn_recorded <= last_updated_turn` -> `SCHEMA_VALIDATION_FAILED`—and nested `active_standing_directives` and `directive_history[*]` `(side_id, major_power_id)` parity -> `MEMORY_SCOPE_MISMATCH`), validates `turnUpdated` as a safe `uint32 >= bank.last_updated_turn`, stamps `last_updated_turn = turnUpdated` consistently onto the bank payload before deterministic compaction (compacting `IntelMemoryBank` strictly within its disjoint `(maxIntelSightingsBytes, maxIntelAnalyticalBytes)` layers without cross-layer eviction), serializes canonical UTF-8 JSON (`payload_utf8`, rejecting `!payload_utf8.isWellFormed()`), verifies `utf8ByteLength(payload_utf8) <= Math.min(configuredBankCap, MAX_MEMORY_PAYLOAD_BYTES)`, computes `payload_digest = computeSha256Hex(payload_utf8)`, and returns a schema-valid `MemoryEnvelope` with `memory_schema_version: MEMORY_SCHEMA_VERSION` and `turn_updated: turnUpdated`.
* `unsealMemoryEnvelope<K extends MemoryBankKind>(envelope: unknown, expectedScope: MemoryEnvelopeScope<K>): PromptMemoryResult<K extends "intel" ? IntelMemoryBank : StrategicMemoryBank>`:
  * Verifies strictly in order **before** parsing `payload_utf8`: (1) `envelope` is a non-null plain object with `Object.hasOwn(envelope, "memory_schema_version")` of type `"string"` (`SCHEMA_VALIDATION_FAILED` if malformed), and `envelope.memory_schema_version === MEMORY_SCHEMA_VERSION` (`INCOMPATIBLE_MEMORY_SCHEMA_VERSION`, noting `MemoryEnvelope.schema.json` types `memory_schema_version` as `string`), (2) `MemoryEnvelope` schema validity (no unknown fields, depth `<= MAX_JSON_DEPTH`), (3) `expectedScope.maxTurn` (when supplied) is a safe `uint32` (`INVALID_CONFIGURATION`), `side_id`, `major_power_id`, `bank_kind` match `expectedScope`, and `turn_updated <= expectedScope.maxTurn` (`MEMORY_SCOPE_MISMATCH` on mismatch or exceeded `maxTurn`), (4) `payload_utf8.isWellFormed()` and `utf8ByteLength(payload_utf8) <= MAX_MEMORY_PAYLOAD_BYTES`, (5) `computeSha256Hex(payload_utf8) === envelope.payload_digest` (`RSK-049`), and only then (6) parses (bounded by `MAX_JSON_DEPTH`) and schema-validates the inner bank payload (enforcing the internal turn-ordering invariants above -> `SCHEMA_VALIDATION_FAILED`) and confirms `inner.last_updated_turn === envelope.turn_updated`, `(side_id, major_power_id, bank_kind)`, and nested `active_standing_directives` / `directive_history[*]` `(side_id, major_power_id)` parity against the outer envelope (`MEMORY_SCOPE_MISMATCH`).

### 2.4 System Invariants

| ID | Core Link | Normative Invariant |
| :--- | :--- | :--- |
| **INV-1** | `CINV-2` | **Fog-of-War & Cross-Faction Isolation:** Zero unspotted enemy ground truth, zero `WorldState::action_seq` / `fired_one_shot_events` / `decision_flags` / `ObserverView` fields, zero hidden opponent stockpiles/plans, and zero opposing-faction free text may enter any assembled prompt, retry diff, Stage 3 validation, or faction-scoped memory bank; any cross-side, non-allowlisted, or semantically tainted input fails closed with non-reflecting `CROSS_FACTION_ISOLATION_VIOLATION` or `TAINTED_GROUND_TRUTH_FIELD`. |
| **INV-2** | `CINV-4` | **Fail-Closed Schema, Intelligence Read-Only & Write-Disjoint Stage 2 Partitioning:** All Stage 1–3 LLM outputs fail closed within `MAX_RAW_LLM_OUTPUT_BYTES` and `MAX_JSON_DEPTH` against prototype-safe, strict `additionalProperties: false` Draft 2020-12 schemas; `intelligence_office` emits zero `TurnAction`s (`INTELLIGENCE_ACTION_FORBIDDEN`); Stage 2 strategic roles emit strictly pairwise write-disjoint subsets of the 14 legal Stage 2 `TurnAction` kinds (`DISALLOWED_ACTION_FOR_ROLE` on out-of-partition/tactical actions). |
| **INV-3** | `CINV-4` | **Pre-Move Stage 3 Subtree Ownership:** Every `OperationalPlan`, `AirDirectivePlan`, and `NavalMissionPlan` inside `TheaterOperationalOutput` is validated against root preconditions, inner sub-plan header parity, `RoleTopology` bijection, cycle-guarded `FowView`/`TheaterFowSlice` command subtrees, all 8 `NavalObjective` ownership/custody rules, and `MAX_PLAN_*` bounds before returning `ok: true`, rejecting violations with `SUBTREE_OWNERSHIP_VIOLATION`. |
| **INV-4** | `CINV-7` | **Immutable Sightings Ledger & Disjoint Separable Analytical Layer:** `applyIntelligenceAnalyticalUpdate` never modifies or evicts `IntelMemoryBank.sightings` (compacting strictly within `maxIntelAnalyticalBytes`); `syncIntelSightingsFromFowView` never modifies `IntelMemoryBank.analytical` (compacting strictly within `maxIntelSightingsBytes`) and enforces deterministic composite-priority eviction `(priority_score DESC, last_seen_turn DESC, entity_kind ASC, entity_id ASC)`. |
| **INV-5** | `CINV-7` | **Deterministic Memory Compaction & Raw-Byte `MemoryEnvelope` Parity:** Both memory banks strictly satisfy entry-count, per-entry UTF-8 byte (code-point safe), and guaranteed-terminating per-bank/per-layer UTF-8 byte bounds across partial and multi-turn updates; `sealMemoryEnvelope` / `unsealMemoryEnvelope` enforce UTF-16 well-formedness, `memory_schema_version === MEMORY_SCHEMA_VERSION`, `MAX_MEMORY_PAYLOAD_BYTES`, and raw-byte SHA-256 verification before JSON parsing, matching `sim_core::MemoryEnvelope` digests identically. |
| **INV-6** | `CINV-7` | **Configurable Staff-Cycle, Priority-Bucketed Budgets & Static-Prefix-First Layout:** Prompt builders support arbitrary phase-monotonic `RoleTopology.staff_cycle` topologies, guarantee final serialized `estimatedTotalTokens <= maxPromptTokens` with fixed `retryReserveTokens` headroom without displacing Bucket 1–2 directives or engaged frontline context behind Bucket 4 reserves, expose frozen `outputSchema` / `providerOutputSchema`, and emit byte-identical `staticPrefix` across turns and retries for KV-cache reuse. |
| **INV-7** | Scope | **Browser-Safe Zero-`node:*` & Upstream Immutability:** `packages/agent-prompts-and-memory` production code contains zero `node:*` imports, zero `eval`/`new Function`, zero network/filesystem calls, and zero modifications to upstream Rust crates or `packages/protocol-types/generated/**`. |

### 2.5 External Versions & Dependencies

| Dependency / Runtime | Pinned Version | Role | Source / Workspace Anchor |
| :--- | :--- | :--- | :--- |
| Node.js | `>=22 LTS` (verified on `v24.13.1` host; maintaining workspace Node 22 LTS compatibility; ES2024/NodeNext ESM) | Offline test runner (`node --test`) and Node ESM target | `docs/openspec/architecture_brief.md` §3 |
| `pnpm` | `12.25.1` | Workspace package manager | Root `package.json` (`packageManager`) |
| `typescript` | `6.0.3` | Strict ESM compilation (`"target": "ES2024"`) and declaration generation | Root `package.json` (`devDependencies`) |
| `@open-hex/protocol-types` | `workspace:*` (`PROTOCOL_ABI_VERSION = 461980c49b543575e48e2a5c3ee77391f5dafa83325412c22892d929a27e8183`, the value since Cut 14 `wasm_bridge` registered its root DTOs) | Canonical generated JSON Schemas and TS DTOs | `packages/protocol-types/package.json` |
| JSON Schema Draft 2020-12 | `2020-12` (`schemars 1.2.3` dialect) | Local authoritative validation dialect | `https://json-schema.org/draft/2020-12/schema` |
| OpenAI Structured Outputs | `strict: true` | Projected provider structured-output target | `https://platform.openai.com/docs/guides/structured-outputs` |
| Anthropic Claude Structured Outputs | `output_config.format` (GA) | Projected provider structured-output target | `https://platform.claude.com/docs/en/build-with-claude/structured-outputs` |

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* `packages/agent-prompts-and-memory` workspace package (`package.json`, browser-safe `tsconfig.json`, ESM TypeScript implementation modules, compiled `dist/` types/JS) implementing §§2.2–2.4.
* Offline deterministic unit test suite (built-in `node --test`) verifying every goal (`G-1`..`G-6`), invariant (`INV-1`..`INV-7`), zero-`node:*` static import check, and cross-language `MemoryEnvelope` SHA-256 digest parity with `sim_core`.

### 3.2 Explicit Non-Goals

* **No network I/O, LLM provider adapters, retry loops, timeouts, or `127.0.0.1` HTTP proxy:** Owned strictly by Cut 7 (`llm_orchestrator`).
* **No Theater/Branch persistent memory bank or toggle:** Omitted in v1 per `RSK-020`.
* **No adversarial prompt-injection defenses or untrusted-mod text sanitization beyond `CINV-2` isolation:** Out of v1 trusted-friends/trusted-mods scope.
* **No edits to Rust crates (`crates/*`) or regenerated `packages/protocol-types/generated/**`:** Cut 6 is strictly a TypeScript consumer of Cut 5's frozen 21-DTO ABI.
* **No live LLM API calls or model evaluations in Cut 6:** Prompt assembly and output validation are purely deterministic offline TypeScript functions; live model runs execute once provider adapters exist in Cut 7.

### 3.3 Deferred Options

| Option | Decision | Rationale / Revisit Path |
| :--- | :--- | :--- |
| Third-party JSON Schema validator (`ajv`) | Deferred / Avoided | `ajv` relies on `new Function()` (breaking strict browser CSP) and adds transitive npm dependencies; a pure-TS Draft 2020-12 validator covering `schemars 1.2.3`'s bounded keyword set is CSP-safe, zero-dependency, and offline-deterministic. |
| `node:crypto` / async WebCrypto for `MemoryEnvelope` SHA-256 | Deferred / Avoided | `node:crypto` breaks browser zero-`node:*` isolation and WebCrypto `crypto.subtle` is async, whereas `sealMemoryEnvelope`, `unsealMemoryEnvelope`, and deterministic note-ID derivation require synchronous pure-function ergonomics; a synchronous pure-TS FIPS 180-4 SHA-256 helper works identically in browsers and Node >=22 LTS with zero dependencies. |
| Bundled BPE tokenizer (`tiktoken` WASM) | Deferred / Pluggable override | Deterministic `Math.ceil(utf8Bytes / 4)` with an optional `estimateTokens` callback keeps Cut 6 zero-dependency and provider-agnostic while allowing Cut 7 or model-specific callers to supply exact tokenizers later. |
| Automatic sparse-role Stage 2 action absorption | Deferred / Strict default | Keeping default Stage 2 partitioning strictly archetype-bound prevents accidental cross-role leakage on sparse fixtures while custom `Stage2ActionPartition` overrides remain available for custom topologies. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [x] | `packages/agent-prompts-and-memory/package.json` | linter |
| [x] | `packages/agent-prompts-and-memory/tsconfig.json` | linter |
| [x] | Role Output Schemas, Provider Projections & Pure-TS Draft 2020-12 Validator (`@open-hex/agent-prompts-and-memory`) | unit, linter |
| [x] | Staff-Cycle Resolver & Write-Disjoint Stage 2 Action Partitioner | unit, linter |
| [x] | Static-Prefix-First Role Prompt Builders & Priority-Bucketed Token Packer | unit, linter |
| [x] | Stage 1–3 Output Parsers, Stage 2 Translator & Pre-Move Stage 3 Subtree Validator | unit, linter |
| [x] | Dual-Layer `IntelMemoryBank`, `StrategicMemoryBank`, Fallback Standing-Order Synthesizer & `MemoryEnvelope` SHA-256 Codec | unit, linter |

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

1. **TypeScript Build & Workspace Wiring:**
   * `pnpm install --offline`
   * `pnpm --filter @open-hex/protocol-types build`
   * `pnpm --filter @open-hex/agent-prompts-and-memory build` (`tsc -p tsconfig.json` with `"target": "ES2024"`, `"lib": ["ES2024", "DOM"]`, `"types": []`, `strict: true`, `verbatimModuleSyntax: true`, `isolatedModules: true`, `module: "NodeNext"`)
   * `pnpm -r build`
2. **Offline Unit & Integration Tests (`node --test` with `CI=true`):**
   * `pnpm --filter @open-hex/agent-prompts-and-memory test` — covers:
     * `PROTOCOL_ABI_VERSION` re-export parity and `verifyProtocolAbiVersion` match / `ABI_VERSION_MISMATCH` unit tests.
     * Role output schemas, `projectProviderStructuredOutputSchema` (asserting zero forbidden keywords `$schema`/`default`/`format`/`minimum`/`maximum`/`minItems`/`maxItems`/`uniqueItems`/`minLength`/`maxLength`/`pattern`/`const`, zero `$ref` siblings, zero unreachable `$defs` confirming `NavalAirAction` is absent from Stage 2 projected schemas, discriminator-first `properties` key order on all projected tagged `anyOf` unions, zero item-less arrays across all projected role schemas, and `INVALID_CONFIGURATION` on schema-valued `additionalProperties`/`propertyNames`), deep-frozen/cloned immutability, and pure-TS Draft 2020-12 validator against the 3 runtime wire schemas, unit-test-imported `@open-hex/protocol-types/schemas/*.schema.json` schemas, and Cut 6 role wrapper schemas (`additionalProperties: false`, `oneOf`, array-`type`, schema-`additionalProperties`, `MAX_JSON_DEPTH`, prototype-key rejection, unsupported-keyword `INVALID_CONFIGURATION`, zero `eval`/`new Function`).
     * Normative CI/unit allowlist parity test asserting exact recursive key-set equality between Cut 6's production allowlist audit tables and `@open-hex/protocol-types/schemas/{FowView,TheaterFowSlice,TurnEventLog,CombatReportLog,Stage2aDeltaSummary}.schema.json`.
     * Configurable `RoleTopology.staff_cycle` resolution (default Stage 1 -> Stage 2a -> Stage 2b -> Stage 3, custom wave counts, sparse `power_roles`, phase-archetype compatibility, `(phase, archetype)` uniqueness, `MAX_STAFF_STAGES`/`MAX_THEATERS_PER_POWER` ceilings, `command_tree` acyclicity & root/binding integrity, `roleId ASC` seat sorting) and write-disjoint Stage 2 action partitioning (`CivilianLeadership` 8 kinds, `HighCommand` 6 kinds, custom/empty/missing-key/duplicate/unknown partition checks, `IntelligenceOffice` zero-action enforcement).
     * Static-prefix-first KV-cache invariance (`staticPrefix` byte-identical across turns, theaters, memory updates, and retries; `schemaInPrompt: "omit" | "compact"`; `retryReserveTokens` upfront reservation with `retryFeedback` strictly capped and appended at tail of `dynamicContext`), `own_power` vs. `side_convoy_interdiction_bps` & `allied_powers_read_only` national aggregates, Stage 1/2/3 Bucket 1 directives & bank-extracted `sector_briefs` with `last_analytical_turn`, Stage 1 report byte capping, and priority-bucketed `maxPromptTokens` packing (including `estimateTokens` exception/output validation and fail-closed post-serialization bound check).
     * `CINV-2` canary/taint isolation tests placing sentinel strings in opposing-faction reports/directives/memories (including nested `StrategicMemoryBank.active_standing_directives` and `directive_history[*]` across `buildRolePrompt`, `applyStrategicMemoryUpdate`, and `synthesizeFallbackStandingDirectives`), `ObserverView` keys, unredacted `spotted_*` fields, cross-side `economy` maps & `production_queue[*][*].owner_nation`, `diplomacy` (including neutral `MinorNation` `morale_bps`/`mobilization_bps`/`default_command_node_id` redaction), `combat_support`, deterministic `PlayableSide`-resolved `CombatReport.own_combat_support_summary` across `FowView` and `TheaterFowSlice`-only paths, `TurnEventLog` `minor_*`, unseen non-friendly `FowHexView` fields, `allied_in_ao_ground_units`/`owner_power`/`friendly_task_forces[*].ships[*]`/`subtree_*` entity & nested ship ownership, `stage1Reports` theater-seat binding/uniqueness, `FieldHq` `parent`-ID cycle rejection (`SUBTREE_OWNERSHIP_VIOLATION`), and unknown/tainted key names across prompt builders, Stage 3 validation, and memory ops, asserting fail-closed rejection and strictly non-reflecting diagnostics (including `PromptMemoryErrorDetail.path`).
     * Stage 1–3 output parsing (pre-`JSON.parse` `MAX_RAW_LLM_OUTPUT_BYTES`, `STAGE1_REPORT_TOO_LARGE` post-parse on canonical minified bytes, lone-surrogate rejection, upfront `roleTopology` RBAC & `MAX_STAGE2_ACTIONS_PER_ROLE` pre-union guard, `DISALLOWED_ACTION_FOR_ROLE` precedence before filtered schema rejection, `roleTopology` theater validation in `sector_briefs`/`theater_directives`) and Stage 3 pre-move `TheaterPlanBundle` validation (dual-view presence/parity including `active_side`, `viewing_side`/`theater_node_id`/root checks, outer/inner header parity, root preconditions & `mapBounds` `1..=65_535` bounds validation, all 8 `NavalObjective` rules including duplicate `ship_ids`, shared cycle-guarded `FowView` vs. `TheaterFowSlice` root-parent/descendant-power & `allied_in_ao_ground_units` exclusion, `MAX_PLAN_*` caps, nullable field normalization).
     * Dual-layer `IntelMemoryBank` (disjoint `maxIntelSightingsBytes` / `maxIntelAnalyticalBytes` eviction & rollback isolation, composite-priority sighting eviction, `(entity_kind, entity_id)` key, `output.turn >= bank.last_updated_turn` monotonicity, deterministic `maxIntelAnalyticalBytes` eviction cascade preserving `sector_briefs` longest) & `StrategicMemoryBank` (update-mode-aware partial-update compaction cascade, `roleTopology` `resolveStaffCyclePlan`/`side_id` validation & omitted-theater reconciliation, pre-existing theater bound validation, mutual-exclusivity & inner scope checks, deterministic `StrategicMemoryNote.id`, code-point sorting, `MIN_STRATEGIC_BANK_BYTES` floor & guaranteed-terminating compaction cascade), `FallbackPolicy` directive synthesis/carry-forward (with `resolveStaffCyclePlan` & nested scope validation), and `MemoryEnvelope` UTF-16 well-formedness, Step 1 plain-object + `memory_schema_version === MEMORY_SCHEMA_VERSION` pre-check, internal turn-ordering bounds, nested directive scope & `turn_updated` parity, `maxTurn` validation, and raw-byte SHA-256 parity with `sim_core::MemoryEnvelope`.
3. **Static Hygiene & Upstream Immutability Checks:**
   * `pnpm --filter @open-hex/agent-prompts-and-memory lint` (declared in `package.json`) — statically scans `packages/agent-prompts-and-memory/src/**` and `dist/**` for forbidden `node:*`, `eval`, `new Function`, and `fetch` usage, and asserts `package.json` declares zero third-party runtime `dependencies` beyond `"@open-hex/protocol-types": "workspace:*"`.
   * `cargo run -p xtask -- check` confirming zero drift or mutations in `crates/*` and `packages/protocol-types/generated/**`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
