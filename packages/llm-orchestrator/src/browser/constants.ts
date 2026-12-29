/**
 * Normative constants, default guardrails, header sets, and re-exported protocol
 * ABI fingerprint for `@open-hex/llm-orchestrator` (`design.md` §2.2.2).
 */

import {
  MAX_STAFF_STAGES,
  MAX_THEATERS_PER_POWER
} from "@open-hex/agent-prompts-and-memory";
import { PROTOCOL_ABI_VERSION } from "@open-hex/protocol-types";

export { PROTOCOL_ABI_VERSION };

/** Exact runtime configuration schema version (`RSK-077`, `RSK-106`). */
export const CONFIG_VERSION = "1.0" as const;

/** Default Anthropic Messages API `anthropic-version` header value. */
export const DEFAULT_ANTHROPIC_API_VERSION = "2026-10-21" as const;

/** Case-insensitive auth-bearing outbound header names (`CINV-3`). */
export const AUTH_HEADER_NAMES = [
  "authorization",
  "x-api-key",
  "x-goog-api-key",
  "api-key"
] as const;

/** Credential and endpoint keys forbidden in launcher configs and saved sessions (`CINV-3`). */
export const CREDENTIAL_CONFIG_KEYS = [
  "apiKey",
  "apiKeyEnv",
  "extraHeaders",
  "baseUrl"
] as const;

/** Safe upstream response headers forwarded by `POST /api/llm/proxy`. */
export const PROXY_RESPONSE_ALLOWLIST_HEADERS = [
  "content-type",
  "retry-after",
  "x-request-id",
  "request-id"
] as const;

/** Mandatory loopback bind host for the local launcher and proxy. */
export const DEFAULT_LAUNCHER_HOST = "127.0.0.1" as const;

/** Deterministic default launcher port preventing silent IndexedDB origin drift (`RSK-140`). */
export const DEFAULT_LAUNCHER_PORT = 41731;

/** Runtime sanity ceiling on LLM-controlled major powers (`RSK-041`). */
export const DEFAULT_MAX_LLM_MAJOR_POWERS = 8;

/** Runtime ceiling on theaters per major power. */
export const DEFAULT_MAX_THEATERS_PER_POWER = MAX_THEATERS_PER_POWER;

/** Runtime ceiling on sequential waves in `staff_cycle`. */
export const DEFAULT_MAX_STAFF_STAGES = MAX_STAFF_STAGES;

/** Default per-LLM-call timeout in milliseconds (`RSK-009`). */
export const DEFAULT_CALL_TIMEOUT_MS = 60_000;

/** Hard ceiling on `callTimeoutMs` keeping requests under Node 22 fetch 300s timers (`RSK-138`). */
export const MAX_CALL_TIMEOUT_MS = 290_000;

/** Maximum signed 32-bit timer delay in milliseconds safe for `setTimeout` without overflow. */
export const MAX_INT32_TIMEOUT_MS = 2_147_483_647;

/** Default wall-clock ceiling per major power turn in milliseconds (`RSK-089`). */
export const DEFAULT_POWER_TURN_TIMEOUT_MS = 300_000;

/** Minimum Stage 3 barrier headroom reserved from `powerTurnTimeoutMs`. */
export const STAGE3_MIN_RESERVE_MS = 10_000;

/** Default outer wall-clock ceiling across a full campaign round (`RSK-089`). */
export const DEFAULT_ROUND_TIMEOUT_MS = 900_000;

/** Default combined input and output token ceiling per major power turn. */
export const DEFAULT_POWER_TOKEN_BUDGET = 120_000;

/** Default outer combined token ceiling across a full round. */
export const DEFAULT_ROUND_TOKEN_BUDGET = 480_000;

/** Default per-role `maxOutputTokens` ceiling sent on outbound LLM requests (`RSK-141`). */
export const DEFAULT_MAX_OUTPUT_TOKENS = 4_096;

/** Default `FowView`-only semantic retries per role seat. */
export const DEFAULT_MAX_SEMANTIC_RETRIES = 2;

/** Default bounded jittered exponential-backoff transport retries (`RSK-139`). */
export const DEFAULT_MAX_TRANSPORT_RETRIES = 3;

/** Maximum honored `Retry-After` delay in milliseconds before clamping. */
export const DEFAULT_RETRY_AFTER_CAP_MS = 15_000;

/** Consecutive transport-exhausted failures tripping the 3-state circuit breaker. */
export const DEFAULT_OUTAGE_CONSECUTIVE_FAILURES = 3;

/** Default per-provider concurrency semaphore ceiling for non-loopback endpoints. */
export const DEFAULT_CLOUD_CONCURRENCY = 4;

/** Mandatory concurrency ceiling on canonical loopback GPU endpoints. */
export const LOOPBACK_CONCURRENCY = 1;

/** Maximum proxy request body size in bytes (2 MiB, `RSK-138`). */
export const DEFAULT_PROXY_MAX_REQUEST_BYTES = 2_097_152;

/** Maximum proxy and upstream response body size in bytes (2 MiB). */
export const DEFAULT_PROXY_MAX_RESPONSE_BYTES = 2_097_152;

/** Startup handshake timeout for `open-hex-stdio-host` in milliseconds (`RSK-131`). */
export const DEFAULT_STDIO_STARTUP_TIMEOUT_MS = 10_000;

/** Per-request timeout for `open-hex-stdio-host` in milliseconds. */
export const DEFAULT_STDIO_REQUEST_TIMEOUT_MS = 30_000;

/** Maximum JSON-line frame length matching Cut 5 `tactical_executor` (32 MiB). */
export const MAX_STDIO_LINE_BYTES = 33_554_432;

/** Maximum decoded `.openhex` archive size accepted over `open_hex_archive_base64` (23 MiB). */
export const MAX_OPENHEX_BASE64_DECODED_BYTES = 24_117_248;

/** Cut 1 `scenario_schema` maximum entry count in packed `.openhex` archives. */
export const MAX_ARCHIVE_ENTRIES = 1_024;

/** Cut 1 `scenario_schema` maximum single decompressed entry size in bytes (64 MiB). */
export const MAX_SINGLE_FILE_BYTES = 67_108_864;

/** Cut 1 `scenario_schema` maximum total decompressed archive size in bytes (256 MiB). */
export const MAX_TOTAL_DECOMPRESSED_BYTES = 268_435_456;

/** Cut 1 `scenario_schema` maximum compressed `.openhex` archive size in bytes (256 MiB). */
export const MAX_ARCHIVE_COMPRESSED_BYTES = 268_435_456;

/** Cut 1 `scenario_schema` maximum UTF-8 byte length of any archive-relative path. */
export const MAX_REL_PATH_BYTES = 1_024;

/** Cut 1 `scenario_schema` maximum path segment count per archive entry. */
export const MAX_REL_PATH_SEGMENTS = 32;

/** Default fallback-rate threshold invalidating a benchmark run (`RSK-035`). */
export const DEFAULT_BENCHMARK_MAX_FALLBACK_RATE = 0.25;

/** Set of lowercase auth-bearing outbound HTTP header names. */
export const AUTH_HEADER_NAME_SET: ReadonlySet<string> = new Set(AUTH_HEADER_NAMES);

/** Set of lowercase safe non-secret header names excluded from literal body scrubbing. */
export const ALLOWLISTED_NON_SECRET_HEADER_SET: ReadonlySet<string> = new Set([
  "content-type",
  "accept",
  "anthropic-version",
  "user-agent"
]);

/** Set of lowercase ambient browser headers stripped from upstream LLM requests. */
export const AMBIENT_STRIPPED_HEADER_SET: ReadonlySet<string> = new Set([
  "host",
  "origin",
  "referer",
  "cookie"
]);

/** Set of lowercase HTTP/1.1 hop-by-hop headers stripped from upstream LLM requests. */
export const HOP_BY_HOP_HEADER_SET: ReadonlySet<string> = new Set([
  "connection",
  "keep-alive",
  "proxy-authenticate",
  "proxy-authorization",
  "te",
  "trailer",
  "transfer-encoding",
  "upgrade"
]);

/** Set of HTTP status codes classified as retryable transient provider failures. */
export const TRANSIENT_HTTP_STATUS_SET: ReadonlySet<number> = new Set([
  408, 429, 500, 502, 503, 504
]);

/** Set of lowercase query parameter names treated as secret tokens during URL scrubbing. */
export const SECRET_QUERY_PARAMETER_SET: ReadonlySet<string> = new Set([
  "key",
  "api_key",
  "apikey",
  "token",
  "access_token",
  "secret"
]);

/** Ordered list of all fallback causes tallied in `FallbackTelemetrySummary.byCause`. */
export const ALL_FALLBACK_CAUSES = [
  "schema_validation_failed",
  "semantic_retry_exhausted",
  "stage2_action_illegal",
  "stage3_subtree_invalid",
  "provider_refusal",
  "provider_terminal_error",
  "provider_transient_exhausted",
  "outage_short_circuit",
  "timeout",
  "budget_exceeded",
  "aborted",
  "fallback_only_mode"
] as const;

/** Lowercase correlation header names paired with `CorrelationContext` fields. */
export const CORRELATION_HEADER_MAP = {
  match_id: "x-openhex-correlation-match-id",
  turn_seq: "x-openhex-correlation-turn-seq",
  major_power_id: "x-openhex-correlation-major-power-id",
  stage_id: "x-openhex-correlation-stage-id",
  role_id: "x-openhex-correlation-role-id",
  attempt: "x-openhex-correlation-attempt"
} as const;
