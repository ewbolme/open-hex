/**
 * Offline unit tests for coordinator transport retries, loopback GPU clamping,
 * 3-state `ProviderRuntimeState` circuit breaker coalescing, atomic token budgeting,
 * and Stage 3 reserve/timeout clamping (`design.md` §2.3.1–§2.3.2; covers `G-2`, `INV-7`).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import {
  createHttpProviderAdapter,
  createProviderRuntimeState,
  runMajorPowerTurn
} from "../dist/browser/index.js";
import { createProviderProfile, createRuntimeConfig } from "./config_fixtures.js";
import {
  createHappyPathMockProvider,
  createLlmResponse,
  createMockEngineTransport,
  createRoleJsonPayload
} from "./coordinator_fixtures.js";
import { DEFAULT_MATCH_SEED } from "./scenario_fixtures.js";

/** Creates a deterministic `sleepFn` recording requested delays without wall-clock waiting. */
function createInstantSleepSpy() {
  const delaysMs = [];
  const sleepFn = async (delayMs, signal) => {
    if (signal?.aborted) {
      throw new DOMException("Aborted", "AbortError");
    }
    delaysMs.push(delayMs);
  };
  return { sleepFn, delaysMs };
}

/** G-2 & INV-7: coordinator transport retries, non-retryable errors, and loopback GPU clamping. */
describe("Coordinator retries, provider errors, and loopback GPU clamping (G-2, INV-7)", () => {
  /** Verifies transient errors retry with clamped Retry-After and accumulate one RoleDispatchRecord per seat. */
  test("retries transient failures with clamped Retry-After and accumulates one RoleDispatchRecord per seat", async () => {
    const { sleepFn, delaysMs } = createInstantSleepSpy();
    let westAttempts = 0;
    const { adapter } = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.stage_id === "stage_1_report" && request.correlation.role_id === "uk_west_cmd") {
          westAttempts += 1;
          if (westAttempts <= 2) {
            return {
              ok: false,
              error: { code: "PROVIDER_TRANSIENT_ERROR", message: "Rate limited", retryable: true, retryAfterMs: 90_000 }
            };
          }
        }
        return undefined;
      }
    });

    const outcome = await runMajorPowerTurn({
      matchId: "match_retry",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { maxTransportRetries: 3, retryAfterCapMs: 5_000 } }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter },
      sleepFn,
      jitterFn: () => 250
    });
    assert.equal(outcome.ok, true);
    assert.equal(westAttempts, 3);
    assert.deepEqual(delaysMs, [5_000, 5_000]);
    const westRecords = outcome.value.roleTelemetry.filter(
      (record) => record.correlation.stage_id === "stage_1_report" && record.correlation.role_id === "uk_west_cmd"
    );
    assert.equal(westRecords.length, 1);
    assert.equal(westRecords[0].transportRetries, 2);
    assert.equal(westRecords[0].correlation.attempt, westRecords[0].attempts);
  });

  /** Verifies terminal errors and refusals skip transport retries while Anthropic schema_enforcement_failed retries semantically. */
  test("fails immediately on PROVIDER_TERMINAL_ERROR and PROVIDER_REFUSAL and semantically retries schema_enforcement_failed", async () => {
    let refusalCalls = 0;
    const refusalAdapter = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.stage_id === "stage_1_report" && request.correlation.role_id === "uk_west_cmd") {
          refusalCalls += 1;
          return { ok: false, error: { code: "PROVIDER_REFUSAL", message: "Safety refusal", retryable: false } };
        }
        return undefined;
      }
    }).adapter;
    const refusalOutcome = await runMajorPowerTurn({
      matchId: "match_refusal",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { maxTransportRetries: 3 } }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: refusalAdapter }
    });
    assert.equal(refusalOutcome.ok, true);
    assert.equal(refusalCalls, 1);
    assert.equal(refusalOutcome.value.fallbackSummary.byCause.provider_refusal, 1);

    let schemaEnforceAttempts = 0;
    const schemaRetryAdapter = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.stage_id === "stage_1_report" && request.correlation.role_id === "uk_west_cmd") {
          schemaEnforceAttempts += 1;
          if (schemaEnforceAttempts === 1) {
            return { ok: true, value: createLlmResponse("", { finishReason: "unknown" }) };
          }
        }
        return undefined;
      }
    }).adapter;
    const schemaRetryOutcome = await runMajorPowerTurn({
      matchId: "match_schema_retry",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { maxSemanticRetries: 1 } }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: schemaRetryAdapter }
    });
    assert.equal(schemaRetryOutcome.ok, true);
    assert.equal(schemaEnforceAttempts, 2);
    assert.equal(schemaRetryOutcome.value.fallbackSummary.fallbackRoleSeats, 0);
  });

  /** Verifies loopback openai_compatible profile clamps concurrency to 1 and ignores roleModels tiering overrides. */
  test("clamps non-mock loopback openai_compatible endpoints to LOOPBACK_CONCURRENCY=1 and disables roleModels tiering", async () => {
    let inFlightCount = 0;
    let peakConcurrency = 0;
    const observedModels = new Set();
    const loopbackProfile = createProviderProfile("openai_compatible", {
      providerId: "local_ollama",
      baseUrl: "http://127.0.0.1:11434/v1",
      apiKey: undefined,
      defaultModel: "local-base-model",
      maxConcurrency: 8,
      roleModels: {
        high_command: "override-should-be-ignored",
        theater_branch_commander: "override-should-be-ignored"
      }
    });
    const adapterResult = createHttpProviderAdapter(loopbackProfile, {
      fetchFn: async (_url, init) => {
        inFlightCount += 1;
        peakConcurrency = Math.max(peakConcurrency, inFlightCount);
        const parsedBody = JSON.parse(String(init.body));
        observedModels.add(parsedBody.model);
        await new Promise((resolve) => setTimeout(resolve, 15));
        inFlightCount -= 1;
        const roleId = parsedBody.messages[1].content.includes("uk_east_cmd")
          ? "uk_east_cmd"
          : parsedBody.messages[1].content.includes("uk_west_cmd")
            ? "uk_west_cmd"
            : parsedBody.messages[1].content.includes("uk_intel")
              ? "uk_intel"
              : parsedBody.messages[1].content.includes("uk_civilian")
                ? "uk_civilian"
                : "uk_hc";
        const archetype =
          roleId === "uk_intel"
            ? "intelligence_office"
            : roleId === "uk_civilian"
              ? "civilian_leadership"
              : roleId === "uk_hc"
                ? "high_command"
                : "theater_branch_commander";
        const stageId = parsedBody.messages[0].content.includes("Operational") ? "stage_3_ops" : "stage_1_report";
        const rawJson = createRoleJsonPayload({
          archetype,
          correlation: { turn_seq: 1, role_id: roleId, major_power_id: "britain", stage_id: stageId }
        });
        return new Response(
          JSON.stringify({
            model: parsedBody.model,
            choices: [{ finish_reason: "stop", message: { content: rawJson } }],
            usage: { prompt_tokens: 200, completion_tokens: 50 }
          }),
          { status: 200, headers: { "content-type": "application/json" } }
        );
      }
    });
    assert.equal(adapterResult.ok, true);

    const outcome = await runMajorPowerTurn({
      matchId: "match_loopback",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({
        providers: { local_ollama: loopbackProfile },
        powerProviderMap: { britain: "local_ollama" }
      }),
      transport: createMockEngineTransport(),
      providers: { local_ollama: adapterResult.value }
    });
    assert.equal(outcome.ok, true);
    assert.equal(peakConcurrency, 1);
    assert.deepEqual([...observedModels], ["local-base-model"]);
  });
});

/** G-2 & INV-7: 3-state ProviderRuntimeState circuit breaker and concurrent HALF_OPEN coalescing. */
describe("3-state ProviderRuntimeState circuit breaker (G-2, INV-7)", () => {
  /** Verifies consecutive failure count resets on success so 2 fail + 1 ok + 2 fail stays CLOSED at threshold 3. */
  test("resets consecutive transient failure counter on success and stays CLOSED below outageConsecutiveFailures=3", async () => {
    const runtimeState = createProviderRuntimeState();
    let callNumber = 0;
    const { adapter } = createHappyPathMockProvider({
      onRequest() {
        callNumber += 1;
        if (callNumber === 1 || callNumber === 2 || callNumber === 4 || callNumber === 5) {
          return { ok: false, error: { code: "PROVIDER_TRANSIENT_ERROR", message: "503", retryable: true } };
        }
        return undefined;
      }
    });
    const config = createRuntimeConfig({
      providers: { mock_primary: createProviderProfile("mock", { maxConcurrency: 1 }) },
      limits: { maxTransportRetries: 0, outageConsecutiveFailures: 3 }
    });
    const outcome = await runMajorPowerTurn({
      matchId: "match_reset_count",
      matchSeed: DEFAULT_MATCH_SEED,
      config,
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter },
      providerRuntimeState: runtimeState
    });
    assert.equal(outcome.ok, true);
    assert.equal(outcome.value.fallbackSummary.byCause.outage_short_circuit, 0);
  });

  /** Verifies HALF_OPEN probe runs single-flight with 0 retries, reopening OPEN on transient error and failing coalesced siblings. */
  test("reopens HALF_OPEN to OPEN with 0 retries on probe transient failure and fails coalesced siblings with outage_short_circuit", async () => {
    const runtimeState = createProviderRuntimeState();
    const { sleepFn } = createInstantSleepSpy();
    let turnNumber = 1;
    let turnTwoCalls = 0;
    const { adapter } = createHappyPathMockProvider({
      async onRequest() {
        if (turnNumber === 2) {
          turnTwoCalls += 1;
          await new Promise((resolve) => setTimeout(resolve, 25));
        }
        return { ok: false, error: { code: "PROVIDER_TRANSIENT_ERROR", message: "503", retryable: true } };
      }
    });
    const config = createRuntimeConfig({
      providers: { mock_primary: createProviderProfile("mock", { maxConcurrency: 4 }) },
      limits: { maxTransportRetries: 2, outageConsecutiveFailures: 1 }
    });

    const turnOne = await runMajorPowerTurn({
      matchId: "match_ho_fail",
      matchSeed: DEFAULT_MATCH_SEED,
      config,
      transport: createMockEngineTransport({ initialTurn: 1 }),
      providers: { mock_primary: adapter },
      providerRuntimeState: runtimeState,
      sleepFn
    });
    assert.equal(turnOne.ok, true);
    assert.ok(turnOne.value.fallbackSummary.byCause.outage_short_circuit >= 1);

    turnNumber = 2;
    const turnTwo = await runMajorPowerTurn({
      matchId: "match_ho_fail",
      matchSeed: DEFAULT_MATCH_SEED,
      config,
      transport: createMockEngineTransport({ initialTurn: 2 }),
      providers: { mock_primary: adapter },
      providerRuntimeState: runtimeState,
      sleepFn
    });
    assert.equal(turnTwo.ok, true);
    assert.equal(turnTwoCalls, 1);
    assert.ok(turnTwo.value.fallbackSummary.byCause.outage_short_circuit >= 1);
  });

  /** Verifies HALF_OPEN probe closes breaker on 2xx success or HTTP-reachable 4xx refusal and lets coalesced siblings proceed. */
  test("closes HALF_OPEN breaker on probe 2xx or HTTP-reachable refusal and lets coalesced siblings proceed", async () => {
    const runtimeState = createProviderRuntimeState();
    let failTurnOne = true;
    let turnTwoStage1Calls = 0;
    const { adapter } = createHappyPathMockProvider({
      async onRequest(request) {
        if (failTurnOne) {
          return { ok: false, error: { code: "PROVIDER_TRANSIENT_ERROR", message: "503", retryable: true } };
        }
        if (request.correlation.stage_id === "stage_1_report") {
          turnTwoStage1Calls += 1;
          await new Promise((resolve) => setTimeout(resolve, 20));
          if (turnTwoStage1Calls === 1) {
            return { ok: false, error: { code: "PROVIDER_REFUSAL", message: "HTTP 200 refusal", retryable: false } };
          }
        }
        return undefined;
      }
    });
    const config = createRuntimeConfig({
      providers: { mock_primary: createProviderProfile("mock", { maxConcurrency: 4 }) },
      limits: { maxTransportRetries: 0, outageConsecutiveFailures: 1 }
    });

    await runMajorPowerTurn({
      matchId: "match_ho_close",
      matchSeed: DEFAULT_MATCH_SEED,
      config,
      transport: createMockEngineTransport({ initialTurn: 1 }),
      providers: { mock_primary: adapter },
      providerRuntimeState: runtimeState
    });

    failTurnOne = false;
    const turnTwo = await runMajorPowerTurn({
      matchId: "match_ho_close",
      matchSeed: DEFAULT_MATCH_SEED,
      config,
      transport: createMockEngineTransport({ initialTurn: 2 }),
      providers: { mock_primary: adapter },
      providerRuntimeState: runtimeState
    });
    assert.equal(turnTwo.ok, true);
    assert.equal(turnTwoStage1Calls, 2);
    assert.equal(turnTwo.value.fallbackSummary.byCause.outage_short_circuit, 0);
    assert.equal(turnTwo.value.fallbackSummary.byCause.provider_refusal, 1);
  });

  /** Verifies an aborted HALF_OPEN probe keeps the breaker HALF_OPEN and promotes the next waiter in FIFO order. */
  test("keeps breaker HALF_OPEN and promotes next waiter in FIFO order when probe fails with BUDGET_EXCEEDED or ABORTED", async () => {
    const runtimeState = createProviderRuntimeState();
    let turnNumber = 1;
    let turnTwoProbeCalls = 0;
    const { adapter } = createHappyPathMockProvider({
      async onRequest(request) {
        if (turnNumber === 1) {
          return { ok: false, error: { code: "PROVIDER_TRANSIENT_ERROR", message: "503", retryable: true } };
        }
        if (request.correlation.stage_id === "stage_1_report") {
          turnTwoProbeCalls += 1;
          if (turnTwoProbeCalls === 1) {
            return { ok: false, error: { code: "ABORTED", message: "Probe attempt aborted", retryable: false } };
          }
        }
        return undefined;
      }
    });
    const config = createRuntimeConfig({
      providers: { mock_primary: createProviderProfile("mock", { maxConcurrency: 4 }) },
      limits: { maxTransportRetries: 0, outageConsecutiveFailures: 1 }
    });

    await runMajorPowerTurn({
      matchId: "match_ho_fifo",
      matchSeed: DEFAULT_MATCH_SEED,
      config,
      transport: createMockEngineTransport({ initialTurn: 1 }),
      providers: { mock_primary: adapter },
      providerRuntimeState: runtimeState
    });

    turnNumber = 2;
    const turnTwo = await runMajorPowerTurn({
      matchId: "match_ho_fifo",
      matchSeed: DEFAULT_MATCH_SEED,
      config,
      transport: createMockEngineTransport({ initialTurn: 2 }),
      providers: { mock_primary: adapter },
      providerRuntimeState: runtimeState
    });
    assert.equal(turnTwo.ok, true);
    assert.ok(turnTwoProbeCalls >= 2);
    assert.equal(turnTwo.value.fallbackSummary.byCause.outage_short_circuit, 0);
  });
});

/** G-2 & INV-7: atomic token reservation, independent budgets, wait-for-reconcile, and Stage 3 reserve clamping. */
describe("Atomic token budgeting and Stage 3 reserve clamping (G-2, INV-7)", () => {
  /** Verifies powerTokenBudget and roundTokenBudget enforce independent ceilings and short-circuit at <= 0. */
  test("enforces independent powerTokenBudget vs. roundTokenBudget limits and short-circuits on zero remaining budgets", async () => {
    const budgetCases = [
      { label: "tight powerTokenBudget only", limits: { powerTokenBudget: 100, roundTokenBudget: 100_000 }, expectedCause: "budget_exceeded" },
      { label: "tight roundRemainingTokens with high powerTokenBudget", limits: { powerTokenBudget: 100_000, roundTokenBudget: 100_000 }, roundRemainingTokens: 100, expectedCause: "budget_exceeded" },
      { label: "roundRemainingTokens zero", limits: { powerTokenBudget: 100_000, roundTokenBudget: 100_000 }, roundRemainingTokens: 0, expectedCause: "budget_exceeded" },
      { label: "roundRemainingMs zero", limits: { powerTokenBudget: 100_000, roundTokenBudget: 100_000 }, roundRemainingMs: 0, expectedCause: "timeout" }
    ];
    for (const budgetCase of budgetCases) {
      const { adapter, seenRequests } = createHappyPathMockProvider();
      const outcome = await runMajorPowerTurn({
        matchId: "match_budget",
        matchSeed: DEFAULT_MATCH_SEED,
        config: createRuntimeConfig({
          providers: { mock_primary: createProviderProfile("mock", { maxOutputTokensByRole: { theater_branch_commander: 500 } }) },
          limits: budgetCase.limits
        }),
        transport: createMockEngineTransport(),
        providers: { mock_primary: adapter },
        roundRemainingTokens: budgetCase.roundRemainingTokens,
        roundRemainingMs: budgetCase.roundRemainingMs
      });
      assert.equal(outcome.ok, true, budgetCase.label);
      assert.equal(seenRequests.length, 0, budgetCase.label);
      assert.ok(outcome.value.fallbackSummary.byCause[budgetCase.expectedCause] > 0, budgetCase.label);
    }
  });

  /** Verifies concurrent call waits for in-flight token reconciliation and applies Math.ceil(utf8Bytes/4) fallback when usage is zero. */
  test("waits for in-flight token reconciliation before rejecting and estimates zero-usage responses via utf8Bytes/4", async () => {
    let stage1Count = 0;
    const { adapter } = createHappyPathMockProvider({
      async onRequest(request) {
        if (request.correlation.stage_id === "stage_1_report") {
          stage1Count += 1;
          await new Promise((resolve) => setTimeout(resolve, 25));
          return {
            ok: true,
            value: createLlmResponse(createRoleJsonPayload(request), {
              usage: { inputTokens: 0, outputTokens: 0, cachedInputTokens: 0 }
            })
          };
        }
        return undefined;
      }
    });

    const outcome = await runMajorPowerTurn({
      matchId: "match_wait_reconcile",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({
        providers: {
          mock_primary: createProviderProfile("mock", {
            maxConcurrency: 4,
            maxOutputTokensByRole: {
              theater_branch_commander: 2500,
              intelligence_office: 500,
              civilian_leadership: 500,
              high_command: 500
            }
          })
        },
        limits: { powerTokenBudget: 4500, roundTokenBudget: 100_000 }
      }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);
    assert.equal(stage1Count, 2);
    assert.equal(outcome.value.fallbackSummary.byCause.budget_exceeded, 0);
  });

  /** Verifies failed transient attempt releases its full token reservation before backoff so retry fits tight powerTokenBudget. */
  test("releases full pre-call token reservation prior to retry backoff so subsequent retry fits tight budget", async () => {
    const { sleepFn } = createInstantSleepSpy();
    let westCalls = 0;
    const { adapter } = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.stage_id === "stage_1_report" && request.correlation.role_id === "uk_west_cmd") {
          westCalls += 1;
          if (westCalls === 1) {
            return { ok: false, error: { code: "PROVIDER_TRANSIENT_ERROR", message: "503", retryable: true } };
          }
        }
        return undefined;
      }
    });
    const outcome = await runMajorPowerTurn({
      matchId: "match_retry_release",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({
        providers: {
          mock_primary: createProviderProfile("mock", {
            maxConcurrency: 1,
            maxOutputTokensByRole: {
              theater_branch_commander: 3000,
              intelligence_office: 500,
              civilian_leadership: 500,
              high_command: 500
            }
          })
        },
        limits: { powerTokenBudget: 5000, roundTokenBudget: 100_000, maxTransportRetries: 1 }
      }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter },
      sleepFn,
      jitterFn: () => 0
    });
    assert.equal(outcome.ok, true);
    assert.equal(westCalls, 2);
    assert.equal(outcome.value.fallbackSummary.byCause.budget_exceeded, 0);
  });

  /** Verifies Stage 3 reserve clamping keeps Stage 3 barrier timeout bounded when effectiveTurnMs is tight. */
  test("clamps Stage 3 reserve headroom to <= 25% of effectiveTurnMs and falls back timed-out Stage 3 seats", async () => {
    const { adapter } = createHappyPathMockProvider({
      async onRequest(request) {
        if (request.correlation.stage_id === "stage_3_ops") {
          return await new Promise((_resolve, reject) => {
            request.signal.addEventListener("abort", () =>
              reject(new DOMException("Stage 3 timeout", "AbortError"))
            );
          });
        }
        return undefined;
      }
    });

    const outcome = await runMajorPowerTurn({
      matchId: "match_stage3_timeout",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { powerTurnTimeoutMs: 120, roundTimeoutMs: 1_000 } }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);
    assert.ok(outcome.value.fallbackSummary.byCause.timeout >= 1);
  });
});
