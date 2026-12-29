---
sdd_cut_archetype: module
sdd_spec_id: SPEC-agent_prompts_and_memory
sdd_level: COMPONENT
sdd_implements: agent_prompts_and_memory
sdd_impl_status: NOT_STARTED
---

# `agent_prompts_and_memory` Technical Design Specification

## 1. Overview, Problem Statement & Measurable Goals

### 1.1 Overview

`packages/agent-prompts-and-memory` (`@open-hex/agent-prompts-and-memory`) is the pure-TypeScript, browser-safe (`zero-node:*`), offline prompt-assembly, structured-output schema validation, Stage 2 strategic-action translation, pre-move Stage 3 subtree validation, and dual-layer faction-scoped persistent memory layer for Open-Hex. It consumes strictly the Rust-generated JSON Schemas, TypeScript DTOs, and `PROTOCOL_ABI_VERSION` exported by `@open-hex/protocol-types` (Cut 5) with zero direct Rust crate linking and zero network I/O, enabling Cut 7 (`llm_orchestrator`) to run deterministic, Fog-of-War-safe multi-agent staff cycles in both Node 22 LTS CLI and browser environments.

### 1.2 Problem Statement

With Cuts 1–5 (`scenario_schema`, `sim_core`, `fog_of_war`, `ground_and_supply`, `tactical_executor`) verified, Rust can execute deterministic land turns and validate/apply `TurnAction` and Stage 3 `TheaterPlanBundle` DTOs over `EngineTransport`, and `@open-hex/protocol-types` exports all 21 canonical wire schemas and TypeScript types. However, TypeScript currently has no role-generic prompt builder respecting `max_prompt_tokens` and KV-cache static-prefix ordering, no structured LLM output wrapper schemas or strict validator for Stage 1–3 roles, no topology-generic Stage 2 write-disjoint action partitioner or Intelligence Office read-only guard, no TS-side pre-move Stage 3 subtree validator, and no bounded dual-layer `IntelMemoryBank` / `StrategicMemoryBank` compaction or `MemoryEnvelope` SHA-256 codec matching `sim_core::MemoryEnvelope`. Pinning these contracts in `agent_prompts_and_memory` unblocks Cut 7 (`llm_orchestrator`) and the first playable CLI land-only vertical slice.

### 1.3 Measurable Goals

| Goal ID | Measurable Target |
| :--- | :--- |
| **G-1** | Deliver `packages/agent-prompts-and-memory` (`@open-hex/agent-prompts-and-memory`) as a strict-TypeScript ESM package targeting Node 22 LTS and modern browsers with zero `node:*` imports, zero third-party runtime dependencies, zero network I/O, and strict consumption of `@open-hex/protocol-types` (`PROTOCOL_ABI_VERSION`, TS types, and JSON Schemas). |
| **G-2** | Deliver role-generic, static-prefix-first prompt builders across configurable `RoleTopology.staff_cycle` topologies (`report`, `strategic`, `operational`) for all 4 v1 `RoleArchetype`s using structured JSON data blocks, front/theater-level aggregates for national strategic roles, capped Stage 1 report payloads, and priority-bucketed `max_prompt_tokens` packing that never truncates standing directives or engaged frontline units/threats behind rear reserves. |
| **G-3** | Deliver Draft 2020-12 structured output schemas, a CSP-safe pure-TypeScript JSON Schema validator, and Stage 1–2 parsers/translators enforcing Intelligence Office zero-`TurnAction` read-only isolation and topology-generic pairwise write-disjoint Stage 2 `TurnAction` partitioning across strategic roles. |
| **G-4** | Deliver pre-move TypeScript Stage 3 output parsing and command-subtree ownership validation for `TheaterPlanBundle` (`OperationalPlan`, `AirDirectivePlan`, `NavalMissionPlan`) enforcing `RoleTopology` bijection, cycle-guarded `FowView`/`TheaterFowSlice` subtree ownership, `MAX_PLAN_*` bounds, and `FowView`-only retry-safe error diagnostics. |
| **G-5** | Deliver dual-layer `IntelMemoryBank` (immutable code-tracked sightings ledger with deterministic composite-priority eviction + separable LLM analytical layer) and `StrategicMemoryBank` (including `FallbackPolicy` standing-order synthesis) with deterministic entry-count and per-entry/per-bank UTF-8 byte compaction plus exact-match `memory_schema_version = "1.0"` raw-byte SHA-256 `MemoryEnvelope` sealing and unsealing bit-identical to `sim_core::MemoryEnvelope`. |
| **G-6** | Enforce strict Fog-of-War and cross-faction prompt/memory isolation across every builder, validator, and memory operation, rejecting mismatched `viewing_side`/`side_id` inputs, opposing-faction free text, and tainted ground-truth keys fail-closed. |

---

## 2. Architecture, Interface Schemas & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TD
    PT["@open-hex/protocol-types<br/>(21 JSON Schemas, TS DTOs, PROTOCOL_ABI_VERSION)"]

    subgraph APM["packages/agent-prompts-and-memory (Browser-Safe, Zero node:*, Zero Network I/O)"]
        SCH["Schema Registry & Pure-TS Draft 2020-12 Validator<br/>(Role Output Wrapper Schemas + Canonical Wire Schemas)"]
        TOP["Staff-Cycle & Write-Disjoint Stage 2 Partitioner<br/>(RoleTopology Validation + Role Action Subsets)"]
        MEM["Dual-Layer Memory & Envelope Codec<br/>(IntelMemoryBank Sightings + Analytical, StrategicMemoryBank,<br/>UTF-8 Compaction, Pure-TS SHA-256 MemoryEnvelope)"]
        PRM["Static-Prefix-First Prompt Builders & Priority Packer<br/>(National Aggregates, Theater Slices, Bucketed Token Budgets,<br/>CINV-2 Hygiene & FowView-Only Retry Diffs)"]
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
* **Runtime Boundary:** Zero `node:*` imports in production source (`src/**/*.ts` and compiled `dist/**/*.js`), zero `eval` / `new Function` dynamic code generation (browser Content Security Policy safe), zero network or filesystem I/O, and zero third-party runtime npm dependencies (only `"@open-hex/protocol-types": "workspace:*"`, consuming Rust-generated schemas and TypeScript types per `RSK-037`, `RSK-039`, `RSK-079`).
* **ABI Re-Export:** Re-exports `PROTOCOL_ABI_VERSION` from `@open-hex/protocol-types` alongside `assertProtocolAbiVersion(expectedAbiVersion: string)` so callers verify exact ABI alignment cleanly.

#### 2.2.2 Normative Constants

| Constant | Value | Purpose |
| :--- | :--- | :--- |
| `MEMORY_SCHEMA_VERSION` | `"1.0"` | Exact supported `MemoryEnvelope.memory_schema_version` matching `sim_core` (`RSK-077`). |
| `MAX_MEMORY_PAYLOAD_BYTES` | `4_194_304` (4 MiB) | Hard UTF-8 byte ceiling on `MemoryEnvelope.payload_utf8` matching `sim_core`. |
| `DEFAULT_MAX_INTEL_BANK_BYTES` | `65_536` (64 KiB) | Default compacted per-bank UTF-8 byte cap for `IntelMemoryBank` (`RSK-101`). |
| `DEFAULT_MAX_STRATEGIC_BANK_BYTES` | `65_536` (64 KiB) | Default compacted per-bank UTF-8 byte cap for `StrategicMemoryBank`. |
| `DEFAULT_MAX_SIGHTING_ENTRIES` | `256` | Default maximum entries in `IntelMemoryBank.sightings`. |
| `DEFAULT_MAX_ANALYTICAL_ENTRIES` | `64` | Default maximum entries per analytical array (`estimated_whereabouts`, `sector_assessments`, `inferred_enemy_priorities`, `sector_briefs`). |
| `DEFAULT_MAX_STRATEGIC_ENTRIES` | `64` | Default maximum entries in `StrategicMemoryBank.strategic_notes`. |
| `DEFAULT_MAX_DIRECTIVE_HISTORY_ENTRIES` | `8` | Default maximum archived prior-turn standing directive snapshots in `StrategicMemoryBank.directive_history`. |
| `DEFAULT_MAX_ENTRY_TEXT_BYTES` | `1_024` | Default maximum UTF-8 byte length per single free-text memory entry or note field. |
| `DEFAULT_MAX_STAGE1_REPORT_BYTES` | `4_096` | Default maximum UTF-8 byte cap per serialized Stage 1 theater staff report (`RSK-020`). |
| `DEFAULT_MAX_STAGE1_REPORTS_TOTAL_BYTES` | `16_384` | Default combined UTF-8 byte cap for all Stage 1 reports injected into a Stage 2 prompt. |
| `DEFAULT_MAX_PROMPT_TOKENS` | `8_192` | Default per-role `max_prompt_tokens` ceiling when no role-specific override is passed. |
| `DEFAULT_MAX_SIGHTING_STALENESS_TURNS` | `12` | Default turn-age threshold beyond which stale sightings are pruned during sightings sync. |
| `DEFAULT_FRONTLINE_DISTANCE_HEXES` | `3` | Hex-distance threshold classifying friendly units and spotted enemy entities as frontline/engaged for priority bucketing and sighting proximity scoring. |
| `MAX_PLAN_OBJECTIVES` / `MAX_WAYPOINTS_PER_OBJECTIVE` / `MAX_ASSIGNED_UNITS_PER_OBJECTIVE` / `MAX_SHIPS_PER_FLEET` / `MAX_PLAN_NOTES_BYTES` | `128` / `64` / `256` / `128` / `2_048` | Stage 3 plan bounds mirrored verbatim from Cut 5 `tactical_executor`. |

#### 2.2.3 Result & Error Contracts

All fallible library entrypoints return a pure discriminated union `PromptMemoryResult<T> = { readonly ok: true; readonly value: T } | { readonly ok: false; readonly error: PromptMemoryError }` (never throwing untyped exceptions on caller/LLM input validation faults).

* `PromptMemoryError`: `{ readonly code: PromptMemoryErrorCode; readonly message: string; readonly details: readonly PromptMemoryErrorDetail[] }`
* `PromptMemoryErrorDetail`: `{ readonly path: string; readonly code: string; readonly summary: string }` — strictly `FowView`-only, non-secret, and safe to feed back into `llm_orchestrator` retry prompts without echoing hidden ground truth.
* `PromptMemoryErrorCode` (flat `SCREAMING_SNAKE_CASE` union):
  * `ABI_VERSION_MISMATCH`: Supplied ABI version does not match `PROTOCOL_ABI_VERSION`.
  * `INVALID_JSON`: Raw LLM output text is not valid UTF-8 JSON or is not a JSON object.
  * `SCHEMA_VALIDATION_FAILED`: Parsed JSON violates the role's Draft 2020-12 output schema (including unknown keys, missing required fields, type/bound/pattern mismatches, or `oneOf` ambiguity).
  * `UNKNOWN_ROLE_OR_POWER`: Requested `major_power_id`, `role_id`, or `theater_command_id` is absent from `RoleTopology` or does not match the bound `RoleArchetype` / `TheaterBranchCommand` bijection.
  * `INVALID_STAFF_STAGE`: `RoleTopology.staff_cycle` is empty, violates phase monotonicity (`report <= strategic <= operational`), contains duplicate `stage_id`s, or the requested role archetype is not active in the specified `stage_id`.
  * `INVALID_ACTION_PARTITION`: Custom Stage 2 action partition references a non-Stage-2 tactical action, assigns any action to `intelligence_office` or `theater_branch_commander`, or assigns the same action kind to multiple strategic archetypes.
  * `INTELLIGENCE_ACTION_FORBIDDEN`: Intelligence Office output contains or attempts to emit any `TurnAction` (`RSK-013`).
  * `DISALLOWED_ACTION_FOR_ROLE`: Stage 2 strategic output emits a `TurnAction` outside the role's write-disjoint partition (including any tactical Stage 3 ground/naval/air action).
  * `SUBTREE_OWNERSHIP_VIOLATION`: Stage 3 `TheaterPlanBundle` targets a foreign-owned, missing, out-of-subtree, non-`FieldHq`, or cap-violating entity/objective.
  * `CROSS_FACTION_ISOLATION_VIOLATION`: Input `FowView`, `TheaterFowSlice`, `TurnEventLog`, `CombatReportLog`, memory bank, Stage 1 report, standing directive, intel brief, or retry feedback belongs to a different `side_id` or `major_power_id` than the active target role.
  * `TAINTED_GROUND_TRUTH_FIELD`: Input view or context contains forbidden ground-truth fields (`action_seq`, `fired_one_shot_events`, `decision_flags`, or raw unspotted enemy structures).
  * `INCOMPATIBLE_MEMORY_SCHEMA_VERSION`: `MemoryEnvelope.memory_schema_version !== "1.0"`.
  * `MEMORY_DIGEST_MISMATCH`: `MemoryEnvelope.payload_digest` does not equal lowercase SHA-256 over raw UTF-8 bytes of `payload_utf8`.
  * `MEMORY_PAYLOAD_TOO_LARGE`: `payload_utf8` exceeds `MAX_MEMORY_PAYLOAD_BYTES` (4 MiB) or configured hard envelope limit.
  * `MEMORY_SCOPE_MISMATCH`: `MemoryEnvelope` `side_id`, `major_power_id`, or `bank_kind` does not match the requested faction/bank scope or embedded payload scope.
  * `PROMPT_BUDGET_INSUFFICIENT`: Configured `max_prompt_tokens` is smaller than the mandatory `staticPrefix` plus minimum required Turn/Scope header block.
  * `INVALID_CONFIGURATION`: Invalid compaction or budget configuration (e.g., negative/non-integer/NaN caps, `maxBankBytes > MAX_MEMORY_PAYLOAD_BYTES`, or zero `maxPromptTokens`).

#### 2.2.4 Structured LLM Output Wrapper DTOs (Cut 6 Owned)

Every LLM role outputs strictly one JSON object conforming to a Draft 2020-12 schema with `additionalProperties: false` and explicit owning-scope headers (`side_id`, `major_power_id`, `role_id`, `turn`):

| Role Output DTO | Phase & Archetype | Normative Fields |
| :--- | :--- | :--- |
| `TheaterStaffReportOutput` | `report` / `theater_branch_commander` | `side_id`, `major_power_id`, `theater_command_id`, `role_id`, `turn`, `sector_status` (`"advancing" \| "holding" \| "pressured" \| "critical" \| "inactive"`), `frontline_assessment`, `logistics_and_supply_summary`, `enemy_activity_summary`, `recommended_priorities: string[]` (`<= 8`), `resource_requests: string[]` (`<= 8`). Serialized UTF-8 size bounded by `maxStage1ReportBytes`. |
| `IntelligenceOfficeOutput` | `strategic` / `intelligence_office` | `side_id`, `major_power_id`, `role_id`, `turn`, `strategic_intel_summary`, `estimated_enemy_spare_resources`, `inferred_enemy_priorities: string[]`, `estimated_whereabouts: EstimatedWhereaboutsEntry[]`, `sector_assessments: SectorAssessmentEntry[]`, `sector_briefs: TheaterSectorBrief[]`. Strictly **zero** `TurnAction` fields permitted (`additionalProperties: false` + explicit prohibition). |
| `CivilianLeadershipOutput` | `strategic` / `civilian_leadership` | `side_id`, `major_power_id`, `role_id`, `turn`, `strategic_actions: TurnAction[]` (schema-filtered strictly to Civilian Leadership's write-disjoint Stage 2 action variants), `policy_summary`, `industrial_outlook`, `strategic_notes: StrategicMemoryNoteInput[]`. |
| `HighCommandOutput` | `strategic` / `high_command` | `side_id`, `major_power_id`, `role_id`, `turn`, `strategic_actions: TurnAction[]` (schema-filtered strictly to High Command's write-disjoint Stage 2 action variants), `standing_directives: StandingDirectivesInput` (`national_intent`, `theater_directives: Record<CommandNodeId, TheaterDirectiveInput>`), `strategic_notes: StrategicMemoryNoteInput[]`. |
| `TheaterOperationalOutput` | `operational` / `theater_branch_commander` | `side_id`, `major_power_id`, `theater_command_id`, `role_id`, `turn`, `plan_bundle: TheaterPlanBundle` (embedding canonical `OperationalPlan`, `AirDirectivePlan`, and `NavalMissionPlan` schemas from `@open-hex/protocol-types`), `commander_summary: string \| null`. |

* Supporting sub-record schemas (all `additionalProperties: false`, bounded string lengths):
  * `EstimatedWhereaboutsEntry`: `{ entity_label, estimated_region, estimated_hex: HexCoord | null, confidence: "low" | "medium" | "high", rationale }`
  * `SectorAssessmentEntry`: `{ sector_id, threat_level: "low" | "moderate" | "high" | "critical", strategic_importance: "low" | "moderate" | "high" | "critical", assessment }`
  * `TheaterSectorBrief`: `{ theater_command_id: CommandNodeId, threat_summary, priority_targets: string[], suspected_enemy_intent }`
  * `TheaterDirectiveInput`: `{ posture_guidance: OperationalPosture, priority: number (1..=5), objectives_summary, constraints: string[] }`
  * `StrategicMemoryNoteInput`: `{ topic, priority: number (1..=5), summary }`

#### 2.2.5 Dual-Layer Persistent Memory Models (`IntelMemoryBank` & `StrategicMemoryBank`)

1. **`IntelMemoryBank` (`bank_kind: "intel"`, `RSK-008`, `RSK-053`, `RSK-092`):**
   * Top-level metadata: `bank_kind: "intel"`, `side_id: SideId`, `major_power_id: MajorPowerId`, `last_updated_turn: number`, `last_sightings_sync_turn: number`.
   * **Layer 1 — `sightings: readonly SightingLedgerEntry[]` (Deterministic Code-Tracked Only; LLM-Immutable):**
     * Derived exclusively from committed `FowView` spotted enemy entities (`spotted_ground_units`, `spotted_task_forces`, `spotted_air_wings`, `spotted_port_ships`, `spotted_field_hqs`).
     * Fields: `entity_kind` (`"ground_unit" | "task_force" | "air_wing" | "port_ship" | "field_hq"`), `entity_id: string`, `owner_nation: NationId`, `unit_type_id: UnitTypeId | null` (`null` for task forces / Field HQs), `ship_count: number | null` (populated strictly for task forces), `last_seen_hex: HexCoord`, `first_seen_turn: number`, `last_seen_turn: number`, `strength_bps: number | null` (or `hp_bps` for port ships; `null` for task forces / Field HQs), `entrenchment: number | null` (ground units only), `priority_score: number` (deterministic integer composite score).
   * **Layer 2 — `analytical: IntelAnalyticalLayer` (Separable LLM-Writable Layer):**
     * Fields: `last_analytical_turn: number`, `strategic_intel_summary: string`, `estimated_enemy_spare_resources: string`, `inferred_enemy_priorities: readonly string[]`, `estimated_whereabouts: readonly EstimatedWhereaboutsEntry[]`, `sector_assessments: readonly SectorAssessmentEntry[]`, `sector_briefs: readonly TheaterSectorBrief[]`.
     * Because `sightings` and `analytical` are strictly separated and updated via pure functions returning new immutable bank objects, Cut 7 (`llm_orchestrator`) can discard/rollback `analytical` on Stage 1/2 failure while retaining unconditional `syncIntelSightingsFromFowView` updates cleanly.
2. **`StrategicMemoryBank` (`bank_kind: "strategic"`):**
   * Top-level metadata: `bank_kind: "strategic"`, `side_id: SideId`, `major_power_id: MajorPowerId`, `last_updated_turn: number`.
   * Fields:
     * `active_standing_directives: StandingDirectivesSnapshot | null` — `{ turn: number, source: "high_command" | "carried_forward" | "fallback_synthesized", fallback_reason: string | null, national_intent: string, theater_directives: Record<CommandNodeId, TheaterDirectiveInput> }`.
     * `directive_history: readonly StandingDirectivesSnapshot[]` — bounded chronological archive of prior standing directives (newest retained under `maxDirectiveHistoryEntries`).
     * `strategic_notes: readonly StrategicMemoryNote[]` — `{ id: string, turn_recorded: number, author_archetype: "civilian_leadership" | "high_command", topic: string, priority: number, summary: string }`.
3. **No Unused Theater/Branch Memory Bank:** Theater/Branch Commanders are stateless across turns in v1 and receive prior-turn standing directives from `StrategicMemoryBank` plus sector briefs from `IntelMemoryBank`; no Theater/Branch persistent memory toggle exists (`RSK-020`).

### 2.3 Public Functional Contracts & Behavioral Rules

#### 2.3.1 Schema Registry & Pure-TS Draft 2020-12 Schema Validator

* `getCanonicalSchema(name: CanonicalSchemaName): JsonSchemaObject`: Returns a read-only deep-frozen Draft 2020-12 schema imported from `@open-hex/protocol-types/schemas/*.schema.json`.
* `getRoleOutputSchema(archetype: RoleArchetype, phase: StaffStagePhase, partition?: Stage2ActionPartition): PromptMemoryResult<JsonSchemaObject>`: Returns the deterministic Draft 2020-12 JSON Schema for the requested `(archetype, phase)` pair. For `strategic` roles (`civilian_leadership`, `high_command`), embeds strictly the `TurnAction` sub-variants permitted by `partition` (so the schema itself statically excludes disallowed domains/kinds); for `intelligence_office`, emits a schema with zero `TurnAction` properties.
* `validateAgainstJsonSchema(schema: JsonSchemaObject, candidate: unknown): PromptMemoryResult<void>`: Pure-TypeScript, CSP-safe (zero `eval`/`new Function`) Draft 2020-12 validator supporting the full vocabulary emitted by `schemars 1.2.3` and Cut 6 wrapper schemas (`$defs`, `$ref` with cycle protection, `type`, `properties`, `required`, `additionalProperties`, `propertyNames`, `oneOf`, `anyOf`, `const`, `enum`, `items`, `uniqueItems`, `minItems`, `maxItems`, `minimum`, `maximum`, `minLength`, `maxLength`, `pattern`, and integer `format` bounds `uint8`/`uint16`/`uint32`/`int32`/`int64` with `Number.isSafeInteger` checks). Fails closed on any unknown property, type mismatch, or ambiguous `oneOf` match (requiring exactly 1 matching branch).

#### 2.3.2 Configurable Staff-Cycle Resolution & Write-Disjoint Stage 2 Partitioning

* **Legal Stage 2 Strategic Action Catalog (`14` variants; zero unit moves, attacks, or tactical naval/air actions):**
  * Default `civilian_leadership` partition (`8` kinds): `economy:convert_civilian_factory`, `economy:build_military_factory`, `economy:develop_mine`, `economy:repair_infra`, `economy:invest_research`, `campaign:declare_war`, `campaign:influence_minor`, `campaign:respond_decision`.
  * Default `high_command` partition (`6` kinds): `economy:queue_production`, `economy:reinforce_ground_unit`, `economy:repair_port_ship`, `economy:reinforce_air_wing`, `economy:refit_entity`, `ground:reassign_command`.
  * `intelligence_office` partition: strictly `[]` (empty — read-only).
  * `theater_branch_commander` Stage 2 partition: strictly `[]` (empty — operates in `report` and `operational` phases only).
  * Strictly excluded from ALL Stage 2 partitions: `ground:move_unit`, `ground:attack_hex`, `ground:entrench_unit`, `ground:move_field_hq`, and all `naval_air:*` actions.
* `validateStage2ActionPartition(partition: Stage2ActionPartition): PromptMemoryResult<ValidatedStage2ActionPartition>`: Fails closed (`INVALID_ACTION_PARTITION`) if any entry is outside the 14-kind Stage 2 catalog, if `intelligence_office` or `theater_branch_commander` has any action kind, or if two strategic archetypes share any `(domain, kind)` pair (`RSK-041`).
* `resolveStaffCyclePlan(roleTopology: RoleTopology, majorPowerId: MajorPowerId, partition?: Stage2ActionPartition): PromptMemoryResult<ResolvedStaffCyclePlan>`:
  * Validates `majorPowerId` exists in `roleTopology.major_powers`, validates `staff_cycle` is non-empty with unique `stage_id`s and monotonic phases (`report <= strategic <= operational`), validates 1:1 `TheaterBranchCommander <-> TheaterBranchCommand` bijection and `0..=1` cardinality for national archetypes within `powerTopology.roles`.
  * Resolves each configured `StaffStageDef` wave to its sorted active `(roleId, archetype, commandNodeId)` seats present in `powerTopology.roles` (skipping archetypes absent under sparse `power_roles`), attaching each strategic seat's write-disjoint allowed action set. Never hard-codes stage count or stage IDs (`CINV-7`).

#### 2.3.3 Static-Prefix-First Prompt Builders, Priority-Bucketed Token Packing & Prompt Hygiene

* `buildRolePrompt(input: BuildRolePromptInput): PromptMemoryResult<AssembledPrompt>` (plus typed phase helpers `buildReportPrompt`, `buildIntelligencePrompt`, `buildCivilianLeadershipPrompt`, `buildHighCommandPrompt`, `buildOperationalPrompt`).
* **Static-Prefix-First Layout (`RSK-142`):**
  * `AssembledPrompt.staticPrefix` contains strictly (1) static role doctrine & output contract instructions for `(archetype, phase)` and (2) the deterministically canonicalized JSON Schema (sorted keys, fixed formatting) for that role's output (reflecting its write-disjoint Stage 2 partition when strategic).
  * `staticPrefix` MUST be byte-for-byte identical across turns, scenarios, theaters of the same archetype/partition, memory updates, and retries, enabling LLM KV-cache prefix hits in Cut 7.
  * `AssembledPrompt.dynamicContext` serializes strictly structured JSON data blocks in deterministic bucket order; optional `retryFeedback` (`RetryErrorFeedback`, containing strictly `FowView`/Stage-2-typed error codes and paths) is placed **strictly as the final JSON block** at the end of `dynamicContext` so retries reuse both `staticPrefix` and the turn-context prefix.
* **National Front/Theater Aggregate Summarization (`RSK-020`):**
  * National roles (`civilian_leadership`, `intelligence_office`, `high_command`) receive compact deterministic aggregates derived from `FowView` rather than raw map hex arrays:
    * Own-side `economy` (`stockpiles`, `unlocked_tech_tier`, `tech_progress_ic`, `production_queue`, `convoy_interdiction_bps`), `diplomacy` (`major_powers`, `minor_nations`, own `pending_decisions`), `weather_zones`, and per-`TheaterBranchCommand` force/frontline/supply aggregates (counts of ground units, total/average strength, frontline unit counts, Field HQ counts/positions, air wing counts, task force & port ship counts, spotted enemy entity counts near each theater, and supply-level distribution).
    * Stage 2b (`high_command`) additionally receives Stage 2a's `Stage2aDeltaSummary` (if Stage 2a ran earlier in the turn) without projecting a new `FowView`, plus capped Stage 1 `TheaterStaffReportOutput` summaries and the current turn's `IntelligenceOfficeOutput` strategic intel summary.
    * Stage 1 reports injected into Stage 2 prompts are deterministically capped per report (`maxStage1ReportBytes`) and combined (`maxStage1ReportsTotalBytes`, truncating secondary fields/lists safely on UTF-8 boundaries while preserving `theater_command_id`, `sector_status`, and `frontline_assessment` before omitting low-priority trailing detail).
* **Priority-Bucketed Token Packing (`RSK-055`):**
  * Token estimation uses an injectable `estimateTokens?: (text: string) => number`, defaulting to deterministic `Math.ceil(utf8ByteLength(text) / 4)`.
  * Fails closed (`PROMPT_BUDGET_INSUFFICIENT`) if `maxPromptTokens` cannot fit `staticPrefix` plus the mandatory Bucket 1 core header.
  * Remaining dynamic token budget is allocated strictly in descending priority bucket order, never allowing lower buckets to displace higher buckets:
    * **Bucket 1 (Mandatory Command & Directives):** Turn/power/side header, active diplomacy & pending decisions, prior-turn standing High Command directives (Stage 1), current High Command theater directive + Intelligence Office sector brief (Stage 3), Stage 2a `Stage2aDeltaSummary` (Stage 2b), and `retryFeedback` (if present — always preserved on retry!).
    * **Bucket 2 (Engaged Frontline Forces & Immediate Threats):** For theater roles (`TheaterFowSlice`), subtree ground units within `frontlineDistanceHexes` of any spotted enemy entity or with `strength_bps < 10_000` (damaged/engaged), active subtree `FieldHq`s, and spotted enemy ground units / task forces / air wings / Field HQs sorted by proximity & priority. For national roles, per-theater frontline aggregates, Stage 1 reports (sorted by `sector_status` severity then `theater_command_id` ASC), and top-priority `IntelMemoryBank.sightings`.
    * **Bucket 3 (Logistics, Economy, Air & Naval Aggregates):** Own economy/tech/production/convoy summary, weather zones, supply summaries, subtree air wings, naval task forces, docked port ships, and allied-in-AO unit summary.
    * **Bucket 4 (Rear Reserves, Analytical Memory & Recent Logs):** Non-frontline rear subtree units, secondary/older sightings, `IntelMemoryBank.analytical` / `StrategicMemoryBank` notes & history, sparse hex terrain/supply details, and recent `TurnEventLog` / `CombatReportLog` entries. When Bucket 4 (or lower items within Bucket 3/2) exceeds remaining budget, items are dropped from lowest priority upward and replaced with an explicit deterministic `{ omitted_count, truncation_reason: "max_prompt_tokens" }` summary marker.
  * `AssembledPrompt.budgetReport` reports `{ maxPromptTokens, estimatedStaticPrefixTokens, estimatedDynamicTokens, estimatedTotalTokens, bucketTokens: { bucket1, bucket2, bucket3, bucket4 }, truncatedBuckets: string[] }`, guaranteeing `estimatedTotalTokens <= maxPromptTokens`.
* **Prompt Hygiene & Cross-Faction Isolation (`CINV-2`):**
  * Validates `fowView.viewing_side === powerTopology.side_id` (and `theaterSlice.viewing_side === powerTopology.side_id`, `theaterSlice.major_power_id === majorPowerId`, `theaterSlice.theater_node_id === roleBinding.command_node_id`).
  * Recursively inspects supplied context objects and rejects (`TAINTED_GROUND_TRUTH_FIELD`) if forbidden keys (`action_seq`, `fired_one_shot_events`, `decision_flags`) are present anywhere on input views.
  * Rejects (`CROSS_FACTION_ISOLATION_VIOLATION`) any memory bank, Stage 1 report, standing directive, intel brief, `TurnEventLog`, `CombatReportLog`, `Stage2aDeltaSummary`, or `RetryErrorFeedback` whose `side_id` or `major_power_id` conflicts with the target power/side.

#### 2.3.4 Stage 1–3 Parsing, Stage 2 Translation & Pre-Move Stage 3 Subtree Validation

* `parseTheaterStaffReport(rawJson: string, expectedScope: TheaterRoleScope, config?: ReportLimitsConfig): PromptMemoryResult<TheaterStaffReportOutput>`: Parses JSON, validates against `TheaterStaffReportOutput` schema, verifies exact scope match (`side_id`, `major_power_id`, `theater_command_id`, `role_id`, `turn`), and enforces `maxStage1ReportBytes`.
* `parseIntelligenceOfficeOutput(rawJson: string, expectedScope: NationalRoleScope): PromptMemoryResult<IntelligenceOfficeOutput>`: Parses JSON, explicitly rejects any `strategic_actions` / `actions` / `turn_actions` keys with `INTELLIGENCE_ACTION_FORBIDDEN`, validates against `IntelligenceOfficeOutput` schema, and verifies exact scope match (`RSK-013`).
* `parseAndTranslateStage2Output(rawJson: string, expectedScope: StrategicRoleScope, partition?: Stage2ActionPartition): PromptMemoryResult<TranslatedStage2Output>`:
  * Rejects `intelligence_office` with `INTELLIGENCE_ACTION_FORBIDDEN` and `theater_branch_commander` with `DISALLOWED_ACTION_FOR_ROLE`.
  * Parses JSON, validates against the role's schema, verifies exact scope match, validates every `TurnAction` against both the canonical `TurnAction.schema.json` and the role's write-disjoint partition (`DISALLOWED_ACTION_FOR_ROLE` on any out-of-partition or tactical action), and returns typed `{ actions: readonly TurnAction[], summary, standingDirectives?, strategicNotes }` (`RSK-012`).
* `parseAndValidateTheaterOperationalOutput(rawJson: string, context: Stage3ValidationContext): PromptMemoryResult<TheaterOperationalOutput>`:
  * Parses JSON, validates against `TheaterOperationalOutput` schema (including embedded canonical `OperationalPlan`, `AirDirectivePlan`, and `NavalMissionPlan` schemas), verifies exact header scope (`side_id`, `major_power_id`, `theater_command_id`, `role_id`, `turn`) and `RoleTopology` 1:1 `TheaterBranchCommander <-> theater_command_id` bijection.
  * Computes the cycle-guarded owned subtree (`{ theater_command_id } ∪ active FieldHQs whose parent chain terminates at theater_command_id under major_power_id`) from `FowView` or `TheaterFowSlice` (rejecting corrupted cycles fail-closed).
  * Validates every `OperationalPlan` (`objectives.length <= 128`, `waypoints` `1..=64`, `assigned_units <= 256`, `notes <= 2_048` UTF-8 bytes, every `assigned_units` entry owned by a power-controlled nation and attached to the subtree and non-embarked, every `RelocateFieldHq` targeting an in-subtree `FieldHq`), `AirDirectivePlan` (`directives.length <= 128`, `notes <= 2_048`, every `air_wing_id` owned and in subtree), and `NavalMissionPlan` (`missions.length <= 128`, `notes <= 2_048`, `AssembleFleet` `ship_ids` `1..=128` owned and in subtree, every `task_force_id` and embark/disembark `unit_id` owned and in subtree). Fails closed with `SUBTREE_OWNERSHIP_VIOLATION` and structured `FowView`-only error details identifying every offending objective path (`RSK-013`).

#### 2.3.5 Dual-Layer Memory Updates, Composite-Priority Eviction, Fallback Synthesis & Envelope Codec

* `createEmptyIntelMemoryBank(sideId, majorPowerId, turn)` / `createEmptyStrategicMemoryBank(sideId, majorPowerId, turn)`: Construct valid zero-entry banks scoped to `(sideId, majorPowerId)`.
* `syncIntelSightingsFromFowView(bank: IntelMemoryBank, fowView: FowView, config?: MemoryCompactionConfig): PromptMemoryResult<IntelMemoryBank>`:
  * Enforces `bank.side_id === fowView.viewing_side` and `bank.major_power_id` belongs to `fowView.viewing_side` (`CROSS_FACTION_ISOLATION_VIOLATION` otherwise).
  * Extracts all currently spotted enemy entities from `fowView` (`spotted_ground_units`, `spotted_task_forces`, `spotted_air_wings`, `spotted_port_ships`, `spotted_field_hqs`), upserts them into `sightings` (preserving `first_seen_turn`, advancing `last_seen_turn = fowView.turn`, updating observed hex/strength/entrenchment/ship_count), prunes entries with `fowView.turn - last_seen_turn > maxSightingStalenessTurns`, and leaves `bank.analytical` completely unchanged.
  * Computes each sighting's deterministic integer `priority_score` (`RSK-055`):
    * `tierWeight`: `task_force` = `500`, `field_hq` = `450`, `ground_unit` = `400 + Math.floor(strength_bps / 100)`, `air_wing` = `350 + Math.floor(strength_bps / 200)`, `port_ship` = `250 + Math.floor(hp_bps / 200)`.
    * `proximityWeight`: let `nearestFriendlyHexDist` be the minimum `odd-q` hex distance from `last_seen_hex` to any friendly land unit, Field HQ, task force, air wing, or friendly-owned hex in `fowView` (clamped at `20` when none exist); `proximityWeight = (20 - Math.min(20, nearestFriendlyHexDist)) * 20`.
    * `stalenessPenalty`: `Math.max(0, fowView.turn - last_seen_turn) * 35`.
    * `priority_score = Math.max(0, tierWeight + proximityWeight - stalenessPenalty)`.
  * Sorts deterministically by `(priority_score DESC, last_seen_turn DESC, entity_kind ASC, entity_id ASC)`, trims to `maxSightingEntries`, and compacts the full bank to `maxIntelBankBytes`.
* `applyIntelligenceAnalyticalUpdate(bank: IntelMemoryBank, output: IntelligenceOfficeOutput, config?: MemoryCompactionConfig): PromptMemoryResult<IntelMemoryBank>`:
  * Validates exact `(side_id, major_power_id)` match; updates **strictly** `bank.analytical` (never touching `bank.sightings`!), truncates per-entry strings safely on UTF-8 code-point boundaries to `maxEntryTextBytes`, caps each analytical array to `maxAnalyticalEntries` (retaining highest-importance/newest entries deterministically), and enforces `maxIntelBankBytes` (evicting lowest-priority analytical entries first, then lowest-priority sightings only if still above `maxIntelBankBytes`).
* `applyStrategicMemoryUpdate(bank: StrategicMemoryBank, update: StrategicMemoryUpdateInput, config?: MemoryCompactionConfig): PromptMemoryResult<StrategicMemoryBank>`:
  * Validates exact `(side_id, major_power_id)` match; archives any replaced `active_standing_directives` into `directive_history` (capped at `maxDirectiveHistoryEntries`), appends normalized `strategic_notes` (deduplicated/truncated safely to `maxEntryTextBytes`, capped at `maxStrategicEntries` sorted by `(priority DESC, turn_recorded DESC, id ASC)`), and enforces `maxStrategicBankBytes` (preserving `active_standing_directives` ahead of older `directive_history` and lower-priority notes).
* `synthesizeFallbackStandingDirectives(strategicBank: StrategicMemoryBank, fowView: FowView, roleTopology: RoleTopology, majorPowerId: MajorPowerId, fallbackReason: string): PromptMemoryResult<StandingDirectivesSnapshot>`:
  * Validates scope and produces a deterministic `StandingDirectivesSnapshot` for `fowView.turn`: if `strategicBank.active_standing_directives` already exists, carries forward its `national_intent` and theater directives (pruned to active `TheaterBranchCommand`s in `roleTopology`, with any newly added theater assigned a default `defensive` hold directive) tagged `source: "carried_forward"`; if none exists (e.g., Turn 1 fallback), synthesizes deterministic `defensive` hold directives for every active `TheaterBranchCommand` tagged `source: "fallback_synthesized"` (`CINV-7`).
* `computeSha256Hex(utf8Text: string): string`: Pure-TypeScript, zero-dependency, synchronous FIPS 180-4 SHA-256 over `TextEncoder.encode(utf8Text)` returning an unprefixed lowercase 64-char hex digest.
* `sealMemoryEnvelope(bank: IntelMemoryBank | StrategicMemoryBank, turnUpdated: number, config?: MemoryCompactionConfig): PromptMemoryResult<MemoryEnvelope>`:
  * Runs deterministic compaction, serializes canonical UTF-8 JSON (`payload_utf8`), verifies `utf8ByteLength(payload_utf8) <= Math.min(maxBankBytes, MAX_MEMORY_PAYLOAD_BYTES)`, computes `payload_digest = computeSha256Hex(payload_utf8)`, and returns a schema-valid `MemoryEnvelope` with `memory_schema_version: "1.0"`.
* `unsealMemoryEnvelope<K extends MemoryBankKind>(envelope: unknown, expectedScope: MemoryEnvelopeScope<K>): PromptMemoryResult<K extends "intel" ? IntelMemoryBank : StrategicMemoryBank>`:
  * Verifies strictly in order **before** parsing `payload_utf8`: (1) `MemoryEnvelope` schema validity (no unknown fields), (2) `memory_schema_version === "1.0"`, (3) `side_id`, `major_power_id`, and `bank_kind` match `expectedScope`, (4) `utf8ByteLength(payload_utf8) <= MAX_MEMORY_PAYLOAD_BYTES`, (5) `computeSha256Hex(payload_utf8) === envelope.payload_digest` (`RSK-049`), and only then (6) parses and schema-validates the inner bank payload and confirms inner `(side_id, major_power_id, bank_kind)` match the outer envelope.

### 2.4 System Invariants

| ID | Core Link | Normative Invariant |
| :--- | :--- | :--- |
| **INV-1** | `CINV-2` | **Fog-of-War & Cross-Faction Isolation:** Zero unspotted enemy ground truth, zero `WorldState::action_seq` / `fired_one_shot_events` / `decision_flags` fields, zero hidden opponent stockpiles/plans, and zero opposing-faction free text may enter any assembled prompt, retry diff, or faction-scoped memory bank; any cross-side or tainted input fails closed with `CROSS_FACTION_ISOLATION_VIOLATION` or `TAINTED_GROUND_TRUTH_FIELD`. |
| **INV-2** | `CINV-4` | **Fail-Closed Schema, Intelligence Read-Only & Write-Disjoint Stage 2 Partitioning:** All Stage 1–3 LLM outputs fail closed against strict `additionalProperties: false` Draft 2020-12 schemas; `intelligence_office` emits zero `TurnAction`s (`INTELLIGENCE_ACTION_FORBIDDEN`); Stage 2 strategic roles emit strictly pairwise write-disjoint subsets of the 14 legal Stage 2 `TurnAction` kinds (zero tactical moves/attacks/naval-air actions). |
| **INV-3** | `CINV-4` | **Pre-Move Stage 3 Subtree Ownership:** Every `OperationalPlan`, `AirDirectivePlan`, and `NavalMissionPlan` inside `TheaterOperationalOutput` is validated against `RoleTopology` bijection, cycle-guarded `FowView`/`TheaterFowSlice` command subtrees, and `MAX_PLAN_*` bounds before returning `ok: true`, rejecting foreign, missing, non-`FieldHq`, or out-of-subtree targets with `SUBTREE_OWNERSHIP_VIOLATION`. |
| **INV-4** | `CINV-7` | **Immutable Sightings Ledger & Separable Analytical Layer:** `applyIntelligenceAnalyticalUpdate` never modifies `IntelMemoryBank.sightings`; `syncIntelSightingsFromFowView` never modifies `IntelMemoryBank.analytical` and enforces deterministic composite-priority eviction `(priority_score DESC, last_seen_turn DESC, entity_kind ASC, entity_id ASC)`. |
| **INV-5** | `CINV-7` | **Deterministic Memory Compaction & Raw-Byte `MemoryEnvelope` Parity:** Both memory banks strictly satisfy entry-count, per-entry UTF-8 byte (code-point safe), and per-bank UTF-8 byte bounds across arbitrary multi-turn updates; `sealMemoryEnvelope` / `unsealMemoryEnvelope` enforce exact `memory_schema_version === "1.0"`, `MAX_MEMORY_PAYLOAD_BYTES`, and raw-byte SHA-256 verification before JSON parsing, matching `sim_core::MemoryEnvelope` digests identically. |
| **INV-6** | `CINV-7` | **Configurable Staff-Cycle, Priority-Bucketed Budgets & Static-Prefix-First Layout:** Prompt builders support arbitrary phase-monotonic `RoleTopology.staff_cycle` topologies, guarantee `estimatedTotalTokens <= maxPromptTokens` without truncating Bucket 1–2 directives or engaged frontline units/threats behind Bucket 4 rear reserves, inject standing directives (including `FallbackPolicy` synthesized/carried-forward directives) and Intel sector briefs accurately, and emit byte-identical `staticPrefix` across turns and retries for KV-cache reuse. |
| **INV-7** | Scope | **Browser-Safe Zero-`node:*` & Upstream Immutability:** `packages/agent-prompts-and-memory` production code contains zero `node:*` imports, zero `eval`/`new Function`, zero network/filesystem calls, and zero modifications to upstream Rust crates or `packages/protocol-types/generated/**`. |

### 2.5 External Versions & Dependencies

| Dependency / Runtime | Pinned Version | Role | Source / Workspace Anchor |
| :--- | :--- | :--- | :--- |
| Node.js | `22 LTS` (verified on `v24.13.1` host; ES2022/NodeNext ESM compatible) | Offline test runner (`node --test`) and Node ESM target | `docs/openspec/architecture_brief.md` §3 |
| `pnpm` | `12.25.1` | Workspace package manager | Root `package.json` (`packageManager`) |
| `typescript` | `6.0.3` | Strict ESM compilation and declaration generation | Root `package.json` (`devDependencies`) |
| `@open-hex/protocol-types` | `workspace:*` (`PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a`) | Canonical generated JSON Schemas and TS DTOs | `packages/protocol-types/package.json` |

*(No external HTTP APIs, cloud services, or third-party runtime npm packages are used in Cut 6; zero `UNVERIFIED_LIVE_ASSUMPTION` tags apply.)*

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
| `node:crypto` / async WebCrypto for `MemoryEnvelope` SHA-256 | Deferred / Avoided | `node:crypto` breaks browser zero-`node:*` isolation and WebCrypto `crypto.subtle` is async and unavailable in non-secure contexts; a synchronous pure-TS FIPS 180-4 SHA-256 helper works identically in browsers and Node 22 LTS with zero dependencies. |
| Bundled BPE tokenizer (`tiktoken` WASM) | Deferred / Pluggable override | Deterministic `Math.ceil(utf8Bytes / 4)` with an optional `estimateTokens` callback keeps Cut 6 zero-dependency and provider-agnostic while allowing Cut 7 or model-specific callers to supply exact tokenizers later. |
| Automatic sparse-role Stage 2 action absorption | Deferred / Strict default | Keeping default Stage 2 partitioning strictly archetype-bound prevents accidental cross-role leakage on sparse fixtures while custom `Stage2ActionPartition` overrides remain available for custom topologies. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `packages/agent-prompts-and-memory/package.json` | linter |
| [ ] | `packages/agent-prompts-and-memory/tsconfig.json` | linter |
| [ ] | Schema Registry & Pure-TS Draft 2020-12 Validator (`@open-hex/agent-prompts-and-memory`) | unit, linter |
| [ ] | Staff-Cycle Resolver & Write-Disjoint Stage 2 Action Partitioner | unit, linter |
| [ ] | Static-Prefix-First Role Prompt Builders & Priority-Bucketed Token Packer | unit, linter |
| [ ] | Stage 1–3 Output Parsers, Stage 2 Translator & Pre-Move Stage 3 Subtree Validator | unit, linter |
| [ ] | Dual-Layer `IntelMemoryBank`, `StrategicMemoryBank`, Fallback Standing-Order Synthesizer & `MemoryEnvelope` SHA-256 Codec | unit, linter |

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
| **INV-7** | `linter` | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **TypeScript Build & Workspace Wiring:**
   * `pnpm --filter @open-hex/protocol-types build`
   * `pnpm --filter @open-hex/agent-prompts-and-memory build` (`tsc -p tsconfig.json` with `strict: true`, `verbatimModuleSyntax: true`, `isolatedModules: true`, `module: "NodeNext"`)
   * `pnpm -r build`
2. **Offline Unit & Integration Tests (`node --test` with `CI=true`):**
   * `pnpm --filter @open-hex/agent-prompts-and-memory test` — covers:
     * Draft 2020-12 schema registry & validator against all canonical `@open-hex/protocol-types` schemas and Cut 6 role output wrapper schemas (strict `additionalProperties: false`, `oneOf`, integer bounds, pattern checks, `$ref` resolution, zero `eval`/`new Function`).
     * Configurable `RoleTopology.staff_cycle` resolution (default 3-stage Stage 1 -> Stage 2a -> Stage 2b -> Stage 3, custom wave counts, sparse `power_roles`, monotonic/duplicate/bijection error rejections) and pairwise write-disjoint Stage 2 action partitioning (`CivilianLeadership` 8 kinds, `HighCommand` 6 kinds, custom valid/invalid overrides, `IntelligenceOffice` zero-action enforcement).
     * Static-prefix-first KV-cache invariance (`staticPrefix` byte-identical across turns, theaters, memory updates, and retries; `retryFeedback` strictly appended at tail of `dynamicContext`), national front/theater aggregate summarization, Stage 1 report byte capping, and priority-bucketed `max_prompt_tokens` packing on dense theaters proving Bucket 1 standing directives and Bucket 2 engaged frontline units/threats are never displaced by Bucket 4 rear reserves.
     * `CINV-2` canary/taint isolation tests placing sentinel strings in opposing-faction reports/directives/memories and forbidden keys (`action_seq`, `fired_one_shot_events`, `decision_flags`) in views, asserting fail-closed rejection and zero sentinel leakage in every assembled prompt and retry feedback block.
     * Stage 1–3 output parsing, Stage 2 `TurnAction` translation (accepting valid in-partition actions, rejecting cross-partition actions, tactical Stage 3 actions, and Intelligence Office actions), and Stage 3 pre-move `TheaterPlanBundle` subtree validation (foreign owner, out-of-subtree, non-`FieldHq`, cycle-guarded parent walk, `MAX_PLAN_*` caps, embarked unit exclusion).
     * Dual-layer `IntelMemoryBank` & `StrategicMemoryBank` multi-turn compaction (100+ turn soak asserting deterministic entry-count, UTF-8 code-point-safe per-entry byte caps, and per-bank byte ceilings), immutable code-tracked sightings vs. separable analytical update/rollback, composite-priority sighting eviction (`tierWeight` + `proximityWeight` - `stalenessPenalty` + deterministic tie-break), `FallbackPolicy` standing-order synthesis/carry-forward, and `MemoryEnvelope` exact `memory_schema_version === "1.0"` + raw-byte SHA-256 verification before JSON parsing (including NIST SHA-256 test vectors and exact byte-for-byte digest parity with `sim_core::MemoryEnvelope`).
3. **Static Hygiene & Upstream Immutability Checks:**
   * Static zero-`node:*` / zero-`eval` / zero-`new Function` / zero-`fetch` scan across `packages/agent-prompts-and-memory/src/**` and `dist/**`.
   * `cargo run -p xtask -- check` confirming zero drift or mutations in `crates/*` and `packages/protocol-types/generated/**`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
