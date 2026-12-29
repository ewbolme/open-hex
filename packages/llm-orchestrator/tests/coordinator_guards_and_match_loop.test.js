/**
 * Offline unit tests for mid-turn victory short-circuits, 3-case external
 * cancellation, `CINV-2` taint isolation, recursive `CINV-3` secret scrubbing,
 * and `runMatchLoop` (`design.md` §2.3.1; covers `G-2`, `INV-1`, `INV-2`, `INV-3`, `INV-7`).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { runMajorPowerTurn, runMatchLoop } from "../dist/browser/index.js";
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

  /** Verifies Case 2 post-beginStage2 cancellation poisons transport while WASM_RUNTIME_RECOVERED stays exempt. */
  test("poisons transport on post-beginStage2 zero-mutation abort (Case 2) while exempting WASM_RUNTIME_RECOVERED", async () => {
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
    assert.equal(abortTransport.isPoisoned, true);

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

  /** Verifies runMatchLoop advances across 3 turns resetting round budgets on turn 2 and routing omitted/fallbackOnlyPowers. */
  test("runMatchLoop spans round boundary resetting round budgets and routes omitted and fallbackOnlyPowers cleanly", async () => {
    const completed = [];
    const transport = createMockEngineTransport();
    const matchResult = await runMatchLoop({
      matchId: "match_loop_rounds",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({
        powerProviderMap: { britain: "mock_primary" },
        limits: { powerTokenBudget: 100_000, roundTokenBudget: 100_000 }
      }),
      transport,
      providers: { mock_primary: createHappyPathMockProvider().adapter },
      maxPowerTurns: 3,
      fallbackOnlyPowers: { germany: true },
      onTurnComplete(outcome) {
        completed.push(`${outcome.turn}:${outcome.majorPowerId}`);
      }
    });
    assert.equal(matchResult.ok, true);
    assert.equal(matchResult.value.turnsCompleted, 3);
    assert.deepEqual(completed, ["1:britain", "1:germany", "2:britain"]);
    assert.equal(matchResult.value.aggregateFallbackSummary.fallbackRate, 0);
  });

  /** Verifies runMatchLoop stops early on victory, halts on onTurnComplete error, and halts cleanly after Case 3 cancel. */
  test("runMatchLoop halts early on victory, onTurnComplete rejection, and Case 3 external cancellation", async () => {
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
