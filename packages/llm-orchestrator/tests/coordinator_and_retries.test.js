/**
 * Offline unit tests for `StaffCycleCoordinator` (`runMajorPowerTurn`, `runMatchLoop`),
 * Stage 2 forward-only commits, barriered Stage 3 execution, retries, 3-state circuit
 * breaking, atomic token budgeting, `FallbackPolicy`, cancellation, and `CINV-2`/`CINV-3`
 * guards (`design.md` §2.3.1–§2.3.2; covers `G-2`, `INV-1`, `INV-3`, `INV-4`, `INV-7`).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import {
  createEmptyIntelMemoryBank,
  sealMemoryEnvelope,
  unsealMemoryEnvelope
} from "../../agent-prompts-and-memory/dist/index.js";
import {
  createDefaultFallbackPolicy,
  createMockProviderAdapter,
  createProviderRuntimeState,
  runMajorPowerTurn,
  runMatchLoop
} from "../dist/browser/index.js";
import {
  DEFAULT_MATCH_SEED,
  SAMPLE_STATE_HASH,
  VICTORY_STATE_HASH,
  assertNoSecretLeaked,
  createCivilianLeadershipOutputJson,
  createFowViewFixture,
  createHighCommandOutputJson,
  createIntelligenceOutputJson,
  createLlmResponse,
  createMockEngineTransport,
  createProviderProfile,
  createRoleTopologyFixture,
  createRuntimeConfig,
  createStage1ReportJson,
  createStage2aDeltaSummaryFixture,
  createTheaterOperationalOutputJson
} from "./fixtures.js";

/** Builds a schema-valid mock provider responding appropriately for every Stage 1–3 role seat. */
function createHappyPathMockProvider(overrides = {}) {
  const seenRequests = [];
  const adapter = createMockProviderAdapter(async (request) => {
    seenRequests.push(request);
    if (typeof overrides.onRequest === "function") {
      const overrideResult = await overrides.onRequest(request, seenRequests);
      if (overrideResult !== undefined) {
        return overrideResult;
      }
    }
    const turn = request.correlation.turn_seq;
    const roleId = request.correlation.role_id;
    const theaterCommandId = roleId === "uk_east_cmd" ? "theater_east" : "theater_west";

    if (request.archetype === "intelligence_office") {
      return { ok: true, value: createLlmResponse(createIntelligenceOutputJson({ turn, role_id: roleId })) };
    }
    if (request.archetype === "civilian_leadership") {
      return { ok: true, value: createLlmResponse(createCivilianLeadershipOutputJson({ turn, role_id: roleId })) };
    }
    if (request.archetype === "high_command") {
      return { ok: true, value: createLlmResponse(createHighCommandOutputJson({ turn, role_id: roleId })) };
    }
    if (request.correlation.stage_id.includes("ops")) {
      return {
        ok: true,
        value: createLlmResponse(
          createTheaterOperationalOutputJson({
            turn,
            role_id: roleId,
            theater_command_id: theaterCommandId
          })
        )
      };
    }
    return {
      ok: true,
      value: createLlmResponse(
        createStage1ReportJson({
          turn,
          role_id: roleId,
          theater_command_id: theaterCommandId
        })
      )
    };
  });
  return { adapter, seenRequests };
}

/** Creates a deterministic `sleepFn` that records requested delays without wall-clock waiting. */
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

/** G-2 & INV-4: pre-flight validation, ABI verification, victor short-circuit, and memory integrity. */
describe("Coordinator pre-flight validation and memory integrity (G-2, INV-4)", () => {
  test("rejects invalid inputs, provider mismatches, ABI mismatches, and topology ceilings without poisoning", async () => {
    const validProvider = createHappyPathMockProvider().adapter;
    const baseConfig = createRuntimeConfig();

    const preflightCases = [
      {
        label: "empty matchId",
        input: {
          matchId: "",
          matchSeed: DEFAULT_MATCH_SEED,
          config: baseConfig,
          transport: createMockEngineTransport(),
          providers: { mock_primary: validProvider }
        },
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "non-hex matchSeed",
        input: {
          matchId: "match_1",
          matchSeed: "ZZZZ",
          config: baseConfig,
          transport: createMockEngineTransport(),
          providers: { mock_primary: validProvider }
        },
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "missing provider adapter entry",
        input: {
          matchId: "match_1",
          matchSeed: DEFAULT_MATCH_SEED,
          config: baseConfig,
          transport: createMockEngineTransport(),
          providers: {}
        },
        expectedCode: "INVALID_CONFIGURATION"
      },
      {
        label: "ABI version mismatch",
        input: {
          matchId: "match_1",
          matchSeed: DEFAULT_MATCH_SEED,
          config: baseConfig,
          transport: createMockEngineTransport({ abiVersion: "0".repeat(64) }),
          providers: { mock_primary: validProvider }
        },
        expectedCode: "ABI_VERSION_MISMATCH"
      },
      {
        label: "runtime maxTheatersPerPower ceiling exceeded",
        input: {
          matchId: "match_1",
          matchSeed: DEFAULT_MATCH_SEED,
          config: createRuntimeConfig({ limits: { maxTheatersPerPower: 1 } }),
          transport: createMockEngineTransport(),
          providers: { mock_primary: validProvider }
        },
        expectedCode: "INVALID_CONFIGURATION"
      }
    ];

    for (const preflightCase of preflightCases) {
      const outcomeResult = await runMajorPowerTurn(preflightCase.input);
      assert.equal(outcomeResult.ok, false, preflightCase.label);
      assert.equal(outcomeResult.error.code, preflightCase.expectedCode, preflightCase.label);
      assert.equal(preflightCase.input.transport.isPoisoned, false, preflightCase.label);
    }
  });

  test("short-circuits Step 1 when victor is already declared without dispatching LLM calls", async () => {
    const { adapter, seenRequests } = createHappyPathMockProvider();
    const transport = createMockEngineTransport({
      initialVictor: "allies",
      initialStateHash: VICTORY_STATE_HASH
    });

    const outcomeResult = await runMajorPowerTurn({
      matchId: "match_victor",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: adapter }
    });

    assert.equal(outcomeResult.ok, true);
    assert.equal(outcomeResult.value.matchEnded, true);
    assert.equal(outcomeResult.value.endTurnResult, null);
    assert.equal(outcomeResult.value.finalStateHash, VICTORY_STATE_HASH);
    assert.equal(seenRequests.length, 0);
    assert.equal(outcomeResult.value.committedStage2Actions.length, 0);
  });

  test("fails closed with MEMORY_ENVELOPE_ERROR when prior intelEnvelope digest is tampered", async () => {
    const emptyBankResult = createEmptyIntelMemoryBank("allies", "britain", 0);
    assert.equal(emptyBankResult.ok, true);
    const sealed = sealMemoryEnvelope(emptyBankResult.value, 0);
    assert.equal(sealed.ok, true);
    const tamperedEnvelope = {
      ...sealed.value,
      payload_digest: "f".repeat(64)
    };
    const transport = createMockEngineTransport();

    const outcomeResult = await runMajorPowerTurn({
      matchId: "match_mem",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      memoryState: {
        intelEnvelope: tamperedEnvelope,
        strategicEnvelope: null,
        priorTheaterPlans: {}
      }
    });

    assert.equal(outcomeResult.ok, false);
    assert.equal(outcomeResult.error.code, "MEMORY_ENVELOPE_ERROR");
    assert.equal(transport.isPoisoned, false);
  });
});

/** G-2, INV-1, INV-3 & INV-4: topology-generic turn lifecycle, sightings sync, and Stage 2/3 order. */
describe("Topology-generic turn lifecycle and Stage 2/3 invariants (G-2, INV-1, INV-3, INV-4)", () => {
  test("executes default 4-wave cycle in canonical order with Stage2aDeltaSummary handoff and pre-endTurn sightings sync", async () => {
    const { adapter, seenRequests } = createHappyPathMockProvider();
    let fowCallCount = 0;
    const transport = createMockEngineTransport({
      handlers: {
        getFowView() {
          fowCallCount += 1;
          const spottedUnits =
            fowCallCount >= 2
              ? {
                  ger_inf_1: {
                    unit_id: "ger_inf_1",
                    unit_type_id: "infantry_div",
                    owner_nation: { kind: "major", id: "germany" },
                    hex: { x: 5, y: 4 },
                    strength_bps: 8800,
                    entrenchment: 1
                  },
                  ger_arm_spotted: {
                    unit_id: "ger_arm_spotted",
                    unit_type_id: "armor_div",
                    owner_nation: { kind: "major", id: "germany" },
                    hex: { x: 6, y: 4 },
                    strength_bps: 9200,
                    entrenchment: 0
                  }
                }
              : undefined;
          return {
            ok: true,
            value: createFowViewFixture(spottedUnits ? { spotted_ground_units: spottedUnits } : {})
          };
        }
      }
    });

    const outcomeResult = await runMajorPowerTurn({
      matchId: "match_4wave",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: adapter }
    });

    assert.equal(outcomeResult.ok, true);
    const methodNames = transport.calls.map((entry) => entry.method);
    const beginStage2Index = methodNames.indexOf("beginStage2");
    const finishStage2Index = methodNames.indexOf("finishStage2");
    const endTurnIndex = methodNames.indexOf("endTurn");
    assert.ok(beginStage2Index >= 0);
    assert.ok(finishStage2Index > beginStage2Index);
    assert.ok(endTurnIndex > finishStage2Index);
    assert.equal(methodNames.filter((name) => name === "beginStage2").length, 1);
    assert.equal(methodNames.filter((name) => name === "finishStage2").length, 1);

    const midStage2FowCalls = methodNames
      .slice(beginStage2Index + 1, finishStage2Index)
      .filter((name) => name === "getFowView");
    assert.equal(midStage2FowCalls.length, 0);
    assert.ok(methodNames.slice(beginStage2Index, finishStage2Index).includes("getStage2DeltaSummary"));

    const preEndTurnFowIndices = methodNames
      .map((name, index) => (name === "getFowView" ? index : -1))
      .filter((index) => index > finishStage2Index && index < endTurnIndex);
    assert.ok(preEndTurnFowIndices.length >= 1);

    const strategicSeats = seenRequests
      .filter((request) => request.correlation.stage_id === "stage_2b_command")
      .map((request) => request.correlation.role_id);
    assert.deepEqual(strategicSeats, ["uk_civilian", "uk_hc"]);

    const stage3Calls = transport.calls
      .filter((entry) => entry.method === "executeTheaterPlan")
      .map((entry) => entry.payload.role_id);
    assert.deepEqual(stage3Calls, ["uk_east_cmd", "uk_west_cmd"]);

    assert.ok(outcomeResult.value.updatedMemory.intelEnvelope !== null);
    const unsealedIntel = unsealMemoryEnvelope(outcomeResult.value.updatedMemory.intelEnvelope, {
      side_id: "allies",
      major_power_id: "britain",
      bank_kind: "intel"
    });
    assert.equal(unsealedIntel.ok, true);
    const sightingIds = unsealedIntel.value.sightings.map((entry) => entry.entity_id);
    assert.equal(sightingIds.includes("ger_arm_spotted"), true);
    assert.ok(outcomeResult.value.staffDispatches.length >= 5);
  });

  test("handles sparse REV-092, 0-strategic-wave, multi-wave strategic, and fallbackOnly topologies", async () => {
    const sparseTransport = createMockEngineTransport({
      roleTopology: createRoleTopologyFixture("sparse")
    });
    const sparseOutcome = await runMajorPowerTurn({
      matchId: "match_sparse",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: sparseTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(sparseOutcome.ok, true);
    assert.equal(sparseOutcome.value.fallbackSummary.fallbackRoleSeats, 0);

    const zeroStrategicTransport = createMockEngineTransport({
      roleTopology: createRoleTopologyFixture("zero_strategic")
    });
    const zeroStrategicOutcome = await runMajorPowerTurn({
      matchId: "match_zero_strat",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: zeroStrategicTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(zeroStrategicOutcome.ok, true);
    assert.equal(
      zeroStrategicTransport.calls.filter((entry) => entry.method === "beginStage2").length,
      1
    );
    assert.equal(
      zeroStrategicTransport.calls.filter((entry) => entry.method === "finishStage2").length,
      1
    );

    const multiWaveTransport = createMockEngineTransport({
      roleTopology: createRoleTopologyFixture("multi_wave_strategic")
    });
    const multiWaveOutcome = await runMajorPowerTurn({
      matchId: "match_multi_wave",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: multiWaveTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(multiWaveOutcome.ok, true);

    const fallbackOnlyTransport = createMockEngineTransport();
    const fallbackOnlyOutcome = await runMajorPowerTurn({
      matchId: "match_fallback_only",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ powerProviderMap: {} }),
      transport: fallbackOnlyTransport,
      providers: {},
      fallbackOnly: true
    });
    assert.equal(fallbackOnlyOutcome.ok, true);
    assert.equal(fallbackOnlyOutcome.value.fallbackSummary.fallbackRate, 0);
    assert.equal(fallbackOnlyOutcome.value.fallbackSummary.benchmarkInvalidated, false);
    assert.ok(fallbackOnlyOutcome.value.fallbackSummary.byCause.fallback_only_mode > 0);
  });
});

/** G-2, INV-1 & INV-3: Stage 2 pre-validation, trailing conflict degradation, and FallbackPolicy union. */
describe("Stage 2 two-phase validation, partial degradation, and FallbackPolicy (G-2, INV-1, INV-3)", () => {
  test("pre-validates entire Stage 2 batch before applyAction, retries on validateAction error, and degrades trailing applyAction conflicts without leaking raw text", async () => {
    let civilianAttempt = 0;
    const civilianPrompts = [];
    const { adapter } = createHappyPathMockProvider({
      onRequest(request) {
        if (request.archetype !== "civilian_leadership") {
          return undefined;
        }
        civilianAttempt += 1;
        civilianPrompts.push(request.dynamicContext);
        return {
          ok: true,
          value: createLlmResponse(
            createCivilianLeadershipOutputJson({
              strategic_actions: [
                { domain: "economy", action: { kind: "invest_research", tech_track_id: "armor", ic_spend: 30 } },
                { domain: "economy", action: { kind: "invest_research", tech_track_id: "armor", ic_spend: 20 } }
              ]
            })
          )
        };
      }
    });

    let validateBatchCalls = 0;
    let applyCount = 0;
    const transport = createMockEngineTransport({
      handlers: {
        validateAction() {
          validateBatchCalls += 1;
          if (validateBatchCalls === 2) {
            return {
              ok: true,
              value: {
                valid: false,
                validationError: { code: "INSUFFICIENT_RESOURCES", message: "Not enough IC." }
              }
            };
          }
          return { ok: true, value: { valid: true } };
        },
        applyAction() {
          applyCount += 1;
          if (applyCount === 2) {
            return {
              ok: false,
              error: {
                code: "ACTION_VALIDATION_FAILED",
                message: "RAW_WORLDSTATE_CONFLICT_CANARY_9911",
                retryable: false,
                validationError: { code: "INSUFFICIENT_RESOURCES", message: "RAW_WORLDSTATE_CONFLICT_CANARY_9911" }
              }
            };
          }
          return {
            ok: true,
            value: { events: [], combat_reports: [], visibility_expanded: false, state_hash: SAMPLE_STATE_HASH }
          };
        }
      }
    });

    const outcomeResult = await runMajorPowerTurn({
      matchId: "match_stage2_phase",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: adapter }
    });

    assert.equal(outcomeResult.ok, true);
    assert.equal(civilianAttempt, 2);
    assert.equal(civilianPrompts[1].includes("INSUFFICIENT_RESOURCES"), true);
    assertNoSecretLeaked("Stage 2 retry prompts", civilianPrompts.join("\n"), [
      "RAW_WORLDSTATE_CONFLICT_CANARY_9911"
    ]);
    assert.ok(outcomeResult.value.committedStage2Actions.length >= 1);
  });

  test("degrades intelligence_office failure non-fatally while preserving sightings, whereas high_command exhaustion bypasses Stage 3 LLMs", async () => {
    const intelFailRequests = [];
    const intelFailProvider = createHappyPathMockProvider({
      onRequest(request) {
        intelFailRequests.push(request);
        if (request.archetype === "intelligence_office") {
          return { ok: true, value: createLlmResponse("{not-valid-json") };
        }
        return undefined;
      }
    }).adapter;

    const intelFailOutcome = await runMajorPowerTurn({
      matchId: "match_intel_degrade",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { maxSemanticRetries: 0 } }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: intelFailProvider }
    });
    assert.equal(intelFailOutcome.ok, true);
    assert.ok(intelFailRequests.some((request) => request.correlation.stage_id === "stage_3_ops"));
    const intelBank = unsealMemoryEnvelope(intelFailOutcome.value.updatedMemory.intelEnvelope, {
      side_id: "allies",
      major_power_id: "britain",
      bank_kind: "intel"
    });
    assert.equal(intelBank.ok, true);
    assert.ok(intelBank.value.sightings.length >= 1);

    const highCommandFailRequests = [];
    const highCommandFailProvider = createHappyPathMockProvider({
      onRequest(request) {
        highCommandFailRequests.push(request);
        if (request.archetype === "high_command") {
          return { ok: true, value: createLlmResponse("{not-valid-json") };
        }
        return undefined;
      }
    }).adapter;

    const highCommandFailOutcome = await runMajorPowerTurn({
      matchId: "match_hc_fallback",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { maxSemanticRetries: 0 } }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: highCommandFailProvider }
    });
    assert.equal(highCommandFailOutcome.ok, true);
    assert.equal(
      highCommandFailRequests.some((request) => request.correlation.stage_id === "stage_3_ops"),
      false
    );
  });

  test("supports both Cut 7 policy_mode and Cut 13 generated_plan FallbackPolicy resolutions with input precedence", async () => {
    const generatedPlanBundle = JSON.parse(createTheaterOperationalOutputJson()).plan_bundle;
    const customFallbackPolicy = {
      policyId: "cut13_generated_plan_policy",
      theaterFallbackMode: "repeat_prior_plan",
      async resolveStrategicFallback(input) {
        return createDefaultFallbackPolicy("repeat_prior_plan").resolveStrategicFallback(input);
      },
      async resolveTheaterFallbackPlan(input) {
        if (input.theaterCommandId === "theater_west") {
          return { ok: true, value: { kind: "generated_plan", plan: generatedPlanBundle } };
        }
        return {
          ok: true,
          value: {
            kind: "policy_mode",
            plan: null,
            fallbackMode: "repeat_prior_plan",
            priorPlan: input.priorPlan
          }
        };
      }
    };

    const transport = createMockEngineTransport();
    const outcomeResult = await runMajorPowerTurn({
      matchId: "match_fallback_union",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ fallbackMode: "hold" }),
      transport,
      providers: {},
      fallbackPolicy: customFallbackPolicy,
      fallbackOnly: true
    });

    assert.equal(outcomeResult.ok, true);
    const executeCalls = transport.calls.filter((entry) => entry.method === "executeTheaterPlan");
    const westCall = executeCalls.find((entry) => entry.payload.theater_command_id === "theater_west");
    const eastCall = executeCalls.find((entry) => entry.payload.theater_command_id === "theater_east");
    assert.ok(westCall && westCall.payload.plan !== null);
    assert.ok(eastCall && eastCall.payload.plan === null);
    assert.equal(eastCall.payload.fallback_mode, "repeat_prior_plan");
    assert.ok(outcomeResult.value.updatedMemory.priorTheaterPlans.theater_west !== undefined);
  });
});

/** G-2 & INV-7: transport retries, loopback clamping, 3-state circuit breaker, and atomic token budgeting. */
describe("Transport retries, loopback clamping, circuit breaker, and atomic token budgets (G-2, INV-7)", () => {
  test("retries transient failures with clamped Retry-After and accumulates one RoleDispatchRecord per seat", async () => {
    const { sleepFn, delaysMs } = createInstantSleepSpy();
    let westReportAttempts = 0;
    const { adapter } = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.stage_id === "stage_1_report" && request.correlation.role_id === "uk_west_cmd") {
          westReportAttempts += 1;
          if (westReportAttempts <= 2) {
            return {
              ok: false,
              error: {
                code: "PROVIDER_TRANSIENT_ERROR",
                message: "Rate limited",
                retryable: true,
                retryAfterMs: 90_000
              }
            };
          }
        }
        return undefined;
      }
    });

    const outcomeResult = await runMajorPowerTurn({
      matchId: "match_retry",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({
        limits: { maxTransportRetries: 3, retryAfterCapMs: 5_000 }
      }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter },
      sleepFn,
      jitterFn: () => 250
    });

    assert.equal(outcomeResult.ok, true);
    assert.equal(westReportAttempts, 3);
    assert.deepEqual(delaysMs, [5_000, 5_000]);
    const westRecords = outcomeResult.value.roleTelemetry.filter(
      (record) =>
        record.correlation.stage_id === "stage_1_report" &&
        record.correlation.role_id === "uk_west_cmd"
    );
    assert.equal(westRecords.length, 1);
    assert.equal(westRecords[0].transportRetries, 2);
    assert.equal(westRecords[0].correlation.attempt, westRecords[0].attempts);
  });

  test("clamps loopback endpoints to LOOPBACK_CONCURRENCY=1 and disables roleModels tiering", async () => {
    let inFlightCount = 0;
    let peakConcurrency = 0;
    const observedModels = new Set();

    const { adapter } = createHappyPathMockProvider({
      async onRequest(request) {
        inFlightCount += 1;
        peakConcurrency = Math.max(peakConcurrency, inFlightCount);
        observedModels.add(request.model);
        await new Promise((resolve) => setTimeout(resolve, 15));
        inFlightCount -= 1;
        return undefined;
      }
    });

    const loopbackConfig = createRuntimeConfig({
      providers: {
        mock_primary: createProviderProfile("mock", {
          baseUrl: "http://127.0.0.1:11434/v1",
          defaultModel: "local-base-model",
          maxConcurrency: 8,
          roleModels: {
            high_command: "override-should-be-ignored",
            theater_branch_commander: "override-should-be-ignored"
          }
        })
      }
    });

    const outcomeResult = await runMajorPowerTurn({
      matchId: "match_loopback",
      matchSeed: DEFAULT_MATCH_SEED,
      config: loopbackConfig,
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter }
    });

    assert.equal(outcomeResult.ok, true);
    assert.equal(peakConcurrency, 1);
    assert.deepEqual([...observedModels], ["local-base-model"]);
  });

  test("transitions ProviderRuntimeState circuit breaker CLOSED -> OPEN -> HALF_OPEN single-flight probe across turns", async () => {
    const runtimeState = createProviderRuntimeState();
    const { sleepFn } = createInstantSleepSpy();
    let failTurnOne = true;
    let probeCallsOnTurnTwo = 0;

    const { adapter } = createHappyPathMockProvider({
      async onRequest() {
        if (failTurnOne) {
          return {
            ok: false,
            error: { code: "PROVIDER_TRANSIENT_ERROR", message: "Upstream 503", retryable: true }
          };
        }
        probeCallsOnTurnTwo += 1;
        await new Promise((resolve) => setTimeout(resolve, 10));
        return undefined;
      }
    });

    const breakerConfig = createRuntimeConfig({
      limits: { maxTransportRetries: 0, outageConsecutiveFailures: 1 }
    });

    const turnOne = await runMajorPowerTurn({
      matchId: "match_breaker",
      matchSeed: DEFAULT_MATCH_SEED,
      config: breakerConfig,
      transport: createMockEngineTransport({ initialTurn: 1 }),
      providers: { mock_primary: adapter },
      providerRuntimeState: runtimeState,
      sleepFn
    });
    assert.equal(turnOne.ok, true);
    assert.ok(turnOne.value.fallbackSummary.byCause.outage_short_circuit >= 1);

    failTurnOne = false;
    const turnTwo = await runMajorPowerTurn({
      matchId: "match_breaker",
      matchSeed: DEFAULT_MATCH_SEED,
      config: breakerConfig,
      transport: createMockEngineTransport({ initialTurn: 2 }),
      providers: { mock_primary: adapter },
      providerRuntimeState: runtimeState,
      sleepFn
    });
    assert.equal(turnTwo.ok, true);
    assert.ok(probeCallsOnTurnTwo >= 1);
    assert.equal(turnTwo.value.fallbackSummary.fallbackRoleSeats, 0);
  });

  test("enforces atomic post-semaphore token reservation and fails cleanly with budget_exceeded when exhausted", async () => {
    const { adapter, seenRequests } = createHappyPathMockProvider();
    const tightBudgetConfig = createRuntimeConfig({
      providers: {
        mock_primary: createProviderProfile("mock", {
          maxOutputTokensByRole: {
            theater_branch_commander: 500,
            intelligence_office: 500,
            civilian_leadership: 500,
            high_command: 500
          }
        })
      },
      limits: {
        powerTokenBudget: 100,
        roundTokenBudget: 100
      }
    });

    const outcomeResult = await runMajorPowerTurn({
      matchId: "match_budget",
      matchSeed: DEFAULT_MATCH_SEED,
      config: tightBudgetConfig,
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter }
    });

    assert.equal(outcomeResult.ok, true);
    assert.equal(seenRequests.length, 0);
    assert.ok(outcomeResult.value.fallbackSummary.byCause.budget_exceeded > 0);
  });
});

/** G-2, INV-1, INV-2, INV-3 & INV-7: mid-turn victory, 3-case cancellation, taint guard, scrubbing, and runMatchLoop. */
describe("Victory short-circuit, cancellation state machine, taint guard, scrubbing, and runMatchLoop (G-2, INV-1, INV-2, INV-3, INV-7)", () => {
  test("halts immediately on mid-turn victory_triggered skipping finishStage2 and endTurn", async () => {
    const transport = createMockEngineTransport({
      handlers: {
        applyAction(_action, stateControl) {
          stateControl.setStateHash(VICTORY_STATE_HASH);
          stateControl.setVictor("allies");
          return {
            ok: true,
            value: {
              events: [{ kind: "victory_triggered", winner: "allies" }],
              combat_reports: [],
              visibility_expanded: false,
              state_hash: VICTORY_STATE_HASH
            }
          };
        }
      }
    });

    const outcomeResult = await runMajorPowerTurn({
      matchId: "match_victory_midturn",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });

    assert.equal(outcomeResult.ok, true);
    assert.equal(outcomeResult.value.matchEnded, true);
    assert.equal(outcomeResult.value.endTurnResult, null);
    assert.equal(outcomeResult.value.finalStateHash, VICTORY_STATE_HASH);
    assert.equal(transport.calls.some((entry) => entry.method === "finishStage2"), false);
    assert.equal(transport.calls.some((entry) => entry.method === "endTurn"), false);
  });

  test("handles 3-case external cancellation cleanly (pre-Stage2 unpoisoned, post-Stage2 0-mut poisoned, post-mutation deterministic completion)", async () => {
    // Case 1: pre-beginStage2 cancellation -> ABORTED, not poisoned.
    const preAbortController = new AbortController();
    preAbortController.abort();
    const caseOneTransport = createMockEngineTransport();
    const caseOneResult = await runMajorPowerTurn({
      matchId: "match_abort_case1",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: caseOneTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      signal: preAbortController.signal
    });
    assert.equal(caseOneResult.ok, false);
    assert.equal(caseOneResult.error.code, "ABORTED");
    assert.equal(caseOneTransport.isPoisoned, false);

    // Case 2: post-beginStage2 with 0 mutations -> poisoned; WASM_RUNTIME_RECOVERED exempt from poison.
    const caseTwoAbortController = new AbortController();
    const caseTwoTransport = createMockEngineTransport({
      handlers: {
        beginStage2() {
          caseTwoAbortController.abort();
          return {
            ok: true,
            value: {
              turn: 1,
              active_side: "allies",
              active_side_id: "allies",
              active_power: "britain",
              victor: null,
              stage: "stage2_strategic",
              scenario_bundle_hash: SAMPLE_STATE_HASH,
              state_hash: SAMPLE_STATE_HASH,
              role_topology: createRoleTopologyFixture("default")
            }
          };
        }
      }
    });
    const caseTwoResult = await runMajorPowerTurn({
      matchId: "match_abort_case2",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: caseTwoTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      signal: caseTwoAbortController.signal
    });
    assert.equal(caseTwoResult.ok, false);
    assert.equal(caseTwoTransport.isPoisoned, true);

    const wasmRecoveredTransport = createMockEngineTransport({
      runtimeKind: "wasm",
      handlers: {
        applyAction() {
          return {
            ok: false,
            error: {
              code: "WASM_RUNTIME_RECOVERED",
              message: "Recovered cleanly to pre-turn state.",
              retryable: false
            }
          };
        }
      }
    });
    const wasmRecoveredResult = await runMajorPowerTurn({
      matchId: "match_wasm_recovered",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: wasmRecoveredTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(wasmRecoveredResult.ok, false);
    assert.equal(wasmRecoveredResult.error.code, "WASM_RUNTIME_RECOVERED");
    assert.equal(wasmRecoveredTransport.isPoisoned, false);

    // Case 3: >= 1 forward-only mutation before abort -> zero-LLM fallback completion returning ok:true.
    const caseThreeAbortController = new AbortController();
    let stage3LlmDispatches = 0;
    const caseThreeProvider = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.stage_id === "stage_3_ops") {
          stage3LlmDispatches += 1;
        }
        return undefined;
      }
    }).adapter;
    const caseThreeTransport = createMockEngineTransport({
      handlers: {
        applyAction() {
          caseThreeAbortController.abort();
          return {
            ok: true,
            value: { events: [], combat_reports: [], visibility_expanded: false, state_hash: SAMPLE_STATE_HASH }
          };
        }
      }
    });
    const caseThreeResult = await runMajorPowerTurn({
      matchId: "match_abort_case3",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: caseThreeTransport,
      providers: { mock_primary: caseThreeProvider },
      signal: caseThreeAbortController.signal
    });
    assert.equal(caseThreeResult.ok, true);
    assert.equal(stage3LlmDispatches, 0);
    assert.ok(caseThreeResult.value.fallbackSummary.byCause.aborted >= 1);
    assert.equal(caseThreeTransport.isPoisoned, false);
  });

  test("aborts immediately with CINV2_ISOLATION_VIOLATION on tainted ground-truth fields and recursively scrubs LLM secrets", async () => {
    const taintedTransport = createMockEngineTransport({
      handlers: {
        getStage2DeltaSummary() {
          return {
            ok: true,
            value: {
              ...createStage2aDeltaSummaryFixture(),
              hidden_enemy_ground_truth: "FORBIDDEN_FIELD"
            }
          };
        }
      }
    });
    const taintedResult = await runMajorPowerTurn({
      matchId: "match_taint",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: taintedTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(taintedResult.ok, false);
    assert.equal(taintedResult.error.code, "CINV2_ISOLATION_VIOLATION");
    assert.equal(taintedTransport.isPoisoned, true);

    const canaryKey = "sk-canary-scrub-dispatch-778899";
    const canaryHost = "secret-llm-gateway.corp.internal";
    const leakyProvider = createHappyPathMockProvider({
      onRequest(request) {
        if (request.archetype === "high_command") {
          return {
            ok: true,
            value: createLlmResponse(
              createHighCommandOutputJson({
                strategic_notes: [
                  { topic: "ops", priority: 5, summary: `Contact ${canaryKey} at ${canaryHost}` }
                ]
              })
            )
          };
        }
        return undefined;
      }
    }).adapter;

    const scrubConfig = createRuntimeConfig({
      providers: {
        mock_primary: createProviderProfile("mock", {
          apiKey: canaryKey,
          baseUrl: `https://${canaryHost}/v1`
        })
      }
    });
    const scrubOutcome = await runMajorPowerTurn({
      matchId: "match_scrub",
      matchSeed: DEFAULT_MATCH_SEED,
      config: scrubConfig,
      transport: createMockEngineTransport(),
      providers: { mock_primary: leakyProvider }
    });

    assert.equal(scrubOutcome.ok, true);
    const serializedOutcome = JSON.stringify({
      dispatches: scrubOutcome.value.staffDispatches,
      memory: scrubOutcome.value.updatedMemory,
      telemetry: scrubOutcome.value.roleTelemetry
    });
    assertNoSecretLeaked("PowerTurnOutcome", serializedOutcome, [canaryKey, canaryHost]);
  });

  test("runMatchLoop routes omitted powers to fallbackOnly, tracks rounds, and halts cleanly on onTurnComplete failure", async () => {
    const completedPowers = [];
    const transport = createMockEngineTransport();
    const matchResult = await runMatchLoop({
      matchId: "match_loop",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({
        powerProviderMap: { britain: "mock_primary" }
      }),
      transport,
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      maxPowerTurns: 2,
      async onTurnComplete(outcome) {
        completedPowers.push(outcome.majorPowerId);
      }
    });

    assert.equal(matchResult.ok, true);
    assert.equal(matchResult.value.turnsCompleted, 2);
    assert.deepEqual(completedPowers, ["britain", "germany"]);
    assert.equal(matchResult.value.aggregateFallbackSummary.fallbackRate, 0);

    const failingCallbackResult = await runMatchLoop({
      matchId: "match_loop_cb_err",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: createMockEngineTransport(),
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      maxPowerTurns: 2,
      async onTurnComplete() {
        throw new Error("Disk full during save");
      }
    });
    assert.equal(failingCallbackResult.ok, false);

    const loopAbortController = new AbortController();
    let savedTurnCount = 0;
    const loopAbortTransport = createMockEngineTransport({
      handlers: {
        applyAction() {
          loopAbortController.abort();
          return {
            ok: true,
            value: { events: [], combat_reports: [], visibility_expanded: false, state_hash: SAMPLE_STATE_HASH }
          };
        }
      }
    });
    const loopAbortResult = await runMatchLoop({
      matchId: "match_loop_abort_case3",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: loopAbortTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      maxPowerTurns: 3,
      signal: loopAbortController.signal,
      async onTurnComplete() {
        savedTurnCount += 1;
      }
    });
    assert.equal(loopAbortResult.ok, false);
    assert.equal(loopAbortResult.error.code, "ABORTED");
    assert.equal(savedTurnCount, 1);
  });
});
