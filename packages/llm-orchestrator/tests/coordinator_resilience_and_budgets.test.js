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
  createFowViewFixture,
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

/** Builds a 3-theater zero-strategic topology + CINV-2-clean transport giving 6 non-turn-aborting seats. */
function createThreeTheaterZeroStrategicTransport() {
  const topology = {
    staff_cycle: [
      { stage_id: "stage_1_report", phase: "report", roles: ["theater_branch_commander"] },
      { stage_id: "stage_3_ops", phase: "operational", roles: ["theater_branch_commander"] }
    ],
    major_powers: {
      britain: {
        side_id: "allies",
        national_high_command: "uk_high_command",
        command_tree: {
          uk_high_command: { kind: "national_high_command", parent: null, children: ["theater_west", "theater_east", "theater_north"] },
          theater_west: { kind: "theater_branch_command", parent: "uk_high_command", children: [] },
          theater_east: { kind: "theater_branch_command", parent: "uk_high_command", children: [] },
          theater_north: { kind: "theater_branch_command", parent: "uk_high_command", children: [] }
        },
        roles: {
          uk_west_cmd: { archetype: "theater_branch_commander", command_node_id: "theater_west" },
          uk_east_cmd: { archetype: "theater_branch_commander", command_node_id: "theater_east" },
          uk_north_cmd: { archetype: "theater_branch_commander", command_node_id: "theater_north" }
        }
      },
      germany: {
        side_id: "axis",
        national_high_command: "ger_high_command",
        command_tree: {
          ger_high_command: { kind: "national_high_command", parent: null, children: ["ger_theater_west"] },
          ger_theater_west: { kind: "theater_branch_command", parent: "ger_high_command", children: [] }
        },
        roles: {
          ger_hc: { archetype: "high_command", command_node_id: "ger_high_command" },
          ger_west_cmd: { archetype: "theater_branch_commander", command_node_id: "ger_theater_west" }
        }
      }
    }
  };
  const baseFow = createFowViewFixture();
  const threeTheaterFow = createFowViewFixture({
    friendly_command_nodes: {
      ...baseFow.friendly_command_nodes,
      theater_north: { major_power_id: "britain", kind: { kind: "theater_branch_command" }, parent: "uk_high_command" }
    },
    friendly_ground_units: {
      ...baseFow.friendly_ground_units,
      uk_inf_north: { ...baseFow.friendly_ground_units.uk_inf_1, unit_id: "uk_inf_north", command_node_id: "theater_north", location: { kind: "land_hex", coord: { x: 1, y: 0 } } }
    }
  });
  return createMockEngineTransport({
    roleTopology: topology,
    handlers: {
      getFowView() {
        return { ok: true, value: structuredClone(threeTheaterFow) };
      },
      getTheaterFowSlice(_payload) {
        const theaterId = _payload.theaterCommandId;
        const unitId = theaterId === "theater_east" ? "uk_inf_east" : theaterId === "theater_north" ? "uk_inf_north" : "uk_inf_1";
        return {
          ok: true,
          value: {
            viewing_side: "allies",
            major_power_id: "britain",
            theater_node_id: theaterId,
            turn: 1,
            active_side: "allies",
            active_power: "britain",
            victor: null,
            state_revision: 1,
            ao_bounds: { min_x: 0, min_y: 0, max_x: 11, max_y: 11 },
            weather_zones: structuredClone(threeTheaterFow.weather_zones),
            diplomacy: structuredClone(threeTheaterFow.diplomacy),
            subtree_command_nodes: { [theaterId]: structuredClone(threeTheaterFow.friendly_command_nodes[theaterId]) },
            subtree_ground_units: { [unitId]: structuredClone(threeTheaterFow.friendly_ground_units[unitId]) },
            subtree_port_ships: {},
            subtree_task_forces: {},
            subtree_air_wings: {},
            allied_in_ao_ground_units: {},
            friendly_fixed_attachments: {},
            hexes: structuredClone(threeTheaterFow.hexes),
            spotted_ground_units: structuredClone(threeTheaterFow.spotted_ground_units),
            spotted_port_ships: {},
            spotted_task_forces: {},
            spotted_air_wings: {},
            spotted_field_hqs: {},
            spotted_fixed_attachments: {}
          }
        };
      }
    }
  });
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

  /** Verifies Stage 1 PROVIDER_TERMINAL_ERROR skips retries and triggers turn-level fallback bypassing Stage 2/3 LLMs. */
  test("fails immediately on PROVIDER_TERMINAL_ERROR skipping retries and bypassing Stage 2 and Stage 3 LLMs", async () => {
    let terminalCalls = 0;
    const seenStages = [];
    const adapter = createHappyPathMockProvider({
      onRequest(request) {
        seenStages.push(request.correlation.stage_id);
        if (request.correlation.stage_id === "stage_1_report" && request.correlation.role_id === "uk_west_cmd") {
          terminalCalls += 1;
          return { ok: false, error: { code: "PROVIDER_TERMINAL_ERROR", message: "Unauthorized 401", retryable: false } };
        }
        return undefined;
      }
    }).adapter;

    const outcome = await runMajorPowerTurn({
      matchId: "match_terminal",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({
        providers: { mock_primary: createProviderProfile("mock", { maxConcurrency: 1 }) },
        limits: { maxTransportRetries: 3 }
      }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);
    assert.equal(terminalCalls, 1);
    assert.equal(seenStages.some((stageId) => stageId.startsWith("stage_2") || stageId === "stage_3_ops"), false);
    assert.ok(outcome.value.fallbackSummary.byCause.provider_terminal_error >= 1);
  });

  /** Verifies PROVIDER_REFUSAL skips transport retries and Anthropic schema_enforcement_failed retries semantically. */
  test("fails immediately on PROVIDER_REFUSAL and semantically retries Anthropic schema_enforcement_failed", async () => {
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

  /** Verifies loopback openai_compatible profile clamps concurrency to 1 and ignores roleModels across all stages including uk_hc. */
  test("clamps non-mock loopback openai_compatible endpoints to LOOPBACK_CONCURRENCY=1 and disables roleModels tiering", async () => {
    let inFlightCount = 0;
    let peakConcurrency = 0;
    const observedModels = new Set();
    const seenRoles = new Set();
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
        const bucketOneHeader = JSON.parse(parsedBody.messages[1].content.split("\n")[1]).header;
        seenRoles.add(bucketOneHeader.role_id);
        await new Promise((resolve) => setTimeout(resolve, 15));
        inFlightCount -= 1;
        const rawJson = createRoleJsonPayload({
          archetype: bucketOneHeader.archetype,
          correlation: {
            turn_seq: bucketOneHeader.turn,
            role_id: bucketOneHeader.role_id,
            major_power_id: bucketOneHeader.major_power_id,
            stage_id: bucketOneHeader.stage_id
          }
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
    assert.equal(outcome.value.fallbackSummary.fallbackRoleSeats, 0);
    assert.equal(peakConcurrency, 1);
    assert.equal(seenRoles.has("uk_hc"), true);
    assert.equal(seenRoles.has("uk_west_cmd"), true);
    assert.deepEqual([...observedModels], ["local-base-model"]);
  });
});

/** G-2 & INV-7: 3-state ProviderRuntimeState circuit breaker and concurrent HALF_OPEN coalescing. */
describe("3-state ProviderRuntimeState circuit breaker (G-2, INV-7)", () => {
  /** Verifies 2 fail -> 1 ok -> 2 fail -> 1 ok stays CLOSED across 6 non-aborting seats while 3 consecutive failures trip OPEN. */
  test("resets consecutive transient failure counter on success across 6 seats and trips OPEN on 3 consecutive failures", async () => {
    const config = createRuntimeConfig({
      providers: { mock_primary: createProviderProfile("mock", { maxConcurrency: 1 }) },
      limits: { maxTransportRetries: 0, outageConsecutiveFailures: 3 }
    });
    let resetCalls = 0;
    const resetAdapter = createHappyPathMockProvider({
      onRequest(request) {
        resetCalls += 1;
        if (resetCalls === 1 || resetCalls === 2 || resetCalls === 4 || resetCalls === 5) {
          return { ok: false, error: { code: "PROVIDER_TRANSIENT_ERROR", message: "503", retryable: true } };
        }
        const theaterId =
          request.correlation.role_id === "uk_east_cmd"
            ? "theater_east"
            : request.correlation.role_id === "uk_north_cmd"
              ? "theater_north"
              : "theater_west";
        const unitId = theaterId === "theater_east" ? "uk_inf_east" : theaterId === "theater_north" ? "uk_inf_north" : "uk_inf_1";
        if (request.correlation.stage_id === "stage_3_ops") {
          return {
            ok: true,
            value: createLlmResponse(
              createRoleJsonPayload("theater_operational", {
                role_id: request.correlation.role_id,
                theater_command_id: theaterId,
                plan_bundle: {
                  operational: {
                    major_power_id: "britain",
                    theater_command_id: theaterId,
                    role_id: request.correlation.role_id,
                    turn: 1,
                    posture: "balanced",
                    objectives: [{ kind: "hold_hex", target_hex: { x: 1, y: 0 }, priority: 5, entrench: true, assigned_units: [unitId] }],
                    notes: "Hold."
                  },
                  air: null,
                  naval: null
                }
              })
            )
          };
        }
        return { ok: true, value: createLlmResponse(createRoleJsonPayload("stage1_report", { role_id: request.correlation.role_id, theater_command_id: theaterId })) };
      }
    }).adapter;

    const resetOutcome = await runMajorPowerTurn({
      matchId: "match_reset_6seats",
      matchSeed: DEFAULT_MATCH_SEED,
      config,
      transport: createThreeTheaterZeroStrategicTransport(),
      providers: { mock_primary: resetAdapter },
      providerRuntimeState: createProviderRuntimeState()
    });
    assert.equal(resetOutcome.ok, true);
    assert.equal(resetCalls, 6);
    assert.equal(resetOutcome.value.fallbackSummary.byCause.outage_short_circuit, 0);

    let consecutiveCalls = 0;
    const tripAdapter = createHappyPathMockProvider({
      onRequest() {
        consecutiveCalls += 1;
        return { ok: false, error: { code: "PROVIDER_TRANSIENT_ERROR", message: "503", retryable: true } };
      }
    }).adapter;
    const tripOutcome = await runMajorPowerTurn({
      matchId: "match_trip_3consec",
      matchSeed: DEFAULT_MATCH_SEED,
      config,
      transport: createThreeTheaterZeroStrategicTransport(),
      providers: { mock_primary: tripAdapter },
      providerRuntimeState: createProviderRuntimeState()
    });
    assert.equal(tripOutcome.ok, true);
    assert.equal(consecutiveCalls, 3);
    assert.ok(tripOutcome.value.fallbackSummary.byCause.outage_short_circuit >= 1);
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

  /** Verifies HALF_OPEN probe closes breaker on HTTP-reachable refusal and lets coalesced siblings proceed. */
  test("closes HALF_OPEN breaker on probe HTTP-reachable refusal and lets coalesced siblings proceed", async () => {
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

  /** Verifies aborting a HALF_OPEN probe keeps breaker HALF_OPEN and promotes Turn B ahead of Turn C in FIFO order. */
  test("keeps breaker HALF_OPEN and promotes next waiter in FIFO order when probe is externally ABORTED", async () => {
    const runtimeState = createProviderRuntimeState();
    const { sleepFn } = createInstantSleepSpy();
    const config = createRuntimeConfig({
      providers: { mock_primary: createProviderProfile("mock", { maxConcurrency: 4 }) },
      limits: { maxTransportRetries: 2, outageConsecutiveFailures: 1 }
    });

    // Trip breaker OPEN on Turn 1.
    await runMajorPowerTurn({
      matchId: "match_ho_fifo",
      matchSeed: DEFAULT_MATCH_SEED,
      config,
      transport: createMockEngineTransport({ topologyVariant: "sparse", initialTurn: 1 }),
      providers: {
        mock_primary: createHappyPathMockProvider({
          onRequest: () => ({ ok: false, error: { code: "PROVIDER_TRANSIENT_ERROR", message: "503", retryable: true } })
        }).adapter
      },
      providerRuntimeState: runtimeState,
      sleepFn
    });

    // On Turn 2, share runtimeState across Turn A (probe), Turn B (waiter 1), Turn C (waiter 2).
    const promotedMatches = [];
    let markProbeAEntered;
    const probeAEntered = new Promise((resolve) => {
      markProbeAEntered = resolve;
    });
    const controllerA = new AbortController();
    const controllerB = new AbortController();
    const controllerC = new AbortController();

    const turnTwoAdapter = createHappyPathMockProvider({
      async onRequest(request) {
        promotedMatches.push(request.correlation.match_id);
        if (request.correlation.match_id === "turn_a") {
          markProbeAEntered();
          return await new Promise((resolve) => {
            if (request.signal.aborted) {
              resolve({ ok: false, error: { code: "ABORTED", message: "Aborted", retryable: false } });
              return;
            }
            request.signal.addEventListener(
              "abort",
              () => resolve({ ok: false, error: { code: "ABORTED", message: "Aborted", retryable: false } }),
              { once: true }
            );
          });
        }
        await new Promise((resolve) => setTimeout(resolve, 25));
        return { ok: false, error: { code: "PROVIDER_TRANSIENT_ERROR", message: "503", retryable: true } };
      }
    }).adapter;

    const promiseA = runMajorPowerTurn({
      matchId: "turn_a",
      matchSeed: DEFAULT_MATCH_SEED,
      config,
      transport: createMockEngineTransport({ topologyVariant: "sparse", initialTurn: 2 }),
      providers: { mock_primary: turnTwoAdapter },
      providerRuntimeState: runtimeState,
      signal: controllerA.signal,
      sleepFn
    });
    await probeAEntered;

    const promiseB = runMajorPowerTurn({
      matchId: "turn_b",
      matchSeed: DEFAULT_MATCH_SEED,
      config,
      transport: createMockEngineTransport({ topologyVariant: "sparse", initialTurn: 2 }),
      providers: { mock_primary: turnTwoAdapter },
      providerRuntimeState: runtimeState,
      signal: controllerB.signal,
      sleepFn
    });
    await new Promise((resolve) => setTimeout(resolve, 15));
    const promiseC = runMajorPowerTurn({
      matchId: "turn_c",
      matchSeed: DEFAULT_MATCH_SEED,
      config,
      transport: createMockEngineTransport({ topologyVariant: "sparse", initialTurn: 2 }),
      providers: { mock_primary: turnTwoAdapter },
      providerRuntimeState: runtimeState,
      signal: controllerC.signal,
      sleepFn
    });
    await new Promise((resolve) => setTimeout(resolve, 15));
    controllerA.abort();

    const [outcomeA, outcomeB, outcomeC] = await Promise.all([promiseA, promiseB, promiseC]);
    assert.equal(outcomeA.ok, false);
    assert.equal(outcomeA.error.code, "ABORTED");
    assert.deepEqual(promotedMatches, ["turn_a", "turn_b"]);
    assert.equal(outcomeB.ok, true);
    assert.equal(outcomeC.ok, true);
    assert.ok(outcomeC.value.fallbackSummary.byCause.outage_short_circuit >= 1);
  });
});

/** G-2 & INV-7: atomic token reservation, independent budgets, wait-for-reconcile, and Stage 3 reserve clamping. */
describe("Atomic token budgeting and Stage 3 reserve clamping (G-2, INV-7)", () => {
  /** Verifies powerTokenBudget and roundRemainingTokens/Ms enforce independent ceilings and short-circuit at <= 0. */
  test("enforces independent powerTokenBudget vs. roundRemainingTokens limits and short-circuits on zero budgets", async () => {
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

  /** Verifies concurrent call waits for in-flight token reconciliation so both Stage 1 and Stage 3 fit cleanly. */
  test("waits for in-flight token reconciliation before rejecting and fits Stage 3 cleanly after low actual usage", async () => {
    let stage1Count = 0;
    const smallUsage = { inputTokens: 50, outputTokens: 50, cachedInputTokens: 0 };
    const { adapter } = createHappyPathMockProvider({
      async onRequest(request) {
        if (request.correlation.stage_id === "stage_1_report") {
          stage1Count += 1;
          await new Promise((resolve) => setTimeout(resolve, 25));
        }
        return { ok: true, value: createLlmResponse(createRoleJsonPayload(request), { usage: smallUsage }) };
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
              theater_branch_commander: 3000,
              intelligence_office: 500,
              civilian_leadership: 500,
              high_command: 500
            }
          })
        },
        limits: { powerTokenBudget: 5600, roundTokenBudget: 100_000 }
      }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);
    assert.equal(stage1Count, 2);
    assert.equal(outcome.value.fallbackSummary.byCause.budget_exceeded, 0);
  });

  /** Verifies zero-usage responses charge Math.ceil(utf8Bytes/4) fallback tokens into budget accounting. */
  test("charges Math.ceil(utf8Bytes/4) fallback tokens when provider reports zero usage", async () => {
    const paddedAssessment = "A".repeat(4000);
    const { adapter } = createHappyPathMockProvider({
      onRequest(request) {
        const text =
          request.correlation.stage_id === "stage_1_report"
            ? createRoleJsonPayload("stage1_report", {
                role_id: request.correlation.role_id,
                theater_command_id: request.correlation.role_id === "uk_east_cmd" ? "theater_east" : "theater_west",
                frontline_assessment: paddedAssessment
              })
            : createRoleJsonPayload(request);
        return {
          ok: true,
          value: createLlmResponse(text, { usage: { inputTokens: 0, outputTokens: 0, cachedInputTokens: 0 } })
        };
      }
    });

    const outcome = await runMajorPowerTurn({
      matchId: "match_zero_usage_fallback",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({
        providers: {
          mock_primary: createProviderProfile("mock", {
            maxConcurrency: 1,
            maxOutputTokensByRole: {
              theater_branch_commander: 1000,
              intelligence_office: 1000,
              civilian_leadership: 1000,
              high_command: 1000
            }
          })
        },
        // Each Stage 1 padded response charges >= 1000 fallback output tokens plus input estimate, exhausting 3200 before Stage 2 completes.
        limits: { powerTokenBudget: 3200, roundTokenBudget: 100_000 }
      }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);
    assert.ok(outcome.value.fallbackSummary.byCause.budget_exceeded >= 1);
  });

  /** Verifies failed transient attempt releases its full token reservation before backoff so retry fits tight powerTokenBudget. */
  test("releases full pre-call token reservation prior to retry backoff so subsequent retry fits tight budget", async () => {
    const { sleepFn } = createInstantSleepSpy();
    const smallUsage = { inputTokens: 50, outputTokens: 50, cachedInputTokens: 0 };
    let westCalls = 0;
    const { adapter } = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.stage_id === "stage_1_report" && request.correlation.role_id === "uk_west_cmd") {
          westCalls += 1;
          if (westCalls === 1) {
            return { ok: false, error: { code: "PROVIDER_TRANSIENT_ERROR", message: "503", retryable: true } };
          }
        }
        return { ok: true, value: createLlmResponse(createRoleJsonPayload(request), { usage: smallUsage }) };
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

  /** Verifies Stage 3 reserve clamps to <= 25% of effectiveTurnMs so Stages 1-2 succeed and Stage 3 times out cleanly. */
  test("clamps Stage 3 reserve headroom to <= 25% of effectiveTurnMs so Stages 1-2 succeed before Stage 3 barrier timeout", async () => {
    let stage3AbortedCount = 0;
    const { adapter } = createHappyPathMockProvider({
      async onRequest(request) {
        if (request.correlation.stage_id === "stage_3_ops") {
          return await new Promise((resolve) => {
            if (request.signal.aborted) {
              stage3AbortedCount += 1;
              resolve({ ok: false, error: { code: "ABORTED", message: "Stage 3 timeout", retryable: false } });
              return;
            }
            request.signal.addEventListener(
              "abort",
              () => {
                stage3AbortedCount += 1;
                resolve({ ok: false, error: { code: "ABORTED", message: "Stage 3 timeout", retryable: false } });
              },
              { once: true }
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
    assert.ok(outcome.value.committedStage2Actions.length >= 1);
    assert.ok(stage3AbortedCount >= 1);
    assert.ok(outcome.value.fallbackSummary.byCause.timeout >= 1);
    const nonStage3Timeouts = outcome.value.roleTelemetry.filter(
      (record) => record.correlation.stage_id !== "stage_3_ops" && record.fallbackCause === "timeout"
    );
    assert.equal(nonStage3Timeouts.length, 0);
  });
});
