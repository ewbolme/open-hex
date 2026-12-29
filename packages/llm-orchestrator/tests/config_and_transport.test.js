/**
 * Offline unit tests for runtime configuration validation, outbound URL security,
 * secret scrubbing, and HTTP/mock provider adapters (`design.md` §2.2.2–§2.2.3, §2.3.2;
 * covers `G-1`, `G-3`, `INV-2`, `INV-5`).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { PROTOCOL_ABI_VERSION as UPSTREAM_PROTOCOL_ABI_VERSION } from "../../protocol-types/dist/index.js";
import {
  AUTH_HEADER_NAMES,
  CONFIG_VERSION,
  CREDENTIAL_CONFIG_KEYS,
  DEFAULT_ANTHROPIC_API_VERSION,
  DEFAULT_LAUNCHER_HOST,
  DEFAULT_LAUNCHER_PORT,
  LOOPBACK_CONCURRENCY,
  MAX_CALL_TIMEOUT_MS,
  MAX_OPENHEX_BASE64_DECODED_BYTES,
  MAX_STDIO_LINE_BYTES,
  PROTOCOL_ABI_VERSION,
  PROXY_RESPONSE_ALLOWLIST_HEADERS,
  STAGE3_MIN_RESERVE_MS,
  createHttpProviderAdapter,
  createMockProviderAdapter,
  scrubSecrets,
  validateOutboundUrl,
  validateRuntimeConfig
} from "../dist/browser/index.js";
import {
  assertNoSecretLeaked,
  createCorrelationContext,
  createLlmResponse,
  createProviderProfile,
  createRuntimeConfig
} from "./fixtures.js";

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

/** G-1 & INV-5: normative constants and PROTOCOL_ABI_VERSION parity. */
describe("Normative constants and ABI parity (G-1, INV-5)", () => {
  test("exports exact normative constants matching design.md and upstream ABI", () => {
    assert.equal(CONFIG_VERSION, "1.0");
    assert.equal(PROTOCOL_ABI_VERSION, UPSTREAM_PROTOCOL_ABI_VERSION);
    assert.equal(DEFAULT_ANTHROPIC_API_VERSION, "2026-10-21");
    assert.equal(DEFAULT_LAUNCHER_HOST, "127.0.0.1");
    assert.equal(DEFAULT_LAUNCHER_PORT, 41731);
    assert.equal(LOOPBACK_CONCURRENCY, 1);
    assert.equal(MAX_CALL_TIMEOUT_MS, 290_000);
    assert.equal(STAGE3_MIN_RESERVE_MS, 10_000);
    assert.equal(MAX_STDIO_LINE_BYTES, 33_554_432);
    assert.equal(MAX_OPENHEX_BASE64_DECODED_BYTES, 24_117_248);
    assert.deepEqual(
      [...AUTH_HEADER_NAMES],
      ["authorization", "x-api-key", "x-goog-api-key", "api-key"]
    );
    assert.deepEqual(
      [...CREDENTIAL_CONFIG_KEYS],
      ["apiKey", "apiKeyEnv", "extraHeaders", "baseUrl"]
    );
    assert.deepEqual(
      [...PROXY_RESPONSE_ALLOWLIST_HEADERS],
      ["content-type", "retry-after", "x-request-id", "request-id"]
    );
  });
});

/** G-1, INV-2 & INV-5: strict RuntimeOrchestratorConfig validation. */
describe("validateRuntimeConfig fail-closed validation (G-1, INV-2, INV-5)", () => {
  test("accepts valid cloud, loopback, mock, proxyUrl, extraHeaders auth, and custom partition configs", () => {
    const validConfiguration = createRuntimeConfig({
      providers: {
        openai_cloud: createProviderProfile("openai_compatible", {
          providerId: "openai_cloud",
          maxTokensField: "max_tokens"
        }),
        local_ollama: createProviderProfile("openai_compatible", {
          providerId: "local_ollama",
          baseUrl: "http://127.0.0.1:11434/v1",
          apiKey: undefined
        }),
        header_auth_anthropic: createProviderProfile("anthropic", {
          providerId: "header_auth_anthropic",
          apiKey: undefined,
          apiVersion: "2026-10-21",
          extraHeaders: { "X-Api-Key": "anthropic-header-secret" }
        }),
        gemini_cloud: createProviderProfile("gemini", {
          providerId: "gemini_cloud",
          roleModels: { high_command: "gemini-2.5-pro" }
        })
      },
      powerProviderMap: {
        britain: "openai_cloud",
        germany: "local_ollama"
      },
      proxyUrl: "/api/llm/proxy",
      stage2ActionPartition: {
        civilian_leadership: [
          "economy:convert_civilian_factory",
          "economy:build_military_factory",
          "economy:develop_mine",
          "economy:repair_infra",
          "economy:invest_research",
          "campaign:influence_minor",
          "campaign:respond_decision",
          "ground:reassign_command"
        ],
        high_command: [
          "economy:queue_production",
          "economy:reinforce_ground_unit",
          "economy:repair_port_ship",
          "economy:reinforce_air_wing",
          "economy:refit_entity",
          "campaign:declare_war"
        ],
        intelligence_office: [],
        theater_branch_commander: []
      }
    });

    const validationResult = validateRuntimeConfig(validConfiguration);
    assert.equal(validationResult.ok, true);
    assert.equal(validationResult.value.config_version, "1.0");
    assert.equal(validationResult.value.proxyUrl, "/api/llm/proxy");

    const explicitLoopbackProxy = validateRuntimeConfig(
      createRuntimeConfig({ proxyUrl: "http://127.0.0.1:41731/api/llm/proxy" })
    );
    assert.equal(explicitLoopbackProxy.ok, true);
  });

  test("rejects incompatible or missing config_version with INCOMPATIBLE_CONFIG_VERSION", () => {
    const versionCases = [
      { label: "older version", version: "0.9" },
      { label: "newer version", version: "2.0" },
      { label: "missing version", version: undefined },
      { label: "numeric version", version: 1 }
    ];

    for (const versionCase of versionCases) {
      const candidate = createRuntimeConfig({ config_version: versionCase.version });
      const validationResult = validateRuntimeConfig(candidate);
      assert.equal(validationResult.ok, false, versionCase.label);
      assert.equal(validationResult.error.code, "INCOMPATIBLE_CONFIG_VERSION", versionCase.label);
    }
  });

  test("rejects invalid config fields, proxyUrl, extraHeaders, credentials, and partitions", () => {
    const invalidCases = [
      {
        label: "unknown top-level key",
        config: { ...createRuntimeConfig(), unexpectedField: true },
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "unknown provider key",
        config: createRuntimeConfig({
          providers: {
            mock_primary: { ...createProviderProfile("mock"), extraUnknown: "nope" }
          }
        }),
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "unresolved apiKeyEnv in browser validator",
        config: createRuntimeConfig({
          providers: {
            openai_primary: createProviderProfile("openai_compatible", {
              apiKey: undefined,
              apiKeyEnv: "OPENAI_API_KEY"
            })
          },
          powerProviderMap: { britain: "openai_primary" }
        }),
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "non-loopback proxyUrl",
        config: createRuntimeConfig({ proxyUrl: "https://example.com/api/llm/proxy" }),
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "privileged port in proxyUrl",
        config: createRuntimeConfig({ proxyUrl: "http://127.0.0.1:80/api/llm/proxy" }),
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "query string in proxyUrl",
        config: createRuntimeConfig({ proxyUrl: "http://127.0.0.1:41731/api/llm/proxy?x=1" }),
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "maxTokensField on anthropic profile",
        config: createRuntimeConfig({
          providers: {
            anthropic_primary: createProviderProfile("anthropic", { maxTokensField: "max_tokens" })
          },
          powerProviderMap: { britain: "anthropic_primary" }
        }),
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "apiVersion on openai_compatible profile",
        config: createRuntimeConfig({
          providers: {
            openai_primary: createProviderProfile("openai_compatible", {
              apiVersion: "2026-10-21"
            })
          },
          powerProviderMap: { britain: "openai_primary" }
        }),
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "path traversal characters in gemini model name",
        config: createRuntimeConfig({
          providers: {
            gemini_primary: createProviderProfile("gemini", { defaultModel: "../evil/model" })
          },
          powerProviderMap: { britain: "gemini_primary" }
        }),
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "CRLF injection in extraHeaders value",
        config: createRuntimeConfig({
          providers: {
            openai_primary: createProviderProfile("openai_compatible", {
              extraHeaders: { "X-Custom": "safe\r\nX-Injected: bad" }
            })
          },
          powerProviderMap: { britain: "openai_primary" }
        }),
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "whitespace-only auth header in extraHeaders",
        config: createRuntimeConfig({
          providers: {
            openai_primary: createProviderProfile("openai_compatible", {
              apiKey: undefined,
              extraHeaders: { Authorization: "   " }
            })
          },
          powerProviderMap: { britain: "openai_primary" }
        }),
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "missing credentials on cloud anthropic profile",
        config: createRuntimeConfig({
          providers: {
            anthropic_primary: createProviderProfile("anthropic", { apiKey: undefined })
          },
          powerProviderMap: { britain: "anthropic_primary" }
        }),
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "duplicate action across roles in stage2ActionPartition",
        config: createRuntimeConfig({
          stage2ActionPartition: {
            civilian_leadership: ["campaign:declare_war"],
            high_command: ["campaign:declare_war"],
            intelligence_office: [],
            theater_branch_commander: []
          }
        }),
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "undeclared provider referenced by powerProviderMap",
        config: createRuntimeConfig({
          powerProviderMap: { britain: "missing_provider" }
        }),
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "non-loopback HTTP baseUrl rejected with TRANSPORT_SECURITY_VIOLATION",
        config: createRuntimeConfig({
          providers: {
            openai_primary: createProviderProfile("openai_compatible", {
              baseUrl: "http://api.openai.com/v1"
            })
          },
          powerProviderMap: { britain: "openai_primary" }
        }),
        expectedCode: "TRANSPORT_SECURITY_VIOLATION"
      }
    ];

    for (const invalidCase of invalidCases) {
      const validationResult = validateRuntimeConfig(invalidCase.config);
      assert.equal(validationResult.ok, false, invalidCase.label);
      assert.equal(validationResult.error.code, invalidCase.expectedCode, invalidCase.label);
    }
  });

  test("enforces OrchestratorLimitsConfig and provider numeric/relational bounds", () => {
    const outOfBoundsCases = [
      { label: "callTimeoutMs above MAX_CALL_TIMEOUT_MS", patch: { provider: { callTimeoutMs: MAX_CALL_TIMEOUT_MS + 1 } } },
      { label: "callTimeoutMs zero", patch: { provider: { callTimeoutMs: 0 } } },
      { label: "maxConcurrency zero", patch: { provider: { maxConcurrency: 0 } } },
      { label: "maxOutputTokensByRole zero", patch: { provider: { maxOutputTokensByRole: { high_command: 0 } } } },
      { label: "maxLlmMajorPowers zero", patch: { limits: { maxLlmMajorPowers: 0 } } },
      { label: "maxTheatersPerPower above 32", patch: { limits: { maxTheatersPerPower: 33 } } },
      { label: "maxStaffStages above 16", patch: { limits: { maxStaffStages: 17 } } },
      { label: "powerTurnTimeoutMs exceeds roundTimeoutMs", patch: { limits: { powerTurnTimeoutMs: 5000, roundTimeoutMs: 4000 } } },
      { label: "powerTokenBudget exceeds roundTokenBudget", patch: { limits: { powerTokenBudget: 2000, roundTokenBudget: 1000 } } },
      { label: "negative maxSemanticRetries", patch: { limits: { maxSemanticRetries: -1 } } },
      { label: "negative maxTransportRetries", patch: { limits: { maxTransportRetries: -1 } } },
      { label: "outageConsecutiveFailures zero", patch: { limits: { outageConsecutiveFailures: 0 } } },
      { label: "benchmarkMaxFallbackRate above 1", patch: { limits: { benchmarkMaxFallbackRate: 1.05 } } }
    ];

    for (const boundCase of outOfBoundsCases) {
      const candidate = createRuntimeConfig({
        providers: {
          mock_primary: createProviderProfile("mock", boundCase.patch.provider ?? {})
        },
        limits: boundCase.patch.limits
      });
      const validationResult = validateRuntimeConfig(candidate);
      assert.equal(validationResult.ok, false, boundCase.label);
      assert.equal(validationResult.error.code, "INVALID_CONFIGURATION", boundCase.label);
    }

    const tooManyPowers = validateRuntimeConfig(
      createRuntimeConfig({
        limits: { maxLlmMajorPowers: 1 },
        powerProviderMap: { britain: "mock_primary", germany: "mock_primary" }
      })
    );
    assert.equal(tooManyPowers.ok, false);
    assert.equal(tooManyPowers.error.code, "INVALID_CONFIGURATION");
  });
});

/** G-3 & INV-2: outbound URL validation and secret scrubbing. */
describe("validateOutboundUrl and scrubSecrets (G-3, INV-2)", () => {
  test("accepts canonical https and loopback http endpoints while normalizing trailing slashes", () => {
    const validUrls = [
      { raw: "https://api.openai.com/v1/", canonical: "https://api.openai.com/v1", isLoopback: false },
      { raw: "http://127.0.0.1:11434/v1/", canonical: "http://127.0.0.1:11434/v1", isLoopback: true },
      { raw: "http://localhost:8080/v1", canonical: "http://localhost:8080/v1", isLoopback: true },
      { raw: "http://[::1]:11434/v1/", canonical: "http://[::1]:11434/v1", isLoopback: true }
    ];

    for (const urlCase of validUrls) {
      const validationResult = validateOutboundUrl(urlCase.raw);
      assert.equal(validationResult.ok, true, urlCase.raw);
      assert.equal(validationResult.value.canonicalUrl, urlCase.canonical);
      assert.equal(validationResult.value.isLoopback, urlCase.isLoopback);
    }
  });

  test("rejects non-https remote hosts, disallowed schemes, userinfo, queries, and fragments without leaking secrets", () => {
    const rejectedUrls = [
      "http://api.openai.com/v1",
      "ftp://api.openai.com/v1",
      "file:///etc/passwd",
      "https://operator:CANARY_USERINFO_SECRET@api.openai.com/v1",
      "https://api.openai.com/v1?api_key=CANARY_QUERY_SECRET",
      "https://api.openai.com/v1#CANARY_FRAGMENT",
      "not-a-valid-url"
    ];

    for (const rejectedUrl of rejectedUrls) {
      const validationResult = validateOutboundUrl(rejectedUrl);
      assert.equal(validationResult.ok, false, rejectedUrl);
      assert.equal(validationResult.error.code, "TRANSPORT_SECURITY_VIOLATION", rejectedUrl);
      assertNoSecretLeaked("validateOutboundUrl error", validationResult.error.message, [
        "CANARY_USERINFO_SECRET",
        "CANARY_QUERY_SECRET"
      ]);
    }
  });

  test("redacts apiKeys, auth headers, baseUrl variants, query/userinfo secrets, and >=4-char custom headers longest-first", () => {
    const secretContext = {
      apiKeys: ["sk-short", "sk-short-extended-secret+token/1", "abc"],
      headers: {
        Authorization: "Bearer header-bearer-secret-42",
        "X-Tenant-Token": "tenant-secret-xyz",
        "X-Short-Header": "xy",
        "Content-Type": "application/json",
        "Anthropic-Version": "2026-10-21"
      },
      urls: ["https://proxy.private-corp.internal:8443/gateway/v1/chat/completions"]
    };

    const rawText = [
      "long=sk-short-extended-secret+token/1",
      "encoded=sk-short-extended-secret%2Btoken%2F1",
      "shortKey=abc",
      "auth=header-bearer-secret-42",
      "tenant=tenant-secret-xyz",
      "shortCustom=xy",
      "allowlisted=application/json",
      "version=2026-10-21",
      "url=https://proxy.private-corp.internal:8443/gateway/v1",
      "host=proxy.private-corp.internal:8443",
      "hostname=proxy.private-corp.internal",
      "redir=https://user:pass999@other.test/path?api_key=querySecret77&token=tok88"
    ].join(" | ");

    const scrubbedText = scrubSecrets(rawText, secretContext);
    assertNoSecretLeaked("scrubSecrets output", scrubbedText, [
      "sk-short-extended-secret+token/1",
      "sk-short-extended-secret%2Btoken%2F1",
      "sk-short",
      "abc",
      "header-bearer-secret-42",
      "tenant-secret-xyz",
      "https://proxy.private-corp.internal:8443/gateway/v1",
      "proxy.private-corp.internal",
      "pass999",
      "querySecret77",
      "tok88"
    ]);
    assert.equal(scrubbedText.includes("shortCustom=xy"), true);
    assert.equal(scrubbedText.includes("allowlisted=application/json"), true);
    assert.equal(scrubbedText.includes("version=2026-10-21"), true);
  });
});

/** G-3 & INV-2: HTTP provider adapter wire mappings, guardrails, and proxy mode. */
describe("createHttpProviderAdapter and createMockProviderAdapter (G-3, INV-2)", () => {
  test("maps openai_compatible requests, cached tokens, custom headers, and refusal/content_filter errors", async () => {
    const capturedRequests = [];
    let nextResponse = createJsonHttpResponse(200, {
      model: "gpt-4o",
      choices: [{ finish_reason: "stop", message: { content: "{\"status\":\"ok\"}" } }],
      usage: {
        prompt_tokens: 500,
        completion_tokens: 80,
        prompt_tokens_details: { cached_tokens: 300 }
      }
    });

    const adapterResult = createHttpProviderAdapter(
      createProviderProfile("openai_compatible", {
        apiKey: undefined,
        maxTokensField: "max_tokens",
        extraHeaders: {
          "Api-Key": "custom-openai-auth-secret",
          Host: "evil.example",
          Origin: "https://evil.example",
          "X-OpenHex-Correlation-Match-Id": "should-be-stripped",
          "Content-Type": "text/plain"
        }
      }),
      {
        fetchFn: async (url, init) => {
          capturedRequests.push({ url: String(url), init });
          return nextResponse;
        }
      }
    );
    assert.equal(adapterResult.ok, true);

    const successResult = await adapterResult.value.invokeStructured(createAdapterCallRequest());
    assert.equal(successResult.ok, true);
    assert.equal(capturedRequests[0].url, "https://api.openai.com/v1/chat/completions");
    assert.equal(capturedRequests[0].init.redirect, "manual");

    const outgoingHeaders = new Headers(capturedRequests[0].init.headers);
    assert.equal(outgoingHeaders.get("content-type"), "application/json");
    assert.equal(outgoingHeaders.get("authorization"), null);
    assert.equal(outgoingHeaders.get("api-key"), "custom-openai-auth-secret");
    assert.equal(outgoingHeaders.get("host"), null);
    assert.equal(outgoingHeaders.get("origin"), null);
    assert.equal(outgoingHeaders.get("x-openhex-correlation-match-id"), null);

    const parsedBody = JSON.parse(String(capturedRequests[0].init.body));
    assert.equal(parsedBody.max_tokens, 1024);
    assert.equal(parsedBody.response_format.type, "json_schema");
    assert.equal(parsedBody.response_format.json_schema.strict, true);
    assert.equal(successResult.value.usage.cachedInputTokens, 300);

    nextResponse = createJsonHttpResponse(200, {
      model: "gpt-4o",
      choices: [{ finish_reason: "content_filter", message: { content: "" } }]
    });
    const filteredResult = await adapterResult.value.invokeStructured(createAdapterCallRequest());
    assert.equal(filteredResult.ok, false);
    assert.equal(filteredResult.error.code, "PROVIDER_REFUSAL");
    assert.equal(filteredResult.error.retryable, false);

    nextResponse = createJsonHttpResponse(200, {
      model: "gpt-4o",
      choices: [{ finish_reason: "stop", message: { refusal: "Policy refusal" } }]
    });
    const refusalResult = await adapterResult.value.invokeStructured(createAdapterCallRequest());
    assert.equal(refusalResult.ok, false);
    assert.equal(refusalResult.error.code, "PROVIDER_REFUSAL");
  });

  test("maps anthropic 2026-10-21 Bearer wire format, thinking/cache tokens, and terminal/schema stop reasons", async () => {
    const capturedRequests = [];
    const queuedResponses = [
      createJsonHttpResponse(200, {
        model: "claude-sonnet-5-6",
        stop_reason: "end_turn",
        content: [
          { type: "thinking", thinking: "internal chain of thought" },
          { type: "text", text: "{\"status\":\"ok\"}" }
        ],
        usage: {
          input_tokens: 100,
          cache_creation_input_tokens: 40,
          cache_read_input_tokens: 260,
          output_tokens: 55
        }
      }),
      createJsonHttpResponse(200, {
        model: "claude-sonnet-5-6",
        stop_reason: "model_context_window_exceeded",
        content: []
      }),
      createJsonHttpResponse(200, {
        model: "claude-sonnet-5-6",
        stop_reason: "schema_enforcement_failed",
        content: [{ type: "text", text: "{\"corrupt\":true}" }],
        usage: { input_tokens: 50, output_tokens: 10 }
      }),
      createJsonHttpResponse(200, {
        model: "claude-sonnet-5-6",
        stop_reason: "refusal",
        content: []
      })
    ];

    const adapterResult = createHttpProviderAdapter(createProviderProfile("anthropic"), {
      fetchFn: async (url, init) => {
        capturedRequests.push({ url: String(url), init });
        return queuedResponses.shift();
      }
    });
    assert.equal(adapterResult.ok, true);

    const request = createAdapterCallRequest({ model: "claude-sonnet-5-6" });
    const firstResult = await adapterResult.value.invokeStructured(request);
    assert.equal(firstResult.ok, true);
    assert.equal(capturedRequests[0].url, "https://api.anthropic.com/v1/messages");

    const outgoingHeaders = new Headers(capturedRequests[0].init.headers);
    assert.equal(outgoingHeaders.get("authorization"), "Bearer sk-ant-test-canary-987654321");
    assert.equal(outgoingHeaders.get("anthropic-version"), "2026-10-21");

    const parsedBody = JSON.parse(String(capturedRequests[0].init.body));
    assert.equal(parsedBody.system[0].cache_control.type, "ephemeral");
    assert.equal(parsedBody.output_config.format.type, "json_schema");
    assert.equal(parsedBody.temperature, undefined);
    assert.equal(firstResult.value.rawText, "{\"status\":\"ok\"}");
    assert.equal(firstResult.value.usage.inputTokens, 400);
    assert.equal(firstResult.value.usage.cachedInputTokens, 260);

    const contextExceeded = await adapterResult.value.invokeStructured(request);
    assert.equal(contextExceeded.ok, false);
    assert.equal(contextExceeded.error.code, "PROVIDER_TERMINAL_ERROR");
    assert.equal(contextExceeded.error.retryable, false);

    const schemaFailed = await adapterResult.value.invokeStructured(request);
    assert.equal(schemaFailed.ok, true);
    assert.equal(schemaFailed.value.finishReason, "unknown");
    assert.equal(schemaFailed.value.rawText, "");

    const refusal = await adapterResult.value.invokeStructured(request);
    assert.equal(refusal.ok, false);
    assert.equal(refusal.error.code, "PROVIDER_REFUSAL");
  });

  test("maps gemini generateContent, excludes thought parts, adds thoughtsTokenCount, and classifies refusals", async () => {
    const capturedRequests = [];
    const queuedResponses = [
      createJsonHttpResponse(200, {
        candidates: [
          {
            finishReason: "STOP",
            content: {
              parts: [
                { thought: true, text: "hidden reasoning" },
                { text: "{\"status\":" },
                { text: "\"ok\"}" }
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
        promptFeedback: { blockReason: "SAFETY" },
        candidates: []
      })
    ];

    const adapterResult = createHttpProviderAdapter(createProviderProfile("gemini"), {
      fetchFn: async (url, init) => {
        capturedRequests.push({ url: String(url), init });
        return queuedResponses.shift();
      }
    });
    assert.equal(adapterResult.ok, true);

    const request = createAdapterCallRequest({ model: "gemini-2.5-flash" });
    const firstResult = await adapterResult.value.invokeStructured(request);
    assert.equal(firstResult.ok, true);
    assert.equal(
      capturedRequests[0].url,
      "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent"
    );
    const outgoingHeaders = new Headers(capturedRequests[0].init.headers);
    assert.equal(outgoingHeaders.get("x-goog-api-key"), "gemini-test-canary-987654321");

    const parsedBody = JSON.parse(String(capturedRequests[0].init.body));
    assert.equal(parsedBody.generationConfig.responseMimeType, "application/json");
    assert.ok(parsedBody.generationConfig.responseJsonSchema);
    assert.equal(firstResult.value.rawText, "{\"status\":\"ok\"}");
    assert.equal(firstResult.value.usage.outputTokens, 150);
    assert.equal(firstResult.value.usage.cachedInputTokens, 120);

    const blockedResult = await adapterResult.value.invokeStructured(request);
    assert.equal(blockedResult.ok, false);
    assert.equal(blockedResult.error.code, "PROVIDER_REFUSAL");
  });

  test("blocks 3xx redirects, enforces streaming byte caps, stays single-attempt, and scrubs upstream error secrets", async () => {
    const profile = createProviderProfile("openai_compatible", {
      apiKey: "sk-live-secret-canary-404",
      baseUrl: "https://upstream.secret-domain.example/v1"
    });
    let fetchCount = 0;

    const redirectAdapter = createHttpProviderAdapter(profile, {
      fetchFn: async () =>
        new Response(null, {
          status: 302,
          headers: { location: "https://evil.example/cb?api_key=sk-live-secret-canary-404" }
        })
    });
    assert.equal(redirectAdapter.ok, true);
    const redirectResult = await redirectAdapter.value.invokeStructured(createAdapterCallRequest());
    assert.equal(redirectResult.ok, false);
    assert.equal(redirectResult.error.code, "TRANSPORT_SECURITY_VIOLATION");
    assertNoSecretLeaked("redirect error", redirectResult.error.message, [
      "sk-live-secret-canary-404",
      "upstream.secret-domain.example"
    ]);

    const largeBodyAdapter = createHttpProviderAdapter(profile, {
      maxResponseBytes: 64,
      fetchFn: async () => createChunkedByteResponse(4, 32)
    });
    assert.equal(largeBodyAdapter.ok, true);
    const largeBodyResult = await largeBodyAdapter.value.invokeStructured(createAdapterCallRequest());
    assert.equal(largeBodyResult.ok, false);
    assert.equal(largeBodyResult.error.code, "PROXY_PAYLOAD_TOO_LARGE");
    assert.equal(largeBodyResult.error.retryable, false);

    const malformedAndRetryAdapter = createHttpProviderAdapter(profile, {
      fetchFn: async () => {
        fetchCount += 1;
        if (fetchCount === 1) {
          return new Response("{broken sk-live-secret-canary-404", {
            status: 200,
            headers: { "content-type": "application/json" }
          });
        }
        return new Response("upstream error echoing sk-live-secret-canary-404 at upstream.secret-domain.example", {
          status: 429,
          headers: { "retry-after": "7" }
        });
      }
    });
    assert.equal(malformedAndRetryAdapter.ok, true);

    const malformedResult = await malformedAndRetryAdapter.value.invokeStructured(createAdapterCallRequest());
    assert.equal(malformedResult.ok, false);
    assertNoSecretLeaked("malformed JSON error", malformedResult.error.message, [
      "sk-live-secret-canary-404",
      "{broken"
    ]);

    const transientResult = await malformedAndRetryAdapter.value.invokeStructured(createAdapterCallRequest());
    assert.equal(transientResult.ok, false);
    assert.equal(transientResult.error.code, "PROVIDER_TRANSIENT_ERROR");
    assert.equal(transientResult.error.retryable, true);
    assert.equal(transientResult.error.retryAfterMs, 7000);
    assert.equal(fetchCount, 2);
    assertNoSecretLeaked("upstream 429 error", transientResult.error.message, [
      "sk-live-secret-canary-404",
      "upstream.secret-domain.example"
    ]);
  });

  test("wraps browser proxy-mode calls with correlation headers and classifies X-OpenHex-Proxy-Error responses", async () => {
    const capturedRequests = [];
    const responses = [
      createJsonHttpResponse(
        413,
        {
          error: {
            code: "PROXY_PAYLOAD_TOO_LARGE",
            message: "Payload exceeded proxy ceiling.",
            retryable: false
          }
        },
        { "x-openhex-proxy-error": "1" }
      ),
      createJsonHttpResponse(200, {
        status: 200,
        headers: { "content-type": "application/json" },
        bodyText: JSON.stringify({
          model: "gpt-4o",
          choices: [{ finish_reason: "stop", message: { content: "{\"status\":\"proxied\"}" } }],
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
    const proxyErrorResult = await adapterResult.value.invokeStructured(request);
    assert.equal(proxyErrorResult.ok, false);
    assert.equal(proxyErrorResult.error.code, "PROXY_PAYLOAD_TOO_LARGE");
    assert.equal(proxyErrorResult.error.retryable, false);

    assert.equal(capturedRequests[0].url, "/api/llm/proxy");
    const proxyHeaders = new Headers(capturedRequests[0].init.headers);
    assert.equal(proxyHeaders.get("x-openhex-correlation-match-id"), "match_alpha");
    assert.equal(proxyHeaders.get("x-openhex-correlation-turn-seq"), "1");
    assert.equal(proxyHeaders.get("x-openhex-correlation-major-power-id"), "britain");
    assert.equal(proxyHeaders.get("x-openhex-correlation-stage-id"), "stage_1_report");
    assert.equal(proxyHeaders.get("x-openhex-correlation-role-id"), "uk_west_cmd");
    assert.equal(proxyHeaders.get("x-openhex-correlation-attempt"), "1");

    const proxySuccessResult = await adapterResult.value.invokeStructured(request);
    assert.equal(proxySuccessResult.ok, true);
    assert.equal(proxySuccessResult.value.rawText, "{\"status\":\"proxied\"}");
  });

  test("createMockProviderAdapter executes deterministically without network calls", async () => {
    const adapter = createMockProviderAdapter((request) => ({
      ok: true,
      value: createLlmResponse(JSON.stringify({ echoedRole: request.correlation.role_id }))
    }));

    assert.equal(adapter.kind, "mock");
    const callResult = await adapter.invokeStructured(createAdapterCallRequest());
    assert.equal(callResult.ok, true);
    assert.equal(callResult.value.rawText, "{\"echoedRole\":\"uk_west_cmd\"}");
  });
});
