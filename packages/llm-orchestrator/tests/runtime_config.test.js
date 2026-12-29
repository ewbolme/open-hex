/**
 * Offline unit tests for normative constants, ABI parity, and fail-closed
 * `validateRuntimeConfig` enforcement (`design.md` §2.2.2–§2.2.3; covers `G-1`,
 * `INV-2`, `INV-5`).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { PROTOCOL_ABI_VERSION as UPSTREAM_PROTOCOL_ABI_VERSION } from "../../protocol-types/dist/index.js";
import * as orchestrator from "../dist/browser/index.js";
import { createProviderProfile, createRuntimeConfig } from "./config_fixtures.js";

/** G-1 & INV-5: normative constants and upstream PROTOCOL_ABI_VERSION parity. */
describe("Normative constants and ABI parity (G-1, INV-5)", () => {
  /** Verifies every exported normative constant in design.md §2.2.2 matches its exact value. */
  test("exports all normative constants from design.md §2.2.2 with exact values", () => {
    const expectedScalarConstants = {
      CONFIG_VERSION: "1.0",
      PROTOCOL_ABI_VERSION: UPSTREAM_PROTOCOL_ABI_VERSION,
      DEFAULT_ANTHROPIC_API_VERSION: "2026-10-21",
      DEFAULT_LAUNCHER_HOST: "127.0.0.1",
      DEFAULT_LAUNCHER_PORT: 41731,
      DEFAULT_MAX_LLM_MAJOR_POWERS: 8,
      DEFAULT_MAX_THEATERS_PER_POWER: 32,
      DEFAULT_MAX_STAFF_STAGES: 16,
      DEFAULT_CALL_TIMEOUT_MS: 60_000,
      MAX_CALL_TIMEOUT_MS: 290_000,
      DEFAULT_POWER_TURN_TIMEOUT_MS: 300_000,
      STAGE3_MIN_RESERVE_MS: 10_000,
      DEFAULT_ROUND_TIMEOUT_MS: 900_000,
      DEFAULT_POWER_TOKEN_BUDGET: 120_000,
      DEFAULT_ROUND_TOKEN_BUDGET: 480_000,
      DEFAULT_MAX_OUTPUT_TOKENS: 4_096,
      DEFAULT_MAX_SEMANTIC_RETRIES: 2,
      DEFAULT_MAX_TRANSPORT_RETRIES: 3,
      DEFAULT_RETRY_AFTER_CAP_MS: 15_000,
      DEFAULT_OUTAGE_CONSECUTIVE_FAILURES: 3,
      DEFAULT_CLOUD_CONCURRENCY: 4,
      LOOPBACK_CONCURRENCY: 1,
      DEFAULT_PROXY_MAX_REQUEST_BYTES: 2_097_152,
      DEFAULT_PROXY_MAX_RESPONSE_BYTES: 2_097_152,
      DEFAULT_STDIO_STARTUP_TIMEOUT_MS: 10_000,
      DEFAULT_STDIO_REQUEST_TIMEOUT_MS: 30_000,
      MAX_STDIO_LINE_BYTES: 33_554_432,
      MAX_OPENHEX_BASE64_DECODED_BYTES: 24_117_248,
      MAX_ARCHIVE_ENTRIES: 1_024,
      MAX_SINGLE_FILE_BYTES: 67_108_864,
      MAX_TOTAL_DECOMPRESSED_BYTES: 268_435_456,
      MAX_ARCHIVE_COMPRESSED_BYTES: 268_435_456,
      MAX_REL_PATH_BYTES: 1_024,
      MAX_REL_PATH_SEGMENTS: 32,
      DEFAULT_BENCHMARK_MAX_FALLBACK_RATE: 0.25
    };
    for (const [constantName, expectedValue] of Object.entries(expectedScalarConstants)) {
      assert.equal(orchestrator[constantName], expectedValue, constantName);
    }
    assert.deepEqual(
      [...orchestrator.AUTH_HEADER_NAMES],
      ["authorization", "x-api-key", "x-goog-api-key", "api-key"]
    );
    assert.deepEqual(
      [...orchestrator.CREDENTIAL_CONFIG_KEYS],
      ["apiKey", "apiKeyEnv", "extraHeaders", "baseUrl"]
    );
    assert.deepEqual(
      [...orchestrator.PROXY_RESPONSE_ALLOWLIST_HEADERS],
      ["content-type", "retry-after", "x-request-id", "request-id"]
    );
  });
});

/** G-1, INV-2 & INV-5: strict RuntimeOrchestratorConfig validation. */
describe("validateRuntimeConfig fail-closed validation (G-1, INV-2, INV-5)", () => {
  /** Verifies valid cloud, loopback, extraHeaders-auth, proxyUrl, and custom partition configs succeed. */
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
      powerProviderMap: { britain: "openai_cloud", germany: "local_ollama" },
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

    const validationResult = orchestrator.validateRuntimeConfig(validConfiguration);
    assert.equal(validationResult.ok, true);
    assert.equal(validationResult.value.config_version, "1.0");

    const explicitProxyResult = orchestrator.validateRuntimeConfig(
      createRuntimeConfig({ proxyUrl: "http://127.0.0.1:41731/api/llm/proxy" })
    );
    assert.equal(explicitProxyResult.ok, true);
  });

  /** Verifies inclusive lower and upper boundary values across limits and callTimeoutMs are accepted. */
  test("accepts exact inclusive boundary values for limits and provider timeouts", () => {
    const boundaryCases = [
      {
        label: "lower inclusive bounds",
        config: createRuntimeConfig({
          providers: { mock_primary: createProviderProfile("mock", { callTimeoutMs: 1, maxConcurrency: 1 }) },
          limits: {
            maxLlmMajorPowers: 1,
            maxTheatersPerPower: 1,
            maxStaffStages: 1,
            powerTurnTimeoutMs: 1,
            roundTimeoutMs: 1,
            powerTokenBudget: 1,
            roundTokenBudget: 1,
            maxSemanticRetries: 0,
            maxTransportRetries: 0,
            retryAfterCapMs: 0,
            outageConsecutiveFailures: 1,
            benchmarkMaxFallbackRate: 0
          }
        })
      },
      {
        label: "upper inclusive bounds",
        config: createRuntimeConfig({
          providers: {
            mock_primary: createProviderProfile("mock", {
              callTimeoutMs: orchestrator.MAX_CALL_TIMEOUT_MS
            })
          },
          limits: {
            maxTheatersPerPower: 32,
            maxStaffStages: 16,
            powerTurnTimeoutMs: 50_000,
            roundTimeoutMs: 50_000,
            powerTokenBudget: 10_000,
            roundTokenBudget: 10_000,
            benchmarkMaxFallbackRate: 1
          }
        })
      }
    ];
    for (const boundaryCase of boundaryCases) {
      const validationResult = orchestrator.validateRuntimeConfig(boundaryCase.config);
      assert.equal(validationResult.ok, true, boundaryCase.label);
    }
  });

  /** Verifies mismatched config_version values and non-object root values fail closed. */
  test("rejects incompatible config_version and non-object root payloads", () => {
    const rootCases = [
      { label: "older version", payload: createRuntimeConfig({ config_version: "0.9" }), code: "INCOMPATIBLE_CONFIG_VERSION" },
      { label: "newer version", payload: createRuntimeConfig({ config_version: "2.0" }), code: "INCOMPATIBLE_CONFIG_VERSION" },
      { label: "missing version", payload: createRuntimeConfig({ config_version: undefined }), code: "INCOMPATIBLE_CONFIG_VERSION" },
      { label: "numeric version", payload: createRuntimeConfig({ config_version: 1 }), code: "INCOMPATIBLE_CONFIG_VERSION" },
      { label: "null root", payload: null, code: "INVALID_CONFIGURATION" },
      { label: "array root", payload: [], code: "INVALID_CONFIGURATION" }
    ];
    for (const rootCase of rootCases) {
      const validationResult = orchestrator.validateRuntimeConfig(rootCase.payload);
      assert.equal(validationResult.ok, false, rootCase.label);
      assert.equal(validationResult.error.code, rootCase.code, rootCase.label);
    }
  });

  /** Verifies unmasked invalid provider credentials, apiKeyEnv, headers, proxyUrl, and partitions fail closed. */
  test("rejects unmasked browser apiKeyEnv, header syntax, missing cloud credentials, and invalid partitions", () => {
    const invalidCases = [
      { label: "unknown top-level key", config: { ...createRuntimeConfig(), unexpectedField: true }, code: "INVALID_CONFIGURATION" },
      {
        label: "unknown provider key",
        config: createRuntimeConfig({ providers: { mock_primary: { ...createProviderProfile("mock"), extraUnknown: 1 } } }),
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "unknown nested limits key",
        config: createRuntimeConfig({ limits: { unknownLimit: 5 } }),
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "unmasked browser apiKeyEnv on loopback profile",
        config: createRuntimeConfig({
          providers: {
            local_ollama: createProviderProfile("openai_compatible", {
              providerId: "local_ollama",
              baseUrl: "http://127.0.0.1:11434/v1",
              apiKey: undefined,
              apiKeyEnv: "LOCAL_KEY"
            })
          },
          powerProviderMap: { britain: "local_ollama" }
        }),
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "unmasked browser apiKeyEnv with valid apiKey present",
        config: createRuntimeConfig({
          providers: {
            openai_primary: createProviderProfile("openai_compatible", {
              apiKey: "sk-valid-key",
              apiKeyEnv: "OPENAI_API_KEY"
            })
          },
          powerProviderMap: { britain: "openai_primary" }
        }),
        code: "INVALID_CONFIGURATION"
      },
      { label: "non-loopback proxyUrl", config: createRuntimeConfig({ proxyUrl: "https://example.com/api/llm/proxy" }), code: "INVALID_CONFIGURATION" },
      { label: "privileged port in proxyUrl", config: createRuntimeConfig({ proxyUrl: "http://127.0.0.1:80/api/llm/proxy" }), code: "INVALID_CONFIGURATION" },
      { label: "query string in proxyUrl", config: createRuntimeConfig({ proxyUrl: "http://127.0.0.1:41731/api/llm/proxy?x=1" }), code: "INVALID_CONFIGURATION" },
      {
        label: "maxTokensField on anthropic profile",
        config: createRuntimeConfig({
          providers: { anthropic_primary: createProviderProfile("anthropic", { maxTokensField: "max_tokens" }) },
          powerProviderMap: { britain: "anthropic_primary" }
        }),
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "apiVersion on openai_compatible profile",
        config: createRuntimeConfig({
          providers: { openai_primary: createProviderProfile("openai_compatible", { apiVersion: "2026-10-21" }) },
          powerProviderMap: { britain: "openai_primary" }
        }),
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "traversal in gemini defaultModel",
        config: createRuntimeConfig({
          providers: { gemini_primary: createProviderProfile("gemini", { defaultModel: "../evil/model" }) },
          powerProviderMap: { britain: "gemini_primary" }
        }),
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "traversal in gemini roleModels",
        config: createRuntimeConfig({
          providers: { gemini_primary: createProviderProfile("gemini", { roleModels: { high_command: "gemini?key=x" } }) },
          powerProviderMap: { britain: "gemini_primary" }
        }),
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "invalid RFC 9110 header name in extraHeaders",
        config: createRuntimeConfig({
          providers: { openai_primary: createProviderProfile("openai_compatible", { extraHeaders: { "Bad Header": "value" } }) },
          powerProviderMap: { britain: "openai_primary" }
        }),
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "CRLF injection in extraHeaders value",
        config: createRuntimeConfig({
          providers: { openai_primary: createProviderProfile("openai_compatible", { extraHeaders: { "X-Custom": "safe\r\nX-Injected: bad" } }) },
          powerProviderMap: { britain: "openai_primary" }
        }),
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "unmasked whitespace auth header in extraHeaders with valid apiKey",
        config: createRuntimeConfig({
          providers: { openai_primary: createProviderProfile("openai_compatible", { apiKey: "sk-valid-key", extraHeaders: { Authorization: "   " } }) },
          powerProviderMap: { britain: "openai_primary" }
        }),
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "missing credentials on cloud openai_compatible",
        config: createRuntimeConfig({
          providers: { openai_primary: createProviderProfile("openai_compatible", { apiKey: undefined }) },
          powerProviderMap: { britain: "openai_primary" }
        }),
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "missing credentials on cloud anthropic",
        config: createRuntimeConfig({
          providers: { anthropic_primary: createProviderProfile("anthropic", { apiKey: undefined }) },
          powerProviderMap: { britain: "anthropic_primary" }
        }),
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "missing credentials on cloud gemini",
        config: createRuntimeConfig({
          providers: { gemini_primary: createProviderProfile("gemini", { apiKey: undefined }) },
          powerProviderMap: { britain: "gemini_primary" }
        }),
        code: "INVALID_CONFIGURATION"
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
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "undeclared provider in powerProviderMap",
        config: createRuntimeConfig({ powerProviderMap: { britain: "missing_provider" } }),
        code: "INVALID_CONFIGURATION"
      },
      {
        label: "non-loopback HTTP baseUrl rejected with TRANSPORT_SECURITY_VIOLATION",
        config: createRuntimeConfig({
          providers: { openai_primary: createProviderProfile("openai_compatible", { baseUrl: "http://api.openai.com/v1" }) },
          powerProviderMap: { britain: "openai_primary" }
        }),
        code: "TRANSPORT_SECURITY_VIOLATION"
      }
    ];
    for (const invalidCase of invalidCases) {
      const validationResult = orchestrator.validateRuntimeConfig(invalidCase.config);
      assert.equal(validationResult.ok, false, invalidCase.label);
      assert.equal(validationResult.error.code, invalidCase.code, invalidCase.label);
    }
  });

  /** Verifies all numeric and relational OrchestratorLimitsConfig and provider ceiling violations fail closed. */
  test("rejects out-of-range OrchestratorLimitsConfig and provider numeric bounds", () => {
    const outOfBoundsCases = [
      { label: "callTimeoutMs above MAX_CALL_TIMEOUT_MS", provider: { callTimeoutMs: orchestrator.MAX_CALL_TIMEOUT_MS + 1 } },
      { label: "callTimeoutMs zero", provider: { callTimeoutMs: 0 } },
      { label: "maxConcurrency zero", provider: { maxConcurrency: 0 } },
      { label: "maxOutputTokensByRole zero", provider: { maxOutputTokensByRole: { high_command: 0 } } },
      { label: "maxLlmMajorPowers zero", limits: { maxLlmMajorPowers: 0 } },
      { label: "maxTheatersPerPower zero", limits: { maxTheatersPerPower: 0 } },
      { label: "maxTheatersPerPower above 32", limits: { maxTheatersPerPower: 33 } },
      { label: "maxStaffStages zero", limits: { maxStaffStages: 0 } },
      { label: "maxStaffStages above 16", limits: { maxStaffStages: 17 } },
      { label: "powerTurnTimeoutMs zero", limits: { powerTurnTimeoutMs: 0 } },
      { label: "powerTurnTimeoutMs exceeds roundTimeoutMs", limits: { powerTurnTimeoutMs: 5000, roundTimeoutMs: 4000 } },
      { label: "powerTokenBudget zero", limits: { powerTokenBudget: 0 } },
      { label: "powerTokenBudget exceeds roundTokenBudget", limits: { powerTokenBudget: 2000, roundTokenBudget: 1000 } },
      { label: "negative maxSemanticRetries", limits: { maxSemanticRetries: -1 } },
      { label: "negative maxTransportRetries", limits: { maxTransportRetries: -1 } },
      { label: "negative retryAfterCapMs", limits: { retryAfterCapMs: -1 } },
      { label: "outageConsecutiveFailures zero", limits: { outageConsecutiveFailures: 0 } },
      { label: "benchmarkMaxFallbackRate below 0", limits: { benchmarkMaxFallbackRate: -0.01 } },
      { label: "benchmarkMaxFallbackRate above 1", limits: { benchmarkMaxFallbackRate: 1.05 } }
    ];
    for (const boundCase of outOfBoundsCases) {
      const candidate = createRuntimeConfig({
        providers: { mock_primary: createProviderProfile("mock", boundCase.provider ?? {}) },
        limits: boundCase.limits
      });
      const validationResult = orchestrator.validateRuntimeConfig(candidate);
      assert.equal(validationResult.ok, false, boundCase.label);
      assert.equal(validationResult.error.code, "INVALID_CONFIGURATION", boundCase.label);
    }

    const tooManyPowers = orchestrator.validateRuntimeConfig(
      createRuntimeConfig({
        limits: { maxLlmMajorPowers: 1 },
        powerProviderMap: { britain: "mock_primary", germany: "mock_primary" }
      })
    );
    assert.equal(tooManyPowers.ok, false);
    assert.equal(tooManyPowers.error.code, "INVALID_CONFIGURATION");
  });
});

/** Code Critic regressions: canonical proxyUrl, provider key parity, 32-bit timer cap, and nested validation. */
describe("Runtime config Code Critic regressions (CODE-018, CODE-019, CODE-020, CODE-021)", () => {
  /** CODE-018: Verifies non-canonical loopback, userinfo, leading-zero port, and dot-segment proxyUrls fail closed. */
  test("rejects non-canonical proxyUrl variants while accepting canonical loopback proxyUrl", () => {
    const nonCanonicalProxyUrls = [
      "http://0x7f000001:41731/api/llm/proxy",
      "http://127.1:41731/api/llm/proxy",
      "http:@127.0.0.1:41731/api/llm/proxy",
      "http://127.0.0.1:041731/api/llm/proxy",
      "http://127.0.0.1:41731/x/../api/llm/proxy"
    ];
    for (const candidateProxyUrl of nonCanonicalProxyUrls) {
      const validationResult = orchestrator.validateRuntimeConfig(
        createRuntimeConfig({ proxyUrl: candidateProxyUrl })
      );
      assert.equal(validationResult.ok, false, candidateProxyUrl);
      assert.equal(validationResult.error.code, "INVALID_CONFIGURATION", candidateProxyUrl);
    }

    const canonicalResult = orchestrator.validateRuntimeConfig(
      createRuntimeConfig({ proxyUrl: "http://127.0.0.1:41731/api/llm/proxy" })
    );
    assert.equal(canonicalResult.ok, true);
  });

  /** CODE-019: Verifies providers map keys must exactly match profile.providerId. */
  test("rejects providers map key mismatch with profile.providerId while accepting matching key", () => {
    const mismatchedResult = orchestrator.validateRuntimeConfig(
      createRuntimeConfig({
        providers: {
          alias_a: createProviderProfile("mock", { providerId: "different_id" })
        },
        powerProviderMap: { britain: "alias_a" }
      })
    );
    assert.equal(mismatchedResult.ok, false);
    assert.equal(mismatchedResult.error.code, "INVALID_CONFIGURATION");

    const matchedResult = orchestrator.validateRuntimeConfig(
      createRuntimeConfig({
        providers: {
          alias_a: createProviderProfile("mock", { providerId: "alias_a" })
        },
        powerProviderMap: { britain: "alias_a" }
      })
    );
    assert.equal(matchedResult.ok, true);
  });

  /** CODE-020: Verifies timeout and retry-after limits reject values exceeding signed 32-bit timer ceiling. */
  test("rejects timeout and retry limits above 2_147_483_647 ms while accepting exact 32-bit ceiling", () => {
    const maxSignedInt32Ms = 2_147_483_647;
    const overflowCases = [
      {
        label: "powerTurnTimeoutMs above int32 max",
        limits: { powerTurnTimeoutMs: maxSignedInt32Ms + 1, roundTimeoutMs: maxSignedInt32Ms + 1 }
      },
      {
        label: "roundTimeoutMs above int32 max",
        limits: { roundTimeoutMs: maxSignedInt32Ms + 1 }
      },
      {
        label: "retryAfterCapMs above int32 max",
        limits: { retryAfterCapMs: maxSignedInt32Ms + 1 }
      }
    ];
    for (const overflowCase of overflowCases) {
      const validationResult = orchestrator.validateRuntimeConfig(
        createRuntimeConfig({ limits: overflowCase.limits })
      );
      assert.equal(validationResult.ok, false, overflowCase.label);
      assert.equal(validationResult.error.code, "INVALID_CONFIGURATION", overflowCase.label);
    }

    const ceilingNeighbor = orchestrator.validateRuntimeConfig(
      createRuntimeConfig({
        limits: {
          powerTurnTimeoutMs: maxSignedInt32Ms,
          roundTimeoutMs: maxSignedInt32Ms,
          retryAfterCapMs: maxSignedInt32Ms
        }
      })
    );
    assert.equal(ceilingNeighbor.ok, true);
  });

  /** CODE-021: Verifies nested promptBudget, memoryCompaction, fallbackMode, and role map allowlists fail closed. */
  test("rejects invalid promptBudget, memoryCompaction, fallbackMode, and unknown RoleArchetype map keys", () => {
    const nestedInvalidCases = [
      { label: "non-object promptBudget", config: createRuntimeConfig({ promptBudget: "invalid" }) },
      {
        label: "unknown promptBudget key",
        config: createRuntimeConfig({ promptBudget: { unknownBudgetKey: 100 } })
      },
      { label: "non-object memoryCompaction", config: createRuntimeConfig({ memoryCompaction: 42 }) },
      {
        label: "unknown memoryCompaction key",
        config: createRuntimeConfig({ memoryCompaction: { unknownCompactionKey: true } })
      },
      { label: "invalid fallbackMode", config: createRuntimeConfig({ fallbackMode: "aggressive" }) },
      {
        label: "unknown roleModels archetype",
        config: createRuntimeConfig({
          providers: {
            mock_primary: createProviderProfile("mock", {
              roleModels: { unknown_archetype: "mock-model" }
            })
          }
        })
      },
      {
        label: "unknown maxOutputTokensByRole archetype",
        config: createRuntimeConfig({
          providers: {
            mock_primary: createProviderProfile("mock", {
              maxOutputTokensByRole: { unknown_archetype: 512 }
            })
          }
        })
      }
    ];
    for (const invalidCase of nestedInvalidCases) {
      const validationResult = orchestrator.validateRuntimeConfig(invalidCase.config);
      assert.equal(validationResult.ok, false, invalidCase.label);
      assert.equal(validationResult.error.code, "INVALID_CONFIGURATION", invalidCase.label);
    }

    const validNeighbor = orchestrator.validateRuntimeConfig(
      createRuntimeConfig({
        fallbackMode: "repeat_prior_plan",
        providers: {
          mock_primary: createProviderProfile("mock", {
            roleModels: { high_command: "mock-staff-model" },
            maxOutputTokensByRole: { high_command: 512 }
          })
        }
      })
    );
    assert.equal(validNeighbor.ok, true);
  });
});
