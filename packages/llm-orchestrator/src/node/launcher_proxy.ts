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
  type OrchestratorErrorCode,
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
import { isStrippedOutboundHeader } from "../../dist/browser/provider_http.js";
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

/** Allowed top-level keys on `ProxyLlmRequest`. */
const PROXY_REQUEST_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "targetUrl",
  "headers",
  "body",
  "correlation",
  "timeoutMs"
]);

/** Allowed keys on `CorrelationContext`. */
const CORRELATION_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "match_id",
  "turn_seq",
  "major_power_id",
  "stage_id",
  "role_id",
  "attempt"
]);

/** Allowlisted upstream response headers forwarded inside `ProxyLlmResponse.headers`. */
const PROXY_RESPONSE_ALLOWLIST_SET: ReadonlySet<string> = new Set(
  PROXY_RESPONSE_ALLOWLIST_HEADERS
);

/** Fallback timer in milliseconds before destroying a 413 socket if flush stalls. */
const PAYLOAD_TOO_LARGE_DESTROY_FALLBACK_MS = 100;

/** UTF-8 decoder used for streaming upstream response byte chunks. */
const UTF8_DECODER = new TextDecoder("utf-8", { fatal: false });

/** Runtime options passed from `LocalLauncherServer` into the proxy request handler. */
export interface ProxyHandlerContext {
  readonly boundPort: number;
  readonly callTimeoutMs: number;
  readonly proxyMaxRequestBytes: number;
  readonly proxyMaxResponseBytes: number;
  readonly fetchFn: typeof fetch;
  readonly shutdownSignal: AbortSignal;
}

/** Extracts a single lowercase header string value from a Node `IncomingHttpHeaders` map. */
function getSingleHeaderValue(
  headers: http.IncomingHttpHeaders,
  loweredName: string
): string | undefined {
  const raw = headers[loweredName];
  if (typeof raw === "string") {
    return raw;
  }
  if (Array.isArray(raw) && raw.length > 0) {
    return raw[0];
  }
  return undefined;
}

/** Writes a typed `ProxyErrorResponse` with `X-OpenHex-Proxy-Error: 1` and zero CORS headers. */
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

/** Validates Origin, Sec-Fetch-Site, method, and Content-Type MIME essence on `/api/llm/proxy`. */
function validateProxyTransportHeaders(
  request: http.IncomingMessage,
  boundPort: number
): { readonly statusCode: number; readonly error: OrchestratorError } | null {
  const expectedOrigin = `http://127.0.0.1:${boundPort}`;
  const originHeader = getSingleHeaderValue(request.headers, "origin");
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

  const fetchSite = getSingleHeaderValue(request.headers, "sec-fetch-site");
  if (fetchSite !== undefined && fetchSite !== "same-origin") {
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

/** Streams incoming request body bytes incrementally while enforcing `maxRequestBytes`. */
function readProxyRequestBodyWithCap(
  request: http.IncomingMessage,
  maxRequestBytes: number
): Promise<
  | { readonly kind: "ok"; readonly rawText: string }
  | { readonly kind: "too_large" }
  | { readonly kind: "aborted" }
> {
  return new Promise((resolve) => {
    const chunks: Buffer[] = [];
    let totalBytes = 0;
    let settled = false;

    const finish = (
      result:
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
      resolve(result);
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

    request.on("data", onData);
    request.on("end", onEnd);
    request.on("error", onAbort);
    request.on("aborted", onAbort);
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

  const { match_id, turn_seq, major_power_id, stage_id, role_id, attempt } = rawCorrelation;
  if (
    typeof match_id !== "string" ||
    match_id.length === 0 ||
    !isSafeIntegerInRange(turn_seq, 0, Number.MAX_SAFE_INTEGER) ||
    typeof major_power_id !== "string" ||
    major_power_id.length === 0 ||
    typeof stage_id !== "string" ||
    stage_id.length === 0 ||
    typeof role_id !== "string" ||
    role_id.length === 0 ||
    !isSafeIntegerInRange(attempt, 0, Number.MAX_SAFE_INTEGER)
  ) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "ProxyLlmRequest.correlation contains missing or invalid correlation fields.",
      false
    );
  }

  const expectedHeaderPairs: readonly [string, string][] = [
    [CORRELATION_HEADER_MAP.match_id, match_id],
    [CORRELATION_HEADER_MAP.turn_seq, String(turn_seq)],
    [CORRELATION_HEADER_MAP.major_power_id, major_power_id],
    [CORRELATION_HEADER_MAP.stage_id, stage_id],
    [CORRELATION_HEADER_MAP.role_id, role_id],
    [CORRELATION_HEADER_MAP.attempt, String(attempt)]
  ];

  for (const [headerName, expectedValue] of expectedHeaderPairs) {
    const actualValue = getSingleHeaderValue(requestHeaders, headerName);
    if (actualValue !== expectedValue) {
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

/** Validates parsed `ProxyLlmRequest` JSON and prepares scrubbed forwarding inputs. */
function validateProxyPayload(
  rawText: string,
  requestHeaders: http.IncomingHttpHeaders,
  launcherCallTimeoutMs: number
):
  | {
      readonly ok: true;
      readonly canonicalTargetUrl: string;
      readonly outboundHeaders: Record<string, string>;
      readonly bodyJson: string;
      readonly correlation: CorrelationContext;
      readonly clampedTimeoutMs: number;
      readonly scrubContext: SecretScrubContext;
    }
  | {
      readonly ok: false;
      readonly statusCode: number;
      readonly error: OrchestratorError;
      readonly correlation?: CorrelationContext;
    } {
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

  if (!isPlainObject(record.headers)) {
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
  for (const [headerName, headerValue] of Object.entries(record.headers)) {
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
    const lowered = headerName.toLowerCase();
    if (lowered === "content-type" || isStrippedOutboundHeader(lowered)) {
      continue;
    }
    outboundHeaders[headerName] = headerValue;
  }
  outboundHeaders["Content-Type"] = "application/json";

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
  const clampedTimeoutMs = Math.min(
    requestedTimeoutMs,
    launcherCallTimeoutMs,
    MAX_CALL_TIMEOUT_MS
  );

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
    outboundHeaders,
    bodyJson: JSON.stringify(record.body as ProxyLlmRequest["body"]),
    correlation,
    clampedTimeoutMs,
    scrubContext
  };
}

/** Reads an upstream Fetch `Response` body incrementally enforcing `maxBytes`. */
async function readUpstreamResponseWithByteCap(
  upstreamResponse: Response,
  maxBytes: number
): Promise<OrchestratorResult<string>> {
  if (upstreamResponse.body === null) {
    const buffer = new Uint8Array(await upstreamResponse.arrayBuffer());
    if (buffer.byteLength > maxBytes) {
      return errorResult(
        "PROXY_PAYLOAD_TOO_LARGE",
        `Upstream response exceeded maximum allowed size (${maxBytes} bytes).`,
        false
      );
    }
    return okResult(UTF8_DECODER.decode(buffer));
  }

  const reader = upstreamResponse.body.getReader();
  const chunks: Uint8Array[] = [];
  let totalBytes = 0;

  try {
    while (true) {
      const step = await reader.read();
      if (step.done) {
        break;
      }
      totalBytes += step.value.byteLength;
      if (totalBytes > maxBytes) {
        await reader.cancel().catch(() => undefined);
        return errorResult(
          "PROXY_PAYLOAD_TOO_LARGE",
          `Upstream response exceeded maximum allowed size (${maxBytes} bytes).`,
          false
        );
      }
      chunks.push(step.value);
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

  const bodyRead = await readProxyRequestBodyWithCap(request, context.proxyMaxRequestBytes);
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

  const validated = validateProxyPayload(
    bodyRead.rawText,
    request.headers,
    context.callTimeoutMs
  );
  if (!validated.ok) {
    writeProxyErrorResponse(request, response, validated.statusCode, validated.error, {
      correlation: validated.correlation
    });
    return;
  }

  const clientAbortController = new AbortController();
  const timeoutController = new AbortController();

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
  const timeoutHandle = setTimeout(() => {
    timeoutController.abort();
  }, validated.clampedTimeoutMs);

  const combinedSignal = AbortSignal.any([
    clientAbortController.signal,
    timeoutController.signal,
    context.shutdownSignal
  ]);

  try {
    const upstreamResponse = await context.fetchFn(validated.canonicalTargetUrl, {
      method: "POST",
      headers: validated.outboundHeaders,
      body: validated.bodyJson,
      redirect: "manual",
      signal: combinedSignal
    });

    if (
      upstreamResponse.type === "opaqueredirect" ||
      (upstreamResponse.status >= 300 && upstreamResponse.status < 400)
    ) {
      const locationHeader = upstreamResponse.headers.get("location") ?? "";
      const redirectContext: SecretScrubContext = {
        ...validated.scrubContext,
        urls: [
          ...(validated.scrubContext.urls ?? []),
          ...(locationHeader ? [locationHeader] : [])
        ]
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
        { correlation: validated.correlation }
      );
      return;
    }

    const upstreamBodyResult = await readUpstreamResponseWithByteCap(
      upstreamResponse,
      context.proxyMaxResponseBytes
    );
    if (!upstreamBodyResult.ok) {
      writeProxyErrorResponse(request, response, 502, upstreamBodyResult.error, {
        correlation: validated.correlation
      });
      return;
    }

    const allowlistedHeaders: Record<string, string> = {};
    upstreamResponse.headers.forEach((value, key) => {
      const lowered = key.toLowerCase();
      if (PROXY_RESPONSE_ALLOWLIST_SET.has(lowered)) {
        allowlistedHeaders[lowered] = scrubSecrets(value, validated.scrubContext);
      }
    });

    let scrubbedBodyText: string;
    if (upstreamResponse.status === 200) {
      const parsedBody = parseJsonSafely(upstreamBodyResult.value);
      scrubbedBodyText = parsedBody.ok
        ? JSON.stringify(scrubJsonValueStrings(parsedBody.value, validated.scrubContext))
        : scrubSecrets(upstreamBodyResult.value, validated.scrubContext);
    } else {
      scrubbedBodyText = scrubSecrets(upstreamBodyResult.value, validated.scrubContext);
    }

    const envelope: ProxyLlmResponse = {
      status: upstreamResponse.status,
      headers: allowlistedHeaders,
      bodyText: scrubbedBodyText
    };
    const serializedEnvelope = JSON.stringify(envelope);
    if (Buffer.byteLength(serializedEnvelope, "utf8") > context.proxyMaxResponseBytes) {
      writeProxyErrorResponse(
        request,
        response,
        502,
        createOrchestratorError(
          "PROXY_PAYLOAD_TOO_LARGE",
          `Serialized ProxyLlmResponse envelope exceeded maximum allowed size (${context.proxyMaxResponseBytes} bytes).`,
          false
        ),
        { correlation: validated.correlation }
      );
      return;
    }

    if (!response.writableEnded && !response.destroyed) {
      response.writeHead(200, {
        "Content-Type": "application/json; charset=utf-8",
        "Content-Length": Buffer.byteLength(serializedEnvelope, "utf8")
      });
      response.end(serializedEnvelope);
    }
  } catch (caughtError) {
    if (clientAbortController.signal.aborted || context.shutdownSignal.aborted) {
      if (!response.writableEnded && !response.destroyed) {
        writeProxyErrorResponse(
          request,
          response,
          502,
          createOrchestratorError("ABORTED", "Proxied LLM request canceled.", false),
          { correlation: validated.correlation, closeConnection: true }
        );
      }
      return;
    }
    if (timeoutController.signal.aborted) {
      writeProxyErrorResponse(
        request,
        response,
        504,
        createOrchestratorError(
          "PROVIDER_TRANSIENT_ERROR",
          `Upstream LLM request timed out after ${validated.clampedTimeoutMs} ms.`,
          true
        ),
        { correlation: validated.correlation }
      );
      return;
    }
    const rawMessage =
      caughtError instanceof Error ? caughtError.message : "Upstream provider fetch error.";
    const code: OrchestratorErrorCode = "PROVIDER_TRANSIENT_ERROR";
    writeProxyErrorResponse(
      request,
      response,
      502,
      createOrchestratorError(
        code,
        scrubSecrets(`Proxy upstream error: ${rawMessage}`, validated.scrubContext),
        true
      ),
      { correlation: validated.correlation }
    );
  } finally {
    clearTimeout(timeoutHandle);
    request.off("close", onRequestClose);
    response.off("close", onResponseClose);
  }
}
