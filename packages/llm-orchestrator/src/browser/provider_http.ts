/**
 * Shared single-attempt secret-scrubbing HTTP provider adapter supporting
 * `openai_compatible`, `anthropic`, native `gemini`, and browser same-origin
 * `/api/llm/proxy` wrapping (`design.md` §2.3.2; covers `G-3`, `INV-2`).
 */

import { isValidGeminiModelName, validateProviderProfile, validateProxyUrl } from "./config.js";
import {
  AMBIENT_STRIPPED_HEADER_SET,
  AUTH_HEADER_NAME_SET,
  CORRELATION_HEADER_MAP,
  DEFAULT_ANTHROPIC_API_VERSION,
  DEFAULT_CALL_TIMEOUT_MS,
  DEFAULT_PROXY_MAX_RESPONSE_BYTES,
  HOP_BY_HOP_HEADER_SET,
  MAX_CALL_TIMEOUT_MS,
  TRANSIENT_HTTP_STATUS_SET
} from "./constants.js";
import { buildScrubContextFromProfile, scrubSecrets } from "./security.js";
import {
  errorResult,
  formatUntrustedPrimitiveSafely,
  isAbortError,
  isPlainObject,
  isSafeIntegerInRange,
  okResult,
  parseJsonSafely
} from "./shared_helpers.js";
import type {
  CorrelationContext,
  HttpTransportOptions,
  LlmCallRequest,
  LlmCallResponse,
  LlmProviderAdapter,
  OrchestratorErrorCode,
  OrchestratorResult,
  ProviderProfileConfig,
  ProxyErrorResponse,
  ProxyLlmRequest,
  ProxyLlmResponse,
  SecretScrubContext
} from "./types.js";

/** Non-retryable proxy error codes whose retryable bit must remain false regardless of payload. */
const NON_RETRYABLE_PROXY_ERROR_CODES: ReadonlySet<OrchestratorErrorCode> = new Set([
  "PROXY_PAYLOAD_TOO_LARGE",
  "PROXY_ORIGIN_FORBIDDEN",
  "TRANSPORT_SECURITY_VIOLATION",
  "INVALID_CONFIGURATION"
]);

/** Gemini candidate refusal reasons mapped strictly to non-retryable `PROVIDER_REFUSAL`. */
const GEMINI_REFUSAL_FINISH_REASONS: ReadonlySet<string> = new Set([
  "SAFETY",
  "RECITATION",
  "BLOCKLIST",
  "PROHIBITED_CONTENT",
  "SPII"
]);

/** UTF-8 decoder used to convert bounded response byte arrays into text. */
const UTF8_DECODER = new TextDecoder("utf-8", { fatal: false });

/** Maximum character length of scrubbed upstream error snippets retained in diagnostics. */
const MAX_ERROR_SNIPPET_CHARS = 256;

/** Exact marker emitted by `scrubSecrets`, kept intact across snippet truncation boundaries. */
const REDACTED_MARKER = "[REDACTED]";

/** Prepared dialect-specific HTTP wire request prior to direct or proxied dispatch. */
interface PreparedDialectRequest {
  readonly targetUrl: string;
  readonly headers: Record<string, string>;
  readonly body: Record<string, unknown>;
}

/** Normalized upstream HTTP response consumed identically across direct and proxy modes. */
interface NormalizedUpstreamHttpResponse {
  readonly status: number;
  readonly headers: Readonly<Record<string, string>>;
  readonly bodyText: string;
}

/** Resolved immutable runtime settings for a single-attempt HTTP provider adapter. */
interface ResolvedHttpAdapterContext {
  readonly profile: ProviderProfileConfig;
  readonly canonicalBaseUrl: string;
  readonly effectiveTimeoutMs: number;
  readonly maxResponseBytes: number;
  readonly fetchImplementation: typeof fetch;
  readonly proxyUrl: string | undefined;
  readonly scrubContext: SecretScrubContext;
}

/** Clamps an untrusted numeric token usage field to a finite non-negative integer. */
function toNonNegativeTokenCount(candidate: unknown): number {
  return typeof candidate === "number" && Number.isFinite(candidate)
    ? Math.max(0, Math.floor(candidate))
    : 0;
}

/** Slices scrubbed error text to at most `maxChars` without splitting a trailing `[REDACTED]`. */
function truncateScrubbedSnippet(scrubbedText: string, maxChars: number): string {
  if (scrubbedText.length <= maxChars) {
    return scrubbedText;
  }
  const searchStart = Math.max(0, maxChars - (REDACTED_MARKER.length - 1));
  const splitMarkerIndex = scrubbedText.indexOf(REDACTED_MARKER, searchStart);
  if (
    splitMarkerIndex >= 0 &&
    splitMarkerIndex < maxChars &&
    splitMarkerIndex + REDACTED_MARKER.length > maxChars
  ) {
    return splitMarkerIndex > 0
      ? scrubbedText.slice(0, splitMarkerIndex)
      : REDACTED_MARKER;
  }
  return scrubbedText.slice(0, maxChars);
}

/**
 * Parses a numeric seconds or HTTP-date `Retry-After` header into non-negative milliseconds.
 *
 * @param headerValue - Raw `Retry-After` HTTP header string, if present.
 * @returns Non-negative delay in milliseconds, or `undefined` when missing or unparseable.
 */
export function parseRetryAfterMs(headerValue: string | undefined): number | undefined {
  if (!headerValue) {
    return undefined;
  }
  const trimmed = headerValue.trim();
  if (trimmed.length === 0) {
    return undefined;
  }
  if (/^\d+$/.test(trimmed)) {
    const seconds = Number(trimmed);
    return Number.isFinite(seconds) ? Math.max(0, seconds * 1000) : undefined;
  }
  const parsedTimestamp = Date.parse(trimmed);
  if (!Number.isNaN(parsedTimestamp)) {
    return Math.max(0, parsedTimestamp - Date.now());
  }
  return undefined;
}

/**
 * Reports whether a lowercase HTTP header name must be stripped before upstream dispatch
 * (ambient browser headers, HTTP/1.1 hop-by-hop headers, `sec-fetch-*`, and correlation headers).
 *
 * @param loweredName - Lowercase HTTP header name.
 * @returns `true` when the header must be stripped from outbound provider requests.
 */
export function isStrippedOutboundHeader(loweredName: string): boolean {
  return (
    AMBIENT_STRIPPED_HEADER_SET.has(loweredName) ||
    HOP_BY_HOP_HEADER_SET.has(loweredName) ||
    loweredName.startsWith("sec-fetch-") ||
    loweredName.startsWith("x-openhex-correlation-")
  );
}

/** Merges profile headers, stripping disallowed headers and avoiding duplicate auth headers. */
function buildCleanUpstreamHeaders(
  profile: ProviderProfileConfig,
  defaultAuthHeader: readonly [string, string] | null,
  extraRequiredHeaders: Readonly<Record<string, string>>
): Record<string, string> {
  const cleaned: Record<string, string> = {};
  let hasCustomAuthHeader = false;

  if (profile.extraHeaders) {
    for (const [headerName, headerValue] of Object.entries(profile.extraHeaders)) {
      const lowered = headerName.toLowerCase();
      if (
        lowered === "content-type" ||
        lowered === "content-length" ||
        isStrippedOutboundHeader(lowered)
      ) {
        continue;
      }
      if (AUTH_HEADER_NAME_SET.has(lowered)) {
        hasCustomAuthHeader = true;
      }
      cleaned[headerName] = headerValue;
    }
  }

  for (const [headerName, headerValue] of Object.entries(extraRequiredHeaders)) {
    const lowered = headerName.toLowerCase();
    const existingKey = Object.keys(cleaned).find((key) => key.toLowerCase() === lowered);
    if (!existingKey) {
      cleaned[headerName] = headerValue;
    }
  }

  if (defaultAuthHeader !== null && !hasCustomAuthHeader) {
    const [authName, authValue] = defaultAuthHeader;
    cleaned[authName] = authValue;
  }

  cleaned["Content-Type"] = "application/json";
  return cleaned;
}

/** Constructs the browser-to-proxy `X-OpenHex-Correlation-*` header map from `correlation`. */
function buildCorrelationHeaders(correlation: CorrelationContext): Record<string, string> {
  return {
    [CORRELATION_HEADER_MAP.match_id]: correlation.match_id,
    [CORRELATION_HEADER_MAP.turn_seq]: String(correlation.turn_seq),
    [CORRELATION_HEADER_MAP.major_power_id]: correlation.major_power_id,
    [CORRELATION_HEADER_MAP.stage_id]: correlation.stage_id,
    [CORRELATION_HEADER_MAP.role_id]: correlation.role_id,
    [CORRELATION_HEADER_MAP.attempt]: String(correlation.attempt)
  };
}

/** Builds dialect-specific URL, headers, and JSON body for one `LlmCallRequest`. */
function buildDialectRequest(
  profile: ProviderProfileConfig,
  canonicalBaseUrl: string,
  request: LlmCallRequest
): OrchestratorResult<PreparedDialectRequest> {
  if (profile.kind === "openai_compatible") {
    const maxTokensKey = profile.maxTokensField ?? "max_completion_tokens";
    const defaultAuth = profile.apiKey
      ? (["Authorization", `Bearer ${profile.apiKey}`] as const)
      : null;
    return okResult({
      targetUrl: `${canonicalBaseUrl}/chat/completions`,
      headers: buildCleanUpstreamHeaders(profile, defaultAuth, {}),
      body: {
        model: request.model,
        messages: [
          { role: "system", content: request.staticPrefix },
          { role: "user", content: request.dynamicContext }
        ],
        response_format: {
          type: "json_schema",
          json_schema: {
            name: request.schemaName,
            strict: true,
            schema: request.providerOutputSchema
          }
        },
        [maxTokensKey]: request.maxOutputTokens
      }
    });
  }

  if (profile.kind === "anthropic") {
    const defaultAuth = profile.apiKey
      ? (["Authorization", `Bearer ${profile.apiKey}`] as const)
      : null;
    return okResult({
      targetUrl: `${canonicalBaseUrl}/messages`,
      headers: buildCleanUpstreamHeaders(profile, defaultAuth, {
        "anthropic-version": profile.apiVersion ?? DEFAULT_ANTHROPIC_API_VERSION
      }),
      body: {
        model: request.model,
        max_tokens: request.maxOutputTokens,
        system: [
          {
            type: "text",
            text: request.staticPrefix,
            cache_control: { type: "ephemeral" }
          }
        ],
        messages: [{ role: "user", content: request.dynamicContext }],
        output_config: {
          format: {
            type: "json_schema",
            schema: request.providerOutputSchema
          }
        }
      }
    });
  }

  if (profile.kind === "gemini") {
    if (!isValidGeminiModelName(request.model)) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "Gemini request model contains forbidden path or control characters.",
        false
      );
    }
    const defaultAuth = profile.apiKey ? (["x-goog-api-key", profile.apiKey] as const) : null;
    return okResult({
      targetUrl: `${canonicalBaseUrl}/models/${encodeURIComponent(request.model)}:generateContent`,
      headers: buildCleanUpstreamHeaders(profile, defaultAuth, {}),
      body: {
        systemInstruction: {
          parts: [{ text: request.staticPrefix }]
        },
        contents: [
          {
            role: "user",
            parts: [{ text: request.dynamicContext }]
          }
        ],
        generationConfig: {
          responseMimeType: "application/json",
          responseJsonSchema: request.providerOutputSchema,
          maxOutputTokens: request.maxOutputTokens
        }
      }
    });
  }

  return errorResult(
    "INVALID_CONFIGURATION",
    `Unsupported HTTP provider kind "${profile.kind}".`,
    false
  );
}

/**
 * Streams a Fetch `Response` body incrementally, enforcing `maxBytes` before UTF-8 decoding
 * and checking `content-length` before buffering when `response.body === null`.
 *
 * @param response - Upstream HTTP `Response` to read.
 * @param maxBytes - Maximum permitted response body size in bytes.
 * @returns Decoded UTF-8 response body text, or `PROXY_PAYLOAD_TOO_LARGE` when exceeded.
 */
export async function readResponseBodyWithByteCap(
  response: Response,
  maxBytes: number
): Promise<OrchestratorResult<string>> {
  if (response.body === null) {
    const contentLengthHeader = response.headers.get("content-length");
    if (contentLengthHeader !== null && /^\d+$/.test(contentLengthHeader.trim())) {
      const declaredBytes = Number(contentLengthHeader.trim());
      if (Number.isFinite(declaredBytes) && declaredBytes > maxBytes) {
        return errorResult(
          "PROXY_PAYLOAD_TOO_LARGE",
          `Upstream response exceeded maximum allowed size (${maxBytes} bytes).`,
          false
        );
      }
    }
    const rawBuffer = new Uint8Array(await response.arrayBuffer());
    if (rawBuffer.byteLength > maxBytes) {
      return errorResult(
        "PROXY_PAYLOAD_TOO_LARGE",
        `Upstream response exceeded maximum allowed size (${maxBytes} bytes).`,
        false
      );
    }
    return okResult(UTF8_DECODER.decode(rawBuffer));
  }

  const reader = response.body.getReader();
  const chunks: Uint8Array[] = [];
  let totalBytes = 0;

  try {
    while (true) {
      const step = await reader.read();
      if (step.done) {
        break;
      }
      const chunk = step.value;
      totalBytes += chunk.byteLength;
      if (totalBytes > maxBytes) {
        await reader.cancel().catch(() => undefined);
        return errorResult(
          "PROXY_PAYLOAD_TOO_LARGE",
          `Upstream response exceeded maximum allowed size (${maxBytes} bytes).`,
          false
        );
      }
      chunks.push(chunk);
    }
  } finally {
    reader.releaseLock();
  }

  const combined = new Uint8Array(totalBytes);
  let offset = 0;
  for (const chunk of chunks) {
    combined.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return okResult(UTF8_DECODER.decode(combined));
}

/** Extracts a lowercase header map from either a Fetch `Headers` instance or plain record. */
function collectLowercaseHeaders(
  headers: Headers | Readonly<Record<string, unknown>>
): Record<string, string> {
  const loweredHeaders: Record<string, string> = {};
  if (headers instanceof Headers) {
    headers.forEach((value, key) => {
      loweredHeaders[key.toLowerCase()] = value;
    });
    return loweredHeaders;
  }
  for (const [headerKey, headerValue] of Object.entries(headers)) {
    if (typeof headerValue === "string") {
      loweredHeaders[headerKey.toLowerCase()] = headerValue;
    }
  }
  return loweredHeaders;
}

/** Parses a 2xx `openai_compatible` Chat Completions JSON response into `LlmCallResponse`. */
function parseOpenAiCompatibleResponse(
  responseBody: Record<string, unknown>,
  fallbackModel: string,
  latencyMs: number,
  providerRequestId?: string
): OrchestratorResult<LlmCallResponse> {
  const choices = Array.isArray(responseBody.choices) ? responseBody.choices : [];
  const firstChoice = choices.length > 0 && isPlainObject(choices[0]) ? choices[0] : null;
  if (firstChoice === null) {
    return errorResult(
      "PROVIDER_TRANSIENT_ERROR",
      "OpenAI-compatible response contained no choices.",
      true
    );
  }
  const messageObject = isPlainObject(firstChoice.message) ? firstChoice.message : null;
  const finishReasonRaw = firstChoice.finish_reason;
  const refusalText =
    messageObject && typeof messageObject.refusal === "string" ? messageObject.refusal.trim() : "";

  if (refusalText.length > 0 || finishReasonRaw === "content_filter") {
    return errorResult(
      "PROVIDER_REFUSAL",
      "OpenAI-compatible provider refused the structured output request.",
      false
    );
  }

  const finishReason: LlmCallResponse["finishReason"] =
    finishReasonRaw === "stop"
      ? "stop"
      : finishReasonRaw === "length"
        ? "length"
        : "unknown";
  const rawText =
    messageObject && typeof messageObject.content === "string" ? messageObject.content : "";

  const usageObject = isPlainObject(responseBody.usage) ? responseBody.usage : {};
  const promptDetails = isPlainObject(usageObject.prompt_tokens_details)
    ? usageObject.prompt_tokens_details
    : {};

  return okResult({
    rawText,
    finishReason,
    usage: {
      inputTokens: toNonNegativeTokenCount(usageObject.prompt_tokens),
      outputTokens: toNonNegativeTokenCount(usageObject.completion_tokens),
      cachedInputTokens: toNonNegativeTokenCount(promptDetails.cached_tokens)
    },
    latencyMs,
    modelUsed: typeof responseBody.model === "string" ? responseBody.model : fallbackModel,
    ...(providerRequestId ? { providerRequestId } : {})
  });
}

/** Parses a 2xx `anthropic` Messages JSON response into `LlmCallResponse`. */
function parseAnthropicResponse(
  responseBody: Record<string, unknown>,
  fallbackModel: string,
  latencyMs: number,
  providerRequestId?: string
): OrchestratorResult<LlmCallResponse> {
  const stopReason = responseBody.stop_reason;
  if (stopReason === "refusal") {
    return errorResult(
      "PROVIDER_REFUSAL",
      "Anthropic provider refused the structured output request.",
      false
    );
  }
  if (stopReason === "model_context_window_exceeded") {
    return errorResult(
      "PROVIDER_TERMINAL_ERROR",
      "Anthropic request exceeded the model context window.",
      false
    );
  }

  const usageObject = isPlainObject(responseBody.usage) ? responseBody.usage : {};
  const baseInput = toNonNegativeTokenCount(usageObject.input_tokens);
  const cacheCreation = toNonNegativeTokenCount(usageObject.cache_creation_input_tokens);
  const cacheRead = toNonNegativeTokenCount(usageObject.cache_read_input_tokens);
  const outputTokens = toNonNegativeTokenCount(usageObject.output_tokens);
  const usage = {
    inputTokens: baseInput + cacheCreation + cacheRead,
    outputTokens,
    cachedInputTokens: cacheRead
  };
  const modelUsed = typeof responseBody.model === "string" ? responseBody.model : fallbackModel;

  if (stopReason === "schema_enforcement_failed") {
    return okResult({
      rawText: "",
      finishReason: "unknown",
      usage,
      latencyMs,
      modelUsed,
      ...(providerRequestId ? { providerRequestId } : {})
    });
  }

  const contentBlocks = Array.isArray(responseBody.content) ? responseBody.content : [];
  const textParts: string[] = [];
  for (const block of contentBlocks) {
    if (isPlainObject(block) && block.type === "text" && typeof block.text === "string") {
      textParts.push(block.text);
    }
  }

  const finishReason: LlmCallResponse["finishReason"] =
    stopReason === "end_turn"
      ? "stop"
      : stopReason === "max_tokens"
        ? "length"
        : "unknown";

  return okResult({
    rawText: textParts.join(""),
    finishReason,
    usage,
    latencyMs,
    modelUsed,
    ...(providerRequestId ? { providerRequestId } : {})
  });
}

/** Parses a 2xx native Google `gemini` `generateContent` JSON response into `LlmCallResponse`. */
function parseGeminiResponse(
  responseBody: Record<string, unknown>,
  fallbackModel: string,
  latencyMs: number,
  providerRequestId?: string
): OrchestratorResult<LlmCallResponse> {
  const promptFeedback = isPlainObject(responseBody.promptFeedback)
    ? responseBody.promptFeedback
    : null;
  if (
    promptFeedback !== null &&
    typeof promptFeedback.blockReason === "string" &&
    promptFeedback.blockReason.length > 0 &&
    promptFeedback.blockReason !== "BLOCK_REASON_UNSPECIFIED"
  ) {
    return errorResult(
      "PROVIDER_REFUSAL",
      "Gemini promptFeedback blocked the structured output request.",
      false
    );
  }

  const candidates = Array.isArray(responseBody.candidates) ? responseBody.candidates : [];
  const firstCandidate =
    candidates.length > 0 && isPlainObject(candidates[0]) ? candidates[0] : null;
  if (firstCandidate === null) {
    return errorResult(
      "PROVIDER_TRANSIENT_ERROR",
      "Gemini response contained no candidates.",
      true
    );
  }

  const finishReasonRaw = firstCandidate.finishReason;
  if (
    typeof finishReasonRaw === "string" &&
    GEMINI_REFUSAL_FINISH_REASONS.has(finishReasonRaw)
  ) {
    return errorResult(
      "PROVIDER_REFUSAL",
      "Gemini candidate terminated due to safety or policy refusal.",
      false
    );
  }

  const contentObject = isPlainObject(firstCandidate.content) ? firstCandidate.content : null;
  const parts = contentObject && Array.isArray(contentObject.parts) ? contentObject.parts : [];
  const textParts: string[] = [];
  for (const part of parts) {
    if (isPlainObject(part) && part.thought !== true && typeof part.text === "string") {
      textParts.push(part.text);
    }
  }

  const usageMetadata = isPlainObject(responseBody.usageMetadata)
    ? responseBody.usageMetadata
    : {};
  const finishReason: LlmCallResponse["finishReason"] =
    finishReasonRaw === "STOP"
      ? "stop"
      : finishReasonRaw === "MAX_TOKENS"
        ? "length"
        : "unknown";

  return okResult({
    rawText: textParts.join(""),
    finishReason,
    usage: {
      inputTokens: toNonNegativeTokenCount(usageMetadata.promptTokenCount),
      outputTokens:
        toNonNegativeTokenCount(usageMetadata.candidatesTokenCount) +
        toNonNegativeTokenCount(usageMetadata.thoughtsTokenCount),
      cachedInputTokens: toNonNegativeTokenCount(usageMetadata.cachedContentTokenCount)
    },
    latencyMs,
    modelUsed:
      typeof responseBody.modelVersion === "string" ? responseBody.modelVersion : fallbackModel,
    ...(providerRequestId ? { providerRequestId } : {})
  });
}

/** Classifies a normalized upstream HTTP response (direct or proxy-unwrapped) into `LlmCallResponse`. */
function classifyUpstreamHttpResponse(
  profile: ProviderProfileConfig,
  upstream: NormalizedUpstreamHttpResponse,
  fallbackModel: string,
  latencyMs: number,
  scrubContext: SecretScrubContext
): OrchestratorResult<LlmCallResponse> {
  if (upstream.status >= 300 && upstream.status < 400) {
    return errorResult(
      "TRANSPORT_SECURITY_VIOLATION",
      scrubSecrets(
        `Upstream provider attempted disallowed HTTP ${upstream.status} redirect.`,
        scrubContext
      ),
      false
    );
  }

  if (upstream.status < 200 || upstream.status >= 300) {
    const retryAfterMs = parseRetryAfterMs(upstream.headers["retry-after"]);
    // Scrub full bounded upstream body before truncating so boundary-straddling secrets cannot leak.
    const scrubbedBodySnippet = truncateScrubbedSnippet(
      scrubSecrets(upstream.bodyText, scrubContext),
      MAX_ERROR_SNIPPET_CHARS
    );
    if (TRANSIENT_HTTP_STATUS_SET.has(upstream.status)) {
      return errorResult(
        "PROVIDER_TRANSIENT_ERROR",
        `Provider returned transient HTTP ${upstream.status}: ${scrubbedBodySnippet}`,
        true,
        retryAfterMs !== undefined ? { retryAfterMs } : undefined
      );
    }
    return errorResult(
      "PROVIDER_TERMINAL_ERROR",
      `Provider returned terminal HTTP ${upstream.status}: ${scrubbedBodySnippet}`,
      false
    );
  }

  const parsedJson = parseJsonSafely(upstream.bodyText);
  if (!parsedJson.ok || !isPlainObject(parsedJson.value)) {
    return errorResult(
      "PROVIDER_TRANSIENT_ERROR",
      "Upstream provider returned malformed JSON response.",
      true
    );
  }

  const providerRequestId =
    upstream.headers["x-request-id"] ?? upstream.headers["request-id"];
  if (profile.kind === "openai_compatible") {
    return parseOpenAiCompatibleResponse(
      parsedJson.value,
      fallbackModel,
      latencyMs,
      providerRequestId
    );
  }
  if (profile.kind === "anthropic") {
    return parseAnthropicResponse(
      parsedJson.value,
      fallbackModel,
      latencyMs,
      providerRequestId
    );
  }
  return parseGeminiResponse(parsedJson.value, fallbackModel, latencyMs, providerRequestId);
}

/** Unwraps a same-origin `POST /api/llm/proxy` HTTP response into either a proxy error or upstream response. */
function unwrapProxyHttpResponse(
  proxyStatus: number,
  proxyHeaders: Readonly<Record<string, string>>,
  proxyBodyText: string,
  scrubContext: SecretScrubContext
): OrchestratorResult<NormalizedUpstreamHttpResponse> {
  if (proxyHeaders["x-openhex-proxy-error"] === "1") {
    const parsedProxyError = parseJsonSafely(proxyBodyText);
    if (
      parsedProxyError.ok &&
      isPlainObject(parsedProxyError.value) &&
      isPlainObject(parsedProxyError.value.error) &&
      typeof parsedProxyError.value.error.code === "string" &&
      parsedProxyError.value.error.code.length > 0
    ) {
      const errorPayload = parsedProxyError.value as unknown as ProxyErrorResponse;
      const code = errorPayload.error.code;
      const retryable = NON_RETRYABLE_PROXY_ERROR_CODES.has(code)
        ? false
        : Boolean(errorPayload.error.retryable);
      const rawMessage =
        typeof errorPayload.error.message === "string"
          ? errorPayload.error.message
          : formatUntrustedPrimitiveSafely(errorPayload.error.message ?? "Proxy error.");
      return errorResult(
        code,
        scrubSecrets(rawMessage, scrubContext),
        retryable,
        typeof errorPayload.error.retryAfterMs === "number" &&
          Number.isFinite(errorPayload.error.retryAfterMs)
          ? { retryAfterMs: errorPayload.error.retryAfterMs }
          : undefined
      );
    }
    return errorResult(
      "PROVIDER_TRANSIENT_ERROR",
      "Local LLM proxy returned a malformed error payload.",
      false
    );
  }

  if (proxyStatus !== 200) {
    const retryable = TRANSIENT_HTTP_STATUS_SET.has(proxyStatus);
    return errorResult(
      retryable ? "PROVIDER_TRANSIENT_ERROR" : "PROVIDER_TERMINAL_ERROR",
      `Local LLM proxy returned unexpected HTTP ${proxyStatus}.`,
      retryable
    );
  }

  const parsedEnvelope = parseJsonSafely(proxyBodyText);
  if (
    !parsedEnvelope.ok ||
    !isPlainObject(parsedEnvelope.value) ||
    typeof parsedEnvelope.value.status !== "number" ||
    !isPlainObject(parsedEnvelope.value.headers) ||
    typeof parsedEnvelope.value.bodyText !== "string"
  ) {
    return errorResult(
      "PROVIDER_TRANSIENT_ERROR",
      "Local LLM proxy returned a malformed ProxyLlmResponse envelope.",
      true
    );
  }

  const envelope = parsedEnvelope.value as unknown as ProxyLlmResponse;
  return okResult({
    status: envelope.status,
    headers: collectLowercaseHeaders(envelope.headers),
    bodyText: envelope.bodyText
  });
}

/** Builds the final URL, headers, and serialized JSON body for direct or proxy fetch dispatch. */
function buildOutboundFetchPayload(
  context: ResolvedHttpAdapterContext,
  prepared: PreparedDialectRequest,
  correlation: CorrelationContext
): {
  readonly dispatchUrl: string;
  readonly dispatchHeaders: Record<string, string>;
  readonly dispatchBodyString: string;
} {
  if (context.proxyUrl === undefined) {
    return {
      dispatchUrl: prepared.targetUrl,
      dispatchHeaders: prepared.headers,
      dispatchBodyString: JSON.stringify(prepared.body)
    };
  }
  const proxyPayload: ProxyLlmRequest = {
    targetUrl: prepared.targetUrl,
    headers: prepared.headers,
    body: prepared.body,
    correlation,
    timeoutMs: context.effectiveTimeoutMs
  };
  return {
    dispatchUrl: context.proxyUrl,
    dispatchHeaders: {
      "Content-Type": "application/json",
      ...buildCorrelationHeaders(correlation)
    },
    dispatchBodyString: JSON.stringify(proxyPayload)
  };
}

/** Classifies a thrown fetch or stream exception into `ABORTED` or scrubbed `PROVIDER_TRANSIENT_ERROR`. */
function classifyDispatchedHttpError(
  caughtError: unknown,
  requestSignal: AbortSignal,
  timeoutSignal: AbortSignal,
  effectiveTimeoutMs: number,
  scrubContext: SecretScrubContext
): OrchestratorResult<LlmCallResponse> {
  if (requestSignal.aborted) {
    return errorResult("ABORTED", "LLM request aborted by caller signal.", false);
  }
  if (timeoutSignal.aborted || isAbortError(caughtError)) {
    return errorResult(
      "PROVIDER_TRANSIENT_ERROR",
      `LLM provider call timed out after ${effectiveTimeoutMs} ms.`,
      true
    );
  }
  const rawMessage =
    caughtError instanceof Error ? caughtError.message : "Network transport failure.";
  return errorResult(
    "PROVIDER_TRANSIENT_ERROR",
    scrubSecrets(`Provider network error: ${rawMessage}`, scrubContext),
    true
  );
}

/** Dispatches one single-attempt structured HTTP or same-origin proxy call. */
async function dispatchStructuredHttpCall(
  context: ResolvedHttpAdapterContext,
  request: LlmCallRequest
): Promise<OrchestratorResult<LlmCallResponse>> {
  if (request.signal.aborted) {
    return errorResult("ABORTED", "LLM request aborted before dispatch.", false);
  }
  const prepared = buildDialectRequest(context.profile, context.canonicalBaseUrl, request);
  if (!prepared.ok) {
    return prepared;
  }

  const startedAtMs = Date.now();
  const timeoutController = new AbortController();
  const timeoutHandle = setTimeout(() => {
    timeoutController.abort();
  }, context.effectiveTimeoutMs);
  const combinedSignal = AbortSignal.any([request.signal, timeoutController.signal]);

  try {
    const outbound = buildOutboundFetchPayload(context, prepared.value, request.correlation);
    const httpResponse = await context.fetchImplementation(outbound.dispatchUrl, {
      method: "POST",
      headers: outbound.dispatchHeaders,
      body: outbound.dispatchBodyString,
      redirect: "manual",
      signal: combinedSignal
    });

    const latencyMs = Math.max(0, Date.now() - startedAtMs);
    if (
      httpResponse.type === "opaqueredirect" ||
      (httpResponse.status >= 300 && httpResponse.status < 400)
    ) {
      const locationHeader = httpResponse.headers.get("location") ?? "";
      await httpResponse.body?.cancel().catch(() => undefined);
      const redirectContext: SecretScrubContext = {
        ...context.scrubContext,
        urls: [
          ...(context.scrubContext.urls ?? []),
          ...(locationHeader ? [locationHeader] : [])
        ]
      };
      return errorResult(
        "TRANSPORT_SECURITY_VIOLATION",
        scrubSecrets(
          `Disallowed HTTP ${httpResponse.status} redirect blocked by transport security policy.`,
          redirectContext
        ),
        false
      );
    }

    const bodyResult = await readResponseBodyWithByteCap(httpResponse, context.maxResponseBytes);
    if (!bodyResult.ok) {
      return bodyResult;
    }
    const lowercaseHeaders = collectLowercaseHeaders(httpResponse.headers);
    const upstreamResult =
      context.proxyUrl !== undefined
        ? unwrapProxyHttpResponse(
            httpResponse.status,
            lowercaseHeaders,
            bodyResult.value,
            context.scrubContext
          )
        : okResult({
            status: httpResponse.status,
            headers: lowercaseHeaders,
            bodyText: bodyResult.value
          });
    if (!upstreamResult.ok) {
      return upstreamResult;
    }

    return classifyUpstreamHttpResponse(
      context.profile,
      upstreamResult.value,
      request.model,
      latencyMs,
      context.scrubContext
    );
  } catch (caughtError) {
    return classifyDispatchedHttpError(
      caughtError,
      request.signal,
      timeoutController.signal,
      context.effectiveTimeoutMs,
      context.scrubContext
    );
  } finally {
    clearTimeout(timeoutHandle);
  }
}

/**
 * Constructs a single-attempt, secret-scrubbing HTTP `LlmProviderAdapter` supporting
 * `openai_compatible`, `anthropic`, `gemini`, and optional same-origin browser proxy wrapping.
 *
 * Never retries internally; retries and circuit breaking are owned by `StaffCycleCoordinator`.
 *
 * @param profile - Provider profile validated against `design.md` §2.2.3.
 * @param options - Optional `fetchFn`, browser `proxyUrl`, byte cap, timeout, and scrub context.
 * @returns Single-attempt `LlmProviderAdapter` on success, or `INVALID_CONFIGURATION` /
 * `TRANSPORT_SECURITY_VIOLATION` on invalid inputs.
 */
export function createHttpProviderAdapter(
  profile: ProviderProfileConfig,
  options?: HttpTransportOptions
): OrchestratorResult<LlmProviderAdapter> {
  const profileCheck = validateProviderProfile(profile);
  if (!profileCheck.ok) {
    return profileCheck;
  }
  if (profileCheck.value.profile.kind === "mock") {
    return errorResult(
      "INVALID_CONFIGURATION",
      "createHttpProviderAdapter does not accept mock provider profiles; use createMockProviderAdapter.",
      false
    );
  }
  if (options?.proxyUrl !== undefined) {
    const proxyCheck = validateProxyUrl(options.proxyUrl);
    if (!proxyCheck.ok) {
      return proxyCheck;
    }
  }
  if (
    options?.defaultCallTimeoutMs !== undefined &&
    !isSafeIntegerInRange(options.defaultCallTimeoutMs, 1, MAX_CALL_TIMEOUT_MS)
  ) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `defaultCallTimeoutMs must be an integer in 1..=${MAX_CALL_TIMEOUT_MS}.`,
      false
    );
  }
  if (
    options?.maxResponseBytes !== undefined &&
    !isSafeIntegerInRange(options.maxResponseBytes, 1, Number.MAX_SAFE_INTEGER)
  ) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "maxResponseBytes must be a positive integer.",
      false
    );
  }

  const validatedProfile = profileCheck.value.profile;
  const context: ResolvedHttpAdapterContext = {
    profile: validatedProfile,
    canonicalBaseUrl: profileCheck.value.canonicalBaseUrl,
    effectiveTimeoutMs:
      validatedProfile.callTimeoutMs ?? options?.defaultCallTimeoutMs ?? DEFAULT_CALL_TIMEOUT_MS,
    maxResponseBytes: options?.maxResponseBytes ?? DEFAULT_PROXY_MAX_RESPONSE_BYTES,
    fetchImplementation: options?.fetchFn ?? fetch,
    proxyUrl: options?.proxyUrl,
    scrubContext: buildScrubContextFromProfile(validatedProfile, options?.scrubContext)
  };

  return okResult({
    providerId: validatedProfile.providerId,
    kind: validatedProfile.kind,
    invokeStructured(request: LlmCallRequest): Promise<OrchestratorResult<LlmCallResponse>> {
      return dispatchStructuredHttpCall(context, request);
    }
  });
}
