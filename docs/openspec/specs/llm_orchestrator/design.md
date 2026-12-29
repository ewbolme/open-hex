---
sdd_cut_archetype: module
sdd_spec_id: SPEC-llm_orchestrator
sdd_level: COMPONENT
sdd_implements: llm_orchestrator
sdd_impl_status: NOT_STARTED
---

# `llm_orchestrator` Technical Design Specification

## 1. Overview, Problem Statement & Measurable Goals

### 1.1 Overview

`packages/llm-orchestrator` (`@open-hex/llm-orchestrator`) delivers Open-Hex's runtime multi-agent LLM staff-cycle coordinator, provider-agnostic HTTP transport, local `127.0.0.1` launcher and same-origin HTTP proxy, Cuts 1–7 native `open-hex-stdio-host` `EngineTransport`, optional Cut 14 `wasm_bridge` full-game runtime adapter, atomic Node filesystem `StorageAdapter`, and interactive/headless CLI (`open-hex-cli`). It splits cleanly into a **zero-`node:*` browser-safe coordinator entrypoint** (`@open-hex/llm-orchestrator`, imported directly by Cut 16 `web_client`) and a **Node-only runtime subpath** (`@open-hex/llm-orchestrator/node` plus `open-hex-cli`). Together with Cuts 1–6, `llm_orchestrator` completes the **first playable end-to-end land-only vertical slice** over `GroundSliceEngine` and `open-hex-stdio-host`.

### 1.2 Problem Statement

Cuts 1–6 provide deterministic Rust simulation, Fog-of-War projection, `GroundSliceEngine`, `open-hex-stdio-host`, generated protocol DTOs (`@open-hex/protocol-types`), and pure offline prompt/schema/parser/memory functions (`@open-hex/agent-prompts-and-memory`), but Open-Hex still lacks:
1. A runtime coordinator driving configurable staff cycles (`Stage 1 -> Stage 2a -> Stage 2b -> Stage 3`) with forward-only Stage 2 `Stage2ValidationView` commits, pre-move Stage 3 structural validation, barriered canonical Stage 3 execution, separated transport vs. `FowView`-only semantic retries, automatic `FallbackPolicy` recovery, and unconditional code-tracked sightings updates.
2. A shared secret-scrubbing `https://`/loopback HTTP transport and a browser-safe local `127.0.0.1` launcher/proxy serving `web_client/dist`, `.wasm`, packed or on-the-fly `.openhex` scenario archives, and same-origin proxied LLM requests without CORS, `file://`, or credential leakage.
3. A Node `EngineTransport` driving `open-hex-stdio-host` (and later optional `@open-hex/wasm-bridge` with `WebAssembly.RuntimeError` recovery), atomic Node FS persistence, correlation telemetry, and a playable CLI (`open-hex-cli`) supporting headless runs, player-visible state inspection, step-by-step action execution, deterministic action-only replay verification, and local serving.

### 1.3 Measurable Goals

| Goal ID | Measurable Target |
| :--- | :--- |
| **G-1** | Deliver `@open-hex/llm-orchestrator` with split browser (`dist/browser/index.js`, zero `node:*`, zero third-party runtime dependencies) and Node (`dist/node/index.js`) entrypoints, optional `@open-hex/wasm-bridge` `peerDependencies` metadata, exact `config_version: "1.0"` validation, and `PROTOCOL_ABI_VERSION` enforcement. |
| **G-2** | Deliver the browser-safe `StaffCycleCoordinator` executing configurable phase-monotonic `RoleTopology.staff_cycle` plans with forward-only Stage 2 commits, `Stage2aDeltaSummary` handoff, pre-move Stage 3 validation, barriered canonical Stage 3 `TacticalExecutor` dispatch, separated transport vs. `FowView`-only semantic retries, outage short-circuiting, automatic `FallbackPolicy` recovery, and unconditional sightings sync. |
| **G-3** | Deliver the shared secret-scrubbing LLM HTTP transport (`openai`, `openai_compatible`, `anthropic`, `gemini`, and offline `mock` adapters) enforcing `https://` on non-loopback hosts, `redirect: "manual"`, loopback-only HTTP, automatic loopback `concurrency = 1` + model-tiering disablement, per-role `maxOutputTokens`, shared `AbortSignal` cancellation, and dynamic + literal credential scrubbing. |
| **G-4** | Deliver the Node-only `127.0.0.1` launcher and same-origin HTTP proxy enforcing deterministic default port binding with fail-fast `EADDRINUSE`, strict `Host`/`Origin`/`Sec-Fetch-Site` checks, canonical `realpath` static containment, `Content-Type: application/wasm`, unified `.openhex` serving (including on-the-fly in-memory zip packing for `--scenario-dir`), client-abort propagation, timeout alignment, and payload byte caps. |
| **G-5** | Deliver the Node `StdioEngineTransport` (driving `open-hex-stdio-host` with binary discovery, timeouts, framing caps, crash reporting, and orphan cleanup), optional `WasmEngineTransport` wrapper (with `WebAssembly.RuntimeError` checkpoint re-instantiation), and atomic Node FS `StorageAdapter`. |
| **G-6** | Deliver `open-hex-cli` (`run`, `inspect`, `step`, `replay`, `serve`) with deterministic exit codes, structured correlation-ID telemetry + `.jsonl` sidecar logging, benchmark fallback-rate threshold checks, and verified end-to-end offline playable turn + action-only replay consistency against `open-hex-stdio-host`. |

---

## 2. Architecture, Interface Schemas & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TD
    subgraph BrowserSafe["@open-hex/llm-orchestrator (Zero node:*)"]
        Config["RuntimeConfigValidator (config_version = 1.0)"]
        Coord["StaffCycleCoordinator (Stages 1 -> 2a -> 2b -> 3)"]
        Retry["Retry & Budget Controller (Transport vs. FowView Semantic)"]
        Providers["Provider Adapters (openai / openai_compatible / anthropic / gemini / mock)"]
        Scrub["Shared Transport & Secret Scrubber (https, redirect:manual)"]
        Telem["Correlation Telemetry & Fallback Accounting"]
        Config --> Coord
        Coord --> Retry
        Retry --> Providers
        Providers --> Scrub
        Coord --> Telem
    end

    subgraph NodeOnly["@open-hex/llm-orchestrator/node (Node >=22 LTS)"]
        Stdio["StdioEngineTransport (open-hex-stdio-host)"]
        WasmAd["WasmEngineTransport (optional peer @open-hex/wasm-bridge)"]
        Storage["NodeFsStorageAdapter (atomic temp+fsync+rename)"]
        ZipPack["InMemoryOpenHexPacker (--scenario-dir -> .openhex)"]
        Proxy["LocalLauncherServer (127.0.0.1 static + same-origin proxy)"]
        Cli["open-hex-cli (run / inspect / step / replay / serve)"]
        Cli --> Coord
        Cli --> Stdio
        Cli --> WasmAd
        Cli --> Storage
        Cli --> Proxy
        Proxy --> ZipPack
        Proxy --> Scrub
    end

    Cut6["@open-hex/agent-prompts-and-memory (Cut 6)"] --> Coord
    Cut5["@open-hex/protocol-types (Cut 5 ABI)"] --> Coord
    Stdio --> HostBin["open-hex-stdio-host (Cut 5 Rust Binary)"]
```

### 2.2 Package Exports, Runtime Constants & Interface Schemas

#### 2.2.1 Package Manifest & Split Compilation Contract

`packages/llm-orchestrator` (`@open-hex/llm-orchestrator`) exports strictly two library entrypoints and one CLI binary (`RSK-038`, `RSK-090`):
* `"."` -> `{ "types": "./dist/browser/index.d.ts", "import": "./dist/browser/index.js" }` (compiled with `tsconfig.browser.json`: `"target": "ES2024"`, `"lib": ["ES2024", "DOM"]`, `"types": []`, `"module": "NodeNext"`, `"moduleResolution": "NodeNext"`, `"strict": true`, `"verbatimModuleSyntax": true`, `"isolatedModules": true`). Contains zero `node:*` imports, zero `eval`/`new Function`, and zero filesystem/process calls.
* `"./node"` -> `{ "types": "./dist/node/index.d.ts", "import": "./dist/node/index.js" }` (compiled with `tsconfig.node.json` targeting Node >=22 LTS).
* `"bin": { "open-hex-cli": "./dist/node/cli.js" }`.
* `"dependencies"`: strictly `"@open-hex/protocol-types": "workspace:*"` and `"@open-hex/agent-prompts-and-memory": "workspace:*"` (zero third-party runtime npm packages).
* `"peerDependencies"`: `{ "@open-hex/wasm-bridge": "workspace:*" }` with `"peerDependenciesMeta": { "@open-hex/wasm-bridge": { "optional": true } }` (`RSK-090`).

#### 2.2.2 Normative Constants & Default Guardrails

| Constant | Default Value | Purpose |
| :--- | :--- | :--- |
| `CONFIG_VERSION` | `"1.0"` | Exact runtime config schema version (`RSK-077`, `RSK-106`) |
| `PROTOCOL_ABI_VERSION` | Re-exported from `@open-hex/protocol-types` | Exact 64-char hex engine wire ABI fingerprint (`RSK-126`) |
| `DEFAULT_LAUNCHER_HOST` | `"127.0.0.1"` | Mandatory loopback bind host for local launcher/proxy |
| `DEFAULT_LAUNCHER_PORT` | `41731` | Deterministic default launcher port preventing silent `IndexedDB` origin drift (`RSK-140`) |
| `DEFAULT_MAX_LLM_MAJOR_POWERS` | `8` | Runtime sanity ceiling on LLM-controlled major powers (`RSK-041`) |
| `DEFAULT_MAX_THEATERS_PER_POWER` | `32` | Runtime ceiling on theaters per major power (bounded by Cut 6 `MAX_THEATERS_PER_POWER`) |
| `DEFAULT_MAX_STAFF_STAGES` | `16` | Runtime ceiling `D_max` on sequential waves in `staff_cycle` |
| `DEFAULT_CALL_TIMEOUT_MS` | `60_000` | Default per-LLM-call timeout (`RSK-009`) |
| `DEFAULT_POWER_TURN_TIMEOUT_MS` | `300_000` | Default wall-clock ceiling per `MajorPower` turn (`RSK-089`) |
| `DEFAULT_ROUND_TIMEOUT_MS` | `900_000` | Default outer wall-clock ceiling across a full round (`RSK-089`) |
| `DEFAULT_POWER_TOKEN_BUDGET` | `120_000` | Default combined input+output token ceiling per `MajorPower` turn |
| `DEFAULT_ROUND_TOKEN_BUDGET` | `480_000` | Default outer combined token ceiling per round |
| `DEFAULT_MAX_OUTPUT_TOKENS` | `4_096` | Default per-role `maxOutputTokens` ceiling sent on outbound LLM requests (`RSK-141`) |
| `DEFAULT_MAX_SEMANTIC_RETRIES` | `2` | Default `N_max` `FowView`-only semantic retries per role seat |
| `DEFAULT_MAX_TRANSPORT_RETRIES` | `3` | Default bounded jittered exponential-backoff transport retries on `429`/`5xx`/network errors (`RSK-139`) |
| `DEFAULT_RETRY_AFTER_CAP_MS` | `15_000` | Maximum honored `Retry-After` delay before clamping |
| `DEFAULT_OUTAGE_CONSECUTIVE_FAILURES` | `3` | Consecutive transport failures tripping the per-provider outage short-circuit |
| `DEFAULT_CLOUD_CONCURRENCY` | `4` | Default per-provider concurrency semaphore for non-loopback endpoints |
| `LOOPBACK_CONCURRENCY` | `1` | Mandatory concurrency ceiling on canonical loopback GPU endpoints (with tiering disabled) |
| `DEFAULT_PROXY_MAX_REQUEST_BYTES` | `2_097_152` (2 MiB) | Maximum proxy request body size (`RSK-138`) |
| `DEFAULT_PROXY_MAX_RESPONSE_BYTES` | `2_097_152` (2 MiB) | Maximum proxy/upstream response body size |
| `DEFAULT_STDIO_STARTUP_TIMEOUT_MS` | `10_000` | Startup handshake (`abi_version`) timeout for `open-hex-stdio-host` (`RSK-131`) |
| `DEFAULT_STDIO_REQUEST_TIMEOUT_MS` | `30_000` | Per-request timeout for `open-hex-stdio-host` |
| `MAX_STDIO_LINE_BYTES` | `33_554_432` (32 MiB) | Maximum JSON-line frame length matching Cut 5 `tactical_executor` |
| `DEFAULT_BENCHMARK_MAX_FALLBACK_RATE` | `0.25` | Default fallback-rate threshold invalidating a benchmark run (`RSK-035`) |

#### 2.2.3 Error Codes, Correlation IDs & Runtime Configuration Schema

```ts
export type OrchestratorErrorCode =
  | "INCOMPATIBLE_CONFIG_VERSION"
  | "INVALID_CONFIGURATION"
  | "ABI_VERSION_MISMATCH"
  | "TRANSPORT_SECURITY_VIOLATION"
  | "PROXY_ORIGIN_FORBIDDEN"
  | "PROXY_PAYLOAD_TOO_LARGE"
  | "ENGINE_TRANSPORT_ERROR"
  | "ENGINE_TIMEOUT"
  | "ENGINE_PROCESS_CRASHED"
  | "WASM_RUNTIME_RECOVERY_FAILED"
  | "STORAGE_IO_ERROR"
  | "PROVIDER_TERMINAL_ERROR"
  | "PROVIDER_TRANSIENT_ERROR"
  | "PROVIDER_REFUSAL"
  | "OUTAGE_SHORT_CIRCUIT"
  | "BUDGET_EXCEEDED"
  | "ABORTED"
  | "CINV2_ISOLATION_VIOLATION"
  | "SCENARIO_ARCHIVE_ERROR"
  | "LAUNCHER_BIND_FAILED"
  | "BENCHMARK_FALLBACK_THRESHOLD_EXCEEDED";

export interface OrchestratorError {
  readonly code: OrchestratorErrorCode;
  readonly message: string; // strictly non-secret, redacted via scrubSecrets()
  readonly retryable: boolean;
  readonly causeCode?: string;
}

export type OrchestratorResult<Value> =
  | { readonly ok: true; readonly value: Value }
  | { readonly ok: false; readonly error: OrchestratorError };

/** Non-secret correlation tuple attached to telemetry, proxy diagnostics, and .jsonl logs (RSK-143). */
export interface CorrelationContext {
  readonly match_id: string;
  readonly turn_seq: number;
  readonly major_power_id: MajorPowerId;
  readonly stage_id: StageId;
  readonly role_id: RoleId;
  readonly attempt: number;
}

export type ProviderKind = "openai" | "openai_compatible" | "anthropic" | "gemini" | "mock";

/** Strictly runtime-only provider endpoint config (CINV-3; never persisted to saves/replays/scenarios). */
export interface ProviderProfileConfig {
  readonly providerId: string;
  readonly kind: ProviderKind;
  readonly baseUrl: string;
  readonly defaultModel: string;
  readonly roleModels?: Readonly<Partial<Record<RoleArchetype, string>>>;
  readonly apiKey?: string; // ephemeral memory or env only; never serialized
  readonly extraHeaders?: Readonly<Record<string, string>>; // redacted if auth-bearing
  readonly maxConcurrency?: number;
  readonly callTimeoutMs?: number;
  readonly maxOutputTokensByRole?: Readonly<Partial<Record<RoleArchetype, number>>>;
}

export interface OrchestratorLimitsConfig {
  readonly maxLlmMajorPowers?: number;
  readonly maxTheatersPerPower?: number;
  readonly maxStaffStages?: number;
  readonly powerTurnTimeoutMs?: number;
  readonly roundTimeoutMs?: number;
  readonly powerTokenBudget?: number;
  readonly roundTokenBudget?: number;
  readonly maxSemanticRetries?: number;
  readonly maxTransportRetries?: number;
  readonly retryAfterCapMs?: number;
  readonly outageConsecutiveFailures?: number;
  readonly benchmarkMaxFallbackRate?: number;
}

export interface RuntimeOrchestratorConfig {
  readonly config_version: "1.0";
  readonly providers: Readonly<Record<string, ProviderProfileConfig>>;
  readonly powerProviderMap: Readonly<Record<MajorPowerId, string>>;
  readonly fallbackMode?: FallbackPolicyMode; // default "hold"
  readonly stage2ActionPartition?: Stage2ActionPartition;
  readonly promptBudget?: PromptBudgetConfig;
  readonly memoryCompaction?: MemoryCompactionConfig;
  readonly limits?: OrchestratorLimitsConfig;
  readonly proxyUrl?: string; // browser mode only: canonical "http://127.0.0.1:<port>/api/llm/proxy"
}
```

Strict configuration validation rules (fail closed with `INCOMPATIBLE_CONFIG_VERSION` or `INVALID_CONFIGURATION`):
* Unknown keys at top-level or nested config objects fail closed (equivalent to strict allowlist validation).
* `config_version !== "1.0"` fails immediately with `INCOMPATIBLE_CONFIG_VERSION` (zero migration fallback).
* Every `ProviderProfileConfig.baseUrl` is validated by the shared URL policy before any call: non-loopback endpoints MUST use `https:`; `http:` is permitted ONLY when `URL.hostname` is strictly `"127.0.0.1"`, `"[::1]"`, or `"localhost"` (`RSK-054`); embedded URL `userinfo` (`username`/`password`) is rejected/stripped (`RSK-093`).
* Every `powerProviderMap` entry must reference a declared provider; `Object.keys(powerProviderMap).length` must not exceed `maxLlmMajorPowers`.

#### 2.2.4 Isomorphic Core Interfaces (`EngineTransport`, `FallbackPolicy`, `StorageAdapter`, `LlmProviderAdapter`, `StaffCycleCoordinator`)

```ts
/** Isomorphic async transport matching Cut 5 EngineTransportRequest / EngineTransportResponse (RSK-037). */
export interface EngineTransport {
  readonly runtimeKind: "stdio" | "wasm" | "custom";
  abiVersion(): Promise<OrchestratorResult<string>>;
  initMatch(source: ScenarioLoadSource, matchSeed: MatchSeedHex): Promise<OrchestratorResult<EngineStateSummary>>;
  getStateSummary(): Promise<OrchestratorResult<EngineStateSummary>>;
  getFowView(sideId?: SideId | null): Promise<OrchestratorResult<FowView>>;
  getTheaterFowSlice(
    majorPowerId: MajorPowerId,
    theaterCommandId: CommandNodeId,
    sideId?: SideId | null,
    aoMarginHexes?: number | null
  ): Promise<OrchestratorResult<TheaterFowSlice>>;
  getTurnLogs(sideId?: SideId | null): Promise<OrchestratorResult<{
    readonly turn_event_log: TurnEventLog;
    readonly combat_reports: CombatReportLog;
  }>>;
  beginStage2(): Promise<OrchestratorResult<EngineStateSummary>>;
  getStage2DeltaSummary(): Promise<OrchestratorResult<Stage2aDeltaSummary>>;
  finishStage2(): Promise<OrchestratorResult<{ readonly view: FowView; readonly delta: Stage2aDeltaSummary }>>;
  validateAction(action: TurnAction): Promise<OrchestratorResult<void>>;
  applyAction(action: TurnAction): Promise<OrchestratorResult<ApplyActionWireResult>>;
  executeTheaterPlan(request: TacticalExecuteRequest): Promise<OrchestratorResult<TacticalExecuteResponse>>;
  endTurn(): Promise<OrchestratorResult<EndTurnWireResult>>;
  shutdown(): Promise<OrchestratorResult<void>>;
}

export type FallbackCause =
  | "schema_validation_failed"
  | "semantic_retry_exhausted"
  | "stage2_action_illegal"
  | "stage3_subtree_invalid"
  | "provider_refusal"
  | "provider_terminal_error"
  | "provider_transient_exhausted"
  | "outage_short_circuit"
  | "timeout"
  | "budget_exceeded"
  | "aborted"
  | "fallback_only_mode";

/** Pluggable fallback strategy: Hold/RepeatPriorPlan in Cuts 1-7; full Standard AI pluggable in Cut 13+. */
export interface FallbackPolicy {
  readonly policyId: string;
  readonly theaterFallbackMode: FallbackPolicyMode;
  resolveStrategicFallback(input: {
    readonly sideId: SideId;
    readonly majorPowerId: MajorPowerId;
    readonly turn: number;
    readonly roleTopology: RoleTopology;
    readonly fowView: FowView;
    readonly priorStandingDirectives: StandingDirectivesSnapshot | null;
    readonly cause: FallbackCause;
    readonly reasonSummary: string;
  }): Promise<OrchestratorResult<{
    readonly additionalStage2Actions: readonly TurnAction[];
    readonly standingDirectives: StandingDirectivesSnapshot;
  }>>;
  resolveTheaterFallbackPlan(input: {
    readonly majorPowerId: MajorPowerId;
    readonly roleId: RoleId;
    readonly theaterCommandId: CommandNodeId;
    readonly priorPlan: TheaterPlanBundle | null;
    readonly cause: FallbackCause;
  }): Promise<OrchestratorResult<{
    readonly fallbackMode: FallbackPolicyMode;
    readonly priorPlan: TheaterPlanBundle | null;
  }>>;
}

/** Transport-agnostic persistence contract implemented by Node FS here and IndexedDB in Cut 16. */
export interface StorageAdapter {
  readBytes(key: string): Promise<OrchestratorResult<Uint8Array | null>>;
  writeBytesAtomic(key: string, payload: Uint8Array): Promise<OrchestratorResult<void>>;
  deleteKey(key: string): Promise<OrchestratorResult<void>>;
  listKeys(prefix?: string): Promise<OrchestratorResult<readonly string[]>>;
}

export interface LlmCallRequest {
  readonly correlation: CorrelationContext;
  readonly archetype: RoleArchetype;
  readonly model: string;
  readonly staticPrefix: string;
  readonly dynamicContext: string;
  readonly schemaName: string;
  readonly providerOutputSchema: JsonSchemaObject;
  readonly maxOutputTokens: number;
  readonly signal: AbortSignal;
}

export interface LlmTokenUsage {
  readonly inputTokens: number;
  readonly outputTokens: number;
  readonly cachedInputTokens: number;
}

export interface LlmCallResponse {
  readonly rawText: string;
  readonly finishReason: "stop" | "length" | "refusal" | "unknown";
  readonly usage: LlmTokenUsage;
  readonly latencyMs: number;
  readonly modelUsed: string;
  readonly providerRequestId?: string;
}

export interface LlmProviderAdapter {
  readonly providerId: string;
  readonly kind: ProviderKind;
  invokeStructured(request: LlmCallRequest): Promise<OrchestratorResult<LlmCallResponse>>;
}

export interface RoleDispatchRecord {
  readonly correlation: CorrelationContext;
  readonly archetype: RoleArchetype;
  readonly providerId: string;
  readonly model: string;
  readonly schemaHash: string;
  readonly promptStaticHash: string;
  readonly status: "succeeded" | "fallback";
  readonly attempts: number;
  readonly transportRetries: number;
  readonly fallbackCause: FallbackCause | null;
  readonly usage: LlmTokenUsage;
  readonly latencyMs: number;
  readonly redactedErrorSummary: string | null;
}

export interface FallbackTelemetrySummary {
  readonly totalRoleSeats: number;
  readonly fallbackRoleSeats: number;
  readonly fallbackRate: number;
  readonly byCause: Readonly<Record<FallbackCause, number>>;
  readonly benchmarkInvalidated: boolean;
}

export interface PowerTurnMemoryState {
  readonly intelEnvelope: MemoryEnvelope | null;
  readonly strategicEnvelope: MemoryEnvelope | null;
  readonly priorTheaterPlans: Readonly<Record<CommandNodeId, TheaterPlanBundle>>;
}

export interface PowerTurnOutcome {
  readonly matchId: string;
  readonly turn: number;
  readonly sideId: SideId;
  readonly majorPowerId: MajorPowerId;
  readonly committedStage2Actions: readonly TurnAction[];
  readonly committedStage3Actions: readonly TurnAction[];
  readonly tacticalResponses: readonly TacticalExecuteResponse[];
  readonly dispatches: readonly RoleDispatchRecord[];
  readonly fallbackSummary: FallbackTelemetrySummary;
  readonly updatedMemory: PowerTurnMemoryState;
  readonly endTurnResult: EndTurnWireResult;
}
```

Public browser-safe coordinator entrypoints (`@open-hex/llm-orchestrator`):
* `validateRuntimeConfig(rawConfig: unknown): OrchestratorResult<RuntimeOrchestratorConfig>`
* `createDefaultHoldFallbackPolicy(mode?: FallbackPolicyMode): FallbackPolicy`
* `createHttpProviderAdapter(profile: ProviderProfileConfig, options?: HttpTransportOptions): OrchestratorResult<LlmProviderAdapter>`
* `createMockProviderAdapter(handler: MockProviderHandler, profile?: Partial<ProviderProfileConfig>): LlmProviderAdapter`
* `scrubSecrets(text: string, secretContext: SecretScrubContext): string`
* `validateOutboundUrl(rawUrl: string): OrchestratorResult<{ readonly canonicalUrl: string; readonly isLoopback: boolean }>`
* `runMajorPowerTurn(input: RunMajorPowerTurnInput): Promise<OrchestratorResult<PowerTurnOutcome>>`
* `runMatchLoop(input: RunMatchLoopInput): Promise<OrchestratorResult<MatchRunOutcome>>`

Public Node-only entrypoints (`@open-hex/llm-orchestrator/node`):
* `resolveStdioHostBinary(options?: { readonly engineBin?: string; readonly env?: Readonly<Record<string, string | undefined>>; readonly workspaceRoot?: string }): OrchestratorResult<string>`
* `createStdioEngineTransport(options: StdioTransportOptions): Promise<OrchestratorResult<EngineTransport>>`
* `createWasmEngineTransport(options: WasmTransportOptions): Promise<OrchestratorResult<EngineTransport>>`
* `createNodeFsStorageAdapter(rootDir: string): OrchestratorResult<StorageAdapter>`
* `packScenarioDirToOpenHexBytes(scenarioDir: string): Promise<OrchestratorResult<Uint8Array>>`
* `startLocalLauncherServer(options: LocalLauncherOptions): Promise<OrchestratorResult<LocalLauncherHandle>>`
* `runCli(argv: readonly string[], io?: CliRuntimeIo): Promise<number>`

### 2.3 Behavioral Rules & Operational Semantics

#### 2.3.1 Three-Step Turn Flow, Stage 2 Forward-Only Commits & Barriered Stage 3

For each active `MajorPower` turn managed by `runMajorPowerTurn`:
1. **Pre-Flight & Unconditional Pre-Stage-1 Sightings Sync (`RSK-092`):**
   * Verify `EngineTransport.abiVersion()` matches `PROTOCOL_ABI_VERSION` on session startup.
   * Fetch `stateSummary = getStateSummary()`, `turnStartFow = getFowView(sideId)`, and `turnLogs = getTurnLogs(sideId)`.
   * Validate `roleTopology` via Cut 6 `resolveStaffCyclePlan(roleTopology, majorPowerId, partition)` and enforce runtime sanity ceilings (`maxTheatersPerPower`, `maxStaffStages`).
   * Unseal prior `intelEnvelope` and `strategicEnvelope` via Cut 6 `unsealMemoryEnvelope` (or initialize empty banks on Turn 1). **Unconditionally** run `syncIntelSightingsFromFowView(intelBank, turnStartFow, memoryCompaction)` so Stage 1 and Stage 2a always see up-to-date code-tracked sightings.
   * Snapshot `committedAnalyticalLayer = intelBank.analytical` and `committedStrategicBank = strategicBank` so any Stage 1/2 failure discards ONLY uncommitted LLM analytical/strategic deltas while retaining `intelBank.sightings` (`RSK-053`).
   * Create one shared turn `AbortController` bounded by `min(remainingRoundMs, powerTurnTimeoutMs)` and linked to any caller-supplied `AbortSignal` (`RSK-141`).
2. **Stage 1 (`phase: "report"`, parallel theater seats):**
   * For every theater seat in canonical `roleId ASC` order, fetch `getTheaterFowSlice` (if available; fallback to `turnStartFow`) and assemble the prompt via Cut 6 `buildReportPrompt` (injecting prior-turn `standingDirectives`).
   * Dispatch seats concurrently subject to the provider concurrency semaphore (`1` on loopback endpoints) and shared turn `AbortSignal`.
   * Parse responses via Cut 6 `parseTheaterStaffReport`. On semantic validation error, retry up to `N_max` times appending `RetryErrorFeedback` strictly at the tail of `dynamicContext`. If a Stage 1 theater seat still fails after retries/timeout/outage, record its fallback telemetry and continue Stage 2 without that theater's report (non-fatal to Stage 2 unless all strategic stages abort, or if configured strict, degrade gracefully into Stage 2/fallback).
3. **Stage 2 (`phase: "strategic"`, sequential waves — default 2a Intel + Civilian -> 2b High Command):**
   * Call `transport.beginStage2()` once before the first strategic wave.
   * **Wave 2a (Intelligence Office + Civilian Leadership):**
     * Intelligence Office runs with `buildIntelligencePrompt` and `parseIntelligenceOfficeOutput` (strictly zero `TurnAction`s); its analytical output is staged in memory via `applyIntelligenceAnalyticalUpdate` (never touching `intelBank.sightings`).
     * Civilian Leadership runs with `buildCivilianLeadershipPrompt` and `parseAndTranslateStage2Output`. Each translated `TurnAction` is validated read-only via `transport.validateAction(action)` (`Stage2ValidationView` — zero map visibility updates or enemy reveals during Stage 2; `RSK-119`, `RSK-072`) and, when valid, applied sequentially forward-only via `transport.applyAction(action)` (`REV-004`). If `validateAction` fails with a typed `ValidationError`, build `RetryErrorFeedback` from strictly the typed `ValidationError.code` and non-reflecting field path (excluding raw `WorldState` apply error strings; `RSK-106`) and retry remaining unapplied actions up to `N_max` times.
   * **Between Strategic Waves (Stage 2a -> Stage 2b):**
     * Call `transport.getStage2DeltaSummary()` (zero `FowView` re-projection during Stage 2!) and pass the resulting `Stage2aDeltaSummary` as `priorStage2Delta` into High Command's `buildHighCommandPrompt`.
   * **Wave 2b (High Command):**
     * Validate and apply High Command's translated `TurnAction`s sequentially via `validateAction` -> `applyAction`, and stage `standing_directives` + `strategic_notes` via `applyStrategicMemoryUpdate`.
   * **Unrecoverable Stage 1/2 Failure Handling (`CINV-4`, `CINV-7`):**
     * Valid already-committed Stage 2a actions remain committed forward-only (zero `WorldState` rollback).
     * Discard uncommitted `intelBank.analytical` and `strategicBank` deltas back to their turn-start snapshots (retaining updated `intelBank.sightings`).
     * Invoke `fallbackPolicy.resolveStrategicFallback(...)` (default policy calls Cut 6 `synthesizeFallbackStandingDirectives` preserving `CINV-7` standing-order continuity), apply any legal fallback Stage 2 actions, and update `strategicBank` with the fallback standing directives snapshot.
   * **Stage 2 Commit Boundary:**
     * Call `transport.finishStage2()` ONCE to receive the single post-Stage-2 refreshed `FowView` before Stage 3 begins (`RSK-072`).
4. **Stage 3 (`phase: "operational"`, parallel LLM generation -> barrier -> canonical sequential execution):**
   * Assemble prompts via `buildOperationalPrompt` (consuming post-Stage-2 `TheaterFowSlice`/`FowView`, High Command `standingDirectives`, and scoped `sectorBrief` from Intelligence Office) and dispatch all active theater seats in parallel under the provider concurrency semaphore and shared Stage 3 `AbortController` ceiling.
   * **Barrier & Pre-Move Validation (`RSK-043`, `RSK-106`):** Wait for all Stage 3 seat promises to settle (canceling any expired in-flight HTTP requests via `AbortController.abort()` at the deadline). Parse and subtree-validate every returned plan pre-move via Cut 6 `parseAndValidateTheaterOperationalOutput`. Any seat that failed, timed out, or failed pre-move validation immediately resolves to `fallbackPolicy.resolveTheaterFallbackPlan(...)` (`plan: null`, `fallback_mode: "hold" | "repeat_prior_plan"`).
   * **Canonical Sequential Execution:** Iterate all active theater seats in strict canonical `(major_power_id ASC, role_id ASC)` order and invoke `transport.executeTheaterPlan(...)` live unit-by-unit (zero Stage 3 rollback past FoW reveals; `RSK-066`). Record every committed `TurnAction` from `response.applied_actions` and update `priorTheaterPlans[theater_command_id]` for each successfully validated LLM plan.
5. **Post-Stage-3 Unconditional Sightings Sync, Sealing & `endTurn` (`RSK-073`, `RSK-092`):**
   * Fetch committed post-Stage-3 `FowView` via `transport.getFowView(sideId)` **BEFORE** calling `transport.endTurn()` (so transient ambush/recon reveals are captured before Side-end transient reveal clearing!).
   * Unconditionally run `syncIntelSightingsFromFowView(intelBank, postStage3Fow, memoryCompaction)`.
   * Seal both banks via Cut 6 `sealMemoryEnvelope` (`memory_schema_version === "1.0"`).
   * Call `transport.endTurn()` and return `PowerTurnOutcome` with full `RoleDispatchRecord`s, `FallbackTelemetrySummary`, and sealed `MemoryEnvelope`s.

#### 2.3.2 Shared Provider Transport, Loopback GPU Rules, Retries & Secret Scrubbing

* **Provider REST Wire Mapping** (`UNVERIFIED_LIVE_ASSUMPTION` for live upstream responses — verified offline against deterministic mock HTTP servers and provider documentation; live calls execute only during opt-in human testing):
  * `openai`: `POST <baseUrl>/chat/completions` (`Authorization: Bearer <apiKey>`, `response_format: { type: "json_schema", json_schema: { name, strict: true, schema } }`, `max_completion_tokens`, system message = `staticPrefix`, user message = `dynamicContext`).
  * `openai_compatible` (Ollama / vLLM / local OpenAI-compatible servers): `POST <baseUrl>/chat/completions` (optional `Authorization: Bearer <apiKey>`, `response_format: { type: "json_schema", json_schema: { name, strict: true, schema } }`, `max_tokens`).
  * `anthropic`: `POST <baseUrl>/messages` (`x-api-key: <apiKey>`, `anthropic-version: "2023-06-01"`, `max_tokens`, `system: [{ type: "text", text: staticPrefix, cache_control: { type: "ephemeral" } }]`, `messages: [{ role: "user", content: dynamicContext }]`, `output_config: { format: { type: "json_schema", schema } }`).
  * `gemini`: `POST <baseUrl>/models/<model>:generateContent` (`x-goog-api-key: <apiKey>`, `systemInstruction: { parts: [{ text: staticPrefix }] }`, `contents: [{ role: "user", parts: [{ text: dynamicContext }] }]`, `generationConfig: { responseMimeType: "application/json", responseJsonSchema: schema, maxOutputTokens }`).
  * `mock`: Deterministic in-memory adapter requiring zero network I/O.
* **Loopback GPU Protection (`RSK-041`, `RSK-089`):** Whenever `validateOutboundUrl(profile.baseUrl).isLoopback === true`, clamp effective concurrency strictly to `LOOPBACK_CONCURRENCY = 1` AND ignore `profile.roleModels` tiering overrides (always sending `profile.defaultModel` so local GPU servers never thrash model weights in VRAM).
* **Shared Transport Hardening (`RSK-054`, `RSK-093`, `RSK-129`):**
  * All outbound `fetch` calls pass `redirect: "manual"` and reject any `3xx` redirect response without forwarding auth headers (returning a scrubbed non-secret error).
  * Reject non-`https:` URLs for non-loopback hosts; allow `http:` strictly for canonical hostnames `127.0.0.1`, `[::1]`, and `localhost`. Reject or strip URL `userinfo` before sending or logging.
  * `scrubSecrets` dynamically extracts outbound auth headers (`authorization`, `x-api-key`, `api-key`, `x-goog-api-key`, `proxy-authorization`), URL query parameters matching secret key names (`key`, `api_key`, `apikey`, `token`, `access_token`, `secret`), URL `userinfo`, and all configured runtime `apiKey`/auth-header literal values, replacing every occurrence with `"[REDACTED]"` across upstream HTTP error bodies, rejected redirect URLs/headers, telemetry records, UI error messages, proxy error responses, and `.jsonl` logs.
* **Separated Transport vs. Semantic Retry Policy (`RSK-139`):**
  * **Terminal errors (fail fast to `FallbackPolicy`, zero transport retries):** HTTP `400`, `401`, `403`, `404`, `422`, context-length-exceeded error codes, and provider safety/content `refusal` responses (`finishReason: "refusal"`).
  * **Transient transport errors (bounded jittered exponential backoff up to `maxTransportRetries`):** HTTP `408`, `429`, `500`, `502`, `503`, `504`, and network/abort-timeout failures. Honor numeric `Retry-After` headers clamped to `retryAfterCapMs`; deterministic seeded/injectable jitter function for testability.
  * **Consecutive-Failure Outage Short-Circuit:** Track consecutive transport-exhausted failures per `providerId` within a turn/run. Once consecutive failures reach `outageConsecutiveFailures`, subsequent calls on that provider in the same turn short-circuit immediately with `OUTAGE_SHORT_CIRCUIT` to `FallbackPolicy` (resetting on any successful provider response).

#### 2.3.3 Node `127.0.0.1` Launcher, On-the-Fly `.openhex` Zip Packer & Same-Origin Proxy

* **Deterministic Binding (`RSK-140`):** Bind strictly to `127.0.0.1:<port>` (default `41731`, overridden by `--port <N>`). On `EADDRINUSE`, fail fast with `LAUNCHER_BIND_FAILED` (CLI exit code `4`) and never silently pick a random port.
* **Uniform `Host` & Proxy Same-Origin Security (`RSK-091`):**
  * Every HTTP route rejects requests whose `Host` header does not exactly equal `127.0.0.1:<boundPort>` (`403 Forbidden`, JSON `{ error: { code: "PROXY_ORIGIN_FORBIDDEN", ... } }`).
  * `POST /api/llm/proxy` additionally requires `Origin === "http://127.0.0.1:<boundPort>"` (failing closed on missing or `"null"` `Origin`), rejects any `Sec-Fetch-Site` value other than `"same-origin"` when present, emits zero wildcard `Access-Control-Allow-Origin` headers, and returns `405` on non-`POST` methods.
* **Static Asset Serving & Canonical `realpath` Containment (`RSK-038`, `RSK-091`):**
  * Resolve `--web-dist` (defaulting via `import.meta.url` relative fallback to `packages/web-client/dist`) once via `fs.realpathSync`. Reject any request URL path containing `\0`, `..`, `%2e%2e`, or resolving via `fs.realpathSync` outside the canonical root directory (`403`).
  * Serve `.wasm` explicitly with `Content-Type: application/wasm`, `.js`/`.mjs` with `text/javascript; charset=utf-8`, `.html` with `text/html; charset=utf-8`, `.css` with `text/css; charset=utf-8`, `.json` with `application/json; charset=utf-8`, and `.png` with `image/png`.
* **Unified `.openhex` Scenario Endpoint (`GET /api/scenario.openhex`, `RSK-128`):**
  * When launched with `--scenario-archive <file.openhex>`, stream the validated `.openhex` file bytes with `Content-Type: application/octet-stream`.
  * When launched with `--scenario-dir <dir>` (defaulting via `import.meta.url` fallback to `scenarios/europe_atlantic`), pack the directory into an in-memory standard ZIP (`.openhex`) archive on the fly using Node built-in `node:zlib` (Store/Deflate, standard CRC-32 + Local File Header + Central Directory + EOCD), normalizing relative paths strictly to forward slashes `/` with zero `./` prefix, zero directory entries, and canonical code-point entry ordering, rejecting symlinks/backslashes escaping the scenario root.
* **Proxy Abort, Timeout Alignment & Byte Caps (`RSK-138`):**
  * Configure Node `http.Server` `headersTimeout`, `requestTimeout`, and `keepAliveTimeout` >= `callTimeoutMs + 5_000` ms so Node does not prematurely sever valid long LLM responses.
  * Bind client `req.on("close")` / `res.on("close")` (before response completion) directly to the upstream `AbortController.abort()` so closing a browser tab cancels the upstream LLM request immediately.
  * Enforce `proxyMaxRequestBytes` (HTTP `413`) before buffering and `proxyMaxResponseBytes` (HTTP `502` structured non-secret JSON error) while streaming upstream responses.
  * Route upstream HTTP execution through the exact same shared secret-scrubbing transport used by CLI mode, including dynamic per-request credential extraction (`RSK-129`) and `X-OpenHex-Correlation-*` non-secret diagnostic propagation (`RSK-143`).

#### 2.3.4 Node `StdioEngineTransport`, Optional `WasmEngineTransport` & Atomic `StorageAdapter`

* **Binary Resolution (`RSK-144`):** `resolveStdioHostBinary` checks in strict precedence: (1) explicit `engineBin` / `--engine-bin`, (2) `OPEN_HEX_ENGINE_BIN` environment variable, (3) workspace `target/release/open-hex-stdio-host[.exe]`, (4) workspace `target/debug/open-hex-stdio-host[.exe]` (resolving `.exe` automatically on `process.platform === "win32"`).
* **Framing, Timeouts, Crash & Orphan Cleanup (`RSK-131`):**
  * Serialized one-request-in-flight queue over child stdin/stdout newline-delimited JSON.
  * Enforce `MAX_STDIO_LINE_BYTES` on both outbound requests and inbound response lines.
  * Enforce `startupTimeoutMs` on initial `abi_version` handshake (verifying exact equality with `PROTOCOL_ABI_VERSION`; `RSK-126`) and `requestTimeoutMs` per subsequent request.
  * Register clean process teardown hooks (`exit`, `SIGINT`, `SIGTERM`) that send `{ "op": "shutdown" }` with a brief grace timeout before `child.kill()` so crashed or interrupted Node runs leave zero orphaned `open-hex-stdio-host` processes.
  * Capture bounded stderr tail (max `4 KiB`, scrubbed) into structured `ENGINE_PROCESS_CRASHED` errors on unexpected exit.
* **Optional `WasmEngineTransport` & `WebAssembly.RuntimeError` Recovery (`RSK-123`, `RSK-090`):**
  * Dynamically imports `@open-hex/wasm-bridge` (or accepts an injected wasm-bridge factory for offline unit testing prior to Cut 14), calls `await wasmModule.initWasm()`, checks `wasmModule.abi_version() === PROTOCOL_ABI_VERSION`, and wraps every engine call in a recovery guard catching `WebAssembly.RuntimeError`.
  * On `WebAssembly.RuntimeError`, disposes the poisoned instance, re-invokes `initWasm()`, restores from the last persisted checkpoint via `StorageAdapter` (if available), and returns either a recovered session or structured `WASM_RUNTIME_RECOVERY_FAILED` without crashing the host process.
* **Atomic Node FS `StorageAdapter` (`RSK-132`):**
  * Validates storage keys against strict relative safe-slug/path rules (no `..`, leading `/`, `\`, drive letters, NUL bytes, or symlinks escaping `rootDir`).
  * `writeBytesAtomic(key, payload)` writes to `<target>.<pid>.<nonce>.tmp` in the same parent directory, calls `fileHandle.sync()` (`fsync`), closes the handle, and atomically replaces `<target>` via `fs.promises.rename`, cleaning up the temp file on failure and returning structured `STORAGE_IO_ERROR` without throwing uncaught exceptions.

#### 2.3.5 `open-hex-cli` Subcommands, Flags & Deterministic Exit Codes

| Subcommand | Key Flags | Behavior & State Changes |
| :--- | :--- | :--- |
| `open-hex-cli run` | `--scenario <dir\|.openhex>`, `--seed <16-hex>`, `--turns <N>` (default `1`), `--mode <llm\|mock\|fallback>` (default `fallback`), `--config <config.json>`, `--engine <stdio\|wasm>` (default `stdio`), `--engine-bin <path>`, `--session <path>`, `--log-jsonl <path>`, `--replay-verify`, `--max-fallback-rate <0..1>` | Initializes a match, runs `N` sequential Major Power turns through `runMatchLoop`, persists session JSON (`scenario`, `seed`, `actionLog`, `sealedMemories`, `stateHashes`, `telemetry` — zero credentials!), optionally replays from Turn 0 asserting identical `state_hash`, and checks fallback-rate threshold. |
| `open-hex-cli inspect` | `--scenario <dir\|.openhex>` or `--session <path>`, `--seed <16-hex>`, `--side <side_id>`, `--engine-bin <path>`, `--json` | Loads the scenario (or replays `--session` to current turn) and prints strictly player-visible `FowView` state (turn, active side/power, visible hex count, friendly units/HQs, spotted contacts, `state_hash`) without exposing hidden enemy ground truth. |
| `open-hex-cli step` | `--session <path>`, `--scenario <dir\|.openhex>` (on new session), `--seed <16-hex>`, `--action-json <json>` or `--action-file <path>`, `--run-llm-turn`, `--mode <llm\|mock\|fallback>`, `--config <config.json>`, `--end-turn`, `--engine-bin <path>` | Loads or initializes `--session`, validates & applies an explicit human/scripted `TurnAction` (or runs one orchestrated power turn), optionally ends the turn, atomically saves updated session + action log, and prints updated cursor and `state_hash`. |
| `open-hex-cli replay` | `--session <path>`, `--engine-bin <path>`, `--json` | Loads `--session`, spawns a fresh `open-hex-stdio-host`, replays strictly the recorded `TurnAction` + `end_turn` stream from Turn 0 with zero AI/LLM calls, and verifies bit-identical `state_hash` at every recorded checkpoint. |
| `open-hex-cli serve` | `--port <N>` (default `41731`), `--web-dist <dir>`, `--scenario-dir <dir>` or `--scenario-archive <file.openhex>`, `--config <config.json>`, `--call-timeout-ms <N>` | Starts `startLocalLauncherServer` on `127.0.0.1:<port>` serving static assets, `.wasm`, `/api/scenario.openhex`, and same-origin `/api/llm/proxy` until `SIGINT`/`SIGTERM`. |

Deterministic CLI exit codes (`RSK-131`):
* `0`: Success (including passing `--replay-verify`).
* `1`: Runtime, engine transport, replay hash mismatch, or storage I/O error.
* `2`: Invalid CLI arguments, unknown flags, invalid config JSON, or `INCOMPATIBLE_CONFIG_VERSION` / `ABI_VERSION_MISMATCH`.
* `3`: `BENCHMARK_FALLBACK_THRESHOLD_EXCEEDED` (match completed cleanly, but fallback rate exceeded `--max-fallback-rate` / `benchmarkMaxFallbackRate`).
* `4`: `LAUNCHER_BIND_FAILED` (e.g., `EADDRINUSE` on `127.0.0.1:<port>`).

### 2.4 System Invariants

| ID | Core Link | Normative Invariant |
| :--- | :--- | :--- |
| **INV-1** | `CINV-2` | **Fog-of-War & Retry-Path Isolation:** Every outbound LLM request, Stage 2b delta handoff (`Stage2aDeltaSummary` only; zero mid-Stage-2 `FowView` projection), `FowView`-only retry prompt (strictly typed `ValidationError`/`PromptMemoryError` codes; zero raw `WorldState` apply error strings), CLI `inspect` view, and persisted `MemoryEnvelope` excludes unspotted enemy ground truth, `WorldState::action_seq`, and opposing-faction free text. |
| **INV-2** | `CINV-3` | **Runtime-Only Credentials & Uniform Secret Scrubbing:** API keys, bearer tokens, URL `userinfo`, and provider `baseUrl` credentials remain strictly in ephemeral memory/CLI env (never persisted to saves, session files, replays, `.jsonl` logs, telemetry, or UI errors); shared proxy/CLI transport enforces `redirect: "manual"`, `https://` on non-loopback hosts, loopback-only HTTP (`127.0.0.1`, `[::1]`, `localhost`), and dynamic + literal credential scrubbing across upstream errors, redirects, logs, and fallback causes. |
| **INV-3** | `CINV-4` | **Guaranteed Forward-Only Turn Progress, Barriered Stage 3 & Retry Separation:** Stage 2 validates read-only via `Stage2ValidationView` and commits sequentially forward-only (`REV-004`) with a single post-Stage-2 `FowView` refresh before Stage 3; unrecoverable Stage 1/2 failures keep committed Stage 2a actions, discard uncommitted LLM analytical/strategic memory deltas, and finish cleanly via `FallbackPolicy`; Stage 3 plans validate pre-move, settle behind a shared `AbortController` barrier, and execute strictly in canonical `(major_power_id, role_id)` order with zero rollback past FoW reveals; transport retries (`429`/`5xx`, clamped `Retry-After`) remain distinct from semantic `N_max` retries with fail-fast terminal handling and outage short-circuiting. |
| **INV-4** | `CINV-7` | **Configurable Staff Cycle & Unconditional Sightings Schedule:** `StaffCycleCoordinator` executes arbitrary phase-monotonic `RoleTopology.staff_cycle` topologies (defaulting to Stage 1 -> 2a -> 2b -> 3), preserves `CINV-7` standing-order continuity across `FallbackPolicy` turns, and updates/compacts `IntelMemoryBank.sightings` unconditionally from committed `FowView` before Stage 1 and after Stage 3 / fallback commits prior to `end_turn` transient reveal clearing. |
| **INV-5** | Scope | **Browser-Safe Entrypoint Split & Exact Versioning:** `@open-hex/llm-orchestrator` (`dist/browser/**`) contains zero `node:*` imports, zero third-party runtime dependencies, and zero `eval`/`new Function`; `@open-hex/wasm-bridge` is declared strictly as an optional `peerDependency`; `config_version` enforces exact `"1.0"` match and engine sessions enforce exact `PROTOCOL_ABI_VERSION` match. |
| **INV-6** | `CINV-3` | **Local `127.0.0.1` Launcher Security & Unified `.openhex` Packing:** The Node launcher binds a deterministic port on `127.0.0.1` with fail-fast `EADDRINUSE`, enforces `Host == 127.0.0.1:<port>` on all routes, strict same-origin `Origin`/`Sec-Fetch-Site` on `/api/llm/proxy` (zero wildcard CORS), canonical `realpath` containment, `Content-Type: application/wasm`, client-abort propagation, payload byte caps, and forward-slash zero-`./` in-memory `.openhex` zip packing for `--scenario-dir`. |
| **INV-7** | Scope | **Bounded Guardrails, Safe Process/WASM Recovery & Atomic Storage:** Runtime topology/token/wall-clock ceilings, loopback `concurrency = 1` with model-tiering disablement, per-role `maxOutputTokens`, correlation-ID propagation, `StdioEngineTransport` timeouts/framing/orphan-cleanup, `WasmEngineTransport` `WebAssembly.RuntimeError` checkpoint re-instantiation, and atomic temp+`fsync`+rename `NodeFsStorageAdapter` hold deterministically. |

### 2.5 External Versions & Dependencies

| Dependency / Platform | Pinned Version | Role | Source / Anchor |
| :--- | :--- | :--- | :--- |
| Node.js | `>=22 LTS` (verified on `v24.13.1` host; built-in `fetch`, `node:http`, `node:zlib`, `node --test`) | Node runtime, launcher/proxy, CLI, offline test runner | `docs/openspec/architecture_brief.md` §3 |
| `pnpm` | `12.25.1` | Workspace package manager | Root `package.json` |
| `typescript` | `6.0.3` | Strict ESM compilation (`tsconfig.browser.json` + `tsconfig.node.json`) | Root `package.json` |
| `@open-hex/protocol-types` | `workspace:*` (`PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a`) | Generated wire DTOs & JSON Schemas | `packages/protocol-types/package.json` |
| `@open-hex/agent-prompts-and-memory` | `workspace:*` | Prompt assembly, schema validation, parsers, dual-layer memory | `packages/agent-prompts-and-memory/package.json` |
| `@open-hex/wasm-bridge` | `workspace:*` (optional `peerDependency`) | Optional Cut 14 full-game WebAssembly runtime adapter | `docs/openspec/architecture_brief.md` §3 |
| OpenAI Chat Completions Structured Outputs | `POST /v1/chat/completions` (`response_format.type = "json_schema"`, `strict: true`, `max_completion_tokens`) — `UNVERIFIED_LIVE_ASSUMPTION` | Cloud OpenAI & OpenAI-compatible (`max_tokens` for Ollama/vLLM) REST wire contract | `https://platform.openai.com/docs/guides/structured-outputs` |
| Anthropic Messages API | `POST /v1/messages` (`anthropic-version: "2023-06-01"`, `output_config.format.type = "json_schema"`, `cache_control: { type: "ephemeral" }`) — `UNVERIFIED_LIVE_ASSUMPTION` | Cloud Claude REST wire contract (GA `output_config`, no beta header) | `https://platform.claude.com/docs/en/build-with-claude/structured-outputs` |
| Google Gemini REST API | `POST /v1beta/models/<model>:generateContent` (`x-goog-api-key`, `generationConfig.responseJsonSchema`, `maxOutputTokens`) — `UNVERIFIED_LIVE_ASSUMPTION` | Cloud Gemini REST wire contract | `https://ai.google.dev/gemini-api/docs/structured-output` |

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* `packages/llm-orchestrator` workspace package with dual browser (`dist/browser`) and Node (`dist/node`) builds, AST browser-hygiene lint check, and `open-hex-cli` binary.
* Offline deterministic unit & local-loopback integration test suite (`node --test`) including real spawned `open-hex-stdio-host` end-to-end turn execution, action application, save/reload, and replay-hash verification.

### 3.2 Explicit Non-Goals

* **No live external paid LLM API calls in automated offline tests:** External provider wire adapters are verified deterministically against local mock HTTP servers; real cloud/local LLM play is opt-in via user-supplied credentials in manual playtesting.
* **No enterprise SSRF IP blocklists or remote multi-user proxy authentication:** Local `127.0.0.1` launcher enforces `Host` + same-origin `Origin`/`Sec-Fetch-Site` under v1 single-user local desktop assumptions.
* **No USD cost/pricing tables or formal ablation baselines:** Replaced by deterministic token/retry/timeout limits and fallback-rate thresholds (`RSK-036`, `RSK-054`).
* **No Cut 12 `match_protocol` binary save/PBEM container format or Cut 13 `standard_ai` heuristic:** Cut 7 uses clean JSON CLI session files for its early vertical slice and composes `match_protocol` + `standard_ai` at runtime via optional `@open-hex/wasm-bridge` once Cuts 12–14 land.
* **No edits to Cuts 1–6 crates or generated `packages/protocol-types/generated/**`.**

### 3.3 Deferred Options

| Option | Decision | Rationale / Revisit Path |
| :--- | :--- | :--- |
| Third-party LLM SDKs (`openai`, `@anthropic-ai/sdk`, `@google/genai`) | Deferred / Avoided | Direct standard `fetch` adapters require zero third-party runtime npm dependencies, guarantee identical `redirect: "manual"` / `AbortSignal` / secret-scrubbing / byte-cap enforcement across browser, proxy, and CLI, and eliminate SDK version churn. |
| Ephemeral per-launch session token header on `/api/llm/proxy` | Deferred (Optional) | Strict `Host == 127.0.0.1:<port>` + same-origin `Origin` + `Sec-Fetch-Site` checks satisfy v1 single-user local security without extra web-client bootstrap coupling (`RSK-038`); can be layered cleanly if desired in Cut 16. |
| Live LLM model-quality evaluations (`tests/eval/`) | Opted out of offline CI (Manual Playtest) | Automated offline builds cannot invoke paid external APIs without explicit user approval; real-model strategic quality checks are tracked in §4.3.3 for user-run live playtests. |
| Delegating `--scenario-dir` packing to external `open-hex-scenario pack` CLI subprocess | Pure Node `node:zlib` packer chosen | An in-memory Node `node:zlib` ZIP builder avoids requiring a second compiled Rust CLI binary at launcher runtime while emitting identical forward-slash, zero-`./`, zero-directory-entry `.openhex` bytes validated by Cut 1 `scenario_schema`. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `packages/llm-orchestrator/package.json` | linter |
| [ ] | `packages/llm-orchestrator/tsconfig.browser.json` | linter |
| [ ] | `packages/llm-orchestrator/tsconfig.node.json` | linter |
| [ ] | Runtime Configuration Validator & Shared Secret-Scrubbing Provider Transport (`@open-hex/llm-orchestrator`) | unit, linter |
| [ ] | Browser-Safe `StaffCycleCoordinator`, Retry/Budget Controller & Fallback Telemetry (`@open-hex/llm-orchestrator`) | unit, linter |
| [ ] | Node `StdioEngineTransport`, Optional `WasmEngineTransport` Wrapper & Atomic `NodeFsStorageAdapter` (`@open-hex/llm-orchestrator/node`) | unit, linter |
| [ ] | Node `127.0.0.1` Local Launcher, On-the-Fly `.openhex` Packer & Same-Origin HTTP Proxy (`@open-hex/llm-orchestrator/node`) | unit, linter |
| [ ] | Playable Headless & Interactive CLI (`open-hex-cli`) | unit, probe |

### 4.2 Invariant & Requirement Coverage Table

| ID | Primary Verification Tier | Grading / Verification Policy |
| :--- | :--- | :--- |
| **G-1** | `unit` | Deterministic Assertion |
| **G-2** | `unit` | Deterministic Assertion |
| **G-3** | `unit` | Deterministic Assertion |
| **G-4** | `unit` | Deterministic Assertion |
| **G-5** | `unit` | Deterministic Assertion |
| **G-6** | `probe` | Manual / Live Check |
| **INV-1** | `unit` | Deterministic Assertion |
| **INV-2** | `unit` | Deterministic Assertion |
| **INV-3** | `unit` | Deterministic Assertion |
| **INV-4** | `unit` | Deterministic Assertion |
| **INV-5** | `linter` | Deterministic Assertion |
| **INV-6** | `unit` | Deterministic Assertion |
| **INV-7** | `unit` | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **Workspace Build & TypeScript Compilation:**
   * `cargo build -p tactical_executor --features stdio-host --bin open-hex-stdio-host`
   * `pnpm --filter @open-hex/llm-orchestrator build` (runs both `tsc -p tsconfig.browser.json` and `tsc -p tsconfig.node.json`)
   * `pnpm -r build`
2. **Offline Unit & Local-Loopback Integration Tests (`CI=true`):**
   * `pnpm --filter @open-hex/llm-orchestrator test` (`node --test`) verifying:
     * Exact `config_version: "1.0"` enforcement, unknown-key rejection, `PROTOCOL_ABI_VERSION` handshake, and topology/budget ceiling enforcement (`G-1`, `INV-5`, `INV-7`).
     * Full staff-cycle orchestration over deterministic mock providers injecting valid outputs, malformed JSON, schema violations, illegal Stage 2 actions, Stage 3 subtree violations, `401`/`403`/`404`/context-overflow terminal errors, provider refusals, `429`/`5xx` transport retries with clamped `Retry-After`, consecutive-failure outage short-circuit, timeouts, and shared `AbortController` barrier cancellation (`G-2`, `INV-3`, `INV-4`).
     * `CINV-2` canary/taint isolation across outbound prompts, Stage 2b `Stage2aDeltaSummary` handoff (zero mid-Stage-2 `FowView` projection), `FowView`-only retry prompts (excluding raw `WorldState` apply strings), and unconditional pre-Stage-1 + post-Stage-3/fallback sightings sync prior to `end_turn` (`INV-1`, `INV-4`).
     * `CINV-3` canary-secret tests across OpenAI, OpenAI-compatible, Anthropic, and Gemini mock HTTP adapters + `127.0.0.1` proxy verifying `redirect: "manual"`, loopback-only HTTP, automatic loopback `concurrency = 1` + model-tiering disablement, `userinfo` stripping, dynamic per-request + literal secret scrubbing in upstream error bodies, redirects, telemetry, `.jsonl` logs, and session saves (`G-3`, `INV-2`).
     * Live `127.0.0.1` local launcher tests verifying deterministic port + fail-fast `EADDRINUSE`, `Host`/`Origin`/`Sec-Fetch-Site` rejection, canonical `realpath` traversal rejection, `Content-Type: application/wasm`, on-the-fly `.openhex` zip packing loaded directly into `open-hex-stdio-host`, client-abort propagation, and payload byte caps (`G-4`, `INV-6`).
     * Real spawned `open-hex-stdio-host` tests verifying binary discovery, timeout/framing/crash handling, orphan cleanup, full playable multi-turn land-only run + `step` + atomic `NodeFsStorageAdapter` save/reload + Turn-0 action-only `replay` hash parity, plus mock `@open-hex/wasm-bridge` `WebAssembly.RuntimeError` recovery (`G-5`, `G-6`, `INV-7`).
3. **Static Browser-Hygiene & Upstream Immutability Checks:**
   * `pnpm --filter @open-hex/llm-orchestrator lint` — AST-scans `src/browser/**` and `dist/browser/**` for zero `node:*`, `eval`, `new Function`, or Node globals, verifies `package.json` exports, zero third-party runtime dependencies, and optional `@open-hex/wasm-bridge` `peerDependenciesMeta`.
   * `cargo run -p xtask -- check` confirming zero upstream drift across Rust crates and `packages/protocol-types/generated/**`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`

*(Live external cloud/local LLM evaluations are explicitly opted out of automated offline verification to avoid unapproved paid API calls; offline determinism and fault recovery are verified via mock HTTP/fetch providers, while real-model play is tracked as a manual acceptance check in §4.3.3.)*

#### 4.3.3 User Acceptance Testing

1. **Automated Offline CLI Playable Vertical-Slice Probe (Executed in Cut 7 Verification):**
   * Run `open-hex-cli inspect` against a real minimal land scenario directory via `open-hex-stdio-host` and verify human-readable player-visible `FowView` output (turn, active power, visible hexes, friendly units, `state_hash`, zero hidden enemy leakage).
   * Run `open-hex-cli step` to issue a legal ground action, advance a turn (`--end-turn`), persist atomically to a session file, reload and inspect the new state, and run `open-hex-cli replay` verifying bit-identical `state_hash` parity.
   * Run `open-hex-cli run --mode mock --turns 2 --replay-verify --log-jsonl <path>` and inspect the redacted `.jsonl` correlation log and fallback telemetry summary.
2. **Pending Human Playtest Checklist (Manual — Requires User-Supplied Credentials / Local Model):**
   * `[ ]` Configure a local Ollama/vLLM endpoint or user API key via environment variables and run `open-hex-cli run --mode llm --turns 2 --replay-verify` to evaluate live model strategic coherence, prompt cache hit telemetry, and fallback rate.
   * `[ ]` Launch `open-hex-cli serve` locally and confirm `GET http://127.0.0.1:41731/api/scenario.openhex` downloads a valid archive and browser requests respect same-origin proxy rules.
