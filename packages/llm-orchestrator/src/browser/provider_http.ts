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

/** Parses numeric seconds or HTTP-date `Retry-After` header into non-negative milliseconds. */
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

/** Reports whether a lowercase header name must be stripped before upstream dispatch. */
export function isStrippedOutboundHeader(loweredName: string): boolean {
  return (
    AMBIENT_STRIPPED_HEADER_SET.has(loweredName) ||
    HOP_BY_HOP_HEADER_SET.has(loweredName) ||
    loweredName.startsWith("sec-fetch-") ||
    loweredName.startsWith("x-openhex-correlation-")
  );
}

/** Merges profile custom headers, stripping ambient/hop-by-hop/correlation headers and locking `Content-Type`. */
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
      if (lowered === "content-type" || isStrippedOutboundHeader(lowered)) {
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

  if (defaultAuthHeader !== null && (profile.apiKey !== undefined || !hasCustomAuthHeader)) {
    const [authName, authValue] = defaultAuthHeader;
    const loweredAuth = authName.toLowerCase();
    const existingAuthKey = Object.keys(cleaned).find((key) => key.toLowerCase() === loweredAuth);
    if (!existingAuthKey) {
      cleaned[authName] = authValue;
    }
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

/** Streams a `Response` body incrementally enforcing `maxBytes` prior to text decoding. */
async function readResponseBodyWithByteCap(
  response: Response,
  maxBytes: number
): Promise<OrchestratorResult<string>> {
  if (response.body === null) {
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

/** Extracts lowercase response header map from a Fetch `Headers` instance. */
function collectLowercaseHeaders(headers: Headers): Record<string, string> {
  const result: Record<string, string> = {};
  headers.forEach((value, key) => {
    result[key.toLowerCase()] = value;
  });
  return result;
}

/** Parses a 2xx `openai_compatible` Chat Completions JSON response into `LlmCallResponse`. */
function parseOpenAiCompatibleResponse(
  parsed: Record<string, unknown>,
  fallbackModel: string,
  latencyMs: number,
  providerRequestId?: string
): OrchestratorResult<LlmCallResponse> {
  const choices = Array.isArray(parsed.choices) ? parsed.choices : [];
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

  const usageObject = isPlainObject(parsed.usage) ? parsed.usage : {};
  const promptDetails = isPlainObject(usageObject.prompt_tokens_details)
    ? usageObject.prompt_tokens_details
    : {};
  const inputTokens =
    typeof usageObject.prompt_tokens === "number" && Number.isFinite(usageObject.prompt_tokens)
      ? Math.max(0, Math.floor(usageObject.prompt_tokens))
      : 0;
  const outputTokens =
    typeof usageObject.completion_tokens === "number" &&
    Number.isFinite(usageObject.completion_tokens)
      ? Math.max(0, Math.floor(usageObject.completion_tokens))
      : 0;
  const cachedInputTokens =
    typeof promptDetails.cached_tokens === "number" && Number.isFinite(promptDetails.cached_tokens)
      ? Math.max(0, Math.floor(promptDetails.cached_tokens))
      : 0;

  return okResult({
    rawText,
    finishReason,
    usage: { inputTokens, outputTokens, cachedInputTokens },
    latencyMs,
    modelUsed: typeof parsed.model === "string" ? parsed.model : fallbackModel,
    ...(providerRequestId ? { providerRequestId } : {})
  });
}

/** Parses a 2xx `anthropic` Messages JSON response into `LlmCallResponse`. */
function parseAnthropicResponse(
  parsed: Record<string, unknown>,
  fallbackModel: string,
  latencyMs: number,
  providerRequestId?: string
): OrchestratorResult<LlmCallResponse> {
  const stopReason = parsed.stop_reason;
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

  const usageObject = isPlainObject(parsed.usage) ? parsed.usage : {};
  const baseInput =
    typeof usageObject.input_tokens === "number" && Number.isFinite(usageObject.input_tokens)
      ? Math.max(0, Math.floor(usageObject.input_tokens))
      : 0;
  const cacheCreation =
    typeof usageObject.cache_creation_input_tokens === "number" &&
    Number.isFinite(usageObject.cache_creation_input_tokens)
      ? Math.max(0, Math.floor(usageObject.cache_creation_input_tokens))
      : 0;
  const cacheRead =
    typeof usageObject.cache_read_input_tokens === "number" &&
    Number.isFinite(usageObject.cache_read_input_tokens)
      ? Math.max(0, Math.floor(usageObject.cache_read_input_tokens))
      : 0;
  const outputTokens =
    typeof usageObject.output_tokens === "number" && Number.isFinite(usageObject.output_tokens)
      ? Math.max(0, Math.floor(usageObject.output_tokens))
      : 0;

  if (stopReason === "schema_enforcement_failed") {
    return okResult({
      rawText: "",
      finishReason: "unknown",
      usage: {
        inputTokens: baseInput + cacheCreation + cacheRead,
        outputTokens,
        cachedInputTokens: cacheRead
      },
      latencyMs,
      modelUsed: typeof parsed.model === "string" ? parsed.model : fallbackModel,
      ...(providerRequestId ? { providerRequestId } : {})
    });
  }

  const contentBlocks = Array.isArray(parsed.content) ? parsed.content : [];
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
    usage: {
      inputTokens: baseInput + cacheCreation + cacheRead,
      outputTokens,
      cachedInputTokens: cacheRead
    },
    latencyMs,
    modelUsed: typeof parsed.model === "string" ? parsed.model : fallbackModel,
    ...(providerRequestId ? { providerRequestId } : {})
  });
}

/** Parses a 2xx native Google `gemini` `generateContent` JSON response into `LlmCallResponse`. */
function parseGeminiResponse(
  parsed: Record<string, unknown>,
  fallbackModel: string,
  latencyMs: number,
  providerRequestId?: string
): OrchestratorResult<LlmCallResponse> {
  const promptFeedback = isPlainObject(parsed.promptFeedback) ? parsed.promptFeedback : null;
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

  const candidates = Array.isArray(parsed.candidates) ? parsed.candidates : [];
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

  const usageMetadata = isPlainObject(parsed.usageMetadata) ? parsed.usageMetadata : {};
  const inputTokens =
    typeof usageMetadata.promptTokenCount === "number" &&
    Number.isFinite(usageMetadata.promptTokenCount)
      ? Math.max(0, Math.floor(usageMetadata.promptTokenCount))
      : 0;
  const candidateTokens =
    typeof usageMetadata.candidatesTokenCount === "number" &&
    Number.isFinite(usageMetadata.candidatesTokenCount)
      ? Math.max(0, Math.floor(usageMetadata.candidatesTokenCount))
      : 0;
  const thoughtsTokens =
    typeof usageMetadata.thoughtsTokenCount === "number" &&
    Number.isFinite(usageMetadata.thoughtsTokenCount)
      ? Math.max(0, Math.floor(usageMetadata.thoughtsTokenCount))
      : 0;
  const cachedInputTokens =
    typeof usageMetadata.cachedContentTokenCount === "number" &&
    Number.isFinite(usageMetadata.cachedContentTokenCount)
      ? Math.max(0, Math.floor(usageMetadata.cachedContentTokenCount))
      : 0;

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
      inputTokens,
      outputTokens: candidateTokens + thoughtsTokens,
      cachedInputTokens
    },
    latencyMs,
    modelUsed: typeof parsed.modelVersion === "string" ? parsed.modelVersion : fallbackModel,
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
    const scrubbedBodySnippet = scrubSecrets(upstream.bodyText.slice(0, 256), scrubContext);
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
      isPlainObject(parsedProxyError.value.error)
    ) {
      const errorPayload = parsedProxyError.value as unknown as ProxyErrorResponse;
      const code = errorPayload.error.code;
      const retryable = NON_RETRYABLE_PROXY_ERROR_CODES.has(code)
        ? false
        : Boolean(errorPayload.error.retryable);
      return errorResult(
        code,
        scrubSecrets(String(errorPayload.error.message ?? "Proxy error."), scrubContext),
        retryable,
        errorPayload.error.retryAfterMs !== undefined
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
  const lowercaseHeaders: Record<string, string> = {};
  for (const [headerKey, headerValue] of Object.entries(envelope.headers)) {
    if (typeof headerValue === "string") {
      lowercaseHeaders[headerKey.toLowerCase()] = headerValue;
    }
  }
  return okResult({
    status: envelope.status,
    headers: lowercaseHeaders,
    bodyText: envelope.bodyText
  });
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
  const canonicalBaseUrl = profileCheck.value.canonicalBaseUrl;
  const effectiveTimeoutMs =
    validatedProfile.callTimeoutMs ?? options?.defaultCallTimeoutMs ?? DEFAULT_CALL_TIMEOUT_MS;
  const maxResponseBytes = options?.maxResponseBytes ?? DEFAULT_PROXY_MAX_RESPONSE_BYTES;
  const fetchImplementation = options?.fetchFn ?? fetch;
  const proxyUrl = options?.proxyUrl;
  const scrubContext = buildScrubContextFromProfile(validatedProfile, options?.scrubContext);

  return okResult({
    providerId: validatedProfile.providerId,
    kind: validatedProfile.kind,
    async invokeStructured(request: LlmCallRequest): Promise<OrchestratorResult<LlmCallResponse>> {
      if (request.signal.aborted) {
        return errorResult("ABORTED", "LLM request aborted before dispatch.", false);
      }
      const prepared = buildDialectRequest(validatedProfile, canonicalBaseUrl, request);
      if (!prepared.ok) {
        return prepared;
      }

      const startedAtMs = Date.now();
      const timeoutController = new AbortController();
      const timeoutHandle = setTimeout(() => {
        timeoutController.abort();
      }, effectiveTimeoutMs);
      const combinedSignal = AbortSignal.any([request.signal, timeoutController.signal]);

      try {
        let dispatchUrl = prepared.value.targetUrl;
        let dispatchHeaders: Record<string, string> = prepared.value.headers;
        let dispatchBodyString = JSON.stringify(prepared.value.body);

        if (proxyUrl !== undefined) {
          const proxyPayload: ProxyLlmRequest = {
            targetUrl: prepared.value.targetUrl,
            headers: prepared.value.headers,
            body: prepared.value.body,
            correlation: request.correlation,
            timeoutMs: effectiveTimeoutMs
          };
          dispatchUrl = proxyUrl;
          dispatchHeaders = {
            "Content-Type": "application/json",
            ...buildCorrelationHeaders(request.correlation)
          };
          dispatchBodyString = JSON.stringify(proxyPayload);
        }

        const httpResponse = await fetchImplementation(dispatchUrl, {
          method: "POST",
          headers: dispatchHeaders,
          body: dispatchBodyString,
          redirect: "manual",
          signal: combinedSignal
        });

        const latencyMs = Math.max(0, Date.now() - startedAtMs);
        if (
          httpResponse.type === "opaqueredirect" ||
          (httpResponse.status >= 300 && httpResponse.status < 400)
        ) {
          const locationHeader = httpResponse.headers.get("location") ?? "";
          const redirectContext: SecretScrubContext = {
            ...scrubContext,
            urls: [...(scrubContext.urls ?? []), ...(locationHeader ? [locationHeader] : [])]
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

        const bodyResult = await readResponseBodyWithByteCap(httpResponse, maxResponseBytes);
        if (!bodyResult.ok) {
          return bodyResult;
        }
        const lowercaseHeaders = collectLowercaseHeaders(httpResponse.headers);

        if (proxyUrl !== undefined) {
          const unwrapped = unwrapProxyHttpResponse(
            httpResponse.status,
            lowercaseHeaders,
            bodyResult.value,
            scrubContext
          );
          if (!unwrapped.ok) {
            return unwrapped;
          }
          return classifyUpstreamHttpResponse(
            validatedProfile,
            unwrapped.value,
            request.model,
            latencyMs,
            scrubContext
          );
        }

        return classifyUpstreamHttpResponse(
          validatedProfile,
          {
            status: httpResponse.status,
            headers: lowercaseHeaders,
            bodyText: bodyResult.value
          },
          request.model,
          latencyMs,
          scrubContext
        );
      } catch (caughtError) {
        if (request.signal.aborted) {
          return errorResult("ABORTED", "LLM request aborted by caller signal.", false);
        }
        if (timeoutController.signal.aborted || isAbortError(caughtError)) {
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
      } finally {
        clearTimeout(timeoutHandle);
      }
    }
  });
}
