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

`packages/llm-orchestrator` (`@open-hex/llm-orchestrator`) is **Cut 7** of the Open-Hex architecture, building on Cuts 1–6's deterministic Rust simulation, Fog-of-War projection, `open-hex-stdio-host`, generated protocol DTOs (`@open-hex/protocol-types`), and offline prompt/schema/parser/memory library (`@open-hex/agent-prompts-and-memory`), ahead of Cut 14 (`@open-hex/wasm-bridge`) and Cut 16 (`web_client`). It drives Open-Hex's 3-stage LLM staff cycle per `MajorPower` turn via the internal `StaffCycleCoordinator` engine behind `runMajorPowerTurn` and `runMatchLoop` (Stage 1 parallel theater reports, Stage 2 forward-only strategic directives/actions, and Stage 3 barriered operational theater plans), splitting cleanly into a **zero-`node:*` browser-safe coordinator entrypoint** (`@open-hex/llm-orchestrator`) and a **Node-only runtime subpath** (`@open-hex/llm-orchestrator/node` plus `open-hex-cli`). Together they complete the **first playable end-to-end land-only vertical slice** under `sim_core` `REV-004` (strictly forward-only Stage 2 commits with zero `WorldState` rollback; `RSK-*` IDs track architectural risk mitigations in `docs/openspec/architecture_brief.md` §4).

### 1.2 Problem Statement

Cuts 1–6 provide deterministic Rust simulation, Fog-of-War projection, the `open-hex-stdio-host` binary, generated protocol DTOs, and pure offline prompt/memory functions, but Open-Hex still lacks:
1. A browser-safe multi-agent runtime coordinator executing configurable staff cycles with forward-only Stage 2 commits, isolated retries, and deterministic fallback recovery.
2. A shared secret-scrubbing HTTP provider transport and local `127.0.0.1` launcher/proxy serving assets, `.openhex` scenarios, and same-origin proxied LLM calls without credential leakage.
3. Native `open-hex-stdio-host` and optional WebAssembly engine transports, atomic filesystem persistence, structured correlation telemetry, and a playable CLI for headless runs, inspection, stepping, replay, and local serving.

### 1.3 Measurable Goals

| Goal ID | Measurable Target |
| :--- | :--- |
| **G-1** | Deliver `@open-hex/llm-orchestrator` with split browser and Node entrypoints (§2.2.1), zero third-party runtime dependencies, optional `@open-hex/wasm-bridge` peer metadata, and strict `CONFIG_VERSION` / `PROTOCOL_ABI_VERSION` validation (§2.2.3). |
| **G-2** | Deliver the browser-safe `StaffCycleCoordinator` executing phase-monotonic `RoleTopology.staff_cycle` plans with forward-only Stage 2 commits, barriered Stage 3 execution, isolated transport vs. semantic retries, circuit breaking, `FallbackPolicy` recovery, and sightings sync (§2.3.1). |
| **G-3** | Deliver the shared secret-scrubbing HTTP transport (`openai_compatible`, `anthropic`, `gemini`, `mock`) enforcing outbound URL security, loopback GPU clamping, per-role token ceilings, `AbortSignal` propagation, and `scrubSecrets` redaction (§2.3.2). |
| **G-4** | Deliver the Node `127.0.0.1` launcher and same-origin `/api/llm/proxy` enforcing deterministic binding, `Host`/`Origin`/`Sec-Fetch-Site` validation, static containment, `.openhex` archive packing/serving, client-abort propagation, and streaming byte caps (§2.3.3). |
| **G-5** | Deliver `StdioEngineTransport`, shared browser-safe `WasmEngineTransport` with `WebAssembly.RuntimeError` recovery, and atomic `NodeFsStorageAdapter` persistence (§2.3.4). |
| **G-6** | Deliver `open-hex-cli` (`run`, `inspect`, `step`, `replay`, `serve`) with deterministic exit codes, redacted `.jsonl` correlation logging, benchmark fallback checks, and verified offline replay parity against `open-hex-stdio-host` (§2.3.5). |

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
| `DEFAULT_ANTHROPIC_API_VERSION` | `"2026-10-21"` | Default Anthropic Messages API `anthropic-version` header |
| `AUTH_HEADER_NAMES` | `["authorization", "x-api-key", "x-goog-api-key", "api-key"]` | Case-insensitive auth-bearing outbound header names (`CINV-3`) |
| `CREDENTIAL_CONFIG_KEYS` | `["apiKey", "apiKeyEnv", "extraHeaders", "baseUrl"]` | `CINV-3` credential/endpoint keys forbidden in launcher configs and session saves |
| `PROXY_RESPONSE_ALLOWLIST_HEADERS` | `["content-type", "retry-after", "x-request-id", "request-id"]` | Safe upstream response headers forwarded by `POST /api/llm/proxy` |
| `DEFAULT_LAUNCHER_HOST` | `"127.0.0.1"` | Mandatory loopback bind host for local launcher/proxy |
| `DEFAULT_LAUNCHER_PORT` | `41731` | Deterministic default launcher port preventing silent `IndexedDB` origin drift (`RSK-140`) |
| `DEFAULT_MAX_LLM_MAJOR_POWERS` | `8` | Runtime sanity ceiling on LLM-controlled major powers (`RSK-041`) |
| `DEFAULT_MAX_THEATERS_PER_POWER` | `MAX_THEATERS_PER_POWER` (`32`) | Runtime ceiling on theaters per major power |
| `DEFAULT_MAX_STAFF_STAGES` | `MAX_STAFF_STAGES` (`16`) | Runtime ceiling on sequential waves in `staff_cycle` |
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
| `MAX_ARCHIVE_ENTRIES` | `1_024` | Cut 1 `scenario_schema` maximum entry count in packed `.openhex` archives |
| `MAX_SINGLE_FILE_BYTES` | `67_108_864` (64 MiB) | Cut 1 `scenario_schema` maximum single decompressed entry size in `.openhex` archives |
| `MAX_TOTAL_DECOMPRESSED_BYTES` | `268_435_456` (256 MiB) | Cut 1 `scenario_schema` maximum total decompressed `.openhex` archive size |
| `MAX_ARCHIVE_COMPRESSED_BYTES` | `268_435_456` (256 MiB) | Cut 1 `scenario_schema` maximum compressed `.openhex` archive size |
| `MAX_REL_PATH_BYTES` | `1_024` | Cut 1 `scenario_schema` maximum UTF-8 byte length of any archive-relative path |
| `MAX_REL_PATH_SEGMENTS` | `32` | Cut 1 `scenario_schema` maximum path segment count per archive entry |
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
  readonly retryAfterMs?: number;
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

/** Strictly runtime-only provider endpoint config (Core Invariant CINV-3; never persisted to saves/replays/scenarios). */
export interface ProviderProfileConfig {
  readonly providerId: string;
  readonly kind: ProviderKind;
  readonly baseUrl: string;
  readonly defaultModel: string;
  readonly roleModels?: Readonly<Partial<Record<RoleArchetype, string>>>;
  readonly apiKey?: string;
  readonly apiKeyEnv?: string;
  readonly extraHeaders?: Readonly<Record<string, string>>;
  readonly maxTokensField?: "max_completion_tokens" | "max_tokens";
  readonly apiVersion?: string;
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
  readonly fallbackMode?: FallbackPolicyMode; // "hold" | "repeat_prior_plan", default "hold"
  readonly stage2ActionPartition?: Stage2ActionPartition;
  readonly promptBudget?: PromptBudgetConfig;
  readonly memoryCompaction?: MemoryCompactionConfig;
  readonly limits?: OrchestratorLimitsConfig;
  readonly proxyUrl?: string; // browser mode only
}

/** Fail-closed non-secret configuration schema accepted by `open-hex-cli serve --config`. */
export interface LocalLauncherConfig {
  readonly config_version: "1.0";
  readonly port?: number;
  readonly callTimeoutMs?: number;
  readonly proxyMaxRequestBytes?: number;
  readonly proxyMaxResponseBytes?: number;
}
```

Strict configuration validation rules (fail closed with `INCOMPATIBLE_CONFIG_VERSION`, `INVALID_CONFIGURATION`, or `TRANSPORT_SECURITY_VIOLATION`):
* Unknown keys at top-level or nested `RuntimeOrchestratorConfig` / `LocalLauncherConfig` objects fail closed (strict allowlist validation; `LocalLauncherConfig` rejects `"providers"` and any `CREDENTIAL_CONFIG_KEYS` field with `INVALID_CONFIGURATION`). All JSON parsing across `--config`, `CliSessionFile`, `POST /api/llm/proxy`, and malformed upstream HTTP responses must emit static, non-reflecting parse error messages (never forwarding raw V8 `SyntaxError.message` excerpts).
* `config_version !== CONFIG_VERSION` fails immediately with `INCOMPATIBLE_CONFIG_VERSION` (zero migration fallback).
* **Node CLI vs. Browser Mode Contract:** Node CLI resolves and strips `apiKeyEnv` into `apiKey` (failing closed with `INVALID_CONFIGURATION` when `apiKeyEnv` is explicitly set to an unset or empty environment variable, even on loopback profiles) and rejects `proxyUrl` with `INVALID_CONFIGURATION` prior to invoking browser-safe `validateRuntimeConfig` (which rejects any remaining `apiKeyEnv` with `INVALID_CONFIGURATION`).
* Every `ProviderProfileConfig.baseUrl` (for non-`mock` providers) must pass `validateOutboundUrl` (§2.3.2). `proxyUrl`, when present, must equal relative `"/api/llm/proxy"` or canonical `"http://127.0.0.1:<port>/api/llm/proxy"` with explicit port in `1024..=65535` and zero `userinfo`, query, or fragment.
* `apiKeyEnv`, when present, must match `/^[A-Za-z_][A-Za-z0-9_]*$/`. `maxTokensField` is allowed only when `kind === "openai_compatible"` (default `"max_completion_tokens"`), `apiVersion` is allowed only when `kind === "anthropic"` (default `DEFAULT_ANTHROPIC_API_VERSION`), and `kind === "gemini"` validates `defaultModel` and `roleModels` values as non-empty and free of `/`, `\`, `?`, `#`, `..`, and control characters during config validation.
* `ProviderProfileConfig.extraHeaders`, when present, must map non-empty RFC 9110 token header names free of CRLF/control characters to non-empty strings free of CRLF/control characters (`\r`, `\n`, `\0`), and any key matching `AUTH_HEADER_NAMES` case-insensitively must have a non-whitespace value (failing closed with `INVALID_CONFIGURATION`).
* Per-`ProviderKind` credential presence: `apiKey` is optional for `"mock"` and loopback `"openai_compatible"`, and required (via `apiKey`, Node-resolved `apiKeyEnv`, or a non-whitespace `AUTH_HEADER_NAMES` entry in `extraHeaders`) for non-loopback `"openai_compatible"`, `"anthropic"`, and `"gemini"`.
* When `stage2ActionPartition` is supplied, invoke Cut 6 `validateStage2ActionPartition`, mapping any failure to `INVALID_CONFIGURATION`.
* Numeric and relational bounds: `maxConcurrency` (when present) must be an integer `>= 1`; `callTimeoutMs` and `maxOutputTokensByRole` values must be positive integers with `1 <= callTimeoutMs <= MAX_CALL_TIMEOUT_MS`; `limits` must satisfy `maxLlmMajorPowers >= 1`, `1 <= maxTheatersPerPower <= MAX_THEATERS_PER_POWER`, `1 <= maxStaffStages <= MAX_STAFF_STAGES`, `1 <= powerTurnTimeoutMs <= roundTimeoutMs`, `1 <= powerTokenBudget <= roundTokenBudget`, `maxSemanticRetries >= 0`, `maxTransportRetries >= 0`, `retryAfterCapMs >= 0`, `outageConsecutiveFailures >= 1`, and `0 <= benchmarkMaxFallbackRate <= 1`.
* `LocalLauncherConfig` / `LocalLauncherOptions` numeric bounds: `port` integer in `1024..=65535`, `callTimeoutMs` integer in `1..=MAX_CALL_TIMEOUT_MS`, and positive integers for `proxyMaxRequestBytes` / `proxyMaxResponseBytes`.
* Every `powerProviderMap` entry must reference a declared provider; `Object.keys(powerProviderMap).length` must not exceed `maxLlmMajorPowers`.
* **Workspace-Root Path Resolution:** Whenever an omitted Node default path (`webDistDir`, `scenarioDir`, or `workspaceRoot` in §§2.3.3–2.3.4) resolves against the repository root, it resolves relative to the package module's `import.meta.url` workspace root rather than `process.cwd()`.

#### 2.2.4 Isomorphic Core Interfaces, External Import Origins & Entrypoint Schemas

External DTOs and constants imported by `@open-hex/llm-orchestrator` originate strictly from two upstream workspace packages (with `FallbackPolicyMode` re-exported from `@open-hex/protocol-types`):

| Upstream Package | Imported Types & Symbols |
| :--- | :--- |
| `@open-hex/protocol-types` | `PROTOCOL_ABI_VERSION`, `ApplyActionWireResult`, `CombatReportLog`, `CommandNodeId`, `DigestHex`, `EndTurnWireResult`, `EngineStateSummary`, `FallbackPolicyMode`, `FowErrorCode`, `FowView`, `MajorPowerId`, `MatchSeedHex`, `MemoryEnvelope`, `PlayableSide`, `RoleArchetype`, `RoleId`, `RoleTopology`, `ScenarioLoadSource`, `SideId`, `Stage2aDeltaSummary`, `StageId`, `TacticalExecuteRequest`, `TacticalExecuteResponse`, `TheaterFowSlice`, `TheaterPlanBundle`, `TurnAction`, `TurnEventLog`, `ValidationError`, `ValidationErrorCode` |
| `@open-hex/agent-prompts-and-memory` | `AssembledPrompt`, `IntelMemoryBank`, `IntelligenceOfficeOutput`, `JsonSchemaObject`, `MAX_STAFF_STAGES`, `MAX_THEATERS_PER_POWER`, `MemoryCompactionConfig`, `PromptBudgetConfig`, `ResolvedStaffCyclePlan`, `RetryErrorFeedback`, `RetryErrorItem`, `ScopedTheaterSectorBrief`, `Stage2ActionPartition`, `StandingDirectivesSnapshot`, `StrategicMemoryBank`, `StrategicMemoryNoteInput`, `TheaterOperationalOutput`, `TheaterStaffReportOutput`, `TranslatedStage2Output`, plus pure functions (`resolveStaffCyclePlan`, `validateStage2ActionPartition`, `build*Prompt`, `parse*`, `computeSha256Hex`, `createEmptyIntelMemoryBank`, `createEmptyStrategicMemoryBank`, `syncIntelSightingsFromFowView`, `applyIntelligenceAnalyticalUpdate`, `applyStrategicMemoryUpdate`, `synthesizeFallbackStandingDirectives`, `sealMemoryEnvelope`, `unsealMemoryEnvelope`, `verifyProtocolAbiVersion`) |

```ts
/** Isomorphic async transport matching Cut 5 EngineTransportRequest / EngineTransportResponse (RSK-037). */
export interface EngineTransport {
  readonly runtimeKind: "stdio" | "wasm" | "custom";
  readonly isPoisoned: boolean;
  /** Marks transport permanently poisoned; subsequent RPCs (except idempotent shutdown()) immediately return `reason`. */
  poison(reason: OrchestratorError): void;
  abiVersion(): Promise<OrchestratorResult<string>>;
  initMatch(source: ScenarioLoadSource, matchSeed: MatchSeedHex): Promise<OrchestratorResult<EngineStateSummary>>; // 16-char lowercase hex seed; returns EngineStateSummary.role_topology
  getStateSummary(): Promise<OrchestratorResult<EngineStateSummary>>; // includes EngineStateSummary.role_topology (zero extra RPC)
  getFowView(sideId?: SideId | null): Promise<OrchestratorResult<FowView>>; // null/undefined -> active power's side
  getTheaterFowSlice(
    majorPowerId: MajorPowerId,
    theaterCommandId: CommandNodeId,
    sideId?: SideId | null, // null/undefined -> active power's side
    aoMarginHexes?: number | null // area-of-operations margin in hexes; null/undefined -> engine default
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
  readonly theaterFallbackMode: FallbackPolicyMode; // "hold" | "repeat_prior_plan"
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

/** One cumulative summary record per role seat (usage and latencyMs summed across all attempts; correlation.attempt === attempts). */
export interface RoleDispatchRecord {
  readonly correlation: CorrelationContext;
  readonly archetype: RoleArchetype;
  readonly providerId: string;
  readonly model: string;
  readonly schemaHash: DigestHex;
  readonly promptStaticHash: DigestHex;
  readonly status: "succeeded" | "fallback";
  readonly attempts: number;
  readonly transportRetries: number;
  readonly fallbackCause: FallbackCause | null;
  readonly usage: LlmTokenUsage;
  readonly latencyMs: number;
  readonly redactedErrorSummary: string | null;
}

/**
 * CINV-3-scrubbed, faction-scoped dispatch payload for Cut 12 saves and Cut 16 Staff Dispatch Inspector.
 * Every nested string field inside `report`, `strategicNotes`, and `redactedSummary` is recursively scrubbed via `scrubSecrets`.
 * Reader for `redactedSummary`: player in Cut 16's Staff Dispatch Inspector (plain language with readable theater/role names and zero raw enum tokens or secrets;
 * e.g. stage1_report succeeded: `"Western Theater Report: reconnaissance indicates 2 armoured divisions near Brussels; supply lines intact."`;
 * stage2_strategic succeeded: `"High Command Directives: prioritize Channel defense; allocate reserve armor to Brussels."`;
 * stage3_operational fallback: `"Western Theater Operational Plan: holding current defensive positions after provider outage."`).
 */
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
  readonly fallbackRoleSeats: number; // unplanned fallback seats only; excludes intentional `fallback_only_mode` seats
  readonly fallbackRate: number;
  readonly byCause: Readonly<Record<FallbackCause, number>>; // intentional `fallback_only_mode` seats tallied here, excluded from `fallbackRoleSeats`, `fallbackRate`, & `benchmarkInvalidated`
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
  readonly finalStateHash: DigestHex;
  readonly committedStage2Actions: readonly TurnAction[];
  readonly committedStage3Actions: readonly TurnAction[];
  readonly tacticalResponses: readonly TacticalExecuteResponse[];
  readonly roleTelemetry: readonly RoleDispatchRecord[];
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
  readonly maxResponseBytes?: number; // default DEFAULT_PROXY_MAX_RESPONSE_BYTES
  readonly defaultCallTimeoutMs?: number;
  readonly scrubContext?: SecretScrubContext;
}

/** Browser-safe handle owning per-providerId concurrency semaphores and 3-state circuit breakers across turns. */
export interface ProviderRuntimeState {
  readonly brand: "ProviderRuntimeState";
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
  readonly headers: Readonly<Record<string, string>>; // allowlisted via PROXY_RESPONSE_ALLOWLIST_HEADERS (§2.2.2)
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
    freshTransport: EngineTransport, // recovery-scoped direct handle bypassing outer queue/mutex (§2.3.4)
    storage?: StorageAdapter
  ) => Promise<OrchestratorResult<EngineStateSummary>>;
}

export interface RunExecutionBase {
  readonly matchId: string;
  readonly matchSeed: MatchSeedHex; // 16-char lowercase hex
  readonly config: RuntimeOrchestratorConfig;
  readonly transport: EngineTransport;
  readonly providers: Readonly<Record<string, LlmProviderAdapter>>;
  readonly providerRuntimeState?: ProviderRuntimeState; // auto-created per runMatchLoop call when omitted
  readonly fallbackPolicy?: FallbackPolicy;
  readonly signal?: AbortSignal;
  readonly jitterFn?: (attempt: number, baseDelayMs: number) => number;
  readonly sleepFn?: (ms: number, signal: AbortSignal) => Promise<void>;
  readonly onTelemetry?: (record: RoleDispatchRecord) => void;
}

export interface RunMajorPowerTurnInput extends RunExecutionBase {
  readonly memoryState?: PowerTurnMemoryState;
  readonly fallbackOnly?: boolean; // when true, bypasses powerProviderMap lookup
  readonly roundRemainingMs?: number;
  readonly roundRemainingTokens?: number;
}

export interface RunMatchLoopInput extends RunExecutionBase {
  readonly maxPowerTurns: number; // sequential Major Power turns executed across rounds
  readonly initialMemoryByPower?: Readonly<Record<MajorPowerId, PowerTurnMemoryState>>;
  readonly fallbackOnlyPowers?: Readonly<Record<MajorPowerId, boolean>>;
  readonly onTurnComplete?: (outcome: PowerTurnOutcome) => Promise<void> | void;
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
  readonly engineArgs?: readonly string[]; // optional argv passed verbatim to child_process.spawn(..., { shell: false }), default []
  readonly env?: Readonly<Record<string, string | undefined>>; // binary-resolution env only (§2.3.4); not forwarded to child_process.spawn
  readonly workspaceRoot?: string;
  readonly startupTimeoutMs?: number;
  readonly requestTimeoutMs?: number;
  readonly installSignalHandlers?: boolean; // default false; set true by standalone scripts opting into transport-owned SIGINT/SIGTERM teardown
}

export interface LocalLauncherOptions {
  readonly host?: string; // must equal DEFAULT_LAUNCHER_HOST; explicit for typed loopback guardrail verification
  readonly port?: number; // validated per §2.2.3 LocalLauncherConfig bounds, default DEFAULT_LAUNCHER_PORT
  readonly webDistDir?: string;
  readonly scenarioDir?: string;
  readonly scenarioArchivePath?: string;
  readonly callTimeoutMs?: number; // validated per §2.2.3 LocalLauncherConfig bounds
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
  readonly stdout?: (line: string) => void; // defaults to process.stdout; `line` omits trailing `\n`
  readonly stderr?: (line: string) => void; // defaults to process.stderr; `line` omits trailing `\n`
  readonly env?: Readonly<Record<string, string | undefined>>;
  readonly cwd?: string;
  readonly signal?: AbortSignal;
}

export type CliReplayStreamEntry =
  | { readonly kind: "action"; readonly action: TurnAction }
  | { readonly kind: "end_turn" };

export interface CliSessionCheckpoint {
  readonly afterStreamIndex: number; // strictly increasing in [0, replayStream.length - 1], ending at replayStream.length - 1 when replayStream.length > 0
  readonly stateHash: DigestHex;
}

/** Fail-closed Cut 7 JSON CLI session schema (rejects unknown keys and CREDENTIAL_CONFIG_KEYS (§2.2.2)). */
export interface CliSessionFile {
  readonly session_version: "1.0";
  readonly protocol_abi_version: string;
  readonly scenario_bundle_hash: DigestHex;
  readonly scenarioSource: ScenarioLoadSource;
  readonly matchSeed: MatchSeedHex;
  readonly hasUncommittedHumanActions: boolean;
  readonly replayStream: readonly CliReplayStreamEntry[];
  readonly initialStateHash: DigestHex;
  readonly checkpoints: readonly CliSessionCheckpoint[];
  readonly sealedMemories: Readonly<Record<MajorPowerId, PowerTurnMemoryState>>;
  readonly staffDispatches: readonly StaffDispatchEntry[];
  readonly roleTelemetry: readonly RoleDispatchRecord[];
}
```

Public browser-safe coordinator entrypoints (`@open-hex/llm-orchestrator`):
* `validateRuntimeConfig(rawConfig: unknown): OrchestratorResult<RuntimeOrchestratorConfig>`
* `createDefaultFallbackPolicy(mode?: FallbackPolicyMode): FallbackPolicy`
* `createProviderRuntimeState(): ProviderRuntimeState`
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

For each active `MajorPower` turn managed by `runMajorPowerTurn` (with `FallbackPolicy` precedence: explicit `RunMajorPowerTurnInput.fallbackPolicy` overrides `RuntimeOrchestratorConfig.fallbackMode`, which configures `createDefaultFallbackPolicy(config.fallbackMode ?? "hold")`; `fallbackOnly: true` turns bypass `powerProviderMap` lookup and enter `fallback_only_mode` directly):

* **Turn-Wide Transition Rules:**
  * **Mid-Turn Victory Short-Circuit:** After every successful `applyAction` or `executeTheaterPlan`, check `events.some(event => event.kind === "victory_triggered")` alongside `fowErrorCode === "MATCH_ENDED"`, `validationError?.code === "MATCH_ENDED"`, and `getStateSummary().victor !== null`. When triggered, update `lastKnownStateHash` from the winning `applyActionWireResult.state_hash` / `tacticalExecuteResponse.final_state_hash` (or `getStateSummary().state_hash`), halt remaining stages/actions immediately, skip `getStage2DeltaSummary`/`finishStage2`/`endTurn`, and proceed directly to Step 5 terminal victory sealing (`matchEnded: true`, `endTurnResult: null`, `finalStateHash: lastKnownStateHash`).
  * **Uncommitted Delta, Secret Scrubbing & `CINV-2` Taint Guard:** Snapshot `committedAnalyticalLayer = intelBank.analytical` and `committedStrategicBank = strategicBank` after Step 1 sightings sync; any Stage 1/2 failure discards ONLY uncommitted LLM deltas while retaining `intelBank.sightings` (`RSK-053`). Across Steps 1–5, any `TAINTED_GROUND_TRUTH_FIELD` from a Cut 6 entrypoint (including `parseAndValidateTheaterOperationalOutput` view audits and Step 5 sightings/memory calls) or `CROSS_FACTION_ISOLATION_VIOLATION` / `MEMORY_SCOPE_MISMATCH` from any prompt builder or memory function immediately aborts with `CINV2_ISOLATION_VIOLATION` (calling `transport.poison(...)` across Steps 3–5 whenever `beginStage2()` has been invoked), reserving semantic retries strictly for untrusted LLM text `parse*` errors. Coordinator constructs a combined `SecretScrubContext` from all profiles in `input.config.providers` (`apiKeys`, `extraHeaders`, `baseUrl`s) and recursively applies `scrubSecrets` to every parsed LLM string field (`TheaterStaffReportOutput`, `IntelligenceOfficeOutput`, `TranslatedStage2Output` `strategicNotes`/`standing_directives`, and `TheaterPlanBundle` free-text fields) before updating `intelBank.analytical`, `strategicBank`, `priorTheaterPlans`, `staffDispatches`, or `RoleDispatchRecord.redactedErrorSummary`.
  * **External Cancellation & Fatal-Error State Machine:** Separate LLM timeout/budget `AbortController`s from external caller cancellation (`input.signal`) and fatal engine/`FallbackPolicy` errors:
    1. *Pre-`beginStage2()` (`0` mutations):* External cancellation returns `{ ok: false, error: { code: "ABORTED", ... } }` cleanly without poisoning.
    2. *Post-`beginStage2()` with `0` committed actions (or any fatal engine/`FallbackPolicy` error preventing clean turn completion):* Calls `transport.poison(...)` (exempting `WASM_RUNTIME_RECOVERED`, where `WasmEngineTransport` has already restored a clean pre-turn instance so `runMajorPowerTurn` returns `{ ok: false, error }` without poisoning) and returns `{ ok: false, error }`.
    3. *After `>= 1` forward-only mutation (`applyAction` or `executeTheaterPlan`):* External cancellation completes deterministically with zero LLM calls: while Stage 2 is open (pre-`finishStage2()`), discard uncommitted deltas, invoke `fallbackPolicy.resolveStrategicFallback(..., cause: "aborted")` + validate/apply `additionalStage2Actions` (checking victory after each commit), call `finishStage2()` once (unless victory short-circuits), and then execute all Stage 3 theaters via `fallbackPolicy.resolveTheaterFallbackPlan(..., cause: "aborted")` + `executeTheaterPlan`; if already past `finishStage2()` (mid-Stage-3), skip `resolveStrategicFallback` and already-executed seats, resolving strictly remaining unexecuted Stage 3 theaters via `fallbackPolicy.resolveTheaterFallbackPlan(..., cause: "aborted")` + `executeTheaterPlan`. Proceed to Step 5 and return `{ ok: true, value: PowerTurnOutcome }` recording `"aborted"` in `fallbackSummary.byCause`, calling `transport.poison(...)` only if zero-LLM completion itself hits a fatal engine/fallback error (still exempting `WASM_RUNTIME_RECOVERED`).

1. **Pre-Flight, Input Validation, Budget Clamping & Initial Sightings Sync (`RSK-092`):**
   * Prior to `beginStage2()` (without poisoning `transport`), validate `input.config` via `validateRuntimeConfig` (`INCOMPATIBLE_CONFIG_VERSION` / `INVALID_CONFIGURATION` / `TRANSPORT_SECURITY_VIOLATION`), verify non-empty `matchId`, valid 16-char lowercase hex `matchSeed` (and integer `maxPowerTurns >= 1` in `runMatchLoop`), and—for every non-`fallbackOnly` power appearing in `config.powerProviderMap`—verify `input.providers[providerId]` is present and matches `config.providers[providerId].kind` (`INVALID_CONFIGURATION`).
   * Verify `EngineTransport.abiVersion()` matches `PROTOCOL_ABI_VERSION` on session startup.
   * Fetch `stateSummary = getStateSummary()`; if `stateSummary.victor !== null`, short-circuit immediately before Stage 1 LLM dispatch returning `{ ok: true, value }` with `matchEnded: true`, `endTurnResult: null`, `finalStateHash: stateSummary.state_hash`, zero LLM calls, and empty committed action/telemetry arrays. Otherwise fetch `turnStartFow = getFowView(sideId)` and `turnLogs = getTurnLogs(sideId)` (tracking `lastKnownStateHash = stateSummary.state_hash`).
   * Source `roleTopology` directly from Cut 5 `EngineStateSummary.role_topology` (`stateSummary.role_topology`, requiring zero extra `EngineTransport` RPC), validate via Cut 6 `resolveStaffCyclePlan(roleTopology, majorPowerId, partition)` (grouping `ResolvedStaffCyclePlan.stages` strictly by monotonic phase `"report" -> "strategic" -> "operational"`, with the 4-wave `Stage 1 -> Wave 2a Intel+Civilian -> Wave 2b High Command -> Stage 3` cycle serving as the illustrative default), and enforce runtime ceilings (`maxTheatersPerPower`, `maxStaffStages`).
   * Unseal prior `intelEnvelope` and `strategicEnvelope` via Cut 6 `unsealMemoryEnvelope`: any digest, schema, or `memory_schema_version` failure aborts fail-closed with `MEMORY_ENVELOPE_ERROR` (never silently wiping to empty banks). **Unconditionally** run `syncIntelSightingsFromFowView(intelBank, turnStartFow, memoryCompaction)` so report and strategic seats always see current code-tracked sightings.
   * Compute `effectiveTurnMs = Math.max(0, Math.min(input.roundRemainingMs ?? powerTurnTimeoutMs, powerTurnTimeoutMs))`. When `input.fallbackOnly === true`, `effectiveTurnMs === 0`, or `(input.roundRemainingTokens !== undefined && input.roundRemainingTokens <= 0)`, short-circuit directly through the full zero-LLM lifecycle (`beginStage2() -> resolveStrategicFallback -> finishStage2() -> Stage 3 fallback -> Step 5` with cause `"fallback_only_mode"`, `"timeout"`, or `"budget_exceeded"`). Otherwise clamp Stage 3 reserve as `Math.min(STAGE3_MIN_RESERVE_MS, Math.floor(effectiveTurnMs * 0.25))` so Stages 1–2 budget `stage12Ms = effectiveTurnMs - stage3ReserveMs >= 0`.
2. **Report Waves (`phase: "report"`, sequential waves; parallel theater seats within each wave):**
   * For each `"report"` wave, dispatch theater seats concurrently (subject to provider concurrency semaphore and LLM `AbortSignal`) using `getTheaterFowSlice` (fallback `turnStartFow`) and Cut 6 `buildReportPrompt`.
   * Parse responses via `parseTheaterStaffReport` (retrying up to `N_max` times with tail-appended `RetryErrorFeedback`). If a report seat fails after retries, record fallback telemetry and continue; if a turn-level abort/outage/budget/terminal failure trips (excluding transient `HALF_OPEN` sibling coalescing in §2.3.2), enter unrecoverable Stage 1/2 fallback (skipping remaining LLM calls).
3. **Strategic Waves (`phase: "strategic"`, sequential waves; deterministic seat order within each wave):**
   * Call `transport.beginStage2()` **once** before strategic execution (even on `0`-strategic-wave topologies so Rust `TurnExecutionStage` advances cleanly into Stage 3 via `finishStage2()`).
   * Within every `"strategic"` wave:
     * **Read-only `intelligence_office` seats run first:** Assemble via `buildIntelligencePrompt` (passing current-turn `priorStage2Delta` if any earlier strategic action committed) and parse via `parseIntelligenceOfficeOutput` (zero `TurnAction`s), staging `applyIntelligenceAnalyticalUpdate` in memory and forwarding current-turn `intelligenceOutput` to same-wave and later strategic seats. On `intelligence_office` failure, discard only uncommitted analytical delta (preserving sightings), record fallback telemetry, and degrade non-fatally unless a turn-level abort/outage/budget tripped.
     * **Action-emitting seats (`civilian_leadership`, `high_command`) execute strictly serialized in canonical `roleId ASC` order** using `buildCivilianLeadershipPrompt` / `buildHighCommandPrompt` and `parseAndTranslateStage2Output`:
       * **Two-Phase Read-Only Batch Pre-Validation:** Pre-validate every translated `TurnAction` in the role's batch read-only via `transport.validateAction(action)` (`Stage2ValidationView` lives inside Rust behind `validateAction` between `beginStage2()` and `finishStage2()` with zero map reveals) **before** calling `applyAction` on any action—keeping semantic validation retries 100% zero-mutation and KV-cache-preserving (`RetryErrorFeedback` constructed strictly from `ValidationError.code` and non-reflecting field path). Once the batch pre-validates, commit actions sequentially forward-only via `transport.applyAction(action)`; if a cumulative inter-action conflict occurs on trailing action `k > 0`, skip/degrade the conflicting trailing action(s) forward-only with redacted telemetry without re-invoking the prompt or reflecting raw `applyAction` text into retries (`RSK-106`).
       * Stage `strategicNotes` from both `civilian_leadership` and `high_command` (plus `standing_directives` from `high_command`) into `strategicBank` via `applyStrategicMemoryUpdate`.
       * After every action-committing strategic seat (whenever no victory occurred and further strategic seats remain), call `transport.getStage2DeltaSummary()` (zero mid-Stage-2 `FowView` projection) and refresh `priorStage2Delta`.
   * On sparse `REV-092` topologies (Cut 1 sparse topologies with `0..=1` national roles and `1:1` theater commander bijection) lacking a `high_command` seat, carry forward prior-turn `standingDirectives` (or synthesize defensive directives on Turn 1 via `synthesizeFallbackStandingDirectives`) without triggering fallback.
   * **Unrecoverable Stage 1/2 Failure Handling (`CINV-4`, `CINV-7`):** On action-emitting strategic seat exhaustion or any turn-level `OUTAGE_SHORT_CIRCUIT`, `BUDGET_EXCEEDED`, `timeout`, `PROVIDER_TERMINAL_ERROR`, `"aborted"`, or `fallback_only_mode`, keep already-committed Stage 2 actions forward-only, discard uncommitted `intelBank.analytical` and `strategicBank` deltas, invoke `fallbackPolicy.resolveStrategicFallback({ ..., strategicBank, ... })`, validate each returned `additionalStage2Actions` entry via `validateAction` before `applyAction` (skipping any invalid or conflicting entry with redacted telemetry and checking for victory after each commit), update `strategicBank`, and mark the turn to **bypass all Stage 3 LLM calls**.
   * **Stage 2 Commit Boundary:** Unless mid-turn victory already short-circuited, call `transport.finishStage2()` **exactly once** before Stage 3.
4. **Operational Waves (`phase: "operational"`, sequential waves; parallel LLM generation -> barrier -> canonical sequential execution per wave):**
   * Execute `"operational"` stages strictly wave-by-wave over `ResolvedStaffCyclePlan.stages`, refreshing `getTheaterFowSlice`/`getFowView` before wave `w + 1`.
   * Within each operational wave: if unrecoverable Stage 1/2 failure or `fallback_only_mode` is active, bypass LLM calls and resolve every active theater seat via `fallbackPolicy.resolveTheaterFallbackPlan(...)`. Otherwise, assemble prompts via `buildOperationalPrompt`, dispatch all active theater seats in parallel under the provider semaphore and Stage 3 LLM `AbortController` barrier, parse/subtree-validate via `parseAndValidateTheaterOperationalOutput`, and resolve any failed/timed-out/invalid seat via `fallbackPolicy.resolveTheaterFallbackPlan(...)`.
   * Iterate all active theater seats in the wave in strict canonical `(major_power_id ASC, role_id ASC)` order and invoke `transport.executeTheaterPlan(...)` live unit-by-unit (zero Stage 3 rollback past FoW reveals; `RSK-066`), updating `priorTheaterPlans[theaterCommandId]` with scrubbed text for each valid LLM/generated plan and halting immediately on mid-turn victory.
5. **Post-Turn Sightings Sync, Sealing & `endTurn` (`RSK-073`, `RSK-092`):**
   * Fetch committed `FowView` via `transport.getFowView(sideId)` **before** calling `transport.endTurn()` (capturing transient reveals before Side-end clearing).
   * Unconditionally run `syncIntelSightingsFromFowView(intelBank, postStage3Fow, memoryCompaction)` and seal both banks via `sealMemoryEnvelope` (all parsed LLM strings and `StaffDispatchEntry` nested strings already scrubbed via `scrubSecrets`).
   * If mid-turn victory occurred (per Turn-Wide Transition Rules), return `PowerTurnOutcome` with `matchEnded: true`, `finalStateHash: lastKnownStateHash`, and `endTurnResult: null`; otherwise call `endTurnResult = await transport.endTurn()`, fetch `postEndSummary = await transport.getStateSummary()`, and return `PowerTurnOutcome` (`matchEnded: postEndSummary.victor !== null`, `finalStateHash: endTurnResult.state_hash`, `roleTelemetry`, `staffDispatches`, `fallbackSummary`, `updatedMemory`, `endTurnResult`).
* **Match Loop Semantics (`runMatchLoop`):** Executes up to `input.maxPowerTurns` sequential active `MajorPower` turns across rounds, detecting round boundaries via `stateSummary.turn` increments (resetting `roundRemainingMs = roundTimeoutMs` and `roundRemainingTokens = roundTokenBudget`), terminating cleanly on `stateSummary.victor !== null` (or `matchEnded: true`), respecting Rust skipping of capitulated powers, and routing active powers absent from `config.powerProviderMap` (or flagged in `fallbackOnlyPowers`) through `runMajorPowerTurn(..., { fallbackOnly: true })` so they advance via non-LLM `hold`/`endTurn`, emit `PowerTurnOutcome`, invoke `onTurnComplete`, and remain excluded from `fallbackRoleSeats`/`fallbackRate`/`benchmarkInvalidated` (`fallback_only_mode`). Any error thrown/rejected by `onTurnComplete` halts fail-closed returning `{ ok: false, error }`. If `input.signal?.aborted` fired during a Case 3 externally canceled turn, `runMatchLoop` checks `input.signal.aborted` after `onTurnComplete` persists that turn and halts cleanly without starting another turn, returning `{ ok: false, error: { code: "ABORTED", ... } }`.

#### 2.3.2 Shared Provider Transport, Loopback GPU Rules, Retries & Secret Scrubbing

* **Provider REST Wire Mapping** (`UNVERIFIED_LIVE_ASSUMPTION` for live upstream responses — verified offline against deterministic mock HTTP servers; malformed JSON in any upstream HTTP response fails with a static, non-reflecting parse error message per §2.2.3):
  * `openai_compatible` (OpenAI, Ollama/vLLM, and other OpenAI-compatible servers; callers include `/v1` in `baseUrl`, e.g. `https://api.openai.com/v1`): `POST <baseUrl>/chat/completions` (optional `Authorization: Bearer <apiKey>`, `response_format: { type: "json_schema", json_schema: { name, strict: true, schema } }`, `max_completion_tokens` or `max_tokens` per `maxTokensField`, system message = `staticPrefix`, user message = `dynamicContext`). Maps non-empty `choices[0].message.refusal` or `choices[0].finish_reason === "content_filter"` to non-retryable `PROVIDER_REFUSAL`, maps `choices[0].finish_reason` (`"stop"` -> `"stop"`, `"length"` -> `"length"`), and sets `cachedInputTokens = usage.prompt_tokens_details?.cached_tokens ?? 0`.
  * `anthropic`: `POST <baseUrl>/messages` (`Authorization: Bearer <apiKey>`, `anthropic-version: profile.apiVersion ?? DEFAULT_ANTHROPIC_API_VERSION`, `max_tokens`, `system: [{ type: "text", text: staticPrefix, cache_control: { type: "ephemeral" } }]`, `messages: [{ role: "user", content: dynamicContext }]`, `output_config: { format: { type: "json_schema", schema } }`; legacy sampling parameters omitted). Extracts text strictly from `block.type === "text"` content blocks, maps `stop_reason` (`"end_turn"` -> `"stop"`, `"max_tokens"` -> `"length"`, `"refusal"` -> non-retryable `PROVIDER_REFUSAL`, `"model_context_window_exceeded"` -> non-retryable `PROVIDER_TERMINAL_ERROR`, and `"schema_enforcement_failed"` -> discard response body cleanly and return `finishReason: "unknown"` for bounded semantic retry), and sets `inputTokens = (input_tokens ?? 0) + (cache_creation_input_tokens ?? 0) + (cache_read_input_tokens ?? 0)` with `cachedInputTokens = cache_read_input_tokens ?? 0`.
  * `gemini`: `POST <baseUrl>/models/<encodeURIComponent(model)>:generateContent` (caller-configured `baseUrl` such as `https://generativelanguage.googleapis.com/v1beta` or `/v1`), `x-goog-api-key: <apiKey>`, request body `{ systemInstruction: { parts: [{ text: staticPrefix }] }, contents: [{ role: "user", parts: [{ text: dynamicContext }] }], generationConfig: { responseMimeType: "application/json", responseJsonSchema: providerOutputSchema, maxOutputTokens } }`. Concatenates strictly `candidates[0].content.parts` where `part.thought !== true && typeof part.text === "string"`, maps `candidates[0].finishReason` (`"STOP"` -> `"stop"`, `"MAX_TOKENS"` -> `"length"`), sets `outputTokens = (candidatesTokenCount ?? 0) + (thoughtsTokenCount ?? 0)` and `cachedInputTokens = cachedContentTokenCount ?? 0`, and maps safety, recitation, prohibited-content, and `promptFeedback.blockReason` refusals to `PROVIDER_REFUSAL`.
  * `mock`: Deterministic in-memory adapter requiring zero network I/O.
  * **Factory Validation, Header Hygiene & Proxy Mode Switch:** `createHttpProviderAdapter(profile, options)` is strictly single-attempt (`LlmProviderAdapter.invokeStructured` never retries internally), enforces §2.2.3 validation (`validateOutboundUrl(profile.baseUrl)`, `proxyUrl` allowlist, browser `apiKeyEnv` rejection, `extraHeaders` syntax/auth checks), resolves effective timeout via `profile.callTimeoutMs ?? options?.defaultCallTimeoutMs ?? DEFAULT_CALL_TIMEOUT_MS` (validated in `1..=MAX_CALL_TIMEOUT_MS`), defaults `maxResponseBytes` to `DEFAULT_PROXY_MAX_RESPONSE_BYTES`, and passes `redirect: "manual"` on both direct and proxied `fetch` calls. Across both direct and proxy modes, strip ambient (`Host`, `Origin`, `Referer`, `Cookie`, `Sec-Fetch-*`), hop-by-hop, and `X-OpenHex-Correlation-*` headers from outbound upstream requests, keep adapter-set `Content-Type` immutable, and omit default `Authorization` / `x-goog-api-key` headers whenever `profile.apiKey` is absent and `profile.extraHeaders` supplies an `AUTH_HEADER_NAMES` entry. When callers forward `config.proxyUrl` into `HttpTransportOptions.proxyUrl` in browser mode, `createHttpProviderAdapter` wraps the outbound `targetUrl`, auth/custom headers, JSON body, and `CorrelationContext` into a `ProxyLlmRequest` posted to `proxyUrl` alongside `X-OpenHex-Correlation-<KebabCaseField>` headers (§2.3.3), inspecting `X-OpenHex-Proxy-Error: 1` to classify proxy-originated errors strictly by `ProxyErrorResponse.error.code` and `retryable` (never retrying `PROXY_PAYLOAD_TOO_LARGE`, `PROXY_ORIGIN_FORBIDDEN`, `TRANSPORT_SECURITY_VIOLATION`, or `INVALID_CONFIGURATION`) while aligning serialized `ProxyLlmResponse` envelope byte caps with §2.3.3.
* **Loopback GPU Protection (`RSK-041`, `RSK-089`):** Whenever `validateOutboundUrl(profile.baseUrl).isLoopback === true`, clamp effective concurrency strictly to `LOOPBACK_CONCURRENCY` AND ignore `profile.roleModels` tiering overrides (always sending `profile.defaultModel`).
* **Shared URL, Streaming Byte-Cap & Secret Scrubbing Policy (`RSK-054`, `RSK-093`, `RSK-129`, `RSK-138`):**
  * `validateOutboundUrl` permits strictly `https:` on non-loopback hosts and `http:` strictly on canonical `127.0.0.1`, `[::1]`, or `localhost`, normalizes trailing slashes, and fails closed with `TRANSPORT_SECURITY_VIOLATION` on any other scheme, any URL `userinfo`, or any query/fragment (across both `baseUrl` and `targetUrl`), running `scrubSecrets` before error formatting.
  * All outbound `fetch` calls pass `redirect: "manual"`, reject any `3xx` redirect without forwarding auth headers, and enforce incremental streaming byte counters against `DEFAULT_PROXY_MAX_RESPONSE_BYTES` (or configured `maxResponseBytes`) uniformly across proxy, CLI, and browser transports, classifying any upstream response byte-cap overflow strictly as `{ code: "PROXY_PAYLOAD_TOO_LARGE", retryable: false }`.
  * `scrubSecrets(text, secretContext)` operates strictly on string fields **prior to JSON serialization** (whereas proxy `200 OK` JSON `ProxyLlmResponse.bodyText` is scrubbed strictly at parsed JSON string leaves, reserving raw-string `scrubSecrets` for non-2xx error bodies, `ProxyErrorResponse`, redirects, headers, and logs). It extracts raw + scheme-stripped (`Bearer`/`Basic`/`Token`) + URL-encoded/decoded + JSON-escaped variants longest-first into `"[REDACTED]"` across error bodies, redirects, telemetry, `StaffDispatchEntry`, UI errors, proxy responses, and `.jsonl` logs from: (a) `apiKeys` (all lengths), (b) URL `userinfo` and secret query params (`key`, `api_key`, `apikey`, `token`, `access_token`, `secret` across rejected URLs, redirect `Location` headers, and echoed upstream error text; all lengths), (c) configured provider `urls`/`baseUrl` values (raw string, canonical `origin`, `host` including explicit port, non-loopback `hostname`, and parent path prefixes stripping `/chat/completions`, `/messages`, `/models/...`; all lengths, keeping the launcher UI bind URL printed by `open-hex-cli serve` unredacted), (d) `AUTH_HEADER_NAMES` (§2.2.2) headers (all lengths), and (e) other non-allowlisted outbound headers outside `content-type`, `accept`, `anthropic-version`, `user-agent`, and `x-openhex-correlation-*` (`>= 4` characters for literal body scrubbing, while structurally redacting their header values in header logs).
* **3-State Circuit Breaker, Atomic Token Budgeting & Coordinator-Owned Retry Policy (`RSK-139`):**
  * **Stateful `ProviderRuntimeState` & Single-Flight `HALF_OPEN` Breaker:** `ProviderRuntimeState` (`createProviderRuntimeState()`, optionally passed on `RunMajorPowerTurnInput`/`RunMatchLoopInput` and auto-created per `runMatchLoop` call when omitted) is scoped to one sequential match and owns per-`providerId` concurrency semaphores and 3-state circuit breakers (`CLOSED -> OPEN` after `outageConsecutiveFailures` `PROVIDER_TRANSIENT_ERROR` transport-exhausted failures, recording `trippedTurnKey`; `OPEN -> HALF_OPEN` on single-match turn-key inequality `currentTurnKey !== trippedTurnKey` where `turnKey = "${match_id}:${turn_seq}:${major_power_id}"`). `HALF_OPEN` probes execute with `0` transport retries (single attempt), while concurrent calls encountering `HALF_OPEN` coalesce abort-aware onto the single in-flight probe: `PROVIDER_TRANSIENT_ERROR` transitions `HALF_OPEN -> OPEN` (updating `trippedTurnKey = currentTurnKey`, failing coalesced waiters with `OUTAGE_SHORT_CIRCUIT`); any HTTP-reachable response (`2xx`, `PROVIDER_REFUSAL`, or HTTP `4xx` `PROVIDER_TERMINAL_ERROR`) transitions `HALF_OPEN -> CLOSED` (resetting failures to `0` and letting coalesced waiters proceed while terminal/refusal still triggers seat/turn fallback); `ABORTED` or `BUDGET_EXCEEDED` before transport completion keeps the breaker `HALF_OPEN`, releases the probe slot, and deterministically promotes the next non-aborted coalesced waiter in FIFO order (or leaves `HALF_OPEN` unprobed if none remain).
  * **Abort-Aware Semaphore & Atomic Token Reservation:** Provider concurrency semaphore acquisition is abort-aware against the caller's `AbortSignal` and executes **before** reserving `estimatedInputTokens + maxOutputTokens` against `powerTokenBudget` and `roundTokenBudget`. Whenever `remaining < reservation` but `inFlightReserved > 0` and `actualSpent + reservation <= budget`, release the semaphore permit and wait (abort-aware) for an in-flight call to reconcile before re-evaluating; fail immediately with `BUDGET_EXCEEDED` only when `actualSpent + reservation > budget` or `inFlightReserved === 0`. On any failed or aborted attempt prior to backoff sleep, release **both** the full pre-call token reservation and the semaphore permit immediately (re-acquiring both before the next retry attempt); on transport completion, reconcile with actual `usage` (or deterministic `Math.ceil(utf8Bytes / 4)` fallback when `usage` is omitted/zero) and clamp remaining budgets at `0` if actual usage exceeds estimate.
  * **Coordinator-Owned Retries & Separated Signals:** `StaffCycleCoordinator` owns all transport retries (`maxTransportRetries`), numeric/HTTP-date `Retry-After` clamping (`OrchestratorError.retryAfterMs` clamped to `[0, retryAfterCapMs]`), circuit-breaker updates, and cumulative per-seat `RoleDispatchRecord` aggregation (one summary record per seat summing `usage` and `latencyMs` across all semantic and transport attempts; `correlation.attempt === attempts`) uniformly across HTTP and mock adapters (using optional `jitterFn`/`sleepFn` hooks). Per-attempt timeout `AbortController`s remain separate from outer `AbortSignal` (never retrying when the outer signal aborts); backoff sleeps are abort-aware. Transient statuses `{408, 429, 500, 502, 503, 504}` and attempt-timeout/network errors retry up to `maxTransportRetries`; all other non-2xx statuses and `finishReason: "refusal"` fail closed immediately to `FallbackPolicy`.

#### 2.3.3 Node `127.0.0.1` Launcher, On-the-Fly `.openhex` Zip Packer & Same-Origin Proxy

* **Deterministic Binding, Option Validation & Shared Route Rules (`RSK-140`):** `startLocalLauncherServer` validates all `LocalLauncherOptions` fail-closed with `INVALID_CONFIGURATION` (per §2.2.3 bounds, `host !== DEFAULT_LAUNCHER_HOST`, mutual exclusion of `scenarioDir` and `scenarioArchivePath`, and missing explicit `webDistDir`/`scenarioDir`/`scenarioArchivePath`). Binds strictly to `DEFAULT_LAUNCHER_HOST:<port>` (default `DEFAULT_LAUNCHER_PORT`); on `EADDRINUSE`, fails fast with `LAUNCHER_BIND_FAILED` (CLI exit code `4`). For static and `/api/scenario.openhex` routes: non-`GET`/`HEAD` returns `405`; `HEAD` omits response bodies; and omitted default paths (`packages/web-client/dist`, `scenarios/europe_atlantic`, resolved per §2.2.3 `import.meta.url` workspace-root rule) return `404` when absent on disk without failing startup, whereas missing/invalid explicit flags fail fast with `INVALID_CONFIGURATION` (exit `2`).
* **Uniform `Host` & `POST /api/llm/proxy` Security (`RSK-091`):**
  * **Origin, Method & MIME Checks:** Every HTTP route rejects requests whose `Host` header does not exactly equal `127.0.0.1:<boundPort>` (`403`, JSON `{ error: { code: "PROXY_ORIGIN_FORBIDDEN", ... } }`). `POST /api/llm/proxy` requires `Origin === "http://127.0.0.1:<boundPort>"` (failing closed on missing/`"null"` `Origin`), `Content-Type` matching case-insensitive `"application/json"` MIME essence (e.g., permitting `; charset=utf-8`), `Sec-Fetch-Site === "same-origin"` when present, zero wildcard CORS headers, and `405` on non-`POST` methods.
  * **Payload Validation & Correlation Headers:** Parses typed `ProxyLlmRequest` with static non-reflecting JSON parse error (`400`, per §2.2.3), strict unknown-key rejection, and `ProxyLlmRequest.body` validated as a non-null plain JSON object. Rejects any mismatch between `ProxyLlmRequest.correlation` and the 6 `X-OpenHex-Correlation-<KebabCaseField>` headers (`Match-Id`, `Turn-Seq`, `Major-Power-Id`, `Stage-Id`, `Role-Id`, `Attempt` — pinned strictly to browser<->proxy and local logs) with HTTP `400`.
  * **Outbound Forwarding, Headers & Redirects:** Wires a per-request `SecretScrubContext` from `ProxyLlmRequest.targetUrl` and `ProxyLlmRequest.headers` (falling back to raw rejected URL/header extraction on validation failure), validates `targetUrl` via `validateOutboundUrl` (`redirect: "manual"`), enforces `POST`-only upstream dispatch and forced upstream `Content-Type: application/json`, clamps positive-integer `timeoutMs` to `min(launcherCallTimeoutMs, MAX_CALL_TIMEOUT_MS)`, validates CRLF/control-char-free header strings and strips ambient (`Host`, `Origin`, `Referer`, `Cookie`, `Sec-Fetch-*`), hop-by-hop, and `X-OpenHex-Correlation-*` headers case-insensitively, allowlists upstream response headers via `PROXY_RESPONSE_ALLOWLIST_HEADERS` (§2.2.2), maps blocked upstream `3xx` redirects to HTTP `502` + `X-OpenHex-Proxy-Error: 1` + `ProxyErrorResponse { error: { code: "TRANSPORT_SECURITY_VIOLATION", retryable: false, ... } }`, and returns HTTP `200` carrying `ProxyLlmResponse` for upstream responses versus non-2xx (`400`/`403`/`405`/`413`/`502`/`504`) + `X-OpenHex-Proxy-Error: 1` + `ProxyErrorResponse` for proxy errors.
* **Static Asset Serving & Canonical Containment (`RSK-038`, `RSK-090`, `RSK-091`):**
  * Parse static request pathnames via `new URL` rejecting non-origin-form URLs, protocol-relative `//host` targets, and unexpected query strings with `400`, map `/` to `/index.html`, wrap `decodeURIComponent` in `try/catch` (`400`), reject `\0`, `\`, and `..` before and after decoding, verify canonical `fs.realpathSync` containment via `path.relative(realRoot, realTarget)` (rejecting `..` or `path.isAbsolute` escapes and `ELOOP`/`EACCES` with `403`), map `ENOENT`, `ENOTDIR`, and non-file targets (`!stat.isFile()`) to `404`, and serve `.wasm` with `Content-Type: application/wasm` (plus `.js`/`.mjs`, `.html`, `.css`, `.json`, `.png`).
* **Unified `.openhex` Scenario Endpoint (`GET /api/scenario.openhex`, `RSK-090`, `RSK-128`):**
  * Serves `Content-Type: application/octet-stream` for both `--scenario-archive` and `--scenario-dir` (or existing default) modes:
    * *Archive mode (`--scenario-archive <file.openhex>`):* Validates pre-stream that the target is a regular non-symlink file with ZIP `PK\x03\x04` header within `MAX_ARCHIVE_COMPRESSED_BYTES` before streaming.
    * *Directory mode (`--scenario-dir <dir>` or existing default):* `packScenarioDirToOpenHexBytes` `lstat`s the root and every entry accepting strictly regular files and directories (`SCENARIO_ARCHIVE_ERROR` on symlinks, FIFOs, sockets, devices, literal backslashes, and NULs); enforces Cut 1 `scenario_schema` limits (`MAX_ARCHIVE_ENTRIES`, `MAX_SINGLE_FILE_BYTES`, `MAX_TOTAL_DECOMPRESSED_BYTES`, `MAX_ARCHIVE_COMPRESSED_BYTES`, `MAX_REL_PATH_BYTES`, `MAX_REL_PATH_SEGMENTS`), where `MAX_ARCHIVE_ENTRIES` (`1_024`) counts all walked filesystem entries (regular files + subdirectories, matching Cut 1 `load_from_dir` so every packed directory is accepted by both `load_from_dir` and `load_from_zip_bytes`); rejects `:`, ASCII/C1 controls, Unicode Bidi/zero-width/BOM characters, ASCII case-insensitive path collisions, and file/directory prefix conflicts; sets ZIP Language Encoding / UTF-8 Flag (`EFS`, `0x0800`); emits Store/Deflate ZIP bytes via `node:zlib` with forward-slash `/` paths, zero `./` prefixes, zero directory entries, and canonical code-point order; and coalesces/caches concurrent `/api/scenario.openhex` requests while evicting rejected promises immediately.
* **Proxy Abort, `http.Server` Timeout Ordering, Byte Caps & Shutdown Lifecycle (`RSK-138`):**
  * Configure `http.Server` with `keepAliveTimeout = 5_000` ms, `headersTimeout = 10_000` ms, and `requestTimeout = callTimeoutMs + 10_000` ms.
  * Abort upstream `fetch` strictly on `req` `'close'` when `!req.complete`, on `res` `'close'` when `!res.writableEnded` (never unconditionally on `req` `'close'`), on the per-request clamped `timeoutMs`, and on a launcher-wide shutdown `AbortController`. `LocalLauncherHandle.close()` aborts that shutdown controller and invokes `server.closeIdleConnections()`, escalating to `server.closeAllConnections()` after a brief drain timeout.
  * Enforce incremental streaming byte counters on incoming proxy request chunks (`DEFAULT_PROXY_MAX_REQUEST_BYTES`): on overflow (regardless of `Transfer-Encoding`), stop buffering `req`, write HTTP `413` + `Connection: close` + `X-OpenHex-Proxy-Error: 1` + `ProxyErrorResponse { error: { code: "PROXY_PAYLOAD_TOO_LARGE", retryable: false, ... } }`, and destroy the underlying socket inside `res.end(..., cb)`'s flush callback (with a brief fallback timer if the client stops reading). Enforce incremental streaming byte counters on upstream response + serialized `ProxyLlmResponse` envelope bytes (`DEFAULT_PROXY_MAX_RESPONSE_BYTES`, returning `502` + `X-OpenHex-Proxy-Error: 1` + `{ code: "PROXY_PAYLOAD_TOO_LARGE", retryable: false }`), scrubbing secrets per §2.3.2.

#### 2.3.4 Node `StdioEngineTransport`, Browser-Safe `WasmEngineTransport` & Atomic `NodeFsStorageAdapter`

* **Binary Resolution (`RSK-090`, `RSK-144`):** `resolveStdioHostBinary` resolves `env = options?.env ?? process.env` and checks: (1) explicit `engineBin` / `--engine-bin`, (2) `OPEN_HEX_ENGINE_BIN`, (3) `<workspaceRoot>/target/release/open-hex-stdio-host[.exe]`, (4) `<workspaceRoot>/target/debug/open-hex-stdio-host[.exe]`, resolving omitted `workspaceRoot` per §2.2.3 (`import.meta.url` workspace root). `options.env` governs `resolveStdioHostBinary` lookup exclusively and is not forwarded to `child_process.spawn` (the spawned process inherits ambient `process.env`, preserving OS variables such as Windows `SystemRoot`/`PATH` when callers pass an isolated `io.env` and preventing caller-injected API credentials from entering the engine subprocess); optional `options.engineArgs` (default `[]`, rejecting non-array values, non-string elements, or NUL bytes with `INVALID_CONFIGURATION`) is passed verbatim as `argv` with `{ shell: false }`. `StdioEngineTransport` and CLI prefer `"directory_path"` for unpacked scenario directories to avoid `MAX_OPENHEX_BASE64_DECODED_BYTES` base64 framing overhead inside `MAX_STDIO_LINE_BYTES`.
* **Framing, Fail-Closed Poisoning & Orphan Cleanup (`RSK-131`):**
  * Pre-validates every outbound JSON-line frame (`<= MAX_STDIO_LINE_BYTES` UTF-8 bytes) and `open_hex_archive_base64` decoded size (`<= MAX_OPENHEX_BASE64_DECODED_BYTES`) before writing to `child.stdin` (failing closed with `SCENARIO_ARCHIVE_ERROR` / `ENGINE_TRANSPORT_ERROR` without poisoning the child).
  * Serialized one-request-in-flight queue framing stdout incrementally on raw `Buffer` bytes (rejecting `> MAX_STDIO_LINE_BYTES` before UTF-8 decode), racing every `child.stdin` `'drain'` wait against `requestTimeoutMs`, `stdin` `'error'`/`'close'`, and `child` `'exit'`, handling `EPIPE`, and continuously draining `child.stderr` into a bounded `4 KiB` scrubbed tail buffer.
  * Enforces `DEFAULT_STDIO_STARTUP_TIMEOUT_MS` (or `startupTimeoutMs`) on initial `abi_version` handshake (`=== PROTOCOL_ABI_VERSION`; `RSK-126`) and `DEFAULT_STDIO_REQUEST_TIMEOUT_MS` (or `requestTimeoutMs`) per request; startup `ABI_VERSION_MISMATCH` immediately kills the child and cleans up `process` listeners.
  * **Fail-Closed Poisoning:** On any `ENGINE_TIMEOUT`, `MAX_STDIO_LINE_BYTES` overflow, malformed UTF-8/JSON, unsolicited `stdout` frame/bytes while no request is in flight, unexpected child exit, or external `transport.poison(reason)` call, immediately kill the child, permanently poison the transport, and immediately reject all queued waiters with the poison/closed `OrchestratorError`.
  * **Orphan Cleanup & Opt-In Signal Teardown:** Restrict `process.on("exit")` strictly to synchronous `child.kill()` (unregistered in `transport.shutdown()`); perform graceful `{ "op": "shutdown" }` + grace timeout + `SIGKILL` in `transport.shutdown()` (rejecting all queued waiters). Per-transport `SIGINT`/`SIGTERM` auto-teardown (preserving default signal exit behavior and unregistering listeners) is installed **only** when `options.installSignalHandlers === true` (default `false` so signal-managing callers such as `open-hex-cli` own cooperative Case 3 drain + saves + `transport.shutdown()`).
* **Shared Browser-Safe `WasmEngineTransport` & `WebAssembly.RuntimeError` Recovery (`RSK-123`, `RSK-090`):**
  * Exported from browser-safe `@open-hex/llm-orchestrator` implementing `WasmTransportOptions` (§2.2.4); omitting `wasmModule` attempts dynamic `import("@open-hex/wasm-bridge")` (returning fail-closed `ENGINE_TRANSPORT_ERROR` if unavailable), and `initMatch` with `{ kind: "directory_path" }` without an injected `packScenarioDir` callback returns `SCENARIO_ARCHIVE_ERROR`.
  * Enforces a serialized single-operation queue and an exclusive trap-recovery mutex; verifies `abiVersion() === PROTOCOL_ABI_VERSION`, invokes `free()` strictly on normal `shutdown()` (`RSK-135`), and synchronizes `shutdown()` with the trap-recovery mutex so an in-flight recovery `.free()`s its untrapped `freshInstance` before `shutdown()` completes.
  * On any `WebAssembly.RuntimeError` trap, quarantine the trapped instance (never calling `.free()` on it), execute at most one recovery sequence per trap via `initWasm({ forceFreshInstance: true })`, pass `restoreSession(freshTransport, storage)` a **recovery-scoped direct `EngineTransport` handle** wrapping `freshInstance` directly (bypassing the outer queue and trap-recovery mutex, disallowing `shutdown()`/`poison()`, mapping any trap inside `restoreSession` straight to `WASM_RUNTIME_RECOVERY_FAILED` without recursion, and invalidating itself when `restoreSession` settles), and resolve all queued concurrent callers with the resulting turn-aborting `WASM_RUNTIME_RECOVERED` or `WASM_RUNTIME_RECOVERY_FAILED` error. If `restoreSession` is absent, fails, traps, or fails `abiVersion() === PROTOCOL_ABI_VERSION`, call `.free()` on the fresh instance iff it did not itself trap, permanently poison `WasmEngineTransport`, and return `WASM_RUNTIME_RECOVERY_FAILED`.
* **Atomic Node FS `StorageAdapter` (`RSK-132`):**
  * Validates keys via a strict cross-platform per-segment allowlist blocking `..`, leading `/`, `\`, drive letters, NUL bytes, Windows reserved device stems case-insensitively before dots (`con.json`, `NUL.save`, `CON`, `PRN`, `AUX`, `NUL`, `COM1`–`9`, `LPT1`–`9`), trailing dots/spaces, symlinks escaping `rootDir`, and the reserved internal staging suffix `.__openhex_tmp`.
  * Canonicalizes parent directories prior to staging writes, writes `<target>.<pid>.<nonce>.__openhex_tmp`, calls `fileHandle.sync()`, closes, and renames atomically with bounded `win32` retries (`3 × 25 ms` on `EPERM`/`EACCES`/`EBUSY`), cleaning temp files on failure and returning `STORAGE_IO_ERROR`. `listKeys()` excludes `.__openhex_tmp` staging files without hiding caller `*.tmp` keys, and `deleteKey()` is idempotent on missing keys.

#### 2.3.5 `open-hex-cli` Subcommands, Flags & Deterministic Exit Codes

All subcommands (`run`, `inspect`, `step`, `replay`) share `--engine <stdio|wasm>` (default `stdio`), `--engine-bin <path>`, and `--json`; `--config <config.json>` is optional for `--mode mock` and `--mode fallback` (CLI `--mode mock` uses a built-in deterministic schema-valid no-op/hold responder), and `--config` resolves `apiKeyEnv` strictly in memory for `--mode llm` while `serve --config` loads `LocalLauncherConfig` (§2.2.3) overridden by explicit CLI flags (all JSON parsing emits static non-reflecting parse errors per §2.2.3). Both `run` (inside `onTurnComplete` after each completed turn as well as on completion) and `step` persist `CliSessionFile` (`session_version: "1.0"`) atomically via `NodeFsStorageAdapter`, rejecting unknown keys or `CREDENTIAL_CONFIG_KEYS` (§2.2.2) fail-closed with `SESSION_INTEGRITY_ERROR`. For signal-abortable commands (`run`, `step`), `open-hex-cli` owns `SIGINT`/`SIGTERM`: the first signal aborts the run `AbortController` allowing cooperative Case 3 turn completion (§2.3.1) + atomic `onTurnComplete` `CliSessionFile` save + `transport.shutdown()` + Exit Code `1`, while a second signal forces immediate termination + Exit Code `1`.

Flag rules scoped by subcommand (all conflicts and invalid `--turns < 1` fail fast with Exit `2`):
* `--seed <16-hex>`: optional when initializing from `--scenario` (deterministic default `"0000000000000001"`); forbidden alongside an existing `--session` (Exit `2`).
* `run`: accepts `--scenario` together with `--session` output path.
* `inspect`: rejects `--scenario` + `--session`.
* `step`: permits `--scenario` + `--session` strictly when creating a new session (Exit `2` if `--session` already exists on disk); `--action-json`, `--action-file`, and `--run-llm-turn` are mutually exclusive; `--end-turn` is valid standalone or paired with `--action-json`/`--action-file`, and conflicts with `--run-llm-turn`.
* `serve`: rejects `--scenario-dir` + `--scenario-archive` (retaining both flags per `RSK-090`/`REV-022`: `--scenario-dir` packs unpacked directories on the fly for `/api/scenario.openhex`, whereas `--scenario-archive` streams a pre-packed `.openhex` file directly).

| Subcommand | Key Flags | Behavior & State Changes |
| :--- | :--- | :--- |
| `open-hex-cli run` | `--scenario <dir\|.openhex>`, `--seed <16-hex>`, `--turns <N>` (default `1`), `--mode <llm\|mock\|fallback>` (default `fallback`), `--config <config.json>`, `--session <path>`, `--log-jsonl <path>`, `--replay-verify` | Initializes a match and executes `N` sequential Major Power turns via `runMatchLoop` (§2.3.1), persisting `CliSessionFile` per turn, optionally replaying from Turn 0 asserting identical `state_hash`, and checking `--max-fallback-rate` (`<0..1>`) > `config.limits.benchmarkMaxFallbackRate` > `DEFAULT_BENCHMARK_MAX_FALLBACK_RATE` strictly on `--mode llm`/`--mode mock` runs (`fallback_only_mode` excluded per §2.3.1; Exit `3` on breach). |
| `open-hex-cli inspect` | `--scenario <dir\|.openhex>` or `--session <path>`, `--seed <16-hex>`, `--side <side_id>` (default active side) | Loads scenario or replays `--session` and prints strictly player-visible `FowView` state without exposing hidden enemy ground truth (`--json` emits `{ "state_hash": DigestHex, "view": FowView }`). |
| `open-hex-cli step` | `--session <path>`, `--scenario <dir\|.openhex>` (new session only), `--seed <16-hex>`, `--action-json <json>` \| `--action-file <path>`, `--run-llm-turn`, `--mode <llm\|mock\|fallback>`, `--config <config.json>`, `--end-turn` | Reloads and verifies `CliSessionFile` (`session_version`, `protocol_abi_version`, `scenario_bundle_hash`, checkpoint hashes) prior to mutation with zero disk writes on failure. Applies an explicit `TurnAction` (setting `hasUncommittedHumanActions: true` until `--end-turn`) or runs one orchestrated power turn (`exit 2` on `--run-llm-turn` if `hasUncommittedHumanActions` is true), preserves unaffected `CliSessionFile` fields, saves atomically, and prints cursor + `state_hash`. |
| `open-hex-cli replay` | `--session <path>` | Loads and validates `CliSessionFile` (per §2.2.4 bounds), replays `replayStream` (`action` \| `end_turn`) from Turn 0 with zero AI calls, and verifies bit-identical `state_hash` at every checkpoint. |
| `open-hex-cli serve` | `--port <1024..=65535>` (default `DEFAULT_LAUNCHER_PORT`), `--web-dist <dir>`, `--scenario-dir <dir>` \| `--scenario-archive <file.openhex>`, `--config <config.json>`, `--call-timeout-ms <N>` | Starts `startLocalLauncherServer` (§2.3.3) on `DEFAULT_LAUNCHER_HOST:<port>` (`404` on absent omitted defaults; Exit `2` on missing/invalid explicit flags; Exit `4` on `EADDRINUSE`). |

* **Human-Readable CLI Outputs & Operator Error Formatting (Reader: local CLI operator or player):**
  * Non-`--json` output must present plain-language facts rather than raw DTO dumps or secrets:
    * `run`: summarizes power turns completed, game/campaign turn, active/victor power names, mode/fallback labeling (`mode=fallback (no LLM calls)` vs. live/mock fallback percentage), `--replay-verify` status, and session path (e.g., `Power turn 2 complete (campaign turn 1; Active: allies / uk); mode=fallback (no LLM calls); replay verified (4 checkpoints); saved ./match.session.json`).
    * `inspect`: lists readable power/unit names, hex coordinates `(q,r)`, spotted contacts, labeled `visible hexes`, and labeled `state_hash` (e.g., `Turn 1 [allies/uk] state_hash=9f3a... visible hexes=42 | 1st Armoured @(12,8) | contact: unknown ground @(15,9)`).
    * `step`: confirms the action/turn applied with readable unit names, labeled `state_hash`, and next command (e.g., action: `Applied ground move: 1st Armoured -> (13,8); state_hash=9f3a...; run --end-turn or next --action-json`; LLM/end-turn: `Completed LLM turn (allies / uk) and ended turn; state_hash=c41e...; next active: axis / germany`).
    * `replay`: reports verified checkpoints or exact divergent 1-based step, turn, and expected-vs-actual `state_hash` (e.g., `Replay FAILED at step 4 (turn 2): expected state_hash=9f3a..., got 4c12...`).
    * `serve`: prints bound URL, scenario source, UI availability (`UI assets: <dir>` vs. `UI assets not found — API/scenario mode only`), and shutdown hint (e.g., `Serving http://127.0.0.1:41731 (scenario: scenarios/europe_atlantic; UI assets not found — API/scenario mode only); Ctrl-C to stop`).
  * Operator-facing `OrchestratorError` messages map cleanly to exit codes with actionable remediation:
    * Exit `1`: failing component, sanitized reason, and next step (e.g., `Engine error (StdioEngineTransport): open-hex-stdio-host exited unexpectedly — verify --engine-bin or rebuild target/release/open-hex-stdio-host`).
    * Exit `2`: invalid flag/config/session/action detail (e.g., session error: `Session error: forbidden credential key "apiKey" in ./match.session.json — remove provider fields from session files and supply credentials only via runtime --config`; config error: `Config error: unsupported config_version "0.9" — expected "1.0"`).
    * Exit `3`: actual fallback rate, configured threshold, dominant failure reason in plain language, and optional log path (e.g., `Benchmark failed: fallback rate 0.50 exceeded threshold 0.25 (most common failure: provider connection timeout); inspect ./run.jsonl if --log-jsonl was enabled`).
    * Exit `4`: port conflict remediation (e.g., `Port 41731 already in use on 127.0.0.1 — retry with --port <1024..=65535>`).

Deterministic CLI exit codes (`RSK-131`):
* `0`: Success (including passing `--replay-verify` and clean `serve` `SIGINT`/`SIGTERM`).
* `1`: Runtime, engine transport, external `ABORTED` cancellation, replay hash mismatch, or storage I/O error.
* `2`: Invalid CLI arguments, subcommand flag conflicts (`inspect --scenario --session`, existing-session `step --scenario`, `--action-json`/`--action-file`/`--run-llm-turn`/`--end-turn` conflicts, `--seed` with existing `--session`, `serve --scenario-dir --scenario-archive`), `--turns < 1`, caller-submitted illegal `--action-json`/`--action-file` move (`ACTION_VALIDATION_FAILED` on `step`), explicit-`--scenario` `SCENARIO_ARCHIVE_ERROR`, `--config` `TRANSPORT_SECURITY_VIOLATION`, unknown flags, invalid config/session JSON (`SESSION_INTEGRITY_ERROR`), mid-turn `step --run-llm-turn` with pending human actions, missing/invalid explicit `--web-dist`/`--scenario-dir`/`--scenario-archive`, or `INCOMPATIBLE_CONFIG_VERSION` / `ABI_VERSION_MISMATCH`.
* `3`: `BENCHMARK_FALLBACK_THRESHOLD_EXCEEDED` (`--mode llm` or `--mode mock` only; never `--mode fallback`).
* `4`: `LAUNCHER_BIND_FAILED` (§2.3.3).

### 2.4 System Invariants

| ID | Core Link | Normative Invariant |
| :--- | :--- | :--- |
| **INV-1** | `CINV-2` | Every outbound LLM prompt, Stage 2b `Stage2aDeltaSummary` handoff, `FowView`-only retry prompt (strictly typed codes; zero raw `applyAction` error text), CLI `inspect` output, and `MemoryEnvelope` excludes unspotted enemy ground truth and opposing-faction text; engine/storage taint aborts immediately with `CINV2_ISOLATION_VIOLATION` (§2.3.1). |
| **INV-2** | `CINV-3` | Credentials (`apiKey`, `apiKeyEnv`-resolved tokens, `baseUrl`, `userinfo`, non-allowlisted headers) stay strictly in ephemeral memory/CLI env and are scrubbed longest-first across all logs, errors, redirects, dispatches, and session files by `scrubSecrets` and `validateOutboundUrl` (§2.2.3, §2.3.2). |
| **INV-3** | `CINV-4` | Stage 2 pre-validates batches read-only via `validateAction`, commits forward-only (`sim_core` `REV-004`), calls `finishStage2()` once (unless mid-turn victory short-circuits), and routes unrecoverable Stage 1/2 or turn failures through `FallbackPolicy` bypassing Stage 3 LLM calls before canonical sequential Stage 3 execution (§2.3.1–§2.3.2). |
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
| Anthropic Messages API | `/v1/messages`, `anthropic-version: DEFAULT_ANTHROPIC_API_VERSION` (`"2026-10-21"`, `UNVERIFIED_LIVE_ASSUMPTION`) | Cloud Claude REST wire contract (§2.3.2) | `https://platform.claude.com/docs/en/build-with-claude/structured-outputs` |
| Google Gemini REST API | `/v1beta` or `/v1` `generateContent` (`UNVERIFIED_LIVE_ASSUMPTION`) | Native Cloud Gemini REST wire contract (§2.3.2) | `https://ai.google.dev/gemini-api/docs/structured-output` |

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* `packages/llm-orchestrator` workspace package with dual browser (`dist/browser`) and Node (`dist/node`) builds, AST browser-hygiene lint check, and `open-hex-cli` binary.
* Offline deterministic unit & local-loopback integration test suite (`node --test`) including real spawned `open-hex-stdio-host` end-to-end turn execution, action application, save/reload, and replay-hash verification.

### 3.2 Explicit Non-Goals

* **No live external paid LLM API calls in automated offline tests:** External provider wire adapters are verified deterministically against local mock HTTP servers; real cloud/local LLM play is opt-in per §3.3 and §4.3.3.
* **No enterprise SSRF IP blocklists or remote multi-user proxy authentication:** Local `127.0.0.1` launcher enforces `Host` + same-origin `Origin`/`Sec-Fetch-Site` under v1 single-user local desktop assumptions.
* **No USD cost/pricing tables or formal ablation baselines:** Replaced by deterministic token/retry/timeout limits and fallback-rate thresholds (`RSK-036`, `RSK-054`).
* **No Cut 12 `match_protocol` binary save/PBEM container format or Cut 13 `standard_ai` heuristic:** Cut 7 uses clean JSON CLI session files for its early vertical slice and composes `match_protocol` + `standard_ai` at runtime via optional `@open-hex/wasm-bridge` once Cuts 12–14 land.
* **No edits to Cuts 1–6 crates or generated `packages/protocol-types/generated/**`.**

### 3.3 Deferred Options

| Option | Decision | Rationale / Revisit Path |
| :--- | :--- | :--- |
| Third-party LLM SDKs (`openai`, `@anthropic-ai/sdk`, `@google/genai`) | Deferred / Avoided | Direct standard `fetch` adapters require zero third-party runtime npm dependencies, guarantee identical `redirect: "manual"` / `AbortSignal` / secret-scrubbing / byte-cap enforcement across browser, proxy, and CLI, and eliminate SDK version churn. |
| Native OpenAI `/v1/responses` Wire Dialect | Deferred (Post-Cut 7) | Parameterized `openai_compatible` covers OpenAI and Ollama/vLLM in Cut 7 while avoiding redundant OpenAI adapter surface; `/v1/responses` can be added later if provider-specific features require it. |
| Ephemeral per-launch session token header on `/api/llm/proxy` | Deferred (Optional) | Satisfied in v1 by §2.3.3/§3.2's single-user local launcher security rules without extra web-client bootstrap coupling (`RSK-038`); can be layered cleanly if desired in Cut 16. |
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
| [ ] | Node `StdioEngineTransport` & Atomic `NodeFsStorageAdapter` (`@open-hex/llm-orchestrator/node`) | unit |
| [ ] | Node `127.0.0.1` Local Launcher, On-the-Fly `.openhex` Packer & Same-Origin HTTP Proxy (`@open-hex/llm-orchestrator/node`) | unit |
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
   * `pnpm install --offline` *(note: adding `@types/node` (`22.x`) to `packages/llm-orchestrator/package.json` first updates root `pnpm-lock.yaml` online or from a pre-populated pnpm store before subsequent `pnpm install --offline` runs succeed)*
   * `pnpm --filter @open-hex/llm-orchestrator build` (runs both `tsc -p tsconfig.browser.json` and `tsc -p tsconfig.node.json`)
   * `pnpm -r build`
2. **Offline Unit & Local-Loopback Integration Tests (`CI=true`):**
   * `pnpm --filter @open-hex/llm-orchestrator test` (`node --test`) verifying:
     * Exact `config_version: "1.0"` enforcement, unknown-key rejection, `PROTOCOL_ABI_VERSION` handshake, and topology/budget ceiling enforcement (`G-1`, `INV-5`, `INV-7`).
     * Full staff-cycle orchestration over deterministic mock providers injecting valid outputs, malformed JSON, schema violations, illegal Stage 2 actions, Stage 3 subtree violations, `401`/`403`/`404`/context-overflow/Anthropic `model_context_window_exceeded` terminal errors, Anthropic `schema_enforcement_failed` (body discard + bounded semantic retry), provider refusals (including `openai_compatible` `finish_reason: "content_filter"`), `429`/`5xx` transport retries with clamped `Retry-After`, consecutive-failure outage short-circuit, timeouts, and shared `AbortController` barrier cancellation (`G-2`, `INV-3`, `INV-4`).
     * `CINV-2` canary/taint isolation across outbound prompts, Stage 2b `Stage2aDeltaSummary` handoff (zero mid-Stage-2 `FowView` projection), `FowView`-only retry prompts (excluding raw `WorldState` apply strings), and unconditional pre-Stage-1 + post-Stage-3/fallback sightings sync prior to `endTurn` (`INV-1`, `INV-4`).
     * `CINV-3` canary-secret tests across `openai_compatible` (OpenAI, local/Ollama), `anthropic`, and `gemini` mock HTTP adapters + `127.0.0.1` proxy verifying `redirect: "manual"`, loopback-only HTTP, automatic loopback `LOOPBACK_CONCURRENCY` + model-tiering disablement, `userinfo` rejection/scrubbing, dynamic per-request + literal secret + provider `baseUrl` scrubbing in upstream error bodies, redirects, telemetry, `StaffDispatchEntry`, `.jsonl` logs, and session saves (`G-3`, `INV-2`).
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
   * Run `open-hex-cli run --scenario <fixture-dir> --mode mock --turns 2 --replay-verify --log-jsonl <path>` and inspect the redacted `.jsonl` correlation log and fallback telemetry summary.
2. **Pending Human Playtest Checklist (Manual — Requires User-Supplied Credentials / Local Model):**
   * `[ ]` Configure a local Ollama/vLLM endpoint or user API key via environment variables and run `open-hex-cli run --scenario <fixture-dir> --config <config.json> --mode llm --turns 2 --max-fallback-rate 0.25 --replay-verify` to evaluate live model strategic coherence, prompt cache hit telemetry, and fallback rate (when testing default-thinking Gemini or OpenAI reasoning models, raise `maxOutputTokensByRole` so thinking tokens do not exhaust `DEFAULT_MAX_OUTPUT_TOKENS`).
   * `[ ]` Launch `open-hex-cli serve --scenario-dir <fixture-dir> --web-dist <fixture-dir>` locally and confirm `GET http://127.0.0.1:41731/api/scenario.openhex` downloads a valid archive and browser requests respect same-origin proxy rules.
