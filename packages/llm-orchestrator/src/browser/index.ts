/**
 * Browser-safe public entrypoint for `@open-hex/llm-orchestrator` (`design.md` §2.2.1–§2.2.4).
 *
 * Exports strictly zero-`node:*` normative constants, TypeScript contracts, runtime
 * configuration validation, URL/secret security helpers, HTTP/mock provider adapters,
 * match-scoped `ProviderRuntimeState`, `StaffCycleCoordinator` (`runMajorPowerTurn`,
 * `runMatchLoop`), default `FallbackPolicy`, and browser-safe `createWasmEngineTransport`.
 */

export {
  AUTH_HEADER_NAMES,
  CONFIG_VERSION,
  CREDENTIAL_CONFIG_KEYS,
  DEFAULT_ANTHROPIC_API_VERSION,
  DEFAULT_BENCHMARK_MAX_FALLBACK_RATE,
  DEFAULT_CALL_TIMEOUT_MS,
  DEFAULT_CLOUD_CONCURRENCY,
  DEFAULT_LAUNCHER_HOST,
  DEFAULT_LAUNCHER_PORT,
  DEFAULT_MAX_LLM_MAJOR_POWERS,
  DEFAULT_MAX_OUTPUT_TOKENS,
  DEFAULT_MAX_SEMANTIC_RETRIES,
  DEFAULT_MAX_STAFF_STAGES,
  DEFAULT_MAX_THEATERS_PER_POWER,
  DEFAULT_MAX_TRANSPORT_RETRIES,
  DEFAULT_OUTAGE_CONSECUTIVE_FAILURES,
  DEFAULT_POWER_TOKEN_BUDGET,
  DEFAULT_POWER_TURN_TIMEOUT_MS,
  DEFAULT_PROXY_MAX_REQUEST_BYTES,
  DEFAULT_PROXY_MAX_RESPONSE_BYTES,
  DEFAULT_RETRY_AFTER_CAP_MS,
  DEFAULT_ROUND_TOKEN_BUDGET,
  DEFAULT_ROUND_TIMEOUT_MS,
  DEFAULT_STDIO_REQUEST_TIMEOUT_MS,
  DEFAULT_STDIO_STARTUP_TIMEOUT_MS,
  LOOPBACK_CONCURRENCY,
  MAX_ARCHIVE_COMPRESSED_BYTES,
  MAX_ARCHIVE_ENTRIES,
  MAX_CALL_TIMEOUT_MS,
  MAX_OPENHEX_BASE64_DECODED_BYTES,
  MAX_REL_PATH_BYTES,
  MAX_REL_PATH_SEGMENTS,
  MAX_SINGLE_FILE_BYTES,
  MAX_STDIO_LINE_BYTES,
  MAX_TOTAL_DECOMPRESSED_BYTES,
  PROTOCOL_ABI_VERSION,
  PROXY_RESPONSE_ALLOWLIST_HEADERS,
  STAGE3_MIN_RESERVE_MS
} from "./constants.js";

export type {
  CliReplayStreamEntry,
  CliRuntimeIo,
  CliSessionCheckpoint,
  CliSessionFile,
  CorrelationContext,
  EngineTransport,
  FallbackCause,
  FallbackPolicy,
  FallbackPolicyMode,
  FallbackTelemetrySummary,
  HttpTransportOptions,
  LlmCallRequest,
  LlmCallResponse,
  LlmProviderAdapter,
  LlmTokenUsage,
  LocalLauncherConfig,
  LocalLauncherHandle,
  LocalLauncherOptions,
  MatchRunOutcome,
  MockProviderHandler,
  OrchestratorError,
  OrchestratorErrorCode,
  OrchestratorLimitsConfig,
  OrchestratorResult,
  PowerTurnMemoryState,
  PowerTurnOutcome,
  ProviderKind,
  ProviderProfileConfig,
  ProviderRuntimeState,
  ProxyErrorResponse,
  ProxyLlmRequest,
  ProxyLlmResponse,
  RoleDispatchRecord,
  RunExecutionBase,
  RunMajorPowerTurnInput,
  RunMatchLoopInput,
  RuntimeOrchestratorConfig,
  SecretScrubContext,
  StaffDispatchEntry,
  StdioTransportOptions,
  StorageAdapter,
  TheaterFallbackResolution,
  WasmBridgeInstance,
  WasmBridgeModule,
  WasmTransportOptions
} from "./types.js";

export { validateRuntimeConfig } from "./config.js";
export { runMajorPowerTurn, runMatchLoop } from "./coordinator.js";
export { createDefaultFallbackPolicy } from "./fallback_policy.js";
export { createHttpProviderAdapter } from "./provider_http.js";
export { createMockProviderAdapter } from "./provider_mock.js";
export { createProviderRuntimeState } from "./runtime_state.js";
export { scrubSecrets, validateOutboundUrl } from "./security.js";
export { createWasmEngineTransport } from "./wasm_transport.js";
