/**
 * Offline unit tests for `createHttpProviderAdapter` (`openai_compatible`,
 * `anthropic`, `gemini`, proxy mode, error classification) and
 * `createMockProviderAdapter` (`design.md` §2.3.2; covers `G-3`, `INV-2`).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import {
  MAX_CALL_TIMEOUT_MS,
  createHttpProviderAdapter,
  createMockProviderAdapter
} from "../dist/browser/index.js";
import { createCorrelationContext, createProviderProfile } from "./config_fixtures.js";
import { createLlmResponse } from "./coordinator_fixtures.js";
import { assertNoSecretLeaked } from "./test_env_helpers.js";

/** Builds a minimal `LlmCallRequest` for provider adapter wire tests. */
function createAdapterCallRequest(overrides = {}) {
  const controller = new AbortController();
  return {
    correlation: createCorrelationContext(),
    archetype: "theater_branch_commander",
    model: "gpt-4o",
    staticPrefix: "STATIC_DOCTRINE_PREFIX",
    dynamicContext: "DYNAMIC_FOW_CONTEXT",
    schemaName: "theater_staff_report",
    providerOutputSchema: {
      type: "object",
      properties: { status: { type: "string" } },
      required: ["status"],
      additionalProperties: false
    },
    maxOutputTokens: 1024,
    signal: controller.signal,
    ...overrides
  };
}

/** Builds a synthetic JSON `Response` object for injected `fetchFn` tests. */
function createJsonHttpResponse(status, payload, headers = {}) {
  return new Response(JSON.stringify(payload), {
    status,
    headers: { "content-type": "application/json", ...headers }
  });
}

/** Builds a streaming `Response` emitting fixed-size byte chunks for byte-cap tests. */
function createChunkedByteResponse(chunkCount, chunkSizeBytes) {
  const bodyStream = new ReadableStream({
    start(controller) {
      for (let i = 0; i < chunkCount; i += 1) {
        controller.enqueue(new Uint8Array(chunkSizeBytes).fill(0x61));
      }
      controller.close();
    }
  });
  return new Response(bodyStream, {
    status: 200,
    headers: { "content-type": "application/json" }
  });
}

/** G-3 & INV-2: HTTP provider factory validation and dialect wire mappings. */
describe("createHttpProviderAdapter factory and dialect mappings (G-3, INV-2)", () => {
  /** Verifies factory rejects invalid baseUrl, apiKeyEnv, proxyUrl, timeout, extraHeaders, and maxResponseBytes. */
  test("rejects invalid provider profiles and transport options fail-closed", () => {
    const invalidFactoryCases = [
      {
        label: "remote HTTP baseUrl",
        profile: createProviderProfile("openai_compatible", { baseUrl: "http://api.openai.com/v1" }),
        options: {},
        code: "TRANSPORT_SECURITY_VIOLATION"
      },
      {
        label: "unresolved browser apiKeyEnv",
        profile: createProviderProfile("openai_compatible", { apiKeyEnv: "OPENAI_API_KEY" }),
        options: {},
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "disallowed proxyUrl",
        profile: createProviderProfile("openai_compatible"),
        options: { proxyUrl: "https://remote.example/api/llm/proxy" },
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "profile callTimeoutMs above ceiling",
        profile: createProviderProfile("openai_compatible", { callTimeoutMs: MAX_CALL_TIMEOUT_MS + 1 }),
        options: {},
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "defaultCallTimeoutMs zero",
        profile: createProviderProfile("openai_compatible"),
        options: { defaultCallTimeoutMs: 0 },
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "CRLF extraHeaders",
        profile: createProviderProfile("openai_compatible", { extraHeaders: { "X-Bad": "a\nb" } }),
        options: {},
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "non-positive maxResponseBytes",
        profile: createProviderProfile("openai_compatible"),
        options: { maxResponseBytes: 0 },
        code: "INVALID_CONFIGURATION"
      }
    ];
    for (const factoryCase of invalidFactoryCases) {
      const adapterResult = createHttpProviderAdapter(factoryCase.profile, factoryCase.options);
      assert.equal(adapterResult.ok, false, factoryCase.label);
      assert.equal(adapterResult.error.code, factoryCase.code, factoryCase.label);
    }
  });

  /** Verifies openai_compatible default wire payload, Bearer header, staticPrefix/dynamicContext placement, and finish reasons. */
  test("maps openai_compatible default Bearer, max_completion_tokens, prompt roles, cached tokens, and length finish", async () => {
    const capturedRequests = [];
    const responses = [
      createJsonHttpResponse(200, {
        model: "gpt-4o",
        choices: [{ finish_reason: "stop", message: { content: '{"status":"ok"}' } }],
        usage: { prompt_tokens: 500, completion_tokens: 80, prompt_tokens_details: { cached_tokens: 300 } }
      }),
      createJsonHttpResponse(200, {
        model: "gpt-4o",
        choices: [{ finish_reason: "length", message: { content: '{"status":"cut' } }],
        usage: { prompt_tokens: 100, completion_tokens: 1024 }
      })
    ];
    const adapterResult = createHttpProviderAdapter(createProviderProfile("openai_compatible"), {
      fetchFn: async (url, init) => {
        capturedRequests.push({ url: String(url), init });
        return responses.shift();
      }
    });
    assert.equal(adapterResult.ok, true);

    const stopResult = await adapterResult.value.invokeStructured(createAdapterCallRequest());
    assert.equal(stopResult.ok, true);
    assert.equal(capturedRequests[0].url, "https://api.openai.com/v1/chat/completions");
    assert.equal(capturedRequests[0].init.redirect, "manual");
    const headers = new Headers(capturedRequests[0].init.headers);
    assert.equal(headers.get("authorization"), "Bearer sk-test-openai-canary-987654321");

    const parsedBody = JSON.parse(String(capturedRequests[0].init.body));
    assert.equal(parsedBody.model, "gpt-4o");
    assert.equal(parsedBody.max_completion_tokens, 1024);
    assert.equal(parsedBody.messages[0].role, "system");
    assert.equal(parsedBody.messages[0].content, "STATIC_DOCTRINE_PREFIX");
    assert.equal(parsedBody.messages[1].role, "user");
    assert.equal(parsedBody.messages[1].content, "DYNAMIC_FOW_CONTEXT");
    assert.equal(parsedBody.response_format.json_schema.strict, true);
    assert.equal(stopResult.value.usage.cachedInputTokens, 300);

    const lengthResult = await adapterResult.value.invokeStructured(createAdapterCallRequest());
    assert.equal(lengthResult.ok, true);
    assert.equal(lengthResult.value.finishReason, "length");
  });

  /** Verifies openai_compatible strips ambient/correlation headers, honors max_tokens and custom auth, and classifies refusals. */
  test("strips ambient headers, honors custom auth and max_tokens, and maps openai_compatible refusals", async () => {
    const capturedRequests = [];
    const responses = [
      createJsonHttpResponse(200, {
        model: "gpt-4o",
        choices: [{ finish_reason: "content_filter", message: { content: "" } }]
      }),
      createJsonHttpResponse(200, {
        model: "gpt-4o",
        choices: [{ finish_reason: "stop", message: { refusal: "Policy refusal" } }]
      })
    ];
    const adapterResult = createHttpProviderAdapter(
      createProviderProfile("openai_compatible", {
        apiKey: undefined,
        maxTokensField: "max_tokens",
        extraHeaders: {
          "Api-Key": "custom-auth-secret",
          Host: "evil.example",
          Origin: "https://evil.example",
          "X-OpenHex-Correlation-Match-Id": "strip-me",
          "Content-Type": "text/plain"
        }
      }),
      {
        fetchFn: async (url, init) => {
          capturedRequests.push({ url: String(url), init });
          return responses.shift();
        }
      }
    );
    assert.equal(adapterResult.ok, true);

    const filteredResult = await adapterResult.value.invokeStructured(createAdapterCallRequest());
    assert.equal(filteredResult.ok, false);
    assert.equal(filteredResult.error.code, "PROVIDER_REFUSAL");
    assert.equal(filteredResult.error.retryable, false);

    const headers = new Headers(capturedRequests[0].init.headers);
    assert.equal(headers.get("content-type"), "application/json");
    assert.equal(headers.get("authorization"), null);
    assert.equal(headers.get("api-key"), "custom-auth-secret");
    assert.equal(headers.get("host"), null);
    assert.equal(headers.get("origin"), null);
    assert.equal(headers.get("x-openhex-correlation-match-id"), null);
    assert.equal(JSON.parse(String(capturedRequests[0].init.body)).max_tokens, 1024);

    const refusalResult = await adapterResult.value.invokeStructured(createAdapterCallRequest());
    assert.equal(refusalResult.ok, false);
    assert.equal(refusalResult.error.code, "PROVIDER_REFUSAL");
  });

  /** Verifies anthropic 2026-10-21 Bearer wire format, prompt caching placement, thinking filtering, and cache token math. */
  test("maps anthropic 2026-10-21 Bearer wire format, cache_control, thinking filter, and input token totals", async () => {
    const capturedRequests = [];
    const adapterResult = createHttpProviderAdapter(createProviderProfile("anthropic"), {
      fetchFn: async (url, init) => {
        capturedRequests.push({ url: String(url), init });
        return createJsonHttpResponse(200, {
          model: "claude-sonnet-5-6",
          stop_reason: "end_turn",
          content: [
            { type: "thinking", thinking: "internal chain of thought" },
            { type: "text", text: '{"status":"ok"}' }
          ],
          usage: {
            input_tokens: 100,
            cache_creation_input_tokens: 40,
            cache_read_input_tokens: 260,
            output_tokens: 55
          }
        });
      }
    });
    assert.equal(adapterResult.ok, true);

    const result = await adapterResult.value.invokeStructured(
      createAdapterCallRequest({ model: "claude-sonnet-5-6" })
    );
    assert.equal(result.ok, true);
    assert.equal(capturedRequests[0].url, "https://api.anthropic.com/v1/messages");
    const headers = new Headers(capturedRequests[0].init.headers);
    assert.equal(headers.get("authorization"), "Bearer sk-ant-test-canary-987654321");
    assert.equal(headers.get("anthropic-version"), "2026-10-21");

    const parsedBody = JSON.parse(String(capturedRequests[0].init.body));
    assert.equal(parsedBody.model, "claude-sonnet-5-6");
    assert.equal(parsedBody.max_tokens, 1024);
    assert.equal(parsedBody.system[0].text, "STATIC_DOCTRINE_PREFIX");
    assert.equal(parsedBody.system[0].cache_control.type, "ephemeral");
    assert.equal(parsedBody.messages[0].content, "DYNAMIC_FOW_CONTEXT");
    assert.equal(parsedBody.output_config.format.type, "json_schema");
    assert.equal(parsedBody.temperature, undefined);
    assert.equal(result.value.rawText, '{"status":"ok"}');
    assert.equal(result.value.usage.inputTokens, 400);
    assert.equal(result.value.usage.cachedInputTokens, 260);
  });

  /** Verifies anthropic stop_reason classification across max_tokens, refusal, context exceeded, and schema failure. */
  test("maps anthropic stop_reason variants across length, refusal, terminal context overflow, and schema failure", async () => {
    const stopCases = [
      { stopReason: "max_tokens", expectedOk: true, finishReason: "length", rawText: '{"status":"cut' },
      { stopReason: "schema_enforcement_failed", expectedOk: true, finishReason: "unknown", rawText: "" },
      { stopReason: "model_context_window_exceeded", expectedOk: false, code: "PROVIDER_TERMINAL_ERROR" },
      { stopReason: "refusal", expectedOk: false, code: "PROVIDER_REFUSAL" }
    ];
    let caseIndex = 0;
    const adapterResult = createHttpProviderAdapter(createProviderProfile("anthropic"), {
      fetchFn: async () => {
        const stopCase = stopCases[caseIndex];
        caseIndex += 1;
        return createJsonHttpResponse(200, {
          model: "claude-sonnet-5-6",
          stop_reason: stopCase.stopReason,
          content: [{ type: "text", text: '{"status":"cut' }],
          usage: { input_tokens: 50, output_tokens: 10 }
        });
      }
    });
    assert.equal(adapterResult.ok, true);

    for (const stopCase of stopCases) {
      const outcome = await adapterResult.value.invokeStructured(
        createAdapterCallRequest({ model: "claude-sonnet-5-6" })
      );
      assert.equal(outcome.ok, stopCase.expectedOk, stopCase.stopReason);
      if (stopCase.expectedOk) {
        assert.equal(outcome.value.finishReason, stopCase.finishReason, stopCase.stopReason);
        assert.equal(outcome.value.rawText, stopCase.rawText, stopCase.stopReason);
      } else {
        assert.equal(outcome.error.code, stopCase.code, stopCase.stopReason);
        assert.equal(outcome.error.retryable, false, stopCase.stopReason);
      }
    }
  });

  /** Verifies gemini generateContent wire payload, thought filtering, thoughtsTokenCount math, and MAX_TOKENS. */
  test("maps gemini generateContent, excludes thought parts, adds thoughtsTokenCount, and maps MAX_TOKENS", async () => {
    const capturedRequests = [];
    const responses = [
      createJsonHttpResponse(200, {
        candidates: [
          {
            finishReason: "STOP",
            content: {
              parts: [
                { thought: true, text: "hidden reasoning" },
                { text: '{"status":' },
                { text: '"ok"}' }
              ]
            }
          }
        ],
        usageMetadata: {
          promptTokenCount: 300,
          candidatesTokenCount: 40,
          thoughtsTokenCount: 110,
          cachedContentTokenCount: 120
        }
      }),
      createJsonHttpResponse(200, {
        candidates: [{ finishReason: "MAX_TOKENS", content: { parts: [{ text: '{"cut":1' }] } }],
        usageMetadata: { promptTokenCount: 100, candidatesTokenCount: 1024 }
      })
    ];
    const adapterResult = createHttpProviderAdapter(createProviderProfile("gemini"), {
      fetchFn: async (url, init) => {
        capturedRequests.push({ url: String(url), init });
        return responses.shift();
      }
    });
    assert.equal(adapterResult.ok, true);

    const request = createAdapterCallRequest({ model: "gemini-2.5-flash" });
    const stopResult = await adapterResult.value.invokeStructured(request);
    assert.equal(stopResult.ok, true);
    assert.equal(
      capturedRequests[0].url,
      "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent"
    );
    assert.equal(new Headers(capturedRequests[0].init.headers).get("x-goog-api-key"), "gemini-test-canary-987654321");

    const parsedBody = JSON.parse(String(capturedRequests[0].init.body));
    assert.equal(parsedBody.systemInstruction.parts[0].text, "STATIC_DOCTRINE_PREFIX");
    assert.equal(parsedBody.contents[0].parts[0].text, "DYNAMIC_FOW_CONTEXT");
    assert.equal(parsedBody.generationConfig.maxOutputTokens, 1024);
    assert.equal(parsedBody.generationConfig.responseMimeType, "application/json");
    assert.ok(parsedBody.generationConfig.responseJsonSchema);
    assert.equal(stopResult.value.rawText, '{"status":"ok"}');
    assert.equal(stopResult.value.usage.outputTokens, 150);
    assert.equal(stopResult.value.usage.cachedInputTokens, 120);

    const maxTokensResult = await adapterResult.value.invokeStructured(request);
    assert.equal(maxTokensResult.ok, true);
    assert.equal(maxTokensResult.value.finishReason, "length");
  });

  /** Verifies gemini promptFeedback and candidate-level refusal reasons map to non-retryable PROVIDER_REFUSAL. */
  test("maps gemini promptFeedback and candidate safety, recitation, and prohibited-content refusals", async () => {
    const refusalPayloads = [
      { label: "promptFeedback SAFETY", body: { promptFeedback: { blockReason: "SAFETY" }, candidates: [] } },
      { label: "candidate SAFETY", body: { candidates: [{ finishReason: "SAFETY", content: { parts: [] } }] } },
      { label: "candidate RECITATION", body: { candidates: [{ finishReason: "RECITATION", content: { parts: [] } }] } },
      { label: "candidate PROHIBITED_CONTENT", body: { candidates: [{ finishReason: "PROHIBITED_CONTENT", content: { parts: [] } }] } }
    ];
    let payloadIndex = 0;
    const adapterResult = createHttpProviderAdapter(createProviderProfile("gemini"), {
      fetchFn: async () => {
        const entry = refusalPayloads[payloadIndex];
        payloadIndex += 1;
        return createJsonHttpResponse(200, entry.body);
      }
    });
    assert.equal(adapterResult.ok, true);

    for (const refusalCase of refusalPayloads) {
      const result = await adapterResult.value.invokeStructured(
        createAdapterCallRequest({ model: "gemini-2.5-flash" })
      );
      assert.equal(result.ok, false, refusalCase.label);
      assert.equal(result.error.code, "PROVIDER_REFUSAL", refusalCase.label);
      assert.equal(result.error.retryable, false, refusalCase.label);
    }
  });
});

/** G-3 & INV-2: HTTP transport error classification, guardrails, proxy wrapping, and mock adapter. */
describe("HTTP error classification, guardrails, proxy mode, and mock adapter (G-3, INV-2)", () => {
  /** Verifies status codes, Retry-After numeric/HTTP-date, network errors, abort, and call timeout classification. */
  test("classifies HTTP statuses, numeric and HTTP-date Retry-After, network errors, abort, and timeout single-attempt", async () => {
    const futureHttpDate = new Date(Date.now() + 12_000).toUTCString();
    const profile = createProviderProfile("openai_compatible", {
      apiKey: "sk-live-secret-canary-404",
      baseUrl: "https://upstream.secret-domain.example/v1",
      callTimeoutMs: 40
    });
    const statusCases = [
      { label: "401 terminal", response: () => new Response("err sk-live-secret-canary-404", { status: 401 }), code: "PROVIDER_TERMINAL_ERROR", retryable: false },
      { label: "403 terminal", response: () => new Response("forbidden", { status: 403 }), code: "PROVIDER_TERMINAL_ERROR", retryable: false },
      { label: "404 terminal", response: () => new Response("not found", { status: 404 }), code: "PROVIDER_TERMINAL_ERROR", retryable: false },
      { label: "408 transient", response: () => new Response("timeout", { status: 408 }), code: "PROVIDER_TRANSIENT_ERROR", retryable: true },
      { label: "429 numeric Retry-After", response: () => new Response("rate", { status: 429, headers: { "retry-after": "7" } }), code: "PROVIDER_TRANSIENT_ERROR", retryable: true, minRetryMs: 7000 },
      { label: "503 HTTP-date Retry-After", response: () => new Response("busy", { status: 503, headers: { "retry-after": futureHttpDate } }), code: "PROVIDER_TRANSIENT_ERROR", retryable: true, minRetryMs: 1000 },
      { label: "500 transient", response: () => new Response("boom", { status: 500 }), code: "PROVIDER_TRANSIENT_ERROR", retryable: true },
      { label: "network throw transient", response: () => { throw new TypeError("socket hang up"); }, code: "PROVIDER_TRANSIENT_ERROR", retryable: true }
    ];

    let fetchCount = 0;
    for (const statusCase of statusCases) {
      const adapterResult = createHttpProviderAdapter(profile, {
        fetchFn: async () => {
          fetchCount += 1;
          return statusCase.response();
        }
      });
      assert.equal(adapterResult.ok, true);
      const beforeCount = fetchCount;
      const result = await adapterResult.value.invokeStructured(createAdapterCallRequest());
      assert.equal(fetchCount, beforeCount + 1, statusCase.label);
      assert.equal(result.ok, false, statusCase.label);
      assert.equal(result.error.code, statusCase.code, statusCase.label);
      assert.equal(result.error.retryable, statusCase.retryable, statusCase.label);
      if (statusCase.minRetryMs !== undefined) {
        assert.ok((result.error.retryAfterMs ?? 0) >= statusCase.minRetryMs, statusCase.label);
      }
      assertNoSecretLeaked(statusCase.label, result.error.message, [
        "sk-live-secret-canary-404",
        "upstream.secret-domain.example"
      ]);
    }

    const abortController = new AbortController();
    abortController.abort();
    const abortAdapter = createHttpProviderAdapter(profile, {
      fetchFn: async (_url, init) => {
        if (init.signal.aborted) {
          throw new DOMException("Aborted", "AbortError");
        }
        return createJsonHttpResponse(200, {});
      }
    });
    const abortedResult = await abortAdapter.value.invokeStructured(
      createAdapterCallRequest({ signal: abortController.signal })
    );
    assert.equal(abortedResult.ok, false);
    assert.equal(abortedResult.error.code, "ABORTED");

    const timeoutAdapter = createHttpProviderAdapter(profile, {
      fetchFn: async (_url, init) =>
        await new Promise((_resolve, reject) => {
          init.signal.addEventListener("abort", () => reject(new DOMException("Timeout", "AbortError")));
        })
    });
    const timeoutResult = await timeoutAdapter.value.invokeStructured(createAdapterCallRequest());
    assert.equal(timeoutResult.ok, false);
    assert.equal(timeoutResult.error.code, "PROVIDER_TRANSIENT_ERROR");
  });

  /** Verifies 3xx redirects are blocked with scrubbed Location, streaming byte caps fail closed, and bad JSON never reflects bodies. */
  test("blocks 3xx redirects, enforces streaming byte caps, and emits non-reflecting JSON parse errors", async () => {
    const profile = createProviderProfile("openai_compatible", {
      apiKey: "sk-live-secret-canary-404",
      baseUrl: "https://upstream.secret-domain.example/v1"
    });
    const redirectAdapter = createHttpProviderAdapter(profile, {
      fetchFn: async () =>
        new Response(null, {
          status: 302,
          headers: { location: "https://evil.example/cb?api_key=sk-live-secret-canary-404" }
        })
    });
    const redirectResult = await redirectAdapter.value.invokeStructured(createAdapterCallRequest());
    assert.equal(redirectResult.ok, false);
    assert.equal(redirectResult.error.code, "TRANSPORT_SECURITY_VIOLATION");
    assertNoSecretLeaked("redirect error", redirectResult.error.message, [
      "sk-live-secret-canary-404",
      "upstream.secret-domain.example"
    ]);

    const largeAdapter = createHttpProviderAdapter(profile, {
      maxResponseBytes: 64,
      fetchFn: async () => createChunkedByteResponse(4, 32)
    });
    const largeResult = await largeAdapter.value.invokeStructured(createAdapterCallRequest());
    assert.equal(largeResult.ok, false);
    assert.equal(largeResult.error.code, "PROXY_PAYLOAD_TOO_LARGE");
    assert.equal(largeResult.error.retryable, false);

    const malformedAdapter = createHttpProviderAdapter(profile, {
      fetchFn: async () => new Response("{broken sk-live-secret-canary-404", { status: 200 })
    });
    const malformedResult = await malformedAdapter.value.invokeStructured(createAdapterCallRequest());
    assert.equal(malformedResult.ok, false);
    assertNoSecretLeaked("malformed JSON error", malformedResult.error.message, [
      "sk-live-secret-canary-404",
      "{broken"
    ]);
  });

  /** Verifies proxy mode wraps ProxyLlmRequest with correlation headers and classifies proxy vs. wrapped upstream errors. */
  test("wraps browser proxy-mode calls cleanly and distinguishes X-OpenHex-Proxy-Error from wrapped upstream statuses", async () => {
    const capturedRequests = [];
    const responses = [
      createJsonHttpResponse(
        413,
        { error: { code: "PROXY_PAYLOAD_TOO_LARGE", message: "Too large.", retryable: false } },
        { "x-openhex-proxy-error": "1" }
      ),
      createJsonHttpResponse(200, {
        status: 429,
        headers: { "retry-after": "3" },
        bodyText: "rate limited"
      }),
      createJsonHttpResponse(200, {
        status: 200,
        headers: { "content-type": "application/json" },
        bodyText: JSON.stringify({
          model: "gpt-4o",
          choices: [{ finish_reason: "stop", message: { content: '{"status":"proxied"}' } }],
          usage: { prompt_tokens: 100, completion_tokens: 20 }
        })
      })
    ];
    const adapterResult = createHttpProviderAdapter(createProviderProfile("openai_compatible"), {
      proxyUrl: "/api/llm/proxy",
      fetchFn: async (url, init) => {
        capturedRequests.push({ url: String(url), init });
        return responses.shift();
      }
    });
    assert.equal(adapterResult.ok, true);

    const request = createAdapterCallRequest();
    const proxyError = await adapterResult.value.invokeStructured(request);
    assert.equal(proxyError.ok, false);
    assert.equal(proxyError.error.code, "PROXY_PAYLOAD_TOO_LARGE");
    assert.equal(capturedRequests[0].url, "/api/llm/proxy");
    assert.equal(capturedRequests[0].init.redirect, "manual");

    const proxyHeaders = new Headers(capturedRequests[0].init.headers);
    assert.equal(proxyHeaders.get("x-openhex-correlation-match-id"), "match_alpha");
    assert.equal(proxyHeaders.get("x-openhex-correlation-attempt"), "1");
    const wrappedPayload = JSON.parse(String(capturedRequests[0].init.body));
    assert.equal(wrappedPayload.targetUrl, "https://api.openai.com/v1/chat/completions");
    assert.equal(wrappedPayload.correlation.role_id, "uk_west_cmd");
    assert.equal(wrappedPayload.headers["x-openhex-correlation-match-id"], undefined);

    const wrapped429 = await adapterResult.value.invokeStructured(request);
    assert.equal(wrapped429.ok, false);
    assert.equal(wrapped429.error.code, "PROVIDER_TRANSIENT_ERROR");
    assert.equal(wrapped429.error.retryAfterMs, 3000);

    const proxySuccess = await adapterResult.value.invokeStructured(request);
    assert.equal(proxySuccess.ok, true);
    assert.equal(proxySuccess.value.rawText, '{"status":"proxied"}');
  });

  /** Verifies createMockProviderAdapter executes deterministically without network calls. */
  test("createMockProviderAdapter executes deterministically without network calls", async () => {
    const adapter = createMockProviderAdapter((request) => ({
      ok: true,
      value: createLlmResponse(JSON.stringify({ echoedRole: request.correlation.role_id }))
    }));
    assert.equal(adapter.kind, "mock");
    const callResult = await adapter.invokeStructured(createAdapterCallRequest());
    assert.equal(callResult.ok, true);
    assert.equal(callResult.value.rawText, '{"echoedRole":"uk_west_cmd"}');
  });
});

/** Code Critic regressions: error-body redaction, redirect stream cancellation, and single auth header. */
describe("Provider adapter Code Critic regressions (CODE-001, CODE-022, CODE-071)", () => {
  /** CODE-001: Verifies non-2xx error bodies redact secrets straddling offset 256 and >256-char tokens. */
  test("scrubs boundary-straddling apiKeys, inline userinfo URLs, and >256-char Bearer tokens before truncating error bodies", async () => {
    const straddleApiKey = "sk-canary-straddle-secret-9876543210";
    const straddleUserinfoUrl = "https://operator:StraddlePass99@internal.host/v1";
    const longBearerToken = `jwt-${"b".repeat(270)}-tail`;
    const straddleProfile = createProviderProfile("openai_compatible", { apiKey: straddleApiKey });
    const longTokenProfile = createProviderProfile("openai_compatible", { apiKey: longBearerToken });

    const errorCases = [
      {
        label: "apiKey straddling offset 256",
        profile: straddleProfile,
        body: `${"p".repeat(244)}${straddleApiKey} trailing`,
        forbiddenCanaries: ["sk-canary-st", straddleApiKey]
      },
      {
        label: "inline userinfo URL straddling offset 256",
        profile: straddleProfile,
        body: `${"q".repeat(235)}${straddleUserinfoUrl}`,
        forbiddenCanaries: ["operator:Str", "StraddlePass99", straddleUserinfoUrl]
      },
      {
        label: ">256-char Bearer token",
        profile: longTokenProfile,
        body: `unauthorized Bearer ${longBearerToken}`,
        forbiddenCanaries: [longBearerToken.slice(0, 24), longBearerToken]
      }
    ];
    for (const errorCase of errorCases) {
      const adapterResult = createHttpProviderAdapter(errorCase.profile, {
        fetchFn: async () => new Response(errorCase.body, { status: 500 })
      });
      assert.equal(adapterResult.ok, true, errorCase.label);
      const failureResult = await adapterResult.value.invokeStructured(createAdapterCallRequest());
      assert.equal(failureResult.ok, false, errorCase.label);
      assert.equal(failureResult.error.code, "PROVIDER_TRANSIENT_ERROR", errorCase.label);
      assertNoSecretLeaked(errorCase.label, failureResult.error.message, errorCase.forbiddenCanaries);
    }

    const neighborAdapter = createHttpProviderAdapter(straddleProfile, {
      fetchFn: async () =>
        createJsonHttpResponse(200, {
          model: "gpt-4o",
          choices: [{ finish_reason: "stop", message: { content: '{"status":"ok"}' } }],
          usage: { prompt_tokens: 10, completion_tokens: 5 }
        })
    });
    assert.equal(neighborAdapter.ok, true);
    const neighborResult = await neighborAdapter.value.invokeStructured(createAdapterCallRequest());
    assert.equal(neighborResult.ok, true);
    assert.equal(neighborResult.value.rawText, '{"status":"ok"}');
  });

  /** CODE-022: Verifies disallowed 3xx redirects cancel the response body stream while valid 200 reads cleanly. */
  test("cancels response.body stream when blocking disallowed 3xx redirects", async () => {
    let cancelCount = 0;
    const redirectBodyStream = new ReadableStream({
      start(controller) {
        controller.enqueue(new Uint8Array([0x72, 0x65, 0x64, 0x69, 0x72]));
      },
      cancel() {
        cancelCount += 1;
      }
    });
    const profile = createProviderProfile("openai_compatible");
    const redirectAdapter = createHttpProviderAdapter(profile, {
      fetchFn: async () =>
        new Response(redirectBodyStream, {
          status: 302,
          headers: { location: "https://redirect.example/next" }
        })
    });
    assert.equal(redirectAdapter.ok, true);

    const redirectResult = await redirectAdapter.value.invokeStructured(createAdapterCallRequest());
    assert.equal(redirectResult.ok, false);
    assert.equal(redirectResult.error.code, "TRANSPORT_SECURITY_VIOLATION");
    assert.ok(cancelCount >= 1, `Expected redirect response body to be canceled, got ${cancelCount}`);

    const neighborAdapter = createHttpProviderAdapter(profile, {
      fetchFn: async () =>
        createJsonHttpResponse(200, {
          model: "gpt-4o",
          choices: [{ finish_reason: "stop", message: { content: '{"status":"ok"}' } }]
        })
    });
    const neighborResult = await neighborAdapter.value.invokeStructured(createAdapterCallRequest());
    assert.equal(neighborResult.ok, true);
  });

  /** CODE-071: Verifies dual apiKey + custom auth header sends one auth header while apiKey-only sends Bearer. */
  test("avoids duplicate Authorization header when extraHeaders supplies custom auth while apiKey-only keeps Bearer", async () => {
    const capturedHeaders = [];
    const dualAuthAdapter = createHttpProviderAdapter(
      createProviderProfile("openai_compatible", {
        apiKey: "sk-default-bearer-key",
        extraHeaders: { "X-Api-Key": "custom-header-auth-secret" }
      }),
      {
        fetchFn: async (_url, init) => {
          capturedHeaders.push(new Headers(init.headers));
          return createJsonHttpResponse(200, {
            model: "gpt-4o",
            choices: [{ finish_reason: "stop", message: { content: '{"status":"ok"}' } }]
          });
        }
      }
    );
    assert.equal(dualAuthAdapter.ok, true);
    const dualResult = await dualAuthAdapter.value.invokeStructured(createAdapterCallRequest());
    assert.equal(dualResult.ok, true);
    assert.equal(capturedHeaders[0].get("x-api-key"), "custom-header-auth-secret");
    assert.equal(capturedHeaders[0].get("authorization"), null);

    const bearerOnlyAdapter = createHttpProviderAdapter(
      createProviderProfile("openai_compatible", { apiKey: "sk-bearer-only-key" }),
      {
        fetchFn: async (_url, init) => {
          capturedHeaders.push(new Headers(init.headers));
          return createJsonHttpResponse(200, {
            model: "gpt-4o",
            choices: [{ finish_reason: "stop", message: { content: '{"status":"ok"}' } }]
          });
        }
      }
    );
    assert.equal(bearerOnlyAdapter.ok, true);
    const bearerResult = await bearerOnlyAdapter.value.invokeStructured(createAdapterCallRequest());
    assert.equal(bearerResult.ok, true);
    assert.equal(capturedHeaders[1].get("authorization"), "Bearer sk-bearer-only-key");
  });
});

/** Repair Round 2 regressions (G-3, INV-2, CODE-005, CODE-017): malformed proxy error payloads and Content-Length stripping. */
describe("Provider adapter Repair Round 2 regressions (CODE-005, CODE-017)", () => {
  /** CODE-005: Verifies proxy error responses with non-primitive message or non-string code fail closed without TypeError or retryable degradation. */
  test("handles malformed X-OpenHex-Proxy-Error message and code payloads without throwing TypeError or becoming retryable", async () => {
    const secretCanary = "sk-proxy-error-canary-005";
    const proxyErrorCases = [
      {
        label: "non-primitive message object with null toString",
        body: { error: { code: "PROXY_ORIGIN_FORBIDDEN", message: { toString: null }, retryable: false } },
        expectedCode: "PROXY_ORIGIN_FORBIDDEN",
        expectedRetryable: false
      },
      {
        label: "numeric error code with retryable true",
        body: { error: { code: 12345, message: "bad code", retryable: true } },
        expectedCode: null,
        expectedRetryable: false
      },
      {
        label: "valid neighbor string code and scrubbed message",
        body: {
          error: {
            code: "PROXY_ORIGIN_FORBIDDEN",
            message: `Forbidden origin carrying ${secretCanary}`,
            retryable: false
          }
        },
        expectedCode: "PROXY_ORIGIN_FORBIDDEN",
        expectedRetryable: false,
        verifyScrubbed: true
      }
    ];

    for (const errorCase of proxyErrorCases) {
      const adapterResult = createHttpProviderAdapter(
        createProviderProfile("openai_compatible", { apiKey: secretCanary }),
        {
          proxyUrl: "/api/llm/proxy",
          fetchFn: async () =>
            createJsonHttpResponse(403, errorCase.body, { "x-openhex-proxy-error": "1" })
        }
      );
      assert.equal(adapterResult.ok, true, errorCase.label);
      const outcome = await adapterResult.value.invokeStructured(createAdapterCallRequest());
      assert.equal(outcome.ok, false, errorCase.label);
      assert.equal(typeof outcome.error.code, "string", errorCase.label);
      assert.equal(outcome.error.retryable, errorCase.expectedRetryable, errorCase.label);
      if (errorCase.expectedCode !== null) {
        assert.equal(outcome.error.code, errorCase.expectedCode, errorCase.label);
      }
      if (errorCase.verifyScrubbed) {
        assert.equal(outcome.error.message.includes("[REDACTED]"), true, errorCase.label);
        assertNoSecretLeaked(errorCase.label, outcome.error.message, [secretCanary]);
      }
    }
  });

  /** CODE-017: Verifies profile.extraHeaders strips Content-Length from outbound fetch headers while forwarding allowed custom headers. */
  test("strips Content-Length from profile.extraHeaders while forwarding allowed custom trace headers", async () => {
    let capturedHeaders = null;
    const adapterResult = createHttpProviderAdapter(
      createProviderProfile("openai_compatible", {
        extraHeaders: {
          "Content-Length": "999999",
          "X-Custom-Trace": "trace-ok"
        }
      }),
      {
        fetchFn: async (_url, init) => {
          capturedHeaders = new Headers(init.headers);
          return createJsonHttpResponse(200, {
            model: "gpt-4o",
            choices: [{ finish_reason: "stop", message: { content: '{"status":"ok"}' } }],
            usage: { prompt_tokens: 10, completion_tokens: 5 }
          });
        }
      }
    );
    assert.equal(adapterResult.ok, true);

    const outcome = await adapterResult.value.invokeStructured(createAdapterCallRequest());
    assert.equal(outcome.ok, true);
    assert.ok(capturedHeaders);
    assert.equal(capturedHeaders.get("content-length"), null);
    assert.equal(capturedHeaders.get("x-custom-trace"), "trace-ok");
  });
});
