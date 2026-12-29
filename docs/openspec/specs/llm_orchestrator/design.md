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

`packages/llm-orchestrator` (`@open-hex/llm-orchestrator`) is **Cut 7** of the Open-Hex architecture, building on Cuts 1–6's deterministic Rust simulation, Fog-of-War projection, `open-hex-stdio-host`, generated protocol DTOs (`@open-hex/protocol-types`), and offline prompt/schema/parser/memory library (`@open-hex/agent-prompts-and-memory`), ahead of Cut 14 (`@open-hex/wasm-bridge`) and Cut 16 (`web_client`). It delivers Open-Hex's runtime multi-agent LLM staff-cycle coordinator, provider-agnostic HTTP transport, local `127.0.0.1` launcher and same-origin HTTP proxy, Cuts 1–7 native `open-hex-stdio-host` `EngineTransport`, shared browser-safe optional Cut 14 `WasmEngineTransport`, atomic Node filesystem `StorageAdapter`, and interactive/headless CLI (`open-hex-cli`). The package splits cleanly into a **zero-`node:*` browser-safe coordinator entrypoint** (`@open-hex/llm-orchestrator`) and a **Node-only runtime subpath** (`@open-hex/llm-orchestrator/node` plus `open-hex-cli`), completing the **first playable end-to-end land-only vertical slice** under `REV-004` (strictly forward-only Stage 2 commits with zero `WorldState` rollback).

### 1.2 Problem Statement

Cuts 1–6 provide deterministic Rust simulation, Fog-of-War projection, the `open-hex-stdio-host` binary, generated protocol DTOs, and pure offline prompt/memory functions, but Open-Hex still lacks:
1. A runtime multi-agent coordinator driving configurable phase-monotonic staff cycles with forward-only Stage 2 commits, barriered canonical Stage 3 execution, isolated transport vs. `FowView`-only semantic retries, automatic `FallbackPolicy` recovery, and unconditional sightings synchronization.
2. A shared secret-scrubbing HTTP transport and local `127.0.0.1` launcher/proxy serving static assets, `.wasm`, `.openhex` archives, and same-origin proxied LLM requests without CORS, `file://`, or credential leakage.
3. Engine transport adapters (`open-hex-stdio-host` and optional WebAssembly runtime recovery), atomic filesystem persistence, correlation telemetry, and a playable CLI (`run`, `inspect`, `step`, `replay`, `serve`) supporting headless runs, Fog-of-War inspection, step execution, deterministic action-only replay verification, and local serving.

### 1.3 Measurable Goals

| Goal ID | Measurable Target |
| :--- | :--- |
| **G-1** | Deliver `@open-hex/llm-orchestrator` with split browser (`dist/browser/index.js`, zero `node:*`, zero third-party runtime dependencies) and Node (`dist/node/index.js`) entrypoints, optional `@open-hex/wasm-bridge` `peerDependencies` metadata, exact `CONFIG_VERSION` validation, and `PROTOCOL_ABI_VERSION` enforcement. |
| **G-2** | Deliver the browser-safe `StaffCycleCoordinator` executing configurable phase-monotonic `RoleTopology.staff_cycle` plans with forward-only Stage 2 commits, inter-wave delta handoff, pre-move Stage 3 validation, barriered canonical Stage 3 execution, separated transport vs. `FowView`-only semantic retries, outage circuit-breaking, automatic `FallbackPolicy` recovery, and unconditional sightings sync. |
| **G-3** | Deliver the shared secret-scrubbing LLM HTTP transport (`openai_compatible`, `anthropic`, `gemini`, and offline `mock` adapters) enforcing `https://` on non-loopback hosts, `redirect: "manual"`, loopback-only HTTP, automatic loopback `LOOPBACK_CONCURRENCY` + model-tiering disablement, per-role `maxOutputTokens`, shared `AbortSignal` cancellation, and dynamic + literal credential scrubbing. |
| **G-4** | Deliver the Node-only `127.0.0.1` launcher and same-origin HTTP proxy enforcing deterministic default port binding with fail-fast `EADDRINUSE`, strict `Host`/`Origin`/`Sec-Fetch-Site` checks, canonical `path.relative` static containment, `Content-Type: application/wasm`, unified `.openhex` serving (including on-the-fly in-memory zip packing for `--scenario-dir`), client-abort propagation, timeout alignment, and streaming payload byte caps. |
| **G-5** | Deliver the Node `StdioEngineTransport` (driving `open-hex-stdio-host` with binary discovery, timeouts, raw-byte framing caps, crash reporting, and fail-closed orphan cleanup), shared browser-safe `WasmEngineTransport` wrapper (with `WebAssembly.RuntimeError` recovery hook), and atomic Node FS `StorageAdapter`. |
| **G-6** | Deliver `open-hex-cli` (`run`, `inspect`, `step`, `replay`, `serve`) with deterministic exit codes, structured correlation-ID telemetry + `.jsonl` sidecar logging, benchmark fallback-rate threshold checks, and verified end-to-end offline playable turn + action-only replay consistency against `open-hex-stdio-host`. |

---

## 2. Architecture, Interface Schemas & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TD
    subgraph BrowserSafe["@open-hex/llm-orchestrator (Zero node:*)"]
        Config["RuntimeConfigValidator (config_version = 1.0)"]
        Coord["StaffCycleCoordinator (Phase-Monotonic Staff Cycle)"]
        Retry["Retry & Budget Controller (Transport vs. FowView Semantic)"]
        Providers["Provider Adapters (openai_compatible / anthropic / gemini / mock)"]
        Scrub["Shared Transport & Secret Scrubber (https, redirect:manual)"]
        WasmAd["WasmEngineTransport (optional peer @open-hex/wasm-bridge)"]
        Telem["Correlation Telemetry & Fallback Accounting"]
        Config --> Coord
        Coord --> Retry
        Retry --> Providers
        Providers --> Scrub
        Coord --> Telem
    end

    subgraph NodeOnly["@open-hex/llm-orchestrator/node (Node >=22 LTS)"]
        Stdio["StdioEngineTransport (open-hex-stdio-host)"]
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
        ZipPack -.->|"optional packScenarioDir"| WasmAd
        Proxy --> Scrub
    end

    Cut6["@open-hex/agent-prompts-and-memory (Cut 6)"] --> Coord
    Cut5["@open-hex/protocol-types (Cut 5 ABI)"] --> Coord
    Stdio --> HostBin["open-hex-stdio-host (Cut 5 Rust Binary)"]
```

### 2.2 Package Exports, Runtime Constants & Interface Schemas

#### 2.2.1 Package Manifest & Split Compilation Contract

`packages/llm-orchestrator` (`@open-hex/llm-orchestrator`) exports strictly two library entrypoints and one CLI binary (`RSK-038`, `RSK-090`):
* `"."` -> `{ "types": "./dist/browser/index.d.ts", "import": "./dist/browser/index.js" }` (compiled with `tsconfig.browser.json`: `"lib": ["ES2024", "DOM"]`, `"types": []`, strict ESM). Contains zero `node:*` imports, zero `eval`/`new Function`, and zero filesystem/process calls.
* `"./node"` -> `{ "types": "./dist/node/index.d.ts", "import": "./dist/node/index.js" }` (compiled with `tsconfig.node.json`: `"types": ["node"]`, strict ESM targeting Node >=22 LTS).
* `"bin": { "open-hex-cli": "./dist/node/cli.js" }`.
* `"dependencies"`: strictly `"@open-hex/protocol-types": "workspace:*"` and `"@open-hex/agent-prompts-and-memory": "workspace:*"` (zero third-party runtime npm packages).
* `"devDependencies"`: pins `"@types/node"` (`22.x`) strictly for `tsconfig.node.json` compilation (recorded in `pnpm-lock.yaml`, excluded from `tsconfig.browser.json` via `"types": []`).
* `"peerDependencies"`: `{ "@open-hex/wasm-bridge": ">=0.1.0" }` with `"peerDependenciesMeta": { "@open-hex/wasm-bridge": { "optional": true } }` (`RSK-090`).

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
| `MAX_CALL_TIMEOUT_MS` | `290_000` | Hard ceiling on `callTimeoutMs` keeping all requests safely under Node 22 `fetch` (`undici`) 300s timers (`RSK-138`) |
| `DEFAULT_POWER_TURN_TIMEOUT_MS` | `300_000` | Default wall-clock ceiling per `MajorPower` turn (`RSK-089`) |
| `STAGE3_MIN_RESERVE_MS` | `10_000` | Minimum Stage 3 barrier headroom reserved from `powerTurnTimeoutMs` (clamped to `<= 25%` of `powerTurnTimeoutMs`) |
| `DEFAULT_ROUND_TIMEOUT_MS` | `900_000` | Default outer wall-clock ceiling across a full round (`RSK-089`) |
| `DEFAULT_POWER_TOKEN_BUDGET` | `120_000` | Default combined input+output token ceiling per `MajorPower` turn |
| `DEFAULT_ROUND_TOKEN_BUDGET` | `480_000` | Default outer combined token ceiling per round |
| `DEFAULT_MAX_OUTPUT_TOKENS` | `4_096` | Default per-role `maxOutputTokens` ceiling sent on outbound LLM requests (`RSK-141`) |
| `DEFAULT_MAX_SEMANTIC_RETRIES` | `2` | Default `N_max` `FowView`-only semantic retries per role seat |
| `DEFAULT_MAX_TRANSPORT_RETRIES` | `3` | Default bounded jittered exponential-backoff transport retries on `429`/`5xx`/network errors (`RSK-139`) |
| `DEFAULT_RETRY_AFTER_CAP_MS` | `15_000` | Maximum honored `Retry-After` delay before clamping |
| `DEFAULT_OUTAGE_CONSECUTIVE_FAILURES` | `3` | Consecutive transport-exhausted failures tripping the per-provider 3-state circuit breaker (`CLOSED -> OPEN`) |
| `DEFAULT_CLOUD_CONCURRENCY` | `4` | Default per-provider concurrency semaphore for non-loopback endpoints |
| `LOOPBACK_CONCURRENCY` | `1` | Mandatory concurrency ceiling on canonical loopback GPU endpoints (with tiering disabled) |
| `DEFAULT_PROXY_MAX_REQUEST_BYTES` | `2_097_152` (2 MiB) | Maximum proxy request body size (`RSK-138`) |
| `DEFAULT_PROXY_MAX_RESPONSE_BYTES` | `2_097_152` (2 MiB) | Maximum proxy/upstream response body size |
| `DEFAULT_STDIO_STARTUP_TIMEOUT_MS` | `10_000` | Startup handshake (`abi_version`) timeout for `open-hex-stdio-host` (`RSK-131`) |
| `DEFAULT_STDIO_REQUEST_TIMEOUT_MS` | `30_000` | Per-request timeout for `open-hex-stdio-host` |
| `MAX_STDIO_LINE_BYTES` | `33_554_432` (32 MiB) | Maximum JSON-line frame length matching Cut 5 `tactical_executor` |
| `MAX_OPENHEX_BASE64_DECODED_BYTES` | `24_117_248` (23 MiB) | Maximum decoded `.openhex` payload accepted over `open_hex_archive_base64` by `open-hex-stdio-host` |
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
  | "ACTION_VALIDATION_FAILED"
  | "ENGINE_TIMEOUT"
  | "ENGINE_PROCESS_CRASHED"
  | "WASM_RUNTIME_RECOVERED"
  | "WASM_RUNTIME_RECOVERY_FAILED"
  | "STORAGE_IO_ERROR"
  | "MEMORY_ENVELOPE_ERROR"
  | "SESSION_INTEGRITY_ERROR"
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
  readonly validationError?: ValidationError;
  readonly fowErrorCode?: FowErrorCode;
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

export type ProviderKind = "openai_compatible" | "anthropic" | "gemini" | "mock";

/** Strictly runtime-only provider endpoint config (CINV-3; never persisted to saves/replays/scenarios). */
export interface ProviderProfileConfig {
  readonly providerId: string;
  readonly kind: ProviderKind;
  readonly baseUrl: string;
  readonly defaultModel: string;
  readonly roleModels?: Readonly<Partial<Record<RoleArchetype, string>>>;
  readonly apiKey?: string; // ephemeral memory only; never serialized
  readonly apiKeyEnv?: string; // Node CLI only: /^[A-Za-z_][A-Za-z0-9_]*$/; rejected in browser mode
  readonly extraHeaders?: Readonly<Record<string, string>>; // redacted if outside non-secret allowlist
  readonly maxTokensField?: "max_completion_tokens" | "max_tokens"; // openai_compatible only (default "max_completion_tokens")
  readonly apiVersion?: string; // anthropic only (default "2026-10-21"; e.g. "2023-06-01" legacy override)
  readonly maxConcurrency?: number;
  readonly callTimeoutMs?: number; // bounded to 1..=MAX_CALL_TIMEOUT_MS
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
  readonly proxyUrl?: string; // browser mode only: "/api/llm/proxy" or "http://127.0.0.1:<1024..=65535>/api/llm/proxy"
}
```

Strict configuration validation rules (fail closed with `INCOMPATIBLE_CONFIG_VERSION`, `INVALID_CONFIGURATION`, or `TRANSPORT_SECURITY_VIOLATION`):
* Unknown keys at top-level or nested config objects fail closed (strict allowlist validation).
* `config_version !== CONFIG_VERSION` fails immediately with `INCOMPATIBLE_CONFIG_VERSION` (zero migration fallback).
* Every `ProviderProfileConfig.baseUrl` (for non-`mock` providers) must pass `validateOutboundUrl` (§2.3.2). `proxyUrl`, when present, must equal relative `"/api/llm/proxy"` or canonical `"http://127.0.0.1:<port>/api/llm/proxy"` with explicit port in `1024..=65535` and zero `userinfo`, query, or fragment.
* `apiKeyEnv`, when present, must match `/^[A-Za-z_][A-Za-z0-9_]*$/`; the Node CLI config loader resolves it strictly in memory into `apiKey`, whereas browser validation rejects `apiKeyEnv` with `INVALID_CONFIGURATION`.
* Per-`ProviderKind` credential presence: `apiKey` is optional for `"mock"` and loopback `"openai_compatible"`, and required (via `apiKey`, Node-resolved `apiKeyEnv`, or an auth-bearing header in `extraHeaders`) for non-loopback `"openai_compatible"`, `"anthropic"`, and `"gemini"`.
* Numeric and relational bounds: `callTimeoutMs` (and `maxOutputTokensByRole` values) are positive integers with `1 <= callTimeoutMs <= MAX_CALL_TIMEOUT_MS`; `limits` must satisfy `maxLlmMajorPowers >= 1`, `1 <= maxTheatersPerPower <= MAX_THEATERS_PER_POWER`, `1 <= maxStaffStages <= MAX_STAFF_STAGES`, `1 <= powerTurnTimeoutMs <= roundTimeoutMs`, `1 <= powerTokenBudget <= roundTokenBudget`, `maxSemanticRetries >= 0`, `maxTransportRetries >= 0`, `retryAfterCapMs >= 0`, `outageConsecutiveFailures >= 1`, and `0 <= benchmarkMaxFallbackRate <= 1`.
* Every `powerProviderMap` entry must reference a declared provider; `Object.keys(powerProviderMap).length` must not exceed `maxLlmMajorPowers`.

#### 2.2.4 Isomorphic Core Interfaces, External Import Origins & Entrypoint Schemas

External DTOs and constants imported by `@open-hex/llm-orchestrator` originate strictly from two upstream workspace packages (with `FallbackPolicyMode` re-exported from `@open-hex/protocol-types`):

| Upstream Package | Imported Types & Symbols |
| :--- | :--- |
| `@open-hex/protocol-types` | `PROTOCOL_ABI_VERSION`, `ApplyActionWireResult`, `CombatReportLog`, `CommandNodeId`, `DigestHex`, `EndTurnWireResult`, `EngineStateSummary`, `FallbackPolicyMode`, `FowErrorCode`, `FowView`, `MajorPowerId`, `MatchSeedHex`, `MemoryEnvelope`, `PlayableSide`, `RoleArchetype`, `RoleId`, `RoleTopology`, `ScenarioLoadSource`, `SideId`, `Stage2aDeltaSummary`, `StageId`, `TacticalExecuteRequest`, `TacticalExecuteResponse`, `TheaterFowSlice`, `TheaterPlanBundle`, `TurnAction`, `TurnEventLog`, `ValidationError` |
| `@open-hex/agent-prompts-and-memory` | `IntelMemoryBank`, `IntelligenceOfficeOutput`, `JsonSchemaObject`, `MemoryCompactionConfig`, `PromptBudgetConfig`, `ResolvedStaffCyclePlan`, `RetryErrorFeedback`, `RetryErrorItem`, `ScopedTheaterSectorBrief`, `Stage2ActionPartition`, `StandingDirectivesSnapshot`, `StrategicMemoryBank`, `StrategicMemoryNoteInput`, `TheaterOperationalOutput`, `TheaterStaffReportOutput`, `TranslatedStage2Output`, plus pure prompt/parser/memory functions (`resolveStaffCyclePlan`, `build*Prompt`, `parse*`, `syncIntelSightingsFromFowView`, `apply*MemoryUpdate`, `synthesizeFallbackStandingDirectives`, `sealMemoryEnvelope`, `unsealMemoryEnvelope`) |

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
  validateAction(
    action: TurnAction
  ): Promise<OrchestratorResult<{ readonly valid: true } | { readonly valid: false; readonly validationError: ValidationError }>>;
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

export type TheaterFallbackResolution =
  | { readonly kind: "generated_plan"; readonly plan: TheaterPlanBundle }
  | {
      readonly kind: "policy_mode";
      readonly plan: null;
      readonly fallbackMode: FallbackPolicyMode;
      readonly priorPlan: TheaterPlanBundle | null;
    };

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
    readonly strategicBank: StrategicMemoryBank;
    readonly cause: FallbackCause;
    readonly reasonSummary: string;
  }): Promise<OrchestratorResult<{
    readonly additionalStage2Actions: readonly TurnAction[];
    readonly standingDirectives: StandingDirectivesSnapshot;
  }>>;
  resolveTheaterFallbackPlan(input: {
    readonly sideId: SideId;
    readonly majorPowerId: MajorPowerId;
    readonly roleId: RoleId;
    readonly theaterCommandId: CommandNodeId;
    readonly turn: number;
    readonly matchSeed: MatchSeedHex;
    readonly roleTopology: RoleTopology;
    readonly fowView: FowView;
    readonly theaterSlice: TheaterFowSlice;
    readonly standingDirectives: StandingDirectivesSnapshot;
    readonly priorPlan: TheaterPlanBundle | null;
    readonly cause: FallbackCause;
  }): Promise<OrchestratorResult<TheaterFallbackResolution>>;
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

/** CINV-3-scrubbed, faction-scoped dispatch payload for Cut 12 saves and Cut 16 Staff Dispatch Inspector. */
export type StaffDispatchEntry =
  | {
      readonly kind: "stage1_report";
      readonly correlation: CorrelationContext;
      readonly theaterCommandId: CommandNodeId;
      readonly status: "succeeded" | "fallback";
      readonly report: TheaterStaffReportOutput | null;
      readonly redactedSummary: string;
    }
  | {
      readonly kind: "stage2_strategic";
      readonly correlation: CorrelationContext;
      readonly archetype: "intelligence_office" | "civilian_leadership" | "high_command";
      readonly status: "succeeded" | "fallback";
      readonly redactedSummary: string;
      readonly committedActionsCount: number;
      readonly strategicNotes: readonly StrategicMemoryNoteInput[];
    }
  | {
      readonly kind: "stage3_operational";
      readonly correlation: CorrelationContext;
      readonly theaterCommandId: CommandNodeId;
      readonly status: "succeeded" | "fallback";
      readonly redactedSummary: string;
      readonly appliedActionsCount: number;
    };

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
  readonly matchEnded: boolean;
  readonly committedStage2Actions: readonly TurnAction[];
  readonly committedStage3Actions: readonly TurnAction[];
  readonly tacticalResponses: readonly TacticalExecuteResponse[];
  readonly dispatches: readonly RoleDispatchRecord[];
  readonly staffDispatches: readonly StaffDispatchEntry[];
  readonly fallbackSummary: FallbackTelemetrySummary;
  readonly updatedMemory: PowerTurnMemoryState;
  readonly endTurnResult: EndTurnWireResult | null;
}

/** Secret extraction context for CINV-3/RSK-129 redaction across logs, errors, and dispatches. */
export interface SecretScrubContext {
  readonly apiKeys?: readonly string[];
  readonly headers?: Readonly<Record<string, string>>;
  readonly urls?: readonly string[];
}

export interface HttpTransportOptions {
  readonly fetchFn?: typeof fetch;
  readonly proxyUrl?: string;
  readonly maxResponseBytes?: number;
  readonly defaultCallTimeoutMs?: number;
  readonly maxTransportRetries?: number;
  readonly retryAfterCapMs?: number;
  readonly jitterFn?: (attempt: number, baseDelayMs: number) => number;
  readonly sleepFn?: (ms: number, signal: AbortSignal) => Promise<void>;
  readonly scrubContext?: SecretScrubContext;
}

export type MockProviderHandler = (
  request: LlmCallRequest
) => Promise<OrchestratorResult<LlmCallResponse>> | OrchestratorResult<LlmCallResponse>;

/** Typed POST /api/llm/proxy wire schemas (proxy-originated errors carry X-OpenHex-Proxy-Error: 1). */
export interface ProxyLlmRequest {
  readonly targetUrl: string;
  readonly headers: Readonly<Record<string, string>>;
  readonly body: unknown;
  readonly correlation: CorrelationContext;
  readonly timeoutMs?: number;
}

export interface ProxyLlmResponse {
  readonly status: number;
  readonly headers: Readonly<Record<string, string>>; // allowlisted: content-type, retry-after, x-request-id, request-id
  readonly bodyText: string;
}

export interface ProxyErrorResponse {
  readonly error: OrchestratorError;
  readonly correlation?: CorrelationContext;
}

/** Cut-5-aligned optional Cut 14 @open-hex/wasm-bridge module & instance contracts. */
export interface WasmBridgeInstance {
  abiVersion(): string;
  handleRequest(requestJson: string): string;
  free(): void;
}

export interface WasmBridgeModule {
  initWasm(options?: { readonly forceFreshInstance?: boolean }): Promise<WasmBridgeInstance>;
}

export interface WasmTransportOptions {
  readonly wasmModule?: WasmBridgeModule;
  readonly storage?: StorageAdapter;
  readonly packScenarioDir?: (scenarioDir: string) => Promise<OrchestratorResult<Uint8Array>>;
  readonly restoreSession?: (
    freshTransport: EngineTransport,
    storage?: StorageAdapter
  ) => Promise<OrchestratorResult<EngineStateSummary>>;
}

export interface RunMajorPowerTurnInput {
  readonly matchId: string;
  readonly matchSeed: MatchSeedHex;
  readonly config: RuntimeOrchestratorConfig;
  readonly transport: EngineTransport;
  readonly providers: Readonly<Record<string, LlmProviderAdapter>>;
  readonly memoryState?: PowerTurnMemoryState;
  readonly fallbackPolicy?: FallbackPolicy;
  readonly fallbackOnly?: boolean;
  readonly roundRemainingMs?: number;
  readonly roundRemainingTokens?: number;
  readonly signal?: AbortSignal;
  readonly onTelemetry?: (record: RoleDispatchRecord) => void;
}

export interface RunMatchLoopInput {
  readonly matchId: string;
  readonly matchSeed: MatchSeedHex;
  readonly maxPowerTurns: number; // sequential Major Power turns executed across rounds
  readonly config: RuntimeOrchestratorConfig;
  readonly transport: EngineTransport;
  readonly providers: Readonly<Record<string, LlmProviderAdapter>>;
  readonly initialMemoryByPower?: Readonly<Record<MajorPowerId, PowerTurnMemoryState>>;
  readonly fallbackPolicy?: FallbackPolicy;
  readonly fallbackOnlyPowers?: Readonly<Record<MajorPowerId, boolean>>;
  readonly signal?: AbortSignal;
  readonly onTurnComplete?: (outcome: PowerTurnOutcome) => Promise<void> | void;
  readonly onTelemetry?: (record: RoleDispatchRecord) => void;
}

export interface MatchRunOutcome {
  readonly matchId: string;
  readonly turnsCompleted: number;
  readonly victor: PlayableSide | null;
  readonly finalStateSummary: EngineStateSummary;
  readonly turnOutcomes: readonly PowerTurnOutcome[];
  readonly memoryByPower: Readonly<Record<MajorPowerId, PowerTurnMemoryState>>;
  readonly aggregateFallbackSummary: FallbackTelemetrySummary;
}

export interface StdioTransportOptions {
  readonly engineBin?: string;
  readonly env?: Readonly<Record<string, string | undefined>>;
  readonly workspaceRoot?: string;
  readonly startupTimeoutMs?: number;
  readonly requestTimeoutMs?: number;
}

export interface LocalLauncherOptions {
  readonly host?: string; // must equal DEFAULT_LAUNCHER_HOST ("127.0.0.1")
  readonly port?: number; // 1024..=65535, default DEFAULT_LAUNCHER_PORT (41731)
  readonly webDistDir?: string;
  readonly scenarioDir?: string;
  readonly scenarioArchivePath?: string;
  readonly callTimeoutMs?: number; // 1..=MAX_CALL_TIMEOUT_MS
  readonly proxyMaxRequestBytes?: number;
  readonly proxyMaxResponseBytes?: number;
  readonly fetchFn?: typeof fetch;
}

export interface LocalLauncherHandle {
  readonly url: string;
  readonly port: number;
  close(): Promise<void>;
}

export interface CliRuntimeIo {
  readonly stdout: (line: string) => void;
  readonly stderr: (line: string) => void;
  readonly env?: Readonly<Record<string, string | undefined>>;
  readonly cwd?: string;
  readonly signal?: AbortSignal;
}

export type CliReplayStreamEntry =
  | { readonly kind: "action"; readonly action: TurnAction }
  | { readonly kind: "end_turn" };

/** Fail-closed Cut 7 JSON CLI session schema (rejects unknown keys and CINV-3 credential keys). */
export interface CliSessionFile {
  readonly session_version: "1.0";
  readonly protocol_abi_version: string;
  readonly scenario_bundle_hash: DigestHex;
  readonly scenarioSource: ScenarioLoadSource;
  readonly matchSeed: MatchSeedHex;
  readonly hasUncommittedHumanActions: boolean;
  readonly replayStream: readonly CliReplayStreamEntry[];
  readonly stateHashes: readonly DigestHex[];
  readonly sealedMemories: Readonly<Record<MajorPowerId, PowerTurnMemoryState>>;
  readonly priorTheaterPlans: Readonly<Record<MajorPowerId, Readonly<Record<CommandNodeId, TheaterPlanBundle>>>>;
  readonly dispatches: readonly StaffDispatchEntry[];
  readonly telemetry: readonly RoleDispatchRecord[];
}
```

Public browser-safe coordinator entrypoints (`@open-hex/llm-orchestrator`):
* `validateRuntimeConfig(rawConfig: unknown): OrchestratorResult<RuntimeOrchestratorConfig>`
* `createDefaultFallbackPolicy(mode?: FallbackPolicyMode): FallbackPolicy`
* `createHttpProviderAdapter(profile: ProviderProfileConfig, options?: HttpTransportOptions): OrchestratorResult<LlmProviderAdapter>`
* `createMockProviderAdapter(handler: MockProviderHandler, profile?: Partial<ProviderProfileConfig>): LlmProviderAdapter`
* `createWasmEngineTransport(options: WasmTransportOptions): Promise<OrchestratorResult<EngineTransport>>`
* `scrubSecrets(text: string, secretContext: SecretScrubContext): string`
* `validateOutboundUrl(rawUrl: string): OrchestratorResult<{ readonly canonicalUrl: string; readonly isLoopback: boolean }>`
* `runMajorPowerTurn(input: RunMajorPowerTurnInput): Promise<OrchestratorResult<PowerTurnOutcome>>`
* `runMatchLoop(input: RunMatchLoopInput): Promise<OrchestratorResult<MatchRunOutcome>>`

Public Node-only entrypoints (`@open-hex/llm-orchestrator/node`):
* `resolveStdioHostBinary(options?: { readonly engineBin?: string; readonly env?: Readonly<Record<string, string | undefined>>; readonly workspaceRoot?: string }): OrchestratorResult<string>`
* `createStdioEngineTransport(options: StdioTransportOptions): Promise<OrchestratorResult<EngineTransport>>`
* `createNodeFsStorageAdapter(rootDir: string): OrchestratorResult<StorageAdapter>`
* `packScenarioDirToOpenHexBytes(scenarioDir: string): Promise<OrchestratorResult<Uint8Array>>`
* `startLocalLauncherServer(options: LocalLauncherOptions): Promise<OrchestratorResult<LocalLauncherHandle>>`
* `runCli(argv: readonly string[], io?: CliRuntimeIo): Promise<number>`

### 2.3 Behavioral Rules & Operational Semantics

#### 2.3.1 Topology-Generic Turn Flow, Stage 2 Forward-Only Commits & Barriered Stage 3

For each active `MajorPower` turn managed by `runMajorPowerTurn` (with `FallbackPolicy` precedence: explicit `RunMajorPowerTurnInput.fallbackPolicy` overrides `RuntimeOrchestratorConfig.fallbackMode`, which otherwise configures `createDefaultFallbackPolicy(config.fallbackMode ?? "hold")`):
1. **Pre-Flight, `CINV-2` Taint Guard & Unconditional Sightings Sync (`RSK-092`):**
   * Verify `EngineTransport.abiVersion()` matches `PROTOCOL_ABI_VERSION` on session startup.
   * Fetch `stateSummary = getStateSummary()`, `turnStartFow = getFowView(sideId)`, and `turnLogs = getTurnLogs(sideId)`.
   * Validate `roleTopology` via Cut 6 `resolveStaffCyclePlan(roleTopology, majorPowerId, partition)` (grouping `ResolvedStaffCyclePlan.stages` strictly by monotonic phase `"report" -> "strategic" -> "operational"`, with the 4-wave `Stage 1 -> Wave 2a Intel+Civilian -> Wave 2b High Command -> Stage 3` cycle serving only as the illustrative default) and enforce runtime ceilings (`maxTheatersPerPower`, `maxStaffStages`).
   * Unseal prior `intelEnvelope` and `strategicEnvelope` via Cut 6 `unsealMemoryEnvelope`: any digest, schema, or `memory_schema_version` failure aborts fail-closed with `MEMORY_ENVELOPE_ERROR` (never silently wiping to empty banks). **Unconditionally** run `syncIntelSightingsFromFowView(intelBank, turnStartFow, memoryCompaction)` so report and strategic seats always see current code-tracked sightings.
   * Any Cut 6 `TAINTED_GROUND_TRUTH_FIELD`, `CROSS_FACTION_ISOLATION_VIOLATION`, or `MEMORY_SCOPE_MISMATCH` error raised on engine or storage inputs immediately aborts `runMajorPowerTurn` with `CINV2_ISOLATION_VIOLATION` prior to any LLM call (reserving semantic retries and fallback strictly for `parse*` errors on untrusted LLM outputs).
   * Snapshot `committedAnalyticalLayer = intelBank.analytical` and `committedStrategicBank = strategicBank` so any strategic/report failure discards ONLY uncommitted LLM deltas while retaining `intelBank.sightings` (`RSK-053`).
   * Separate **LLM timeout/budget `AbortController`s** (bounded by `min(remainingRoundMs, powerTurnTimeoutMs)` minus reserved Stage 3 barrier headroom `min(STAGE3_MIN_RESERVE_MS, floor(powerTurnTimeoutMs * 0.25))` for Stages 1–2) from **external caller cancellation (`input.signal`)**: LLM timeouts/budgets always transition cleanly through `FallbackPolicy` + `endTurn()`, whereas external caller cancellation completes via zero-LLM fallback if Stage 2 already committed, or poisons the session for checkpoint reload before returning `ABORTED`.
2. **Report Waves (`phase: "report"`, sequential waves; parallel theater seats within each wave):**
   * For each `"report"` wave, dispatch theater seats concurrently (subject to provider concurrency semaphore and LLM `AbortSignal`) using `getTheaterFowSlice` (fallback `turnStartFow`) and Cut 6 `buildReportPrompt`.
   * Parse responses via `parseTheaterStaffReport` (retrying up to `N_max` times with tail-appended `RetryErrorFeedback`). If a report seat fails after retries, record fallback telemetry and continue; if a turn-level abort/outage/budget/terminal failure trips, enter unrecoverable Stage 1/2 fallback (skipping remaining LLM calls).
3. **Strategic Waves (`phase: "strategic"`, sequential waves; deterministic seat order within each wave):**
   * Call `transport.beginStage2()` **once** before strategic execution (even on `0`-strategic-wave topologies so Rust `TurnExecutionStage` advances cleanly into Stage 3 via `finishStage2()`).
   * Within every `"strategic"` wave:
     * **Read-only `intelligence_office` seats run first:** Assemble via `buildIntelligencePrompt` (passing current-turn `priorStage2Delta` if any earlier strategic wave committed actions) and parse via `parseIntelligenceOfficeOutput` (zero `TurnAction`s), staging `applyIntelligenceAnalyticalUpdate` in memory and forwarding current-turn `intelligenceOutput` to same-wave and later strategic seats. On `intelligence_office` failure, discard only uncommitted analytical delta (preserving sightings), record fallback telemetry, and degrade non-fatally unless a turn-level abort/outage/budget tripped.
     * **Action-emitting seats (`civilian_leadership`, `high_command`) execute strictly serialized in canonical `roleId ASC` order** (eliminating intra-wave token/budget races) using `buildCivilianLeadershipPrompt` / `buildHighCommandPrompt` and `parseAndTranslateStage2Output`:
       * **Option A — Two-Phase Read-Only Batch Pre-Validation (`REV-004`):** Pre-validate every translated `TurnAction` in the role's batch read-only via `transport.validateAction(action)` (`Stage2ValidationView` lives inside Rust behind `validateAction` between `beginStage2()` and `finishStage2()` with zero map reveals) **before** calling `applyAction` on any action—keeping semantic validation retries 100% zero-mutation and KV-cache-preserving (`RetryErrorFeedback` constructed strictly from `ValidationError.code` and non-reflecting field path). Once the batch pre-validates, commit actions sequentially forward-only via `transport.applyAction(action)`; if a cumulative inter-action conflict occurs on trailing action `k > 0`, skip/degrade the conflicting trailing action(s) forward-only with redacted telemetry without re-invoking the prompt or reflecting raw `applyAction` text into retries (`RSK-106`).
       * Stage `strategicNotes` from both `civilian_leadership` and `high_command` (plus `standing_directives` from `high_command`) into `strategicBank` via `applyStrategicMemoryUpdate`.
   * After any strategic wave committing `>= 1` action, call `transport.getStage2DeltaSummary()` (zero mid-Stage-2 `FowView` projection) and pass as `priorStage2Delta` to subsequent strategic waves.
   * On sparse `REV-092` topologies lacking a `high_command` seat, carry forward prior-turn `standingDirectives` (or synthesize defensive directives on Turn 1 via `synthesizeFallbackStandingDirectives`) without triggering fallback.
   * **Unrecoverable Stage 1/2 Failure Handling (`CINV-4`, `CINV-7`):** On action-emitting strategic seat exhaustion or any turn-level `OUTAGE_SHORT_CIRCUIT`, `BUDGET_EXCEEDED`, `timeout`, `PROVIDER_TERMINAL_ERROR`, or `fallback_only_mode`, keep already-committed Stage 2 actions forward-only, discard uncommitted `intelBank.analytical` and `strategicBank` deltas, invoke `fallbackPolicy.resolveStrategicFallback({ ..., strategicBank, ... })`, validate each returned `additionalStage2Actions` entry via `validateAction` before `applyAction`, update `strategicBank`, and mark the turn to **bypass all Stage 3 LLM calls**.
   * **Stage 2 Commit Boundary & Mid-Turn Victory Guard:** Every non-fatal turn path after `beginStage2()` MUST call `transport.finishStage2()` **exactly once** before Stage 3 (unless a Stage 2 commit already set `victor !== null` / `fowErrorCode === "MATCH_ENDED"`, in which case skip `getStage2DeltaSummary`/`finishStage2`/Stage 3/`endTurn` and proceed straight to Step 5 terminal victory sealing). If a fatal abort prevents `finishStage2()`, poison the engine session so no subsequent calls execute on wedged Stage 2 state.
4. **Operational Waves (`phase: "operational"`, parallel LLM generation -> barrier -> canonical sequential execution):**
   * If unrecoverable Stage 1/2 failure or `fallback_only_mode` is active, bypass all Stage 3 LLM calls and resolve every active theater seat via `fallbackPolicy.resolveTheaterFallbackPlan(...)`.
   * Otherwise, assemble prompts via `buildOperationalPrompt` (consuming post-Stage-2 `TheaterFowSlice`/`FowView`, `standingDirectives`, and scoped `sectorBrief`), dispatch all active theater seats in parallel under the provider semaphore and Stage 3 LLM `AbortController` barrier, parse/subtree-validate via `parseAndValidateTheaterOperationalOutput`, and resolve any failed/timed-out/invalid seat via `fallbackPolicy.resolveTheaterFallbackPlan(...)` (producing either `{ kind: "generated_plan", plan }` or `{ kind: "policy_mode", plan: null, fallbackMode, priorPlan }`).
   * Iterate all active theater seats in strict canonical `(major_power_id ASC, role_id ASC)` order and invoke `transport.executeTheaterPlan(...)` live unit-by-unit (zero Stage 3 rollback past FoW reveals; `RSK-066`), updating `priorTheaterPlans[theater_command_id]` for each valid LLM/generated plan. If a committed Stage 3 execution sets `victor !== null` / `MATCH_ENDED`, halt remaining theaters cleanly as terminal victory.
5. **Post-Turn Sightings Sync, Sealing & `endTurn` (`RSK-073`, `RSK-092`):**
   * Fetch committed `FowView` via `transport.getFowView(sideId)` **before** calling `transport.endTurn()` (capturing transient reveals before Side-end clearing).
   * Unconditionally run `syncIntelSightingsFromFowView(intelBank, postStage3Fow, memoryCompaction)` and seal both banks via `sealMemoryEnvelope`.
   * If mid-turn victory occurred (`victor !== null` / `MATCH_ENDED`), skip `transport.endTurn()` and return `PowerTurnOutcome` with `matchEnded: true` and `endTurnResult: null`; otherwise call `transport.endTurn()` and return `PowerTurnOutcome` (`matchEnded: victor !== null`, `dispatches`, `CINV-3`-scrubbed `staffDispatches`, `fallbackSummary`, `updatedMemory`, `endTurnResult`).

#### 2.3.2 Shared Provider Transport, Loopback GPU Rules, Retries & Secret Scrubbing

* **Provider REST Wire Mapping** (`UNVERIFIED_LIVE_ASSUMPTION` for live upstream responses — verified offline against deterministic mock HTTP servers):
  * `openai_compatible` (OpenAI, Ollama/vLLM, and other OpenAI-compatible servers): `POST <baseUrl>/chat/completions` (optional `Authorization: Bearer <apiKey>`, `response_format: { type: "json_schema", json_schema: { name, strict: true, schema } }`, `max_completion_tokens` or `max_tokens` per `maxTokensField`, system message = `staticPrefix`, user message = `dynamicContext`).
  * `anthropic`: `POST <baseUrl>/messages` (`Authorization: Bearer <apiKey>`, `anthropic-version: profile.apiVersion ?? "2026-10-21"`, `max_tokens`, `system: [{ type: "text", text: staticPrefix, cache_control: { type: "ephemeral" } }]`, `messages: [{ role: "user", content: dynamicContext }]`, `output_config: { format: { type: "json_schema", schema } }`; legacy sampling parameters omitted).
  * `gemini`: `POST <baseUrl>/models/<encodeURIComponent(model)>:generateContent` (caller-configured `baseUrl` such as `https://generativelanguage.googleapis.com/v1beta` or `/v1`; validate `model` as non-empty and free of `/`, `\`, `?`, `#`, `..`, and control characters prior to `encodeURIComponent(model)`), `x-goog-api-key: <apiKey>`, request body `{ systemInstruction: { parts: [{ text: staticPrefix }] }, contents: [{ role: "user", parts: [{ text: dynamicContext }] }], generationConfig: { responseMimeType: "application/json", responseJsonSchema: providerOutputSchema, maxOutputTokens } }`; parses `candidates[0].content.parts` text and `usageMetadata` (`promptTokenCount`, `candidatesTokenCount`, `cachedContentTokenCount`), mapping safety, recitation, prohibited-content, and `promptFeedback.blockReason` refusals to `PROVIDER_REFUSAL`.
  * `mock`: Deterministic in-memory adapter requiring zero network I/O.
  * **Proxy Mode Switch:** When `HttpTransportOptions.proxyUrl` (or `RuntimeOrchestratorConfig.proxyUrl`) is configured in browser mode, `createHttpProviderAdapter` wraps the outbound `targetUrl`, auth/custom headers, JSON body, and `CorrelationContext` into a `ProxyLlmRequest` posted to `proxyUrl` alongside the 6 `X-OpenHex-Correlation-*` headers, inspecting `X-OpenHex-Proxy-Error: 1` to distinguish proxy-originated errors (`403`/`413`/`502`) from upstream LLM HTTP responses.
* **Loopback GPU Protection (`RSK-041`, `RSK-089`):** Whenever `validateOutboundUrl(profile.baseUrl).isLoopback === true`, clamp effective concurrency strictly to `LOOPBACK_CONCURRENCY` AND ignore `profile.roleModels` tiering overrides (always sending `profile.defaultModel`).
* **Shared URL, Streaming Byte-Cap & Secret Scrubbing Policy (`RSK-054`, `RSK-093`, `RSK-129`, `RSK-138`):**
  * `validateOutboundUrl` permits strictly `https:` on non-loopback hosts and `http:` strictly on canonical `127.0.0.1`, `[::1]`, or `localhost`, normalizes trailing slashes, and fails closed with `TRANSPORT_SECURITY_VIOLATION` on any other scheme, any URL `userinfo`, or any query/fragment on `baseUrl` (running `scrubSecrets` before error formatting).
  * All outbound `fetch` calls pass `redirect: "manual"`, reject any `3xx` redirect without forwarding auth headers, enforce `callTimeoutMs <= MAX_CALL_TIMEOUT_MS`, and enforce incremental streaming byte counters against `DEFAULT_PROXY_MAX_RESPONSE_BYTES` uniformly across proxy, CLI, and browser transports.
  * `scrubSecrets(text, secretContext)` extracts raw + scheme-stripped (`Bearer`/`Basic`/`Token`) + URL-encoded/decoded + JSON-escaped variants from all configured `apiKeys`, URL `userinfo`, secret query params (`key`, `api_key`, `apikey`, `token`, `access_token`, `secret`), and all outbound headers outside the small non-secret allowlist (`content-type`, `accept`, `anthropic-version`, `user-agent`, `x-openhex-correlation-*`)—retaining `x-api-key` and `x-goog-api-key` coverage—and replaces non-empty tokens longest-first with `"[REDACTED]"` across error bodies, redirects, telemetry, UI errors, proxy responses, and `.jsonl` logs.
* **3-State Circuit Breaker, Atomic Token Budgeting & Retry Policy (`RSK-139`):**
  * **3-State Outage Circuit Breaker (per `providerId`):** `CLOSED -> OPEN` after `outageConsecutiveFailures` transport-exhausted failures; transitions `OPEN -> HALF_OPEN` at the next `MajorPower` turn boundary allowing 1 serialized probe call (resetting to `CLOSED` on success, or re-opening to `OPEN` for the remainder of that turn on failure).
  * **Atomic Token Reservation:** Before dispatching any call, atomically reserve `estimatedInputTokens + maxOutputTokens` against both `powerTokenBudget` and `roundTokenBudget`, reconciling post-call with actual `usage` or deterministic `Math.ceil(utf8Bytes / 4)` fallback when `usage` is omitted or zero.
  * **Separated Retries & Signals:** Per-attempt timeout `AbortController`s remain separate from outer `AbortSignal` (never retrying when the outer signal aborts); backoff sleeps are abort-aware. Transient statuses `{408, 429, 500, 502, 503, 504}` and attempt-timeout/network errors retry up to `maxTransportRetries` honoring numeric or HTTP-date `Retry-After` clamped to `[0, retryAfterCapMs]`; all other non-2xx statuses and `finishReason: "refusal"` fail closed immediately to `FallbackPolicy`.

#### 2.3.3 Node `127.0.0.1` Launcher, On-the-Fly `.openhex` Zip Packer & Same-Origin Proxy

* **Deterministic Binding (`RSK-140`):** Bind strictly to `DEFAULT_LAUNCHER_HOST:<port>` (`--port` constrained to `1024..=65535`, default `DEFAULT_LAUNCHER_PORT`). On `EADDRINUSE`, fail fast with `LAUNCHER_BIND_FAILED` (CLI exit code `4`).
* **Uniform `Host` & `POST /api/llm/proxy` Security (`RSK-091`):**
  * Every HTTP route rejects requests whose `Host` header does not exactly equal `127.0.0.1:<boundPort>` (`403`, JSON `{ error: { code: "PROXY_ORIGIN_FORBIDDEN", ... } }`).
  * `POST /api/llm/proxy` requires `Origin === "http://127.0.0.1:<boundPort>"` (failing closed on missing/`"null"` `Origin`), rejects any `Sec-Fetch-Site` other than `"same-origin"` when present, emits zero wildcard CORS headers, and returns `405` on non-`POST` methods.
  * Parses typed `ProxyLlmRequest`, validates `targetUrl` via `validateOutboundUrl` and enforces `POST`-only upstream dispatch, strips browser-ambient headers (`Host`, `Origin`, `Referer`, `Cookie`, `Sec-Fetch-*`, hop-by-hop) and the 6 `X-OpenHex-Correlation-*` headers (`X-OpenHex-Correlation-Match-Id`, `X-OpenHex-Correlation-Turn-Seq`, `X-OpenHex-Correlation-Major-Power-Id`, `X-OpenHex-Correlation-Stage-Id`, `X-OpenHex-Correlation-Role-Id`, `X-OpenHex-Correlation-Attempt` — pinned strictly to browser<->proxy and local logs), allowlists only safe upstream response headers (`content-type`, `retry-after`, `x-request-id`, `request-id`), and returns `ProxyLlmResponse` or `ProxyErrorResponse` tagged with `X-OpenHex-Proxy-Error: 1`.
* **Static Asset Serving & Canonical Containment (`RSK-038`, `RSK-091`):**
  * If `--web-dist` is omitted and the default `packages/web-client/dist` directory does not yet exist (e.g., Cut 7 standalone runs), serve `404` on static routes without failing launcher startup; if an explicit `--web-dist <dir>` is missing, fail fast with exit code `2`.
  * Wrap `decodeURIComponent` in `try/catch` (`400`), reject `\0`, `\`, and `..` before and after decoding, verify canonical `fs.realpathSync` containment via `path.relative(realRoot, realTarget)` (rejecting `..` or `path.isAbsolute` escapes with `403`), map `ENOENT` to `404`, return `405` on non-`GET`/`HEAD`, and serve `.wasm` with `Content-Type: application/wasm` (plus `.js`/`.mjs`, `.html`, `.css`, `.json`, `.png`).
* **Unified `.openhex` Scenario Endpoint (`GET /api/scenario.openhex`, `RSK-128`):**
  * When launched with `--scenario-archive <file.openhex>`, validate pre-stream that the target is a regular non-symlink file with ZIP `PK\x03\x04` header within Cut 1's `256 MiB` cap before streaming `Content-Type: application/octet-stream` (returning `405` on non-`GET`/`HEAD`).
  * When launched with `--scenario-dir <dir>` (or default `scenarios/europe_atlantic`), `packScenarioDirToOpenHexBytes` walks via `lstat` rejecting **all** symlinks, literal backslashes, and NULs (matching Cut 1 `scenario_schema`), enforces Cut 1 archive caps (`10_000` entries, `16 MiB` per file, `256 MiB` total), sets ZIP UTF-8 EFS flag `0x0800`, emits Store/Deflate ZIP bytes via `node:zlib` with forward-slash `/` paths, zero `./` prefixes, zero directory entries, and canonical code-point order, and coalesces/caches concurrent `/api/scenario.openhex` requests.
* **Proxy Abort, `http.Server` Timeout Ordering & Streaming Byte Caps (`RSK-138`):**
  * Configure `http.Server` with `keepAliveTimeout = 5_000` ms, `headersTimeout = 10_000` ms (`headersTimeout > keepAliveTimeout`), and `requestTimeout = callTimeoutMs + 10_000` ms.
  * Bind a server-side per-request timeout `AbortSignal` alongside client `req`/`res` `close` events to cancel upstream `fetch` immediately on disconnect or timeout.
  * Enforce incremental streaming byte counters on incoming proxy request chunks (returning `413` + `X-OpenHex-Proxy-Error: 1` and destroying the stream regardless of `Transfer-Encoding`) and on upstream response streams (`502` + `X-OpenHex-Proxy-Error: 1`), scrubbing all secrets via §2.3.2.

#### 2.3.4 Node `StdioEngineTransport`, Browser-Safe `WasmEngineTransport` & Atomic `NodeFsStorageAdapter`

* **Binary Resolution (`RSK-144`):** `resolveStdioHostBinary` checks: (1) explicit `engineBin` / `--engine-bin`, (2) `OPEN_HEX_ENGINE_BIN`, (3) workspace `target/release/open-hex-stdio-host[.exe]`, (4) workspace `target/debug/open-hex-stdio-host[.exe]`. `StdioEngineTransport` and CLI prefer `"directory_path"` for unpacked scenario directories to avoid `MAX_OPENHEX_BASE64_DECODED_BYTES` (`23 MiB`) base64 framing overhead inside `MAX_STDIO_LINE_BYTES` (`32 MiB`).
* **Framing, Fail-Closed Poisoning & Orphan Cleanup (`RSK-131`):**
  * Serialized one-request-in-flight queue framing stdout incrementally on raw `Buffer` bytes (rejecting `> MAX_STDIO_LINE_BYTES` before UTF-8 decode), handling `child.stdin` `drain` backpressure and `EPIPE`, and continuously draining `child.stderr` into a bounded `4 KiB` scrubbed tail buffer.
  * Enforce `startupTimeoutMs` on initial `abi_version` handshake (`=== PROTOCOL_ABI_VERSION`; `RSK-126`) and `requestTimeoutMs` per request.
  * **Fail-Closed Poisoning:** On any `ENGINE_TIMEOUT`, `MAX_STDIO_LINE_BYTES` overflow, malformed UTF-8/JSON, or unexpected exit, immediately kill the child and permanently poison/close the transport so desynchronized pipes never corrupt later calls.
  * **Orphan Cleanup:** Restrict `process.on("exit")` strictly to synchronous `child.kill()`; perform graceful `{ "op": "shutdown" }` + grace timeout + `SIGKILL` in `transport.shutdown()` and an idempotent signal teardown that unregisters per-transport `SIGINT`/`SIGTERM` listeners and preserves default signal exit behavior.
* **Shared Browser-Safe `WasmEngineTransport` & `WebAssembly.RuntimeError` Recovery (`RSK-123`, `RSK-090`):**
  * Exported from browser-safe `@open-hex/llm-orchestrator` (accepting an optional `packScenarioDir` callback from Node callers to convert `directory_path` sources via `packScenarioDirToOpenHexBytes`, `RSK-128`).
  * Uses the `WasmBridgeModule` / `WasmBridgeInstance` contract (`initWasm({ forceFreshInstance })`, `abiVersion()`, `handleRequest(requestJson)`, `free()`), verifies `abiVersion() === PROTOCOL_ABI_VERSION`, and invokes `free()` strictly on normal `shutdown()` (`RSK-135`).
  * On any `WebAssembly.RuntimeError` trap, never call `free()` on the trapped instance, force fresh instantiation (`initWasm({ forceFreshInstance: true })`), cap recovery at 1 attempt per trap, invoke the pluggable `restoreSession(freshTransport, storage)` recovery hook (Turn-0 `TurnAction` replay with `state_hash` verification in Cuts 7–11; Cut 12 checkpoints later), and **always** return a turn-aborting `WASM_RUNTIME_RECOVERED` (or `WASM_RUNTIME_RECOVERY_FAILED`) error so coordinators never resume mid-turn against rewound state.
* **Atomic Node FS `StorageAdapter` (`RSK-132`):**
  * Validates keys via a strict cross-platform per-segment allowlist blocking `..`, leading `/`, `\`, drive letters, NUL bytes, Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`9`, `LPT1`–`9`), trailing dots/spaces, and symlinks escaping `rootDir`.
  * `writeBytesAtomic(key, payload)` writes `<target>.<pid>.<nonce>.tmp`, calls `fileHandle.sync()`, closes, and renames atomically with bounded `win32` retries (`3 × 25 ms` on `EPERM`/`EACCES`/`EBUSY`), cleaning temp files on failure and returning `STORAGE_IO_ERROR`. `listKeys()` filters out `*.tmp` staging files, and `deleteKey()` is idempotent on missing keys.

#### 2.3.5 `open-hex-cli` Subcommands, Flags & Deterministic Exit Codes

All subcommands (`run`, `inspect`, `step`, `replay`) accept consistent `--engine <stdio|wasm>` (default `stdio`) and `--engine-bin <path>` flags; `--config <config.json>` is optional for `--mode mock` and `--mode fallback` (CLI `--mode mock` uses a built-in deterministic schema-valid no-op/hold responder), and `--config` loads `apiKeyEnv` strictly in memory for `--mode llm` while `serve --config` accepts strictly non-secret limits/timeouts (zero credential storage/injection). Both `run` and `step` persist `CliSessionFile` (`session_version: "1.0"`) atomically via `NodeFsStorageAdapter`, rejecting unknown keys or `CINV-3` credential keys fail-closed with `SESSION_INTEGRITY_ERROR`.

| Subcommand | Key Flags | Behavior & State Changes |
| :--- | :--- | :--- |
| `open-hex-cli run` | `--scenario <dir\|.openhex>`, `--seed <16-hex>`, `--turns <N>` (default `1`), `--mode <llm\|mock\|fallback>` (default `fallback`), `--config <config.json>`, `--engine <stdio\|wasm>`, `--engine-bin <path>`, `--session <path>`, `--log-jsonl <path>`, `--replay-verify`, `--max-fallback-rate <0..1>` | Initializes a match and runs `N` sequential Major Power turns through `runMatchLoop` (resetting `roundTimeoutMs`/`roundTokenBudget` whenever `stateSummary.turn` increments, terminating cleanly on `victor !== null`, advancing non-LLM powers via `hold`/`endTurn`, and respecting Rust skipping of capitulated powers). Atomically saves `CliSessionFile`, optionally replays from Turn 0 asserting identical `state_hash`, and checks `--max-fallback-rate` strictly on `--mode llm` / `--mode mock` runs (`--mode fallback` records `fallback_only_mode` with `benchmarkInvalidated: false` and never triggers Exit Code `3`). |
| `open-hex-cli inspect` | `--scenario <dir\|.openhex>` or `--session <path>`, `--seed <16-hex>`, `--side <side_id>`, `--engine <stdio\|wasm>`, `--engine-bin <path>`, `--json` | Loads scenario or replays `--session` and prints strictly player-visible `FowView` state without exposing hidden enemy ground truth. |
| `open-hex-cli step` | `--session <path>`, `--scenario <dir\|.openhex>` (on new session), `--seed <16-hex>`, `--action-json <json>` or `--action-file <path>`, `--run-llm-turn`, `--mode <llm\|mock\|fallback>`, `--config <config.json>`, `--end-turn`, `--engine <stdio\|wasm>`, `--engine-bin <path>` | Loads/initializes `--session`, applies an explicit `TurnAction` (setting `hasUncommittedHumanActions: true` until `--end-turn`) or runs one orchestrated power turn (rejecting `--run-llm-turn` with exit `2` if `hasUncommittedHumanActions` is true), preserves all unaffected `CliSessionFile` fields (frame-condition invariant), atomically saves, and prints cursor + `state_hash`. |
| `open-hex-cli replay` | `--session <path>`, `--engine <stdio\|wasm>`, `--engine-bin <path>`, `--json` | Loads and validates `CliSessionFile` (including `protocol_abi_version` and `scenario_bundle_hash`), replays strictly `replayStream` (`action` \| `end_turn`) from Turn 0 with zero AI calls, and verifies bit-identical `state_hash` at every checkpoint. |
| `open-hex-cli serve` | `--port <1024..=65535>` (default `DEFAULT_LAUNCHER_PORT`), `--web-dist <dir>`, `--scenario-dir <dir>` or `--scenario-archive <file.openhex>`, `--config <config.json>`, `--call-timeout-ms <N>` | Starts `startLocalLauncherServer` on `127.0.0.1:<port>` serving static assets, `.wasm`, `/api/scenario.openhex`, and `/api/llm/proxy`; exits `0` on clean `SIGINT`/`SIGTERM`. |

* **Human-Readable CLI Outputs & Operator Error Formatting (Reader: local CLI operator or player):**
  * Non-`--json` output must present plain-language facts rather than raw DTO dumps: `run` summarizes turns completed, active/victor power names, fallback rate, and session path (e.g., `Turn 2 complete (Active: allies / uk); fallback 0.0%; saved ./match.session.json`); `inspect` lists readable power/unit names, hex coordinates `(q,r)`, and spotted contacts (e.g., `Turn 1 [allies/uk] visible=42 | 1st Armoured @(12,8) | contact: unknown ground @(15,9)`); `step` confirms the applied action and next command (e.g., `Applied ground:move unit=uk_1arm -> (13,8); hash 9f3a...; run --end-turn or next --action-json`); `replay` reports verified checkpoints or exact divergent turn/expected-vs-actual `state_hash` (e.g., `Replay FAILED at step 4 (turn 2): expected 9f3a..., got 4c12...`); `serve` prints bound URL, scenario source, and shutdown hint (e.g., `Serving http://127.0.0.1:41731 (scenario: scenarios/europe_atlantic); Ctrl-C to stop`).
  * Operator-facing `OrchestratorError` messages map cleanly to exit codes with actionable remediation (e.g., exit `2`: `Config error: unknown key "apiKey" in session or unsupported config_version — use config_version "1.0" and pass secrets via apiKeyEnv`; exit `4`: `Port 41731 already in use on 127.0.0.1 — retry with --port <1024..=65535>`).

Deterministic CLI exit codes (`RSK-131`):
* `0`: Success (including passing `--replay-verify` and clean `serve` `SIGINT`/`SIGTERM`).
* `1`: Runtime, engine transport, replay hash mismatch, or storage I/O error.
* `2`: Invalid CLI arguments, unknown flags, invalid config/session JSON (`SESSION_INTEGRITY_ERROR`), mid-turn `step --run-llm-turn` with pending human actions, or `INCOMPATIBLE_CONFIG_VERSION` / `ABI_VERSION_MISMATCH`.
* `3`: `BENCHMARK_FALLBACK_THRESHOLD_EXCEEDED` (`--mode llm` or `--mode mock` only; never `--mode fallback`).
* `4`: `LAUNCHER_BIND_FAILED` (e.g., `EADDRINUSE` on `127.0.0.1:<port>`).

### 2.4 System Invariants

| ID | Core Link | Normative Invariant |
| :--- | :--- | :--- |
| **INV-1** | `CINV-2` | Every outbound LLM prompt, Stage 2b `Stage2aDeltaSummary` handoff, `FowView`-only retry prompt (strictly typed codes; zero raw `applyAction` error text), CLI `inspect` output, and `MemoryEnvelope` excludes unspotted enemy ground truth and opposing-faction text; engine/storage taint aborts immediately with `CINV2_ISOLATION_VIOLATION` (§2.3.1). |
| **INV-2** | `CINV-3` | Credentials (`apiKey`, `apiKeyEnv`-resolved tokens, `userinfo`, non-allowlisted headers) stay strictly in ephemeral memory/CLI env and are scrubbed longest-first across all logs, errors, redirects, dispatches, and session files by `scrubSecrets` and `validateOutboundUrl` (§2.2.3, §2.3.2). |
| **INV-3** | `CINV-4` | Stage 2 pre-validates batches read-only via `validateAction`, commits forward-only (`REV-004`), calls `finishStage2()` once (unless `victor !== null`), and routes unrecoverable Stage 1/2 or turn failures through `FallbackPolicy` bypassing Stage 3 LLM calls before canonical sequential Stage 3 execution (§2.3.1–§2.3.2). |
| **INV-4** | `CINV-7` | `StaffCycleCoordinator` executes arbitrary phase-monotonic `RoleTopology.staff_cycle` waves (serializing strategic action-emitting seats in `roleId ASC` order), preserves standing-order continuity across sparse/fallback turns, and unconditionally syncs `IntelMemoryBank.sightings` before report waves and prior to `endTurn` (§2.3.1). |
| **INV-5** | Scope | `@open-hex/llm-orchestrator` (`dist/browser/**`) contains zero `node:*` imports, third-party runtime dependencies, or `eval`/`new Function`, declares `@open-hex/wasm-bridge` as an optional `peerDependency`, and enforces exact `CONFIG_VERSION` and `PROTOCOL_ABI_VERSION` parity (§2.2.1–§2.2.3). |
| **INV-6** | `CINV-3` | The Node launcher binds deterministically on `DEFAULT_LAUNCHER_HOST` (`1024..=65535`), enforces `Host` + same-origin `/api/llm/proxy` checks with ambient-header stripping and streaming byte caps, verifies `path.relative` static containment, and packs valid zero-symlink `.openhex` archives (§2.3.3). |
| **INV-7** | Scope | Runtime ceilings, loopback concurrency clamping (`LOOPBACK_CONCURRENCY`), 3-state provider circuit breaking, atomic token reservation, fail-closed `StdioEngineTransport` poisoning/cleanup, non-resuming `WasmEngineTransport` trap recovery, and atomic `NodeFsStorageAdapter` writes hold deterministically (§2.2.2, §2.3.2, §2.3.4). |

### 2.5 External Versions & Dependencies

| Dependency / Platform | Pinned Version | Role | Source / Anchor |
| :--- | :--- | :--- | :--- |
| Node.js | `>=22 LTS` (verified on `v24.13.1` host; built-in `fetch`, `node:http`, `node:zlib`, `node --test`) | Node runtime, launcher/proxy, CLI, offline test runner | `docs/openspec/architecture_brief.md` §3 |
| `pnpm` | `12.25.1` | Workspace package manager | Root `package.json` |
| `typescript` | `6.0.3` | Strict ESM compilation (`tsconfig.browser.json` + `tsconfig.node.json`) | Root `package.json` |
| `@types/node` | `22.x` (`devDependencies` only) | Node built-in type declarations for `tsconfig.node.json` | Root `pnpm-lock.yaml` |
| `@open-hex/protocol-types` | `workspace:*` (`PROTOCOL_ABI_VERSION`) | Generated wire DTOs & JSON Schemas | `packages/protocol-types/package.json` |
| `@open-hex/agent-prompts-and-memory` | `workspace:*` | Prompt assembly, schema validation, parsers, dual-layer memory | `packages/agent-prompts-and-memory/package.json` |
| `@open-hex/wasm-bridge` | `>=0.1.0` (optional `peerDependency`) | Optional Cut 14 full-game WebAssembly runtime adapter | `docs/openspec/architecture_brief.md` §3 |
| OpenAI-Compatible Chat Completions | `/v1/chat/completions` (`UNVERIFIED_LIVE_ASSUMPTION`) | OpenAI, Ollama/vLLM, and OpenAI-compatible wire contract (§2.3.2) | `https://platform.openai.com/docs/guides/structured-outputs` |
| Anthropic Messages API | `/v1/messages`, `anthropic-version: "2026-10-21"` (`UNVERIFIED_LIVE_ASSUMPTION`) | Cloud Claude REST wire contract (§2.3.2) | `https://platform.claude.com/docs/en/build-with-claude/structured-outputs` |
| Google Gemini REST API | `/v1beta` or `/v1` `generateContent` (`UNVERIFIED_LIVE_ASSUMPTION`) | Native Cloud Gemini REST wire contract (§2.3.2) | `https://ai.google.dev/gemini-api/docs/structured-output` |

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
| Native OpenAI `/v1/responses` Wire Dialect | Deferred (Post-Cut 7) | Parameterized `openai_compatible` covers OpenAI and Ollama/vLLM in Cut 7 while avoiding redundant OpenAI adapter surface; `/v1/responses` can be added later if provider-specific features require it. |
| Ephemeral per-launch session token header on `/api/llm/proxy` | Deferred (Optional) | Strict `Host == 127.0.0.1:<port>` + same-origin `Origin` + `Sec-Fetch-Site` checks satisfy v1 single-user local security without extra web-client bootstrap coupling (`RSK-038`); can be layered cleanly if desired in Cut 16. |
| Live LLM model-quality evaluations (`tests/eval/`) | Opted out of offline CI (Manual Playtest) | Automated offline builds cannot invoke paid external APIs without explicit user approval; real-model strategic quality checks are tracked in §4.3.3 for user-run live playtests. |
| Delegating `--scenario-dir` packing to external `open-hex-scenario pack` CLI subprocess | Pure Node `node:zlib` packer chosen | An in-memory Node `node:zlib` ZIP builder (§2.3.3) avoids requiring a second compiled Rust binary at launcher runtime while emitting `scenario_schema`-compliant `.openhex` bytes. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `packages/llm-orchestrator/package.json` | linter |
| [ ] | `packages/llm-orchestrator/tsconfig.browser.json` | linter |
| [ ] | `packages/llm-orchestrator/tsconfig.node.json` | linter |
| [ ] | Runtime Configuration Validator & Shared Secret-Scrubbing Provider Transport (`@open-hex/llm-orchestrator`) | unit, linter |
| [ ] | Browser-Safe `StaffCycleCoordinator`, `WasmEngineTransport` Wrapper, Retry/Budget Controller & Fallback Telemetry (`@open-hex/llm-orchestrator`) | unit, linter |
| [ ] | Node `StdioEngineTransport` & Atomic `NodeFsStorageAdapter` (`@open-hex/llm-orchestrator/node`) | unit, linter |
| [ ] | Node `127.0.0.1` Local Launcher, On-the-Fly `.openhex` Packer & Same-Origin HTTP Proxy (`@open-hex/llm-orchestrator/node`) | unit, linter |
| [ ] | Playable Headless & Interactive CLI (`open-hex-cli`) | unit |
| [ ] | Browser-Hygiene & Package-Boundary Lint Script (`pnpm --filter @open-hex/llm-orchestrator lint`) | linter |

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
| **INV-7** | `unit` | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **Workspace Build & TypeScript Compilation:**
   * `cargo build -p tactical_executor --features stdio-host --bin open-hex-stdio-host`
   * `pnpm install --offline`
   * `pnpm --filter @open-hex/llm-orchestrator build` (runs both `tsc -p tsconfig.browser.json` and `tsc -p tsconfig.node.json`)
   * `pnpm -r build`
2. **Offline Unit & Local-Loopback Integration Tests (`CI=true`):**
   * `pnpm --filter @open-hex/llm-orchestrator test` (`node --test`) verifying:
     * Exact `config_version: "1.0"` enforcement, unknown-key rejection, `PROTOCOL_ABI_VERSION` handshake, and topology/budget ceiling enforcement (`G-1`, `INV-5`, `INV-7`).
     * Full staff-cycle orchestration over deterministic mock providers injecting valid outputs, malformed JSON, schema violations, illegal Stage 2 actions, Stage 3 subtree violations, `401`/`403`/`404`/context-overflow terminal errors, provider refusals, `429`/`5xx` transport retries with clamped `Retry-After`, consecutive-failure outage short-circuit, timeouts, and shared `AbortController` barrier cancellation (`G-2`, `INV-3`, `INV-4`).
     * `CINV-2` canary/taint isolation across outbound prompts, Stage 2b `Stage2aDeltaSummary` handoff (zero mid-Stage-2 `FowView` projection), `FowView`-only retry prompts (excluding raw `WorldState` apply strings), and unconditional pre-Stage-1 + post-Stage-3/fallback sightings sync prior to `end_turn` (`INV-1`, `INV-4`).
     * `CINV-3` canary-secret tests across `openai_compatible` (OpenAI, local/Ollama), `anthropic`, and `gemini` mock HTTP adapters + `127.0.0.1` proxy verifying `redirect: "manual"`, loopback-only HTTP, automatic loopback `LOOPBACK_CONCURRENCY` + model-tiering disablement, `userinfo` rejection/scrubbing, dynamic per-request + literal secret scrubbing in upstream error bodies, redirects, telemetry, `.jsonl` logs, and session saves (`G-3`, `INV-2`).
     * Live `127.0.0.1` local launcher tests verifying deterministic port + fail-fast `EADDRINUSE`, `Host`/`Origin`/`Sec-Fetch-Site` rejection, canonical `path.relative` traversal rejection, `Content-Type: application/wasm`, on-the-fly `.openhex` zip packing loaded directly into `open-hex-stdio-host`, client-abort propagation, and streaming payload byte caps (`G-4`, `INV-6`).
     * Real spawned `open-hex-stdio-host` tests verifying binary discovery, timeout/raw-byte framing/crash handling, fail-closed poisoning, orphan cleanup, full playable multi-turn land-only run + `step` + atomic `NodeFsStorageAdapter` save/reload + Turn-0 action-only `replay` hash parity, plus browser-safe `createWasmEngineTransport` `WebAssembly.RuntimeError` recovery (`G-5`, `G-6`, `INV-7`).
3. **Static Browser-Hygiene & Upstream Immutability Checks:**
   * `pnpm --filter @open-hex/llm-orchestrator lint` — AST-scans `src/browser/**` and `dist/browser/**` for zero `node:*`, `eval`, `new Function`, or Node globals, verifies `package.json` exports, zero third-party runtime dependencies, and optional `@open-hex/wasm-bridge` `peerDependenciesMeta`.
   * `cargo run -p xtask -- check` confirming zero upstream drift across Rust crates and `packages/protocol-types/generated/**`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`

*(Per §3.2 and §3.3, automated offline verification uses mock HTTP/fetch providers; opt-in live-model evaluation is covered in §4.3.3.)*

#### 4.3.3 User Acceptance Testing

1. **Automated Offline CLI Playable Vertical-Slice Probe (Executed in Cut 7 Verification):**
   * Run `open-hex-cli inspect` against a real minimal land scenario directory via `open-hex-stdio-host` and verify human-readable player-visible `FowView` output (turn, active power, visible hexes, friendly units, `state_hash`, zero hidden enemy leakage).
   * Run `open-hex-cli step` to issue a legal ground action, advance a turn (`--end-turn`), persist atomically to a session file, reload and inspect the new state, and run `open-hex-cli replay` verifying bit-identical `state_hash` parity.
   * Run `open-hex-cli run --mode mock --turns 2 --replay-verify --log-jsonl <path>` and inspect the redacted `.jsonl` correlation log and fallback telemetry summary.
2. **Pending Human Playtest Checklist (Manual — Requires User-Supplied Credentials / Local Model):**
   * `[ ]` Configure a local Ollama/vLLM endpoint or user API key via environment variables and run `open-hex-cli run --mode llm --turns 2 --replay-verify` to evaluate live model strategic coherence, prompt cache hit telemetry, and fallback rate.
   * `[ ]` Launch `open-hex-cli serve --scenario-dir <fixture-dir> --web-dist <fixture-dir>` locally and confirm `GET http://127.0.0.1:41731/api/scenario.openhex` downloads a valid archive and browser requests respect same-origin proxy rules.
