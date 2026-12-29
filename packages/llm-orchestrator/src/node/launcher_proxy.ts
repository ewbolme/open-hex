/**
 * Same-origin `POST /api/llm/proxy` handler enforcing Origin/Sec-Fetch-Site/MIME
 * checks, correlation header parity, incremental request/response streaming byte caps,
 * Node 22 `req.complete`-safe abort propagation, `redirect: "manual"`, header hygiene,
 * and `CINV-3` secret scrubbing (`design.md` §2.3.3; covers `G-4`, `INV-2`, `INV-6`).
 */

import type http from "node:http";
import {
  MAX_CALL_TIMEOUT_MS,
  type CorrelationContext,
  type OrchestratorError,
  type OrchestratorResult,
  PROXY_RESPONSE_ALLOWLIST_HEADERS,
  type ProxyErrorResponse,
  type ProxyLlmRequest,
  type ProxyLlmResponse,
  type SecretScrubContext,
  scrubSecrets,
  validateOutboundUrl
} from "@open-hex/llm-orchestrator";
import { CORRELATION_HEADER_MAP } from "../../dist/browser/constants.js";
import {
  isStrippedOutboundHeader,
  readResponseBodyWithByteCap
} from "../../dist/browser/provider_http.js";
import { scrubJsonValueStrings } from "../../dist/browser/security.js";
import {
  createOrchestratorError,
  errorResult,
  findUnknownObjectKey,
  isPlainObject,
  isSafeIntegerInRange,
  isValidHttpHeaderName,
  isValidHttpHeaderValue,
  okResult,
  parseJsonSafely
} from "../../dist/browser/shared_helpers.js";
import { CORRELATION_ALLOWED_KEYS, isValidCorrelationContext } from "./node_utils.js";

/** Allowed top-level keys on `ProxyLlmRequest`. */
const PROXY_REQUEST_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "targetUrl",
  "headers",
  "body",
  "correlation",
  "timeoutMs"
]);

/** Allowlisted upstream response headers forwarded inside `ProxyLlmResponse.headers`. */
const PROXY_RESPONSE_ALLOWLIST_SET: ReadonlySet<string> = new Set(
  PROXY_RESPONSE_ALLOWLIST_HEADERS
);

/** Fallback timer in milliseconds before destroying a 413 socket if flush stalls. */
const PAYLOAD_TOO_LARGE_DESTROY_FALLBACK_MS = 100;

/** Runtime options passed from `LocalLauncherServer` into the proxy request handler. */
export interface ProxyHandlerContext {
  readonly boundPort: number;
  readonly callTimeoutMs: number;
  readonly proxyMaxRequestBytes: number;
  readonly proxyMaxResponseBytes: number;
  readonly fetchFn: typeof fetch;
  readonly shutdownSignal: AbortSignal;
}

/** Validated and sanitized proxy forwarding parameters ready for upstream dispatch. */
interface ValidatedProxyForwardingPlan {
  readonly canonicalTargetUrl: string;
  readonly outboundHeaders: Record<string, string>;
  readonly bodyJson: string;
  readonly correlation: CorrelationContext;
  readonly clampedTimeoutMs: number;
  readonly scrubContext: SecretScrubContext;
}

/** Validation failure payload emitted back to the caller as a `ProxyErrorResponse`. */
interface ProxyValidationFailure {
  readonly ok: false;
  readonly statusCode: number;
  readonly error: OrchestratorError;
  readonly correlation?: CorrelationContext;
}

/** Extracts a single lowercase header string value, failing closed on multi-valued arrays. */
function getSingleHeaderValue(
  headers: http.IncomingHttpHeaders,
  loweredName: string
): string | undefined {
  const headerValue = headers[loweredName];
  if (typeof headerValue === "string") {
    return headerValue;
  }
  if (Array.isArray(headerValue)) {
    return headerValue.length === 1 ? headerValue[0] : undefined;
  }
  return undefined;
}

/**
 * Writes a typed `ProxyErrorResponse` with `X-OpenHex-Proxy-Error: 1`, `X-Content-Type-Options: nosniff`,
 * and zero CORS headers.
 *
 * When `options.closeConnection` is `true`, emits `Connection: close` and destroys `request.socket`
 * once the response flushes (or after a bounded fallback timer if the client stops reading) so
 * oversized or canceled connections cannot keep streaming bytes into memory.
 *
 * @param request - Incoming Node HTTP request whose underlying socket may be closed on fatal errors.
 * @param response - Outgoing Node HTTP response receiving the JSON error envelope.
 * @param statusCode - HTTP status code (such as `400`, `403`, `405`, `413`, `502`, or `504`).
 * @param error - Scrubbed structured `OrchestratorError` payload.
 * @param options - Optional correlation metadata and `closeConnection` socket-destruction toggle.
 */
export function writeProxyErrorResponse(
  request: http.IncomingMessage,
  response: http.ServerResponse,
  statusCode: number,
  error: OrchestratorError,
  options?: {
    readonly correlation?: CorrelationContext;
    readonly closeConnection?: boolean;
  }
): void {
  if (response.writableEnded || response.destroyed) {
    return;
  }
  const payload: ProxyErrorResponse = {
    error,
    ...(options?.correlation !== undefined ? { correlation: options.correlation } : {})
  };
  const body = JSON.stringify(payload);
  const headers: Record<string, string | number> = {
    "Content-Type": "application/json; charset=utf-8",
    "Content-Length": Buffer.byteLength(body, "utf8"),
    "X-Content-Type-Options": "nosniff",
    "X-OpenHex-Proxy-Error": "1"
  };
  if (options?.closeConnection) {
    headers.Connection = "close";
  }

  response.writeHead(statusCode, headers);
  if (options?.closeConnection) {
    let destroyed = false;
    const destroySocket = (): void => {
      if (destroyed) {
        return;
      }
      destroyed = true;
      clearTimeout(fallbackTimer);
      request.socket.destroy();
    };
    const fallbackTimer = setTimeout(destroySocket, PAYLOAD_TOO_LARGE_DESTROY_FALLBACK_MS);
    fallbackTimer.unref();
    response.end(body, destroySocket);
  } else {
    response.end(body);
  }
}

/** Validates Origin, Sec-Fetch-Site, HTTP method (`POST`-only), and JSON MIME essence on `/api/llm/proxy`. */
function validateProxyTransportHeaders(
  request: http.IncomingMessage,
  boundPort: number
): { readonly statusCode: number; readonly error: OrchestratorError } | null {
  const expectedOrigin = `http://127.0.0.1:${boundPort}`;
  const hasOriginHeader = request.headers.origin !== undefined;
  const originHeader = getSingleHeaderValue(request.headers, "origin");
  if (hasOriginHeader && originHeader !== expectedOrigin) {
    return {
      statusCode: 403,
      error: createOrchestratorError(
        "PROXY_ORIGIN_FORBIDDEN",
        "Proxy requests require an exact same-origin 127.0.0.1 Origin header.",
        false
      )
    };
  }

  const hasFetchSiteHeader = request.headers["sec-fetch-site"] !== undefined;
  const fetchSite = getSingleHeaderValue(request.headers, "sec-fetch-site");
  if (hasFetchSiteHeader && fetchSite !== "same-origin") {
    return {
      statusCode: 403,
      error: createOrchestratorError(
        "PROXY_ORIGIN_FORBIDDEN",
        "Cross-site Sec-Fetch-Site header is forbidden on /api/llm/proxy.",
        false
      )
    };
  }

  if (request.method !== "POST") {
    return {
      statusCode: 405,
      error: createOrchestratorError(
        "INVALID_CONFIGURATION",
        "POST is the only permitted HTTP method on /api/llm/proxy.",
        false
      )
    };
  }

  if (originHeader !== expectedOrigin) {
    return {
      statusCode: 403,
      error: createOrchestratorError(
        "PROXY_ORIGIN_FORBIDDEN",
        "Proxy requests require an exact same-origin 127.0.0.1 Origin header.",
        false
      )
    };
  }

  const contentType = getSingleHeaderValue(request.headers, "content-type") ?? "";
  const mimeEssence = contentType.split(";")[0]?.trim().toLowerCase() ?? "";
  if (mimeEssence !== "application/json") {
    return {
      statusCode: 400,
      error: createOrchestratorError(
        "INVALID_CONFIGURATION",
        "Proxy requests require Content-Type: application/json.",
        false
      )
    };
  }

  return null;
}

/** Streams incoming request body bytes incrementally while enforcing `maxRequestBytes` and abort/shutdown listeners. */
function readProxyRequestBodyWithCap(
  request: http.IncomingMessage,
  maxRequestBytes: number,
  shutdownSignal: AbortSignal
): Promise<
  | { readonly kind: "ok"; readonly rawText: string }
  | { readonly kind: "too_large" }
  | { readonly kind: "aborted" }
> {
  if (shutdownSignal.aborted || request.destroyed || (request.closed && !request.complete)) {
    return Promise.resolve({ kind: "aborted" });
  }

  return new Promise((resolve) => {
    const chunks: Buffer[] = [];
    let totalBytes = 0;
    let settled = false;

    const finish = (
      outcome:
        | { readonly kind: "ok"; readonly rawText: string }
        | { readonly kind: "too_large" }
        | { readonly kind: "aborted" }
    ): void => {
      if (settled) {
        return;
      }
      settled = true;
      request.off("data", onData);
      request.off("end", onEnd);
      request.off("error", onAbort);
      request.off("aborted", onAbort);
      request.off("close", onClose);
      shutdownSignal.removeEventListener("abort", onShutdownAbort);
      resolve(outcome);
    };

    const onData = (chunk: Buffer): void => {
      totalBytes += chunk.length;
      if (totalBytes > maxRequestBytes) {
        request.pause();
        finish({ kind: "too_large" });
        return;
      }
      chunks.push(chunk);
    };

    const onEnd = (): void => {
      finish({ kind: "ok", rawText: Buffer.concat(chunks, totalBytes).toString("utf8") });
    };

    const onAbort = (): void => {
      finish({ kind: "aborted" });
    };

    const onClose = (): void => {
      if (!request.complete) {
        finish({ kind: "aborted" });
      }
    };

    const onShutdownAbort = (): void => {
      request.pause();
      finish({ kind: "aborted" });
    };

    request.on("data", onData);
    request.on("end", onEnd);
    request.on("error", onAbort);
    request.on("aborted", onAbort);
    request.on("close", onClose);
    shutdownSignal.addEventListener("abort", onShutdownAbort, { once: true });
  });
}

/** Validates `ProxyLlmRequest.correlation` structure and exact parity with the 6 correlation headers. */
function validateCorrelationParity(
  rawCorrelation: unknown,
  requestHeaders: http.IncomingHttpHeaders
): OrchestratorResult<CorrelationContext> {
  if (!isPlainObject(rawCorrelation)) {
    return errorResult("INVALID_CONFIGURATION", "Proxy correlation must be a plain object.", false);
  }
  const unknownKey = findUnknownObjectKey(rawCorrelation, CORRELATION_ALLOWED_KEYS);
  if (unknownKey !== null) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Unknown key "${unknownKey}" in ProxyLlmRequest.correlation.`,
      false
    );
  }
  if (!isValidCorrelationContext(rawCorrelation)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "ProxyLlmRequest.correlation contains missing or invalid correlation fields.",
      false
    );
  }

  const { match_id, turn_seq, major_power_id, stage_id, role_id, attempt } = rawCorrelation;

  const expectedHeaderPairs: readonly [string, string][] = [
    [CORRELATION_HEADER_MAP.match_id, match_id],
    [CORRELATION_HEADER_MAP.turn_seq, String(turn_seq)],
    [CORRELATION_HEADER_MAP.major_power_id, major_power_id],
    [CORRELATION_HEADER_MAP.stage_id, stage_id],
    [CORRELATION_HEADER_MAP.role_id, role_id],
    [CORRELATION_HEADER_MAP.attempt, String(attempt)]
  ];

  for (const [headerName, expectedValue] of expectedHeaderPairs) {
    if (getSingleHeaderValue(requestHeaders, headerName) !== expectedValue) {
      return errorResult(
        "INVALID_CONFIGURATION",
        `Correlation header "${headerName}" does not match ProxyLlmRequest.correlation.`,
        false
      );
    }
  }

  return okResult({
    match_id,
    turn_seq,
    major_power_id,
    stage_id,
    role_id,
    attempt
  });
}

/** Validates caller-supplied upstream headers, strips framing/ambient headers, and captures scrub inputs. */
function sanitizeProxyOutboundHeaders(
  rawHeaders: unknown,
  correlation: CorrelationContext
):
  | {
      readonly ok: true;
      readonly rawHeadersRecord: Record<string, string>;
      readonly outboundHeaders: Record<string, string>;
    }
  | ProxyValidationFailure {
  if (!isPlainObject(rawHeaders)) {
    return {
      ok: false,
      statusCode: 400,
      correlation,
      error: createOrchestratorError(
        "INVALID_CONFIGURATION",
        "ProxyLlmRequest.headers must be a plain object mapping header names to strings.",
        false
      )
    };
  }

  const rawHeadersRecord: Record<string, string> = {};
  const outboundHeaders: Record<string, string> = {};
  for (const [headerName, headerValue] of Object.entries(rawHeaders)) {
    if (
      !isValidHttpHeaderName(headerName) ||
      typeof headerValue !== "string" ||
      !isValidHttpHeaderValue(headerValue)
    ) {
      return {
        ok: false,
        statusCode: 400,
        correlation,
        error: createOrchestratorError(
          "INVALID_CONFIGURATION",
          "ProxyLlmRequest.headers contains invalid header syntax or control characters.",
          false
        )
      };
    }
    rawHeadersRecord[headerName] = headerValue;
    const loweredName = headerName.toLowerCase();
    if (
      loweredName === "content-type" ||
      loweredName === "content-length" ||
      isStrippedOutboundHeader(loweredName)
    ) {
      continue;
    }
    outboundHeaders[headerName] = headerValue;
  }
  outboundHeaders["Content-Type"] = "application/json";
  return { ok: true, rawHeadersRecord, outboundHeaders };
}

/** Validates `timeoutMs` and `targetUrl` against outbound security rules, returning scrubbed errors. */
function resolveProxyTimeoutAndTargetUrl(
  record: Record<string, unknown>,
  rawHeadersRecord: Record<string, string>,
  launcherCallTimeoutMs: number,
  correlation: CorrelationContext
):
  | {
      readonly ok: true;
      readonly canonicalTargetUrl: string;
      readonly clampedTimeoutMs: number;
      readonly scrubContext: SecretScrubContext;
    }
  | ProxyValidationFailure {
  if (
    record.timeoutMs !== undefined &&
    !isSafeIntegerInRange(record.timeoutMs, 1, Number.MAX_SAFE_INTEGER)
  ) {
    return {
      ok: false,
      statusCode: 400,
      correlation,
      error: createOrchestratorError(
        "INVALID_CONFIGURATION",
        "ProxyLlmRequest.timeoutMs must be a positive integer when provided.",
        false
      )
    };
  }
  const requestedTimeoutMs =
    typeof record.timeoutMs === "number" ? record.timeoutMs : launcherCallTimeoutMs;
  const clampedTimeoutMs = Math.min(requestedTimeoutMs, launcherCallTimeoutMs, MAX_CALL_TIMEOUT_MS);

  const rawTargetUrl = typeof record.targetUrl === "string" ? record.targetUrl : "";
  const scrubContext: SecretScrubContext = {
    headers: rawHeadersRecord,
    urls: rawTargetUrl ? [rawTargetUrl] : []
  };

  const urlCheck = validateOutboundUrl(rawTargetUrl);
  if (!urlCheck.ok) {
    return {
      ok: false,
      statusCode: 400,
      correlation,
      error: {
        ...urlCheck.error,
        message: scrubSecrets(urlCheck.error.message, scrubContext)
      }
    };
  }

  return {
    ok: true,
    canonicalTargetUrl: urlCheck.value.canonicalUrl,
    clampedTimeoutMs,
    scrubContext
  };
}

/** Validates parsed `ProxyLlmRequest` JSON and prepares scrubbed forwarding inputs. */
function validateProxyPayload(
  rawText: string,
  requestHeaders: http.IncomingHttpHeaders,
  launcherCallTimeoutMs: number
): ({ readonly ok: true } & ValidatedProxyForwardingPlan) | ProxyValidationFailure {
  const parsed = parseJsonSafely(rawText);
  if (!parsed.ok || !isPlainObject(parsed.value)) {
    return {
      ok: false,
      statusCode: 400,
      error: createOrchestratorError(
        "INVALID_CONFIGURATION",
        "Proxy request body must be a valid JSON object.",
        false
      )
    };
  }

  const record = parsed.value;
  const unknownKey = findUnknownObjectKey(record, PROXY_REQUEST_ALLOWED_KEYS);
  if (unknownKey !== null) {
    return {
      ok: false,
      statusCode: 400,
      error: createOrchestratorError(
        "INVALID_CONFIGURATION",
        `Unknown top-level key "${unknownKey}" in ProxyLlmRequest.`,
        false
      )
    };
  }

  const correlationCheck = validateCorrelationParity(record.correlation, requestHeaders);
  if (!correlationCheck.ok) {
    return { ok: false, statusCode: 400, error: correlationCheck.error };
  }
  const correlation = correlationCheck.value;

  if (!isPlainObject(record.body)) {
    return {
      ok: false,
      statusCode: 400,
      correlation,
      error: createOrchestratorError(
        "INVALID_CONFIGURATION",
        "ProxyLlmRequest.body must be a non-null plain JSON object.",
        false
      )
    };
  }

  const headerCheck = sanitizeProxyOutboundHeaders(record.headers, correlation);
  if (!headerCheck.ok) {
    return headerCheck;
  }

  const targetCheck = resolveProxyTimeoutAndTargetUrl(
    record,
    headerCheck.rawHeadersRecord,
    launcherCallTimeoutMs,
    correlation
  );
  if (!targetCheck.ok) {
    return targetCheck;
  }

  return {
    ok: true,
    canonicalTargetUrl: targetCheck.canonicalTargetUrl,
    outboundHeaders: headerCheck.outboundHeaders,
    bodyJson: JSON.stringify(record.body as ProxyLlmRequest["body"]),
    correlation,
    clampedTimeoutMs: targetCheck.clampedTimeoutMs,
    scrubContext: targetCheck.scrubContext
  };
}

/** Builds a scrubbed, byte-capped serialized `ProxyLlmResponse` JSON envelope from an upstream response. */
function buildSerializedProxyEnvelope(
  upstreamResponse: Response,
  rawBodyText: string,
  scrubContext: SecretScrubContext,
  maxResponseBytes: number
): OrchestratorResult<string> {
  const allowlistedHeaders: Record<string, string> = {};
  upstreamResponse.headers.forEach((headerValue, headerName) => {
    const loweredName = headerName.toLowerCase();
    if (PROXY_RESPONSE_ALLOWLIST_SET.has(loweredName)) {
      allowlistedHeaders[loweredName] = scrubSecrets(headerValue, scrubContext);
    }
  });

  let scrubbedBodyText: string;
  if (upstreamResponse.status === 200) {
    const parsedBody = parseJsonSafely(rawBodyText);
    scrubbedBodyText = parsedBody.ok
      ? JSON.stringify(scrubJsonValueStrings(parsedBody.value, scrubContext))
      : scrubSecrets(rawBodyText, scrubContext);
  } else {
    scrubbedBodyText = scrubSecrets(rawBodyText, scrubContext);
  }

  const envelope: ProxyLlmResponse = {
    status: upstreamResponse.status,
    headers: allowlistedHeaders,
    bodyText: scrubbedBodyText
  };
  const serializedEnvelope = JSON.stringify(envelope);
  if (Buffer.byteLength(serializedEnvelope, "utf8") > maxResponseBytes) {
    return errorResult(
      "PROXY_PAYLOAD_TOO_LARGE",
      `Serialized ProxyLlmResponse envelope exceeded maximum allowed size (${maxResponseBytes} bytes).`,
      false
    );
  }
  return okResult(serializedEnvelope);
}

/** Translates upstream fetch rejections into deterministic scrubbed `502` or `504` proxy error responses. */
function handleUpstreamProxyError(
  request: http.IncomingMessage,
  response: http.ServerResponse,
  caughtError: unknown,
  plan: ValidatedProxyForwardingPlan,
  clientAborted: boolean,
  shutdownAborted: boolean,
  timeoutAborted: boolean
): void {
  if (clientAborted || shutdownAborted) {
    if (!response.writableEnded && !response.destroyed) {
      writeProxyErrorResponse(
        request,
        response,
        502,
        createOrchestratorError("ABORTED", "Proxied LLM request canceled.", false),
        { correlation: plan.correlation, closeConnection: true }
      );
    }
    return;
  }
  if (timeoutAborted) {
    writeProxyErrorResponse(
      request,
      response,
      504,
      createOrchestratorError(
        "PROVIDER_TRANSIENT_ERROR",
        `Upstream LLM request timed out after ${plan.clampedTimeoutMs} ms.`,
        true
      ),
      { correlation: plan.correlation }
    );
    return;
  }
  const rawMessage =
    caughtError instanceof Error ? caughtError.message : "Upstream provider fetch error.";
  writeProxyErrorResponse(
    request,
    response,
    502,
    createOrchestratorError(
      "PROVIDER_TRANSIENT_ERROR",
      scrubSecrets(`Proxy upstream error: ${rawMessage}`, plan.scrubContext),
      true
    ),
    { correlation: plan.correlation }
  );
}

/** Dispatches one validated proxy request upstream, cancelling blocked `3xx` bodies and capping responses. */
async function dispatchUpstreamProxyFetch(
  request: http.IncomingMessage,
  response: http.ServerResponse,
  context: ProxyHandlerContext,
  plan: ValidatedProxyForwardingPlan,
  combinedSignal: AbortSignal
): Promise<void> {
  const upstreamResponse = await context.fetchFn(plan.canonicalTargetUrl, {
    method: "POST",
    headers: plan.outboundHeaders,
    body: plan.bodyJson,
    redirect: "manual",
    signal: combinedSignal
  });

  if (
    upstreamResponse.type === "opaqueredirect" ||
    (upstreamResponse.status >= 300 && upstreamResponse.status < 400)
  ) {
    await upstreamResponse.body?.cancel().catch(() => undefined);
    const locationHeader = upstreamResponse.headers.get("location") ?? "";
    const redirectContext: SecretScrubContext = {
      ...plan.scrubContext,
      urls: [...(plan.scrubContext.urls ?? []), ...(locationHeader ? [locationHeader] : [])]
    };
    writeProxyErrorResponse(
      request,
      response,
      502,
      createOrchestratorError(
        "TRANSPORT_SECURITY_VIOLATION",
        scrubSecrets(
          `Upstream provider attempted disallowed HTTP ${upstreamResponse.status} redirect.`,
          redirectContext
        ),
        false
      ),
      { correlation: plan.correlation }
    );
    return;
  }

  const upstreamBodyResult = await readResponseBodyWithByteCap(
    upstreamResponse,
    context.proxyMaxResponseBytes
  );
  if (!upstreamBodyResult.ok) {
    writeProxyErrorResponse(request, response, 502, upstreamBodyResult.error, {
      correlation: plan.correlation
    });
    return;
  }

  const serializedResult = buildSerializedProxyEnvelope(
    upstreamResponse,
    upstreamBodyResult.value,
    plan.scrubContext,
    context.proxyMaxResponseBytes
  );
  if (!serializedResult.ok) {
    writeProxyErrorResponse(request, response, 502, serializedResult.error, {
      correlation: plan.correlation
    });
    return;
  }

  if (!response.writableEnded && !response.destroyed) {
    response.writeHead(200, {
      "Content-Type": "application/json; charset=utf-8",
      "Content-Length": Buffer.byteLength(serializedResult.value, "utf8"),
      "X-Content-Type-Options": "nosniff"
    });
    response.end(serializedResult.value);
  }
}

/** Executes a validated forwarding plan with request-scoped disconnect, timeout, and shutdown signals. */
async function executeValidatedProxyCall(
  request: http.IncomingMessage,
  response: http.ServerResponse,
  context: ProxyHandlerContext,
  plan: ValidatedProxyForwardingPlan
): Promise<void> {
  const clientAbortController = new AbortController();
  const requestAbortController = new AbortController();
  let timedOut = false;

  const forwardAbortToRequest = (): void => {
    if (!requestAbortController.signal.aborted) {
      requestAbortController.abort();
    }
  };

  // Node 22 fires `req.close` right after body read completes (`req.complete === true`).
  const onRequestClose = (): void => {
    if (!request.complete) {
      clientAbortController.abort();
    }
  };
  const onResponseClose = (): void => {
    if (!response.writableEnded) {
      clientAbortController.abort();
    }
  };

  request.on("close", onRequestClose);
  response.on("close", onResponseClose);

  if (
    response.closed ||
    response.destroyed ||
    context.shutdownSignal.aborted ||
    (!request.complete && request.closed)
  ) {
    clientAbortController.abort();
    request.off("close", onRequestClose);
    response.off("close", onResponseClose);
    return;
  }

  clientAbortController.signal.addEventListener("abort", forwardAbortToRequest, { once: true });
  context.shutdownSignal.addEventListener("abort", forwardAbortToRequest, { once: true });
  const timeoutHandle = setTimeout(() => {
    timedOut = true;
    forwardAbortToRequest();
  }, plan.clampedTimeoutMs);

  try {
    await dispatchUpstreamProxyFetch(
      request,
      response,
      context,
      plan,
      requestAbortController.signal
    );
  } catch (caughtError) {
    handleUpstreamProxyError(
      request,
      response,
      caughtError,
      plan,
      clientAbortController.signal.aborted,
      context.shutdownSignal.aborted,
      timedOut
    );
  } finally {
    clearTimeout(timeoutHandle);
    clientAbortController.signal.removeEventListener("abort", forwardAbortToRequest);
    context.shutdownSignal.removeEventListener("abort", forwardAbortToRequest);
    request.off("close", onRequestClose);
    response.off("close", onResponseClose);
  }
}

/**
 * Handles one same-origin `POST /api/llm/proxy` request with full security validation,
 * byte-cap enforcement, client/shutdown abort propagation, and secret redaction.
 *
 * @param request - Incoming Node HTTP request.
 * @param response - Outgoing Node HTTP response.
 * @param context - Launcher runtime limits, port, `fetchFn`, and shutdown signal.
 */
export async function handleProxyLlmRequest(
  request: http.IncomingMessage,
  response: http.ServerResponse,
  context: ProxyHandlerContext
): Promise<void> {
  const headerFailure = validateProxyTransportHeaders(request, context.boundPort);
  if (headerFailure !== null) {
    writeProxyErrorResponse(request, response, headerFailure.statusCode, headerFailure.error);
    return;
  }

  const bodyRead = await readProxyRequestBodyWithCap(
    request,
    context.proxyMaxRequestBytes,
    context.shutdownSignal
  );
  if (bodyRead.kind === "aborted") {
    return;
  }
  if (bodyRead.kind === "too_large") {
    writeProxyErrorResponse(
      request,
      response,
      413,
      createOrchestratorError(
        "PROXY_PAYLOAD_TOO_LARGE",
        `Proxy request exceeded maximum allowed body size (${context.proxyMaxRequestBytes} bytes).`,
        false
      ),
      { closeConnection: true }
    );
    return;
  }

  const validated = validateProxyPayload(bodyRead.rawText, request.headers, context.callTimeoutMs);
  if (!validated.ok) {
    writeProxyErrorResponse(request, response, validated.statusCode, validated.error, {
      correlation: validated.correlation
    });
    return;
  }

  await executeValidatedProxyCall(request, response, context, validated);
}
