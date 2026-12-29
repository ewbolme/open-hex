/**
 * Offline unit tests for mid-turn victory short-circuits, 3-case external
 * cancellation, `CINV-2` taint isolation, recursive `CINV-3` secret scrubbing,
 * and `runMatchLoop` (`design.md` §2.3.1; covers `G-2`, `INV-1`, `INV-2`, `INV-3`, `INV-7`).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { unsealMemoryEnvelope } from "../../agent-prompts-and-memory/dist/index.js";
import { runMajorPowerTurn, runMatchLoop } from "../dist/browser/index.js";
import { createDefaultFallbackPolicy } from "../dist/browser/index.js";
import { createProviderProfile, createRuntimeConfig } from "./config_fixtures.js";
import {
  SAMPLE_STATE_HASH,
  VICTORY_STATE_HASH,
  createEngineStateSummaryFixture,
  createHappyPathMockProvider,
  createLlmResponse,
  createMockEngineTransport,
  createRoleJsonPayload,
  createStage2aDeltaSummaryFixture
} from "./coordinator_fixtures.js";
import { DEFAULT_MATCH_SEED } from "./scenario_fixtures.js";
import { assertNoSecretLeaked } from "./test_env_helpers.js";

/** G-2 & INV-3: mid-turn victory short-circuits in Stage 2 and Stage 3. */
describe("Mid-turn victory short-circuits (G-2, INV-3)", () => {
  /** Verifies Stage 2 victory_triggered immediately halts remaining stages, skipping finishStage2 and endTurn. */
  test("halts immediately on Stage 2 applyAction victory_triggered skipping finishStage2 and endTurn", async () => {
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
    const outcome = await runMajorPowerTurn({
      matchId: "match_victory_stage2",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(outcome.ok, true);
    assert.equal(outcome.value.matchEnded, true);
    assert.equal(outcome.value.endTurnResult, null);
    assert.equal(outcome.value.finalStateHash, VICTORY_STATE_HASH);
    assert.equal(transport.calls.some((entry) => entry.method === "finishStage2"), false);
    assert.equal(transport.calls.some((entry) => entry.method === "endTurn"), false);
  });

  /** Verifies Stage 3 executeTheaterPlan victory_triggered skips remaining theaters and endTurn. */
  test("halts immediately on Stage 3 executeTheaterPlan victory_triggered skipping remaining theaters and endTurn", async () => {
    let executedTheaters = 0;
    const transport = createMockEngineTransport({
      handlers: {
        executeTheaterPlan(_request, stateControl) {
          executedTheaters += 1;
          stateControl.setStateHash(VICTORY_STATE_HASH);
          stateControl.setVictor("allies");
          return {
            ok: true,
            value: {
              applied_actions: [],
              events: [{ kind: "victory_triggered", winner: "allies" }],
              combat_reports: [],
              fallback_used: false,
              degraded_objectives: [],
              visibility_expanded: false,
              ai_steps_executed: 1,
              final_state_hash: VICTORY_STATE_HASH,
              halted_error: null
            }
          };
        }
      }
    });
    const outcome = await runMajorPowerTurn({
      matchId: "match_victory_stage3",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(outcome.ok, true);
    assert.equal(outcome.value.matchEnded, true);
    assert.equal(outcome.value.endTurnResult, null);
    assert.equal(outcome.value.finalStateHash, VICTORY_STATE_HASH);
    assert.equal(executedTheaters, 1);
    assert.equal(transport.calls.some((entry) => entry.method === "endTurn"), false);
  });
});

/** G-2, INV-3 & INV-7: 3-case external cancellation state machine and WASM recovery exemption. */
describe("External cancellation state machine and poison rules (G-2, INV-3, INV-7)", () => {
  /** Verifies Case 1 pre-beginStage2 cancellation returns ABORTED cleanly without poisoning transport. */
  test("returns ABORTED without poisoning when canceled prior to beginStage2 (Case 1)", async () => {
    const abortController = new AbortController();
    abortController.abort();
    const transport = createMockEngineTransport();
    const outcome = await runMajorPowerTurn({
      matchId: "match_abort_case1",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      signal: abortController.signal
    });
    assert.equal(outcome.ok, false);
    assert.equal(outcome.error.code, "ABORTED");
    assert.equal(transport.isPoisoned, false);
  });

  /** Verifies Case 2 post-beginStage2 zero-mutation cancellation returns ABORTED and poisons transport. */
  test("returns ABORTED and poisons transport on post-beginStage2 zero-mutation cancellation (Case 2)", async () => {
    const abortController = new AbortController();
    const abortTransport = createMockEngineTransport({
      handlers: {
        beginStage2() {
          abortController.abort();
          return { ok: true, value: createEngineStateSummaryFixture({ stage: "stage2_strategic" }) };
        }
      }
    });
    const abortOutcome = await runMajorPowerTurn({
      matchId: "match_abort_case2",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: abortTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      signal: abortController.signal
    });
    assert.equal(abortOutcome.ok, false);
    assert.equal(abortOutcome.error.code, "ABORTED");
    assert.equal(abortTransport.isPoisoned, true);
  });

  /** Verifies WASM_RUNTIME_RECOVERED aborts the turn without poisoning the recovered WasmEngineTransport. */
  test("exempts WASM_RUNTIME_RECOVERED from transport poisoning after beginStage2", async () => {
    const wasmTransport = createMockEngineTransport({
      runtimeKind: "wasm",
      handlers: {
        applyAction() {
          return {
            ok: false,
            error: { code: "WASM_RUNTIME_RECOVERED", message: "Recovered cleanly.", retryable: false }
          };
        }
      }
    });
    const wasmOutcome = await runMajorPowerTurn({
      matchId: "match_wasm_exempt",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: wasmTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(wasmOutcome.ok, false);
    assert.equal(wasmOutcome.error.code, "WASM_RUNTIME_RECOVERED");
    assert.equal(wasmTransport.isPoisoned, false);
  });

  /** Verifies Case 3 mid-Stage-2 cancellation finishes deterministically via fallback without Stage 3 LLMs or poisoning. */
  test("completes mid-Stage-2 post-mutation cancellation deterministically with zero Stage 3 LLM calls (Case 3a)", async () => {
    const abortController = new AbortController();
    let stage3LlmDispatches = 0;
    const adapter = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.stage_id === "stage_3_ops") {
          stage3LlmDispatches += 1;
        }
        return undefined;
      }
    }).adapter;
    const transport = createMockEngineTransport({
      handlers: {
        applyAction() {
          abortController.abort();
          return { ok: true, value: { events: [], combat_reports: [], visibility_expanded: false, state_hash: SAMPLE_STATE_HASH } };
        }
      }
    });

    const outcome = await runMajorPowerTurn({
      matchId: "match_abort_case3a",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: adapter },
      signal: abortController.signal
    });
    assert.equal(outcome.ok, true);
    assert.equal(stage3LlmDispatches, 0);
    assert.ok(outcome.value.fallbackSummary.byCause.aborted >= 1);
    assert.equal(transport.calls.filter((entry) => entry.method === "finishStage2").length, 1);
    assert.equal(transport.isPoisoned, false);
  });

  /** Verifies Case 3 mid-Stage-3 cancellation skips already-executed theaters and resolves only remaining theaters via fallback. */
  test("completes mid-Stage-3 post-mutation cancellation resolving only unexecuted theaters via fallback (Case 3b)", async () => {
    const abortController = new AbortController();
    let executeCount = 0;
    const transport = createMockEngineTransport({
      handlers: {
        executeTheaterPlan(request) {
          executeCount += 1;
          if (executeCount === 1) {
            abortController.abort();
          }
          return {
            ok: true,
            value: {
              applied_actions: [],
              events: [],
              combat_reports: [],
              fallback_used: request.plan === null,
              degraded_objectives: [],
              visibility_expanded: false,
              ai_steps_executed: 1,
              final_state_hash: SAMPLE_STATE_HASH,
              halted_error: null
            }
          };
        }
      }
    });

    const outcome = await runMajorPowerTurn({
      matchId: "match_abort_case3b",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      signal: abortController.signal
    });
    assert.equal(outcome.ok, true);
    assert.equal(executeCount, 2);
    assert.equal(transport.calls.filter((entry) => entry.method === "finishStage2").length, 1);
    assert.equal(outcome.value.tacticalResponses[0].fallback_used, false);
    assert.equal(outcome.value.tacticalResponses[1].fallback_used, true);
    assert.equal(transport.isPoisoned, false);
  });
});

/** G-2, INV-1, INV-2 & INV-7: CINV-2 taint isolation, recursive CINV-3 scrubbing, and runMatchLoop. */
describe("CINV-2 taint guard, CINV-3 scrubbing, and runMatchLoop (G-2, INV-1, INV-2, INV-7)", () => {
  /** Verifies tainted engine DTO fields abort immediately with CINV2_ISOLATION_VIOLATION and poison post-beginStage2. */
  test("aborts immediately with CINV2_ISOLATION_VIOLATION and poisons transport on tainted Stage 2 delta", async () => {
    const transport = createMockEngineTransport({
      handlers: {
        getStage2DeltaSummary() {
          return {
            ok: true,
            value: { ...createStage2aDeltaSummaryFixture(), hidden_enemy_ground_truth: "FORBIDDEN_FIELD" }
          };
        }
      }
    });
    const outcome = await runMajorPowerTurn({
      matchId: "match_taint",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(outcome.ok, false);
    assert.equal(outcome.error.code, "CINV2_ISOLATION_VIOLATION");
    assert.equal(transport.isPoisoned, true);
  });

  /** Verifies recursive scrubSecrets redacts apiKey and baseUrl from dispatches, sealed memory, and telemetry. */
  test("recursively scrubs provider apiKey and baseUrl across staffDispatches, sealed envelopes, and telemetry", async () => {
    const canaryKey = "sk-canary-scrub-dispatch-778899";
    const canaryHost = "secret-llm-gateway.corp.internal";
    const adapter = createHappyPathMockProvider({
      onRequest(request) {
        if (request.archetype === "high_command") {
          return {
            ok: true,
            value: createLlmResponse(
              createRoleJsonPayload("high_command", {
                strategic_notes: [{ topic: "ops", priority: 5, summary: `Contact ${canaryKey} at ${canaryHost}` }]
              })
            )
          };
        }
        return undefined;
      }
    }).adapter;

    const outcome = await runMajorPowerTurn({
      matchId: "match_scrub",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({
        providers: { mock_primary: createProviderProfile("mock", { apiKey: canaryKey, baseUrl: `https://${canaryHost}/v1` }) }
      }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);
    const unsealedStrategic = unsealMemoryEnvelope(outcome.value.updatedMemory.strategicEnvelope, {
      side_id: "allies",
      major_power_id: "britain",
      bank_kind: "strategic"
    });
    assert.equal(unsealedStrategic.ok, true);
    const persistedOpsNote = unsealedStrategic.value.strategic_notes.find((note) => note.topic === "ops");
    assert.ok(persistedOpsNote && persistedOpsNote.summary.includes("[REDACTED]"));
    const strategicDispatch = outcome.value.staffDispatches.find(
      (entry) => entry.kind === "stage2_strategic" && entry.archetype === "high_command"
    );
    assert.ok(strategicDispatch);
    const dispatchOpsNote = strategicDispatch.strategicNotes.find((note) => note.topic === "ops");
    assert.ok(dispatchOpsNote && dispatchOpsNote.summary.includes("[REDACTED]"));
    assertNoSecretLeaked(
      "PowerTurnOutcome",
      JSON.stringify({
        dispatches: outcome.value.staffDispatches,
        memory: outcome.value.updatedMemory,
        telemetry: outcome.value.roleTelemetry
      }),
      [canaryKey, canaryHost]
    );
  });

  /** Builds a fixed-usage mock provider and low-output profile for round-token budget boundary tests. */
  function createFixedUsageLoopSetup() {
    const tightUsage = { inputTokens: 250, outputTokens: 250, cachedInputTokens: 0 };
    const lowOutputProfile = createProviderProfile("mock", {
      maxConcurrency: 1,
      maxOutputTokensByRole: {
        theater_branch_commander: 300,
        intelligence_office: 300,
        civilian_leadership: 300,
        high_command: 300
      }
    });
    const fixedUsageProvider = createHappyPathMockProvider({
      onRequest(request) {
        return { ok: true, value: createLlmResponse(createRoleJsonPayload(request), { usage: tightUsage }) };
      }
    }).adapter;
    return { lowOutputProfile, fixedUsageProvider };
  }

  /** Verifies runMatchLoop resets roundTokenBudget when campaign turn increments from Turn 1 to Turn 2. */
  test("runMatchLoop resets roundTokenBudget across Turn-2 boundary so Turn 2 Britain finishes with zero budget_exceeded", async () => {
    const { lowOutputProfile, fixedUsageProvider } = createFixedUsageLoopSetup();
    const resetMatch = await runMatchLoop({
      matchId: "match_round_reset",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({
        providers: { mock_primary: lowOutputProfile },
        powerProviderMap: { britain: "mock_primary" },
        limits: { powerTokenBudget: 5000, roundTokenBudget: 5000 }
      }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: fixedUsageProvider },
      maxPowerTurns: 3
    });
    assert.equal(resetMatch.ok, true);
    assert.equal(resetMatch.value.turnsCompleted, 3);
    assert.equal(resetMatch.value.turnOutcomes[2].turn, 2);
    assert.equal(resetMatch.value.turnOutcomes[2].fallbackSummary.byCause.budget_exceeded, 0);
  });

  /** Verifies runMatchLoop passes reduced roundRemainingTokens from Power 1 to Power 2 within the same round. */
  test("runMatchLoop passes reduced roundRemainingTokens to Power 2 within the same round", async () => {
    const { lowOutputProfile, fixedUsageProvider } = createFixedUsageLoopSetup();
    const sharedRoundMatch = await runMatchLoop({
      matchId: "match_shared_round",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({
        providers: { mock_primary: lowOutputProfile },
        powerProviderMap: { britain: "mock_primary", germany: "mock_primary" },
        limits: { powerTokenBudget: 5000, roundTokenBudget: 5000 }
      }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: fixedUsageProvider },
      maxPowerTurns: 2
    });
    assert.equal(sharedRoundMatch.ok, true);
    assert.equal(sharedRoundMatch.value.turnOutcomes[0].fallbackSummary.byCause.budget_exceeded, 0);
    assert.ok(sharedRoundMatch.value.turnOutcomes[1].fallbackSummary.byCause.budget_exceeded >= 1);
  });

  /** Verifies powers omitted from powerProviderMap run via fallbackOnly with zero LLM calls and excluded from fallbackRate. */
  test("routes powers omitted from powerProviderMap via fallbackOnly with zero LLM calls and zero fallbackRate impact", async () => {
    const omittedCalls = [];
    const omittedMatch = await runMatchLoop({
      matchId: "match_omitted_power",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ powerProviderMap: { britain: "mock_primary" } }),
      transport: createMockEngineTransport(),
      providers: {
        mock_primary: createHappyPathMockProvider({
          onRequest(request) {
            omittedCalls.push(request.correlation.major_power_id);
            return undefined;
          }
        }).adapter
      },
      maxPowerTurns: 2
    });
    assert.equal(omittedMatch.ok, true);
    assert.equal(omittedCalls.includes("britain"), true);
    assert.equal(omittedCalls.includes("germany"), false);
    assert.equal(omittedMatch.value.turnOutcomes[0].fallbackSummary.byCause.fallback_only_mode, 0);
    assert.ok(omittedMatch.value.turnOutcomes[1].fallbackSummary.byCause.fallback_only_mode > 0);
    assert.equal(omittedMatch.value.turnOutcomes[1].fallbackSummary.fallbackRoleSeats, 0);
    assert.equal(omittedMatch.value.aggregateFallbackSummary.fallbackRoleSeats, 0);
    assert.equal(omittedMatch.value.aggregateFallbackSummary.fallbackRate, 0);
    assert.equal(omittedMatch.value.aggregateFallbackSummary.benchmarkInvalidated, false);
    assert.ok(omittedMatch.value.aggregateFallbackSummary.byCause.fallback_only_mode > 0);
  });

  /** Verifies mapped powers flagged in fallbackOnlyPowers run via fallbackOnly with zero LLM calls and excluded from fallbackRate. */
  test("routes mapped fallbackOnlyPowers entries via fallbackOnly with zero LLM calls and zero fallbackRate impact", async () => {
    const mappedFallbackCalls = [];
    const mappedFallbackMatch = await runMatchLoop({
      matchId: "match_mapped_fallback_only",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ powerProviderMap: { britain: "mock_primary", germany: "mock_primary" } }),
      transport: createMockEngineTransport(),
      providers: {
        mock_primary: createHappyPathMockProvider({
          onRequest(request) {
            mappedFallbackCalls.push(request.correlation.major_power_id);
            return undefined;
          }
        }).adapter
      },
      fallbackOnlyPowers: { germany: true },
      maxPowerTurns: 2
    });
    assert.equal(mappedFallbackMatch.ok, true);
    assert.equal(mappedFallbackCalls.includes("britain"), true);
    assert.equal(mappedFallbackCalls.includes("germany"), false);
    assert.equal(mappedFallbackMatch.value.turnOutcomes[0].fallbackSummary.byCause.fallback_only_mode, 0);
    assert.ok(mappedFallbackMatch.value.turnOutcomes[1].fallbackSummary.byCause.fallback_only_mode > 0);
    assert.equal(mappedFallbackMatch.value.turnOutcomes[1].fallbackSummary.fallbackRoleSeats, 0);
    assert.equal(mappedFallbackMatch.value.aggregateFallbackSummary.fallbackRoleSeats, 0);
    assert.equal(mappedFallbackMatch.value.aggregateFallbackSummary.fallbackRate, 0);
    assert.equal(mappedFallbackMatch.value.aggregateFallbackSummary.benchmarkInvalidated, false);
    assert.ok(mappedFallbackMatch.value.aggregateFallbackSummary.byCause.fallback_only_mode > 0);
  });

  /** Verifies runMatchLoop stops early on mid-match victory returning final victor and completed turn count. */
  test("runMatchLoop terminates early when a turn triggers victory", async () => {
    const victoryTransport = createMockEngineTransport({
      handlers: {
        applyAction(_action, stateControl) {
          stateControl.setStateHash(VICTORY_STATE_HASH);
          stateControl.setVictor("allies");
          return {
            ok: true,
            value: { events: [{ kind: "victory_triggered", winner: "allies" }], combat_reports: [], visibility_expanded: false, state_hash: VICTORY_STATE_HASH }
          };
        }
      }
    });
    const victoryMatch = await runMatchLoop({
      matchId: "match_loop_win",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: victoryTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      maxPowerTurns: 4
    });
    assert.equal(victoryMatch.ok, true);
    assert.equal(victoryMatch.value.turnsCompleted, 1);
    assert.equal(victoryMatch.value.victor, "allies");
  });

  /** Verifies runMatchLoop halts fail-closed when onTurnComplete rejects. */
  test("runMatchLoop halts fail-closed when onTurnComplete rejects", async () => {
    const callbackFailure = await runMatchLoop({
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
    assert.equal(callbackFailure.ok, false);
  });

  /** Verifies runMatchLoop persists a Case 3 externally canceled turn via onTurnComplete before halting with ABORTED. */
  test("runMatchLoop persists Case 3 canceled turn via onTurnComplete and halts with ABORTED", async () => {
    const abortController = new AbortController();
    let savedCount = 0;
    const abortTransport = createMockEngineTransport({
      handlers: {
        applyAction() {
          abortController.abort();
          return { ok: true, value: { events: [], combat_reports: [], visibility_expanded: false, state_hash: SAMPLE_STATE_HASH } };
        }
      }
    });
    const abortMatch = await runMatchLoop({
      matchId: "match_loop_abort",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: abortTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      maxPowerTurns: 3,
      signal: abortController.signal,
      onTurnComplete() {
        savedCount += 1;
      }
    });
    assert.equal(abortMatch.ok, false);
    assert.equal(abortMatch.error.code, "ABORTED");
    assert.equal(savedCount, 1);
  });
});

/** Code Critic regressions: Turn 2 stale briefs, intel Case 3, telemetry parity, fallbackOnlyPowers, catch guards, and scrubbing. */
describe("Coordinator guards and match loop Code Critic regressions (CODE-004, CODE-005, CODE-009, CODE-010, CODE-011, CODE-070)", () => {
  /** CODE-004: Verifies Turn 2 Stage 3 still invokes LLMs cleanly when Turn 2 intelligence_office degrades after Turn 1 brief. */
  test("does not pass stale Turn 1 intelBank sector briefs as explicit Turn 2 Stage 3 sectorBriefs", async () => {
    const turnTwoStage3Roles = [];
    const { adapter } = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.turn_seq === 2 && request.archetype === "intelligence_office") {
          return {
            ok: false,
            error: { code: "PROVIDER_REFUSAL", message: "Non-fatal refusal on Turn 2 intel", retryable: false }
          };
        }
        if (request.correlation.turn_seq === 2 && request.correlation.stage_id === "stage_3_ops") {
          turnTwoStage3Roles.push(request.correlation.role_id);
        }
        return undefined;
      }
    });

    const matchOutcome = await runMatchLoop({
      matchId: "match_turn2_stale_brief",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ powerProviderMap: { britain: "mock_primary" } }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter },
      maxPowerTurns: 3
    });
    assert.equal(matchOutcome.ok, true);
    assert.equal(matchOutcome.value.turnsCompleted, 3);
    assert.equal(matchOutcome.value.turnOutcomes[0].fallbackSummary.fallbackRoleSeats, 0);
    const turnTwoBritain = matchOutcome.value.turnOutcomes[2];
    assert.equal(turnTwoBritain.turn, 2);
    assert.equal(turnTwoBritain.majorPowerId, "britain");
    assert.equal(turnTwoBritain.fallbackSummary.byCause.schema_validation_failed, 0);
    assert.deepEqual(turnTwoStage3Roles.sort(), ["uk_east_cmd", "uk_west_cmd"]);
  });

  /** CODE-005: Verifies post-mutation external abort during intelligence_office completes Case 3 without poisoning transport. */
  test("completes Case 3 deterministically via finishStage2 without poisoning when aborted during post-mutation intelligence_office", async () => {
    const postMutationIntelTopology = {
      staff_cycle: [
        { stage_id: "stage_1_report", phase: "report", roles: ["theater_branch_commander"] },
        { stage_id: "stage_2a_civilian", phase: "strategic", roles: ["civilian_leadership"] },
        { stage_id: "stage_2b_intel", phase: "strategic", roles: ["intelligence_office"] },
        { stage_id: "stage_2c_hc", phase: "strategic", roles: ["high_command"] },
        { stage_id: "stage_3_ops", phase: "operational", roles: ["theater_branch_commander"] }
      ],
      major_powers: createEngineStateSummaryFixture().role_topology.major_powers
    };

    const abortController = new AbortController();
    const abortingAdapter = createHappyPathMockProvider({
      onRequest(request) {
        if (request.archetype === "intelligence_office") {
          abortController.abort();
          return { ok: false, error: { code: "ABORTED", message: "Aborted during intel", retryable: false } };
        }
        return undefined;
      }
    }).adapter;
    const abortTransport = createMockEngineTransport({ roleTopology: postMutationIntelTopology });
    const abortOutcome = await runMajorPowerTurn({
      matchId: "match_case3_intel_abort",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: abortTransport,
      providers: { mock_primary: abortingAdapter },
      signal: abortController.signal
    });
    assert.equal(abortOutcome.ok, true);
    assert.equal(abortTransport.isPoisoned, false);
    assert.equal(abortTransport.calls.filter((entry) => entry.method === "finishStage2").length, 1);
    assert.ok(abortOutcome.value.fallbackSummary.byCause.aborted >= 1);

    const healthyTransport = createMockEngineTransport({ roleTopology: postMutationIntelTopology });
    const healthyOutcome = await runMajorPowerTurn({
      matchId: "match_case3_intel_ok",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: healthyTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(healthyOutcome.ok, true);
    assert.equal(healthyOutcome.value.fallbackSummary.fallbackRoleSeats, 0);
  });

  /** CODE-009: Verifies Case 3 high_command semantic-retry abort preserves cumulative roleTelemetry, dispatches, and tokens. */
  test("preserves cumulative roleTelemetry, staffDispatches, and spent tokens on Case 3 high_command retry abort", async () => {
    const retryAbortController = new AbortController();
    const retryTelemetryEvents = [];
    let highCommandAttempts = 0;
    const retryAbortAdapter = createHappyPathMockProvider({
      onRequest(request) {
        if (request.archetype === "high_command") {
          highCommandAttempts += 1;
          if (highCommandAttempts === 1) {
            return {
              ok: true,
              value: createLlmResponse("{invalid-json", {
                usage: { inputTokens: 400, outputTokens: 120, cachedInputTokens: 0 }
              })
            };
          }
          retryAbortController.abort();
          return { ok: false, error: { code: "ABORTED", message: "Aborted retry", retryable: false } };
        }
        return undefined;
      }
    }).adapter;

    const retryAbortOutcome = await runMajorPowerTurn({
      matchId: "match_case3_hc_retry_abort",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { maxSemanticRetries: 1 } }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: retryAbortAdapter },
      signal: retryAbortController.signal,
      onTelemetry(record) {
        retryTelemetryEvents.push(record);
      }
    });
    assert.equal(retryAbortOutcome.ok, true);
    const highCommandRecord = retryAbortOutcome.value.roleTelemetry.find(
      (record) => record.correlation.role_id === "uk_hc"
    );
    assert.ok(highCommandRecord, "Expected cumulative RoleDispatchRecord for aborted high_command seat");
    assert.equal(highCommandRecord.status, "fallback");
    assert.equal(highCommandRecord.fallbackCause, "aborted");
    assert.ok(highCommandRecord.usage.inputTokens + highCommandRecord.usage.outputTokens >= 520);
    assert.deepEqual(retryTelemetryEvents, retryAbortOutcome.value.roleTelemetry);
    assert.equal(
      retryAbortOutcome.value.staffDispatches.some(
        (entry) => entry.kind === "stage2_strategic" && entry.archetype === "high_command"
      ),
      true
    );
  });

  /** CODE-009: Verifies Case 3 high_command pre-applyAction abort avoids emitting false succeeded onTelemetry records. */
  test("avoids false succeeded onTelemetry records on Case 3 high_command pre-applyAction abort", async () => {
    const preApplyAbortController = new AbortController();
    const preApplyTelemetryEvents = [];
    const preApplyTransport = createMockEngineTransport({
      handlers: {
        validateAction(action) {
          if (action.action.kind === "reinforce_ground_unit") {
            preApplyAbortController.abort();
          }
          return { ok: true, value: { valid: true } };
        }
      }
    });
    const preApplyOutcome = await runMajorPowerTurn({
      matchId: "match_case3_hc_preapply_abort",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: preApplyTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      signal: preApplyAbortController.signal,
      onTelemetry(record) {
        preApplyTelemetryEvents.push(record);
      }
    });
    assert.equal(preApplyOutcome.ok, true);
    const preApplyHighCommandEvents = preApplyTelemetryEvents.filter(
      (record) => record.correlation.role_id === "uk_hc"
    );
    assert.equal(preApplyHighCommandEvents.length, 1);
    assert.notEqual(preApplyHighCommandEvents[0].status, "succeeded");
    assert.deepEqual(preApplyTelemetryEvents, preApplyOutcome.value.roleTelemetry);
    assert.equal(
      preApplyOutcome.value.staffDispatches.some(
        (entry) => entry.kind === "stage2_strategic" && entry.archetype === "high_command"
      ),
      true
    );
  });

  /** CODE-010: Verifies runMatchLoop allows omitting unused provider adapters for powers in fallbackOnlyPowers. */
  test("accepts fallbackOnlyPowers mapped in powerProviderMap when their unused adapter is omitted from input.providers", async () => {
    const dualProviderConfig = createRuntimeConfig({
      providers: {
        mock_primary: createProviderProfile("mock"),
        omitted_axis_provider: createProviderProfile("mock", { providerId: "omitted_axis_provider" })
      },
      powerProviderMap: { britain: "mock_primary", germany: "omitted_axis_provider" }
    });
    const matchOutcome = await runMatchLoop({
      matchId: "match_fallback_only_omitted_adapter",
      matchSeed: DEFAULT_MATCH_SEED,
      config: dualProviderConfig,
      transport: createMockEngineTransport(),
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      fallbackOnlyPowers: { germany: true },
      maxPowerTurns: 2
    });
    assert.equal(matchOutcome.ok, true);
    assert.equal(matchOutcome.value.turnsCompleted, 2);
    assert.ok(matchOutcome.value.turnOutcomes[1].fallbackSummary.byCause.fallback_only_mode > 0);

    const activeMissingOutcome = await runMatchLoop({
      matchId: "match_active_missing_adapter",
      matchSeed: DEFAULT_MATCH_SEED,
      config: dualProviderConfig,
      transport: createMockEngineTransport(),
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      maxPowerTurns: 2
    });
    assert.equal(activeMissingOutcome.ok, false);
    assert.equal(activeMissingOutcome.error.code, "INVALID_CONFIGURATION");
  });

  /** CODE-011: Verifies uncaught fallbackPolicy exceptions after beginStage2 return { ok: false } and poison transport. */
  test("catches uncaught fallbackPolicy exceptions after beginStage2 returning ok: false and poisoning transport", async () => {
    const failingFallbackAdapter = createHappyPathMockProvider({
      onRequest(request) {
        if (request.archetype === "high_command") {
          return { ok: true, value: createLlmResponse("{broken-json") };
        }
        return undefined;
      }
    }).adapter;
    const throwingPolicy = {
      policyId: "throwing_policy",
      theaterFallbackMode: "hold",
      resolveStrategicFallback() {
        throw new Error("Unexpected fallbackPolicy crash");
      },
      resolveTheaterFallbackPlan(input) {
        return createDefaultFallbackPolicy("hold").resolveTheaterFallbackPlan(input);
      }
    };
    const poisonTransport = createMockEngineTransport();
    const policyCrashOutcome = await runMajorPowerTurn({
      matchId: "match_fallback_policy_throw",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { maxSemanticRetries: 0 } }),
      transport: poisonTransport,
      providers: { mock_primary: failingFallbackAdapter },
      fallbackPolicy: throwingPolicy
    });
    assert.equal(policyCrashOutcome.ok, false);
    assert.equal(poisonTransport.isPoisoned, true);
  });

  /** CODE-011: Verifies throwing onTelemetry callbacks are isolated without aborting an in-progress turn. */
  test("isolates throwing onTelemetry observer callbacks without aborting an in-progress turn", async () => {
    const observerTransport = createMockEngineTransport();
    const observerOutcome = await runMajorPowerTurn({
      matchId: "match_telemetry_throw_isolated",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: observerTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      onTelemetry() {
        throw new Error("Telemetry listener crashed");
      }
    });
    assert.equal(observerOutcome.ok, true);
    assert.equal(observerTransport.isPoisoned, false);
    assert.ok(observerOutcome.value.roleTelemetry.length >= 5);
  });

  /** CODE-070: Verifies thrown onTurnComplete errors containing provider secrets are scrubbed in OrchestratorError.message. */
  test("scrubs configured provider secrets from thrown onTurnComplete error messages", async () => {
    const secretApiKey = "sk-turn-complete-secret-canary-70";
    const secretHost = "secret-turn-hook.corp.internal";
    const secretConfig = createRuntimeConfig({
      providers: {
        mock_primary: createProviderProfile("mock", {
          apiKey: secretApiKey,
          baseUrl: `https://${secretHost}/v1`
        })
      }
    });
    const failedLoop = await runMatchLoop({
      matchId: "match_on_turn_complete_scrub",
      matchSeed: DEFAULT_MATCH_SEED,
      config: secretConfig,
      transport: createMockEngineTransport(),
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      maxPowerTurns: 1,
      async onTurnComplete() {
        throw new Error(`Failed saving turn for ${secretApiKey} via https://${secretHost}/v1`);
      }
    });
    assert.equal(failedLoop.ok, false);
    assert.equal(failedLoop.error.code, "STORAGE_IO_ERROR");
    assertNoSecretLeaked("onTurnComplete error", failedLoop.error.message, [secretApiKey, secretHost]);

    const healthyLoop = await runMatchLoop({
      matchId: "match_on_turn_complete_ok",
      matchSeed: DEFAULT_MATCH_SEED,
      config: secretConfig,
      transport: createMockEngineTransport(),
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      maxPowerTurns: 1,
      async onTurnComplete() {}
    });
    assert.equal(healthyLoop.ok, true);
  });
});
