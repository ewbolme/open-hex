/**
 * Public TypeScript contracts, error unions, configuration schemas, transport
 * interfaces, and outcome DTOs for `@open-hex/llm-orchestrator` (`design.md` §2.2.3–§2.2.4).
 */

import type {
  JsonSchemaObject,
  MemoryCompactionConfig,
  PromptBudgetConfig,
  Stage2ActionPartition,
  StandingDirectivesSnapshot,
  StrategicMemoryBank,
  StrategicMemoryNoteInput,
  TheaterStaffReportOutput
} from "@open-hex/agent-prompts-and-memory";
import type {
  ApplyActionWireResult,
  CombatReportLog,
  CommandNodeId,
  DigestHex,
  EndTurnWireResult,
  EngineStateSummary,
  FallbackPolicyMode,
  FowErrorCode,
  FowView,
  MajorPowerId,
  MatchSeedHex,
  MemoryEnvelope,
  PlayableSide,
  RoleArchetype,
  RoleId,
  RoleTopology,
  ScenarioLoadSource,
  SideId,
  Stage2aDeltaSummary,
  StageId,
  TacticalExecuteRequest,
  TacticalExecuteResponse,
  TheaterFowSlice,
  TheaterPlanBundle,
  TurnAction,
  TurnEventLog,
  ValidationError
} from "@open-hex/protocol-types";

export type { FallbackPolicyMode };

/** Closed union of machine-readable error codes emitted by `@open-hex/llm-orchestrator`. */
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

/** Structured non-secret error payload returned on fallible orchestrator operations. */
export interface OrchestratorError {
  readonly code: OrchestratorErrorCode;
  readonly message: string;
  readonly retryable: boolean;
  readonly retryAfterMs?: number;
  readonly causeCode?: string;
  readonly validationError?: ValidationError;
  readonly fowErrorCode?: FowErrorCode;
}

/** Discriminated result union returned by all fallible orchestrator APIs. */
export type OrchestratorResult<Value> =
  | { readonly ok: true; readonly value: Value }
  | { readonly ok: false; readonly error: OrchestratorError };

/** Non-secret correlation tuple attached to telemetry, proxy diagnostics, and `.jsonl` logs. */
export interface CorrelationContext {
  readonly match_id: string;
  readonly turn_seq: number;
  readonly major_power_id: MajorPowerId;
  readonly stage_id: StageId;
  readonly role_id: RoleId;
  readonly attempt: number;
}

/** Supported LLM provider wire dialects. */
export type ProviderKind = "openai_compatible" | "anthropic" | "gemini" | "mock";

/** Ephemeral runtime-only provider configuration forbidden in saved sessions (`CINV-3`). */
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

/** Runtime ceiling, timeout, retry, outage, and benchmark configuration overrides. */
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

/** Top-level runtime orchestrator configuration pinned to `config_version: "1.0"`. */
export interface RuntimeOrchestratorConfig {
  readonly config_version: "1.0";
  readonly providers: Readonly<Record<string, ProviderProfileConfig>>;
  readonly powerProviderMap: Readonly<Record<MajorPowerId, string>>;
  readonly fallbackMode?: FallbackPolicyMode;
  readonly stage2ActionPartition?: Stage2ActionPartition;
  readonly promptBudget?: PromptBudgetConfig;
  readonly memoryCompaction?: MemoryCompactionConfig;
  readonly limits?: OrchestratorLimitsConfig;
  readonly proxyUrl?: string;
}

/** Fail-closed non-secret launcher configuration accepted by `open-hex-cli serve --config`. */
export interface LocalLauncherConfig {
  readonly config_version: "1.0";
  readonly port?: number;
  readonly callTimeoutMs?: number;
  readonly proxyMaxRequestBytes?: number;
  readonly proxyMaxResponseBytes?: number;
}

/** Isomorphic async transport matching Cut 5 `EngineTransportRequest` / `EngineTransportResponse`. */
export interface EngineTransport {
  readonly runtimeKind: "stdio" | "wasm" | "custom";
  readonly isPoisoned: boolean;
  poison(reason: OrchestratorError): void;
  abiVersion(): Promise<OrchestratorResult<string>>;
  initMatch(
    source: ScenarioLoadSource,
    matchSeed: MatchSeedHex
  ): Promise<OrchestratorResult<EngineStateSummary>>;
  getStateSummary(): Promise<OrchestratorResult<EngineStateSummary>>;
  getFowView(sideId?: SideId | null): Promise<OrchestratorResult<FowView>>;
  getTheaterFowSlice(
    majorPowerId: MajorPowerId,
    theaterCommandId: CommandNodeId,
    sideId?: SideId | null,
    aoMarginHexes?: number | null
  ): Promise<OrchestratorResult<TheaterFowSlice>>;
  getTurnLogs(sideId?: SideId | null): Promise<
    OrchestratorResult<{
      readonly turn_event_log: TurnEventLog;
      readonly combat_reports: CombatReportLog;
    }>
  >;
  beginStage2(): Promise<OrchestratorResult<EngineStateSummary>>;
  getStage2DeltaSummary(): Promise<OrchestratorResult<Stage2aDeltaSummary>>;
  finishStage2(): Promise<
    OrchestratorResult<{ readonly view: FowView; readonly delta: Stage2aDeltaSummary }>
  >;
  validateAction(
    action: TurnAction
  ): Promise<
    OrchestratorResult<
      { readonly valid: true } | { readonly valid: false; readonly validationError: ValidationError }
    >
  >;
  applyAction(action: TurnAction): Promise<OrchestratorResult<ApplyActionWireResult>>;
  executeTheaterPlan(
    request: TacticalExecuteRequest
  ): Promise<OrchestratorResult<TacticalExecuteResponse>>;
  endTurn(): Promise<OrchestratorResult<EndTurnWireResult>>;
  shutdown(): Promise<OrchestratorResult<void>>;
}

/** Closed union of causes recorded when a role seat resolves through fallback. */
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

/** Discriminated theater fallback output supporting Cut 7 policy modes and Cut 13 generated plans. */
export type TheaterFallbackResolution =
  | { readonly kind: "generated_plan"; readonly plan: TheaterPlanBundle }
  | {
      readonly kind: "policy_mode";
      readonly plan: null;
      readonly fallbackMode: FallbackPolicyMode;
      readonly priorPlan: TheaterPlanBundle | null;
    };

/** Pluggable fallback policy governing Stage 2 directive synthesis and Stage 3 theater fallback. */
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
  }): Promise<
    OrchestratorResult<{
      readonly additionalStage2Actions: readonly TurnAction[];
      readonly standingDirectives: StandingDirectivesSnapshot;
    }>
  >;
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

/** Transport-agnostic persistence contract implemented by Node FS and future browser stores. */
export interface StorageAdapter {
  readBytes(key: string): Promise<OrchestratorResult<Uint8Array | null>>;
  writeBytesAtomic(key: string, payload: Uint8Array): Promise<OrchestratorResult<void>>;
  deleteKey(key: string): Promise<OrchestratorResult<void>>;
  listKeys(prefix?: string): Promise<OrchestratorResult<readonly string[]>>;
}

/** Single structured-output request dispatched to an `LlmProviderAdapter`. */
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

/** Token usage counts reported for an LLM completion. */
export interface LlmTokenUsage {
  readonly inputTokens: number;
  readonly outputTokens: number;
  readonly cachedInputTokens: number;
}

/** Normalized response returned by a single-attempt `LlmProviderAdapter`. */
export interface LlmCallResponse {
  readonly rawText: string;
  readonly finishReason: "stop" | "length" | "refusal" | "unknown";
  readonly usage: LlmTokenUsage;
  readonly latencyMs: number;
  readonly modelUsed: string;
  readonly providerRequestId?: string;
}

/** Single-attempt LLM provider adapter interface. */
export interface LlmProviderAdapter {
  readonly providerId: string;
  readonly kind: ProviderKind;
  invokeStructured(request: LlmCallRequest): Promise<OrchestratorResult<LlmCallResponse>>;
}

/** Cumulative per-role-seat dispatch record emitted to telemetry and `.jsonl` logs. */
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

/** `CINV-3`-scrubbed, faction-scoped dispatch entry for saves and inspector UIs. */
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

/** Aggregated fallback statistics excluding intentional `fallback_only_mode` from fallback rate. */
export interface FallbackTelemetrySummary {
  readonly totalRoleSeats: number;
  readonly fallbackRoleSeats: number;
  readonly fallbackRate: number;
  readonly byCause: Readonly<Record<FallbackCause, number>>;
  readonly benchmarkInvalidated: boolean;
}

/** Persistent per-major-power memory envelopes and prior theater operational plans. */
export interface PowerTurnMemoryState {
  readonly intelEnvelope: MemoryEnvelope | null;
  readonly strategicEnvelope: MemoryEnvelope | null;
  readonly priorTheaterPlans: Readonly<Record<CommandNodeId, TheaterPlanBundle>>;
}

/** Result summary of a single executed `MajorPower` turn. */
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

/** Secret extraction context driving `CINV-3` longest-first redaction. */
export interface SecretScrubContext {
  readonly apiKeys?: readonly string[];
  readonly headers?: Readonly<Record<string, string>>;
  readonly urls?: readonly string[];
}

/** Options configuring `createHttpProviderAdapter`. */
export interface HttpTransportOptions {
  readonly fetchFn?: typeof fetch;
  readonly proxyUrl?: string;
  readonly maxResponseBytes?: number;
  readonly defaultCallTimeoutMs?: number;
  readonly scrubContext?: SecretScrubContext;
}

/** Opaque match-scoped runtime handle owning provider semaphores and 3-state circuit breakers. */
export interface ProviderRuntimeState {
  readonly brand: "ProviderRuntimeState";
}

/** Deterministic mock handler callback passed to `createMockProviderAdapter`. */
export type MockProviderHandler = (
  request: LlmCallRequest
) => Promise<OrchestratorResult<LlmCallResponse>> | OrchestratorResult<LlmCallResponse>;

/** Typed request body accepted by `POST /api/llm/proxy`. */
export interface ProxyLlmRequest {
  readonly targetUrl: string;
  readonly headers: Readonly<Record<string, string>>;
  readonly body: unknown;
  readonly correlation: CorrelationContext;
  readonly timeoutMs?: number;
}

/** Typed HTTP 200 wrapper payload returned by `POST /api/llm/proxy`. */
export interface ProxyLlmResponse {
  readonly status: number;
  readonly headers: Readonly<Record<string, string>>;
  readonly bodyText: string;
}

/** Typed non-2xx proxy error payload paired with `X-OpenHex-Proxy-Error: 1`. */
export interface ProxyErrorResponse {
  readonly error: OrchestratorError;
  readonly correlation?: CorrelationContext;
}

/** Cut-5-aligned optional `@open-hex/wasm-bridge` instance contract. */
export interface WasmBridgeInstance {
  abiVersion(): string;
  handleRequest(requestJson: string): string;
  free(): void;
}

/** Cut-5-aligned optional `@open-hex/wasm-bridge` module entrypoint contract. */
export interface WasmBridgeModule {
  initWasm(options?: { readonly forceFreshInstance?: boolean }): Promise<WasmBridgeInstance>;
}

/** Options configuring browser-safe `createWasmEngineTransport`. */
export interface WasmTransportOptions {
  readonly wasmModule?: WasmBridgeModule;
  readonly storage?: StorageAdapter;
  readonly packScenarioDir?: (scenarioDir: string) => Promise<OrchestratorResult<Uint8Array>>;
  readonly restoreSession?: (
    freshTransport: EngineTransport,
    storage?: StorageAdapter
  ) => Promise<OrchestratorResult<EngineStateSummary>>;
}

/** Shared execution inputs inherited by `RunMajorPowerTurnInput` and `RunMatchLoopInput`. */
export interface RunExecutionBase {
  readonly matchId: string;
  readonly matchSeed: MatchSeedHex;
  readonly config: RuntimeOrchestratorConfig;
  readonly transport: EngineTransport;
  readonly providers: Readonly<Record<string, LlmProviderAdapter>>;
  readonly providerRuntimeState?: ProviderRuntimeState;
  readonly fallbackPolicy?: FallbackPolicy;
  readonly signal?: AbortSignal;
  readonly jitterFn?: (attempt: number, baseDelayMs: number) => number;
  readonly sleepFn?: (ms: number, signal: AbortSignal) => Promise<void>;
  readonly onTelemetry?: (record: RoleDispatchRecord) => void;
}

/** Input contract for `runMajorPowerTurn`. */
export interface RunMajorPowerTurnInput extends RunExecutionBase {
  readonly memoryState?: PowerTurnMemoryState;
  readonly fallbackOnly?: boolean;
  readonly roundRemainingMs?: number;
  readonly roundRemainingTokens?: number;
}

/** Input contract for `runMatchLoop`. */
export interface RunMatchLoopInput extends RunExecutionBase {
  readonly maxPowerTurns: number;
  readonly initialMemoryByPower?: Readonly<Record<MajorPowerId, PowerTurnMemoryState>>;
  readonly fallbackOnlyPowers?: Readonly<Record<MajorPowerId, boolean>>;
  readonly onTurnComplete?: (outcome: PowerTurnOutcome) => Promise<void> | void;
}

/** Result summary of a multi-turn `runMatchLoop` execution. */
export interface MatchRunOutcome {
  readonly matchId: string;
  readonly turnsCompleted: number;
  readonly victor: PlayableSide | null;
  readonly finalStateSummary: EngineStateSummary;
  readonly turnOutcomes: readonly PowerTurnOutcome[];
  readonly memoryByPower: Readonly<Record<MajorPowerId, PowerTurnMemoryState>>;
  readonly aggregateFallbackSummary: FallbackTelemetrySummary;
}

/** Options configuring Node `createStdioEngineTransport`. */
export interface StdioTransportOptions {
  readonly engineBin?: string;
  readonly engineArgs?: readonly string[];
  readonly env?: Readonly<Record<string, string | undefined>>;
  readonly workspaceRoot?: string;
  readonly startupTimeoutMs?: number;
  readonly requestTimeoutMs?: number;
  readonly installSignalHandlers?: boolean;
}

/** Options configuring Node `startLocalLauncherServer`. */
export interface LocalLauncherOptions {
  readonly host?: string;
  readonly port?: number;
  readonly webDistDir?: string;
  readonly scenarioDir?: string;
  readonly scenarioArchivePath?: string;
  readonly callTimeoutMs?: number;
  readonly proxyMaxRequestBytes?: number;
  readonly proxyMaxResponseBytes?: number;
  readonly fetchFn?: typeof fetch;
}

/** Running local launcher handle supporting graceful drain and shutdown. */
export interface LocalLauncherHandle {
  readonly url: string;
  readonly port: number;
  close(): Promise<void>;
}

/** Injectable I/O and environment hooks for programmatic `runCli` execution. */
export interface CliRuntimeIo {
  readonly stdout?: (line: string) => void;
  readonly stderr?: (line: string) => void;
  readonly env?: Readonly<Record<string, string | undefined>>;
  readonly cwd?: string;
  readonly signal?: AbortSignal;
}

/** Single deterministic turn-replay stream entry persisted inside `CliSessionFile`. */
export type CliReplayStreamEntry =
  | { readonly kind: "action"; readonly action: TurnAction }
  | { readonly kind: "end_turn" };

/** Verified state-hash checkpoint anchored to an index inside `CliSessionFile.replayStream`. */
export interface CliSessionCheckpoint {
  readonly afterStreamIndex: number;
  readonly stateHash: DigestHex;
}

/** Fail-closed Cut 7 JSON CLI session schema forbidding credentials and unknown keys. */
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
