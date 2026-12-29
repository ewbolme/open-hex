/**
 * Offline unit tests for `StaffCycleCoordinator` pre-flight checks, topology-generic
 * turn execution, Stage 2 two-phase pre-validation, partial degradation, and
 * `FallbackPolicy` resolution (`design.md` §2.3.1; covers `G-2`, `INV-1`, `INV-3`, `INV-4`).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import {
  applyStrategicMemoryUpdate,
  createEmptyIntelMemoryBank,
  createEmptyStrategicMemoryBank,
  sealMemoryEnvelope,
  unsealMemoryEnvelope
} from "../../agent-prompts-and-memory/dist/index.js";
import {
  createDefaultFallbackPolicy,
  createMockProviderAdapter,
  runMajorPowerTurn,
  runMatchLoop
} from "../dist/browser/index.js";
import { createRuntimeConfig } from "./config_fixtures.js";
import {
  SAMPLE_STATE_HASH,
  VICTORY_STATE_HASH,
  createFowViewFixture,
  createHappyPathMockProvider,
  createLlmResponse,
  createMockEngineTransport,
  createRoleJsonPayload
} from "./coordinator_fixtures.js";
import { DEFAULT_MATCH_SEED } from "./scenario_fixtures.js";
import { assertNoSecretLeaked } from "./test_env_helpers.js";

/** G-2 & INV-4: pre-flight validation, victor short-circuit, and memory envelope integrity. */
describe("Coordinator pre-flight validation and memory integrity (G-2, INV-4)", () => {
  /** Verifies pre-flight checks reject invalid inputs, provider kind mismatches, ABI mismatches, and ceilings without poisoning. */
  test("rejects invalid inputs, provider kind mismatches, ABI mismatches, and topology ceilings without poisoning", async () => {
    const mockAdapter = createHappyPathMockProvider().adapter;
    const baseConfig = createRuntimeConfig();
    const wrongKindAdapter = createMockProviderAdapter(() => ({ ok: true, value: createLlmResponse("{}") }), {
      kind: "anthropic"
    });
    const preflightCases = [
      { label: "empty matchId", input: { matchId: "", matchSeed: DEFAULT_MATCH_SEED, config: baseConfig, transport: createMockEngineTransport(), providers: { mock_primary: mockAdapter } }, code: "INVALID_CONFIGURATION" },
      { label: "non-hex matchSeed", input: { matchId: "m1", matchSeed: "ZZZZ", config: baseConfig, transport: createMockEngineTransport(), providers: { mock_primary: mockAdapter } }, code: "INVALID_CONFIGURATION" },
      { label: "invalid config", input: { matchId: "m1", matchSeed: DEFAULT_MATCH_SEED, config: createRuntimeConfig({ config_version: "0.9" }), transport: createMockEngineTransport(), providers: { mock_primary: mockAdapter } }, code: "INCOMPATIBLE_CONFIG_VERSION" },
      { label: "missing provider adapter", input: { matchId: "m1", matchSeed: DEFAULT_MATCH_SEED, config: baseConfig, transport: createMockEngineTransport(), providers: {} }, code: "INVALID_CONFIGURATION" },
      { label: "provider kind mismatch", input: { matchId: "m1", matchSeed: DEFAULT_MATCH_SEED, config: baseConfig, transport: createMockEngineTransport(), providers: { mock_primary: { ...wrongKindAdapter, kind: "anthropic" } } }, code: "INVALID_CONFIGURATION" },
      { label: "ABI version mismatch", input: { matchId: "m1", matchSeed: DEFAULT_MATCH_SEED, config: baseConfig, transport: createMockEngineTransport({ abiVersion: "0".repeat(64) }), providers: { mock_primary: mockAdapter } }, code: "ABI_VERSION_MISMATCH" },
      { label: "maxTheatersPerPower exceeded", input: { matchId: "m1", matchSeed: DEFAULT_MATCH_SEED, config: createRuntimeConfig({ limits: { maxTheatersPerPower: 1 } }), transport: createMockEngineTransport(), providers: { mock_primary: mockAdapter } }, code: "INVALID_CONFIGURATION" },
      { label: "maxStaffStages exceeded", input: { matchId: "m1", matchSeed: DEFAULT_MATCH_SEED, config: createRuntimeConfig({ limits: { maxStaffStages: 2 } }), transport: createMockEngineTransport(), providers: { mock_primary: mockAdapter } }, code: "INVALID_CONFIGURATION" }
    ];

    for (const preflightCase of preflightCases) {
      const outcome = await runMajorPowerTurn(preflightCase.input);
      assert.equal(outcome.ok, false, preflightCase.label);
      assert.equal(outcome.error.code, preflightCase.code, preflightCase.label);
      assert.equal(preflightCase.input.transport.isPoisoned, false, preflightCase.label);
    }

    const zeroTurnsMatch = await runMatchLoop({
      matchId: "m1",
      matchSeed: DEFAULT_MATCH_SEED,
      config: baseConfig,
      transport: createMockEngineTransport(),
      providers: { mock_primary: mockAdapter },
      maxPowerTurns: 0
    });
    assert.equal(zeroTurnsMatch.ok, false);
    assert.equal(zeroTurnsMatch.error.code, "INVALID_CONFIGURATION");
  });

  /** Verifies Step 1 short-circuits immediately when victor is already declared without LLM calls. */
  test("short-circuits Step 1 when victor is already declared without dispatching LLM calls", async () => {
    const { adapter, seenRequests } = createHappyPathMockProvider();
    const transport = createMockEngineTransport({
      initialVictor: "allies",
      initialStateHash: VICTORY_STATE_HASH
    });
    const outcome = await runMajorPowerTurn({
      matchId: "match_victor",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);
    assert.equal(outcome.value.matchEnded, true);
    assert.equal(outcome.value.endTurnResult, null);
    assert.equal(outcome.value.finalStateHash, VICTORY_STATE_HASH);
    assert.equal(seenRequests.length, 0);
  });

  /** Verifies tampered digests fail with MEMORY_ENVELOPE_ERROR and cross-faction scope mismatch fails with CINV2_ISOLATION_VIOLATION. */
  test("fails closed with MEMORY_ENVELOPE_ERROR on tampered digests and CINV2_ISOLATION_VIOLATION on scope mismatch", async () => {
    const intelBank = createEmptyIntelMemoryBank("allies", "britain", 0);
    const strategicBank = createEmptyStrategicMemoryBank("allies", "britain", 0);
    const wrongScopeBank = createEmptyStrategicMemoryBank("axis", "germany", 0);
    assert.equal(intelBank.ok && strategicBank.ok && wrongScopeBank.ok, true);

    const sealedIntel = sealMemoryEnvelope(intelBank.value, 0);
    const sealedStrategic = sealMemoryEnvelope(strategicBank.value, 0);
    const sealedWrongScope = sealMemoryEnvelope(wrongScopeBank.value, 0);
    assert.equal(sealedIntel.ok && sealedStrategic.ok && sealedWrongScope.ok, true);

    const envelopeCases = [
      {
        label: "tampered intel digest",
        memoryState: { intelEnvelope: { ...sealedIntel.value, payload_digest: "f".repeat(64) }, strategicEnvelope: null, priorTheaterPlans: {} },
        expectedCode: "MEMORY_ENVELOPE_ERROR"
      },
      {
        label: "tampered strategic digest",
        memoryState: { intelEnvelope: null, strategicEnvelope: { ...sealedStrategic.value, payload_digest: "f".repeat(64) }, priorTheaterPlans: {} },
        expectedCode: "MEMORY_ENVELOPE_ERROR"
      },
      {
        label: "cross-faction strategic scope mismatch",
        memoryState: { intelEnvelope: null, strategicEnvelope: sealedWrongScope.value, priorTheaterPlans: {} },
        expectedCode: "CINV2_ISOLATION_VIOLATION"
      }
    ];
    for (const envelopeCase of envelopeCases) {
      const transport = createMockEngineTransport();
      const outcome = await runMajorPowerTurn({
        matchId: "match_mem",
        matchSeed: DEFAULT_MATCH_SEED,
        config: createRuntimeConfig(),
        transport,
        providers: { mock_primary: createHappyPathMockProvider().adapter },
        memoryState: envelopeCase.memoryState
      });
      assert.equal(outcome.ok, false, envelopeCase.label);
      assert.equal(outcome.error.code, envelopeCase.expectedCode, envelopeCase.label);
      assert.equal(transport.isPoisoned, false, envelopeCase.label);
    }
  });
});

/** G-2, INV-1, INV-3 & INV-4: topology-generic turn lifecycle, Stage 2/3 order, and sightings sync. */
describe("Topology-generic turn lifecycle and Stage 2/3 invariants (G-2, INV-1, INV-3, INV-4)", () => {
  /** Verifies default 4-wave turn executes canonical Stage 2/3 order with delta handoff and pre-endTurn sightings sync. */
  test("executes default 4-wave cycle in canonical order with Stage2aDeltaSummary handoff and pre-endTurn sightings sync", async () => {
    const { adapter, seenRequests } = createHappyPathMockProvider();
    let fowCalls = 0;
    const transport = createMockEngineTransport({
      handlers: {
        getFowView() {
          fowCalls += 1;
          return {
            ok: true,
            value: createFowViewFixture(
              fowCalls >= 2
                ? {
                    spotted_ground_units: {
                      ger_arm_spotted: {
                        unit_id: "ger_arm_spotted",
                        unit_type_id: "armor_div",
                        owner_nation: { kind: "major", id: "germany" },
                        hex: { x: 6, y: 4 },
                        strength_bps: 9200,
                        entrenchment: 0
                      }
                    }
                  }
                : {}
            )
          };
        }
      }
    });

    const outcome = await runMajorPowerTurn({
      matchId: "match_4wave",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);

    const methods = transport.calls.map((entry) => entry.method);
    const beginIndex = methods.indexOf("beginStage2");
    const finishIndex = methods.indexOf("finishStage2");
    const endTurnIndex = methods.indexOf("endTurn");
    assert.equal(methods.filter((name) => name === "beginStage2").length, 1);
    assert.equal(methods.filter((name) => name === "finishStage2").length, 1);
    assert.equal(methods.slice(beginIndex + 1, finishIndex).includes("getFowView"), false);
    assert.equal(methods.slice(beginIndex, finishIndex).includes("getStage2DeltaSummary"), true);
    assert.equal(methods.slice(finishIndex + 1, endTurnIndex).includes("getFowView"), true);

    assert.deepEqual(
      seenRequests.filter((request) => request.correlation.stage_id === "stage_2b_command").map((request) => request.correlation.role_id),
      ["uk_civilian", "uk_hc"]
    );
    assert.deepEqual(
      transport.calls.filter((entry) => entry.method === "executeTheaterPlan").map((entry) => entry.payload.role_id),
      ["uk_east_cmd", "uk_west_cmd"]
    );

    const intelPrompt = seenRequests.find((request) => request.archetype === "intelligence_office");
    assert.ok(intelPrompt && intelPrompt.dynamicContext.includes("ger_inf_1"));

    const unsealedIntel = unsealMemoryEnvelope(outcome.value.updatedMemory.intelEnvelope, {
      side_id: "allies",
      major_power_id: "britain",
      bank_kind: "intel"
    });
    assert.equal(unsealedIntel.ok, true);
    assert.equal(unsealedIntel.value.sightings.some((entry) => entry.entity_id === "ger_inf_1"), true);
    assert.equal(unsealedIntel.value.sightings.some((entry) => entry.entity_id === "ger_arm_spotted"), true);
    assert.equal(
      unsealedIntel.value.analytical.strategic_intel_summary,
      "Enemy forces hold eastern river crossings."
    );

    const unsealedStrategic = unsealMemoryEnvelope(outcome.value.updatedMemory.strategicEnvelope, {
      side_id: "allies",
      major_power_id: "britain",
      bank_kind: "strategic"
    });
    assert.equal(unsealedStrategic.ok, true);
    const noteTopics = unsealedStrategic.value.strategic_notes.map((note) => note.topic);
    assert.equal(noteTopics.includes("armor_research"), true);
    assert.equal(noteTopics.includes("western_defense"), true);
    assert.equal(
      unsealedStrategic.value.active_standing_directives.national_intent,
      "Hold forward approaches and conserve reserves."
    );
    assert.ok(outcome.value.staffDispatches.length >= 5);
  });

  /** Verifies sparse REV-092, zero-strategic-wave, multi-wave strategic ordering, and fallbackOnly topologies. */
  test("executes sparse REV-092, zero-strategic-wave, multi-wave strategic ordering, and fallbackOnly topologies", async () => {
    const topologyCases = [
      { label: "sparse REV-092", variant: "sparse", fallbackOnly: false },
      { label: "zero strategic waves", variant: "zero_strategic", fallbackOnly: false },
      { label: "multi-wave strategic", variant: "multi_wave_strategic", fallbackOnly: false },
      { label: "fallbackOnly mode", variant: "default", fallbackOnly: true }
    ];
    for (const topologyCase of topologyCases) {
      const transport = createMockEngineTransport({ topologyVariant: topologyCase.variant });
      const mockProvider = createHappyPathMockProvider();
      const outcome = await runMajorPowerTurn({
        matchId: `match_${topologyCase.variant}`,
        matchSeed: DEFAULT_MATCH_SEED,
        config: createRuntimeConfig(topologyCase.fallbackOnly ? { powerProviderMap: {} } : {}),
        transport,
        providers: topologyCase.fallbackOnly ? {} : { mock_primary: mockProvider.adapter },
        fallbackOnly: topologyCase.fallbackOnly
      });
      assert.equal(outcome.ok, true, topologyCase.label);
      const methods = transport.calls.map((entry) => entry.method);
      assert.equal(methods.filter((name) => name === "beginStage2").length, 1, topologyCase.label);
      assert.equal(methods.filter((name) => name === "finishStage2").length, 1, topologyCase.label);
      assert.equal(outcome.value.fallbackSummary.fallbackRoleSeats, 0, topologyCase.label);
      assert.equal(outcome.value.fallbackSummary.fallbackRate, 0, topologyCase.label);
      assert.equal(outcome.value.fallbackSummary.benchmarkInvalidated, false, topologyCase.label);
      if (topologyCase.variant === "multi_wave_strategic") {
        const strategicRoles = mockProvider.seenRequests
          .filter((request) => request.correlation.stage_id.startsWith("stage_2"))
          .map((request) => request.correlation.role_id);
        assert.deepEqual(strategicRoles, ["uk_intel", "uk_civilian", "uk_hc"]);
        const beginIndex = methods.indexOf("beginStage2");
        const finishIndex = methods.indexOf("finishStage2");
        assert.equal(methods.slice(beginIndex + 1, finishIndex).includes("getStage2DeltaSummary"), true);
      }
      if (topologyCase.fallbackOnly) {
        assert.ok(outcome.value.fallbackSummary.byCause.fallback_only_mode > 0, topologyCase.label);
      }
    }
  });

  /** Verifies Turn-2 sparse REV-092 carries forward prior standingDirectives into Stage 3 with zero fallback. */
  test("carries forward prior strategicEnvelope standingDirectives on Turn-2 sparse REV-092 without fallback", async () => {
    const emptyStrategic = createEmptyStrategicMemoryBank("allies", "britain", 1);
    assert.equal(emptyStrategic.ok, true);
    const updatedStrategic = applyStrategicMemoryUpdate(emptyStrategic.value, {
      side_id: "allies",
      major_power_id: "britain",
      turn: 1,
      standingDirectives: {
        side_id: "allies",
        major_power_id: "britain",
        turn: 1,
        source: "high_command",
        fallback_reason: null,
        national_intent: "CARRIED_FORWARD_DIRECTIVE_TOKEN",
        theater_directives: [
          {
            theater_command_id: "theater_west",
            posture_guidance: "defensive",
            priority: 5,
            objectives_summary: "Hold western perimeter.",
            constraints: []
          }
        ]
      }
    });
    assert.equal(updatedStrategic.ok, true);
    const sealedStrategic = sealMemoryEnvelope(updatedStrategic.value, 1);
    assert.equal(sealedStrategic.ok, true);

    const { adapter, seenRequests } = createHappyPathMockProvider();
    const outcome = await runMajorPowerTurn({
      matchId: "match_sparse_carry",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: createMockEngineTransport({ topologyVariant: "sparse", initialTurn: 2 }),
      providers: { mock_primary: adapter },
      memoryState: { intelEnvelope: null, strategicEnvelope: sealedStrategic.value, priorTheaterPlans: {} }
    });
    assert.equal(outcome.ok, true);
    assert.equal(outcome.value.fallbackSummary.fallbackRoleSeats, 0);
    const stage3Prompt = seenRequests.find((request) => request.correlation.stage_id === "stage_3_ops");
    assert.ok(stage3Prompt && stage3Prompt.dynamicContext.includes("CARRIED_FORWARD_DIRECTIVE_TOKEN"));
  });

  /** Verifies intelligence_office executes before action-emitting seats inside a combined strategic wave. */
  test("runs read-only intelligence_office before action-emitting seats within the same strategic wave", async () => {
    const { adapter, seenRequests } = createHappyPathMockProvider();
    const outcome = await runMajorPowerTurn({
      matchId: "match_same_wave",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: createMockEngineTransport({ topologyVariant: "same_wave_strategic" }),
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);
    const strategicRoles = seenRequests
      .filter((request) => request.correlation.stage_id === "stage_2_combined")
      .map((request) => request.correlation.role_id);
    assert.deepEqual(strategicRoles, ["uk_intel", "uk_civilian", "uk_hc"]);
  });
});

/** G-2, INV-1 & INV-3: Stage 2 batch pre-validation, partial degradation, Stage 3 subtree fallback, and FallbackPolicy. */
describe("Stage 2 pre-validation, partial degradation, and FallbackPolicy (G-2, INV-1, INV-3)", () => {
  /** Verifies read-only batch pre-validation runs zero applyAction calls before retry and degrades trailing conflicts cleanly. */
  test("pre-validates entire Stage 2 batch before applyAction, keeps staticPrefix identical on retry, and isolates trailing applyAction text", async () => {
    const civilianAttempts = [];
    const highCommandPrompts = [];
    const { adapter } = createHappyPathMockProvider({
      onRequest(request) {
        if (request.archetype === "high_command") {
          highCommandPrompts.push(request.dynamicContext);
          return undefined;
        }
        if (request.archetype !== "civilian_leadership") {
          return undefined;
        }
        civilianAttempts.push({ staticPrefix: request.staticPrefix, dynamicContext: request.dynamicContext });
        return {
          ok: true,
          value: createLlmResponse(
            createRoleJsonPayload("civilian_leadership", {
              strategic_actions: [
                { domain: "economy", action: { kind: "invest_research", tech_track_id: "armor", ic_spend: 30 } },
                { domain: "economy", action: { kind: "invest_research", tech_track_id: "armor", ic_spend: 20 } }
              ]
            })
          )
        };
      }
    });

    let validateCalls = 0;
    let applyCalls = 0;
    const transport = createMockEngineTransport({
      handlers: {
        validateAction() {
          validateCalls += 1;
          if (validateCalls === 2) {
            return {
              ok: true,
              value: { valid: false, validationError: { code: "INSUFFICIENT_RESOURCES", message: "Not enough IC." } }
            };
          }
          return { ok: true, value: { valid: true } };
        },
        applyAction() {
          applyCalls += 1;
          if (applyCalls === 2) {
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
          return { ok: true, value: { events: [], combat_reports: [], visibility_expanded: false, state_hash: SAMPLE_STATE_HASH } };
        }
      }
    });

    const outcome = await runMajorPowerTurn({
      matchId: "match_stage2_phase",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport,
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);
    assert.equal(civilianAttempts.length, 2);
    assert.equal(civilianAttempts[0].staticPrefix, civilianAttempts[1].staticPrefix);
    assert.equal(civilianAttempts[1].dynamicContext.includes("INSUFFICIENT_RESOURCES"), true);

    const stage2ActionMethods = transport.calls
      .filter((entry) => entry.method === "validateAction" || entry.method === "applyAction")
      .map((entry) => entry.method);
    assert.deepEqual(stage2ActionMethods.slice(0, 6), [
      "validateAction",
      "validateAction",
      "validateAction",
      "validateAction",
      "applyAction",
      "applyAction"
    ]);
    assert.equal(outcome.value.committedStage2Actions.length, 2);
    assert.equal(outcome.value.committedStage2Actions[0].action.ic_spend, 30);
    assert.equal(outcome.value.committedStage2Actions[1].action.kind, "reinforce_ground_unit");
    assertNoSecretLeaked("Stage 2 prompts and telemetry", JSON.stringify({ civilianAttempts, highCommandPrompts, telemetry: outcome.value.roleTelemetry }), [
      "RAW_WORLDSTATE_CONFLICT_CANARY_9911"
    ]);
  });

  /** Verifies intelligence_office failure discards only analytical delta while retaining sightings and Stage 3 LLMs. */
  test("degrades intelligence_office failure non-fatally while preserving Layer 1 sightings and Stage 3 LLMs", async () => {
    const seenRequests = [];
    const adapter = createHappyPathMockProvider({
      onRequest(request) {
        seenRequests.push(request);
        if (request.archetype === "intelligence_office") {
          return { ok: true, value: createLlmResponse("{not-valid-json") };
        }
        return undefined;
      }
    }).adapter;

    const outcome = await runMajorPowerTurn({
      matchId: "match_intel_degrade",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { maxSemanticRetries: 0 } }),
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);
    assert.equal(seenRequests.some((request) => request.correlation.stage_id === "stage_3_ops"), true);
    const intelBank = unsealMemoryEnvelope(outcome.value.updatedMemory.intelEnvelope, {
      side_id: "allies",
      major_power_id: "britain",
      bank_kind: "intel"
    });
    assert.equal(intelBank.ok, true);
    assert.ok(intelBank.value.sightings.length >= 1);
    assert.equal(intelBank.value.analytical.strategic_intel_summary, "");
  });

  /** Verifies high_command exhaustion discards uncommitted deltas, pre-validates additionalStage2Actions, and bypasses Stage 3 LLMs. */
  test("bypasses Stage 3 LLMs on high_command exhaustion while discarding uncommitted deltas and validating fallback actions", async () => {
    const seenRequests = [];
    const adapter = createHappyPathMockProvider({
      onRequest(request) {
        seenRequests.push(request);
        if (request.archetype === "high_command") {
          return { ok: true, value: createLlmResponse("{not-valid-json") };
        }
        return undefined;
      }
    }).adapter;
    const invalidFallbackAction = { domain: "economy", action: { kind: "invest_research", tech_track_id: "armor", ic_spend: 999 } };
    const validFallbackAction = { domain: "economy", action: { kind: "invest_research", tech_track_id: "armor", ic_spend: 10 } };
    const fallbackPolicy = {
      policyId: "strategic_extra_action_policy",
      theaterFallbackMode: "hold",
      async resolveStrategicFallback(input) {
        const base = await createDefaultFallbackPolicy("hold").resolveStrategicFallback(input);
        return {
          ok: true,
          value: { ...base.value, additionalStage2Actions: [invalidFallbackAction, validFallbackAction] }
        };
      },
      resolveTheaterFallbackPlan(input) {
        return createDefaultFallbackPolicy("hold").resolveTheaterFallbackPlan(input);
      }
    };
    const transport = createMockEngineTransport({
      handlers: {
        validateAction(action) {
          if (action.action.ic_spend === 999) {
            return {
              ok: true,
              value: { valid: false, validationError: { code: "INSUFFICIENT_RESOURCES", message: "Too expensive." } }
            };
          }
          return { ok: true, value: { valid: true } };
        }
      }
    });

    const outcome = await runMajorPowerTurn({
      matchId: "match_hc_fallback",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { maxSemanticRetries: 0 } }),
      transport,
      providers: { mock_primary: adapter },
      fallbackPolicy
    });
    assert.equal(outcome.ok, true);
    assert.equal(seenRequests.some((request) => request.correlation.stage_id === "stage_3_ops"), false);

    const validatedSpends = transport.calls
      .filter((entry) => entry.method === "validateAction")
      .map((entry) => entry.payload.action.ic_spend);
    const appliedSpends = transport.calls
      .filter((entry) => entry.method === "applyAction")
      .map((entry) => entry.payload.action.ic_spend);
    assert.equal(validatedSpends.includes(999), true);
    assert.equal(validatedSpends.includes(10), true);
    assert.equal(appliedSpends.includes(999), false);
    assert.equal(appliedSpends.includes(10), true);

    const committedSpends = outcome.value.committedStage2Actions.map((action) => action.action.ic_spend);
    assert.deepEqual(committedSpends, [30, 10]);

    const intelBank = unsealMemoryEnvelope(outcome.value.updatedMemory.intelEnvelope, {
      side_id: "allies",
      major_power_id: "britain",
      bank_kind: "intel"
    });
    assert.equal(intelBank.ok, true);
    assert.equal(intelBank.value.analytical.strategic_intel_summary, "");

    const strategicBank = unsealMemoryEnvelope(outcome.value.updatedMemory.strategicEnvelope, {
      side_id: "allies",
      major_power_id: "britain",
      bank_kind: "strategic"
    });
    assert.equal(strategicBank.ok, true);
    assert.equal(
      strategicBank.value.strategic_notes.some((note) => note.topic === "armor_research"),
      false
    );
  });

  /** Verifies Stage 3 subtree validation error falls back only the offending theater while sibling executes its LLM plan. */
  test("falls back only a theater with stage3_subtree_invalid while sibling theater executes its valid LLM plan", async () => {
    const adapter = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.stage_id === "stage_3_ops" && request.correlation.role_id === "uk_west_cmd") {
          return {
            ok: true,
            value: createLlmResponse(
              createRoleJsonPayload("theater_operational", {
                plan_bundle: {
                  operational: {
                    major_power_id: "britain",
                    theater_command_id: "theater_west",
                    role_id: "uk_west_cmd",
                    turn: 1,
                    posture: "balanced",
                    objectives: [{ kind: "hold_hex", target_hex: { x: 2, y: 2 }, priority: 5, entrench: true, assigned_units: ["uk_inf_east"] }],
                    notes: "Wrong-subtree unit."
                  },
                  air: null,
                  naval: null
                }
              })
            )
          };
        }
        return undefined;
      }
    }).adapter;

    const transport = createMockEngineTransport();
    const outcome = await runMajorPowerTurn({
      matchId: "match_stage3_subtree",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { maxSemanticRetries: 0 } }),
      transport,
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);
    assert.equal(outcome.value.fallbackSummary.byCause.stage3_subtree_invalid, 1);
    const executeCalls = transport.calls.filter((entry) => entry.method === "executeTheaterPlan");
    assert.equal(executeCalls.find((entry) => entry.payload.theater_command_id === "theater_west").payload.plan, null);
    assert.notEqual(executeCalls.find((entry) => entry.payload.theater_command_id === "theater_east").payload.plan, null);
  });

  /** Verifies default hold/repeat_prior_plan policies, config.fallbackMode, and Cut 13 generated_plan precedence. */
  test("supports default hold and repeat_prior_plan policies plus Cut 13 generated_plan FallbackPolicy precedence", async () => {
    const generatedPlanBundle = JSON.parse(createRoleJsonPayload("theater_operational")).plan_bundle;
    const repeatTransport = createMockEngineTransport();
    const repeatOutcome = await runMajorPowerTurn({
      matchId: "match_repeat_cfg",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ fallbackMode: "repeat_prior_plan", powerProviderMap: {} }),
      transport: repeatTransport,
      providers: {},
      memoryState: { intelEnvelope: null, strategicEnvelope: null, priorTheaterPlans: { theater_west: generatedPlanBundle } },
      fallbackOnly: true
    });
    assert.equal(repeatOutcome.ok, true);
    const repeatWestCall = repeatTransport.calls.find(
      (entry) => entry.method === "executeTheaterPlan" && entry.payload.theater_command_id === "theater_west"
    );
    assert.equal(repeatWestCall.payload.fallback_mode, "repeat_prior_plan");
    assert.deepEqual(repeatWestCall.payload.prior_plan, generatedPlanBundle);

    const customFallbackPolicy = {
      policyId: "cut13_generated_plan_policy",
      theaterFallbackMode: "repeat_prior_plan",
      resolveStrategicFallback(input) {
        return createDefaultFallbackPolicy("repeat_prior_plan").resolveStrategicFallback(input);
      },
      async resolveTheaterFallbackPlan(input) {
        if (input.theaterCommandId === "theater_west") {
          return { ok: true, value: { kind: "generated_plan", plan: generatedPlanBundle } };
        }
        return { ok: true, value: { kind: "policy_mode", plan: null, fallbackMode: "repeat_prior_plan", priorPlan: input.priorPlan } };
      }
    };
    const customTransport = createMockEngineTransport();
    const customOutcome = await runMajorPowerTurn({
      matchId: "match_fallback_union",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ fallbackMode: "hold", powerProviderMap: {} }),
      transport: customTransport,
      providers: {},
      fallbackPolicy: customFallbackPolicy,
      fallbackOnly: true
    });
    assert.equal(customOutcome.ok, true);
    const westExec = customTransport.calls.find(
      (entry) => entry.method === "executeTheaterPlan" && entry.payload.theater_command_id === "theater_west"
    );
    const eastExec = customTransport.calls.find(
      (entry) => entry.method === "executeTheaterPlan" && entry.payload.theater_command_id === "theater_east"
    );
    assert.notEqual(westExec.payload.plan, null);
    assert.equal(eastExec.payload.plan, null);
    assert.equal(eastExec.payload.fallback_mode, "repeat_prior_plan");
    assert.ok(customOutcome.value.updatedMemory.priorTheaterPlans.theater_west !== undefined);
  });
});

/** Code Critic regressions: Stage 3 header hallucination, Stage 1 slice errors, short-key scrubbing, and dispatch prose. */
describe("Coordinator lifecycle Code Critic regressions (CODE-003, CODE-012, CODE-013, CODE-027)", () => {
  /** CODE-003: Verifies Stage 3 foreign side/power hallucination retries semantically and falls back without poisoning. */
  test("routes Stage 3 foreign side_id and major_power_id hallucinations to semantic retry and single-theater fallback without poisoning", async () => {
    let westStage3Attempts = 0;
    const { adapter } = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.stage_id === "stage_3_ops" && request.correlation.role_id === "uk_west_cmd") {
          westStage3Attempts += 1;
          return {
            ok: true,
            value: createLlmResponse(
              createRoleJsonPayload("theater_operational", {
                side_id: "axis",
                major_power_id: "germany"
              })
            )
          };
        }
        return undefined;
      }
    });
    const transport = createMockEngineTransport();
    const outcome = await runMajorPowerTurn({
      matchId: "match_stage3_hallucinated_scope",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { maxSemanticRetries: 1 } }),
      transport,
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);
    assert.equal(transport.isPoisoned, false);
    assert.equal(westStage3Attempts, 2);
    const executeCalls = transport.calls.filter((entry) => entry.method === "executeTheaterPlan");
    assert.equal(
      executeCalls.find((entry) => entry.payload.theater_command_id === "theater_west").payload.plan,
      null
    );
    assert.notEqual(
      executeCalls.find((entry) => entry.payload.theater_command_id === "theater_east").payload.plan,
      null
    );
  });

  /** CODE-012: Verifies Stage 1 getTheaterFowSlice transport failure fails closed instead of falling back to turnStartFow. */
  test("fails closed when Stage 1 getTheaterFowSlice returns a transport error while valid slices succeed", async () => {
    let stageOneSliceFailed = false;
    const baseTransport = createMockEngineTransport();
    const wrappedFailingTransport = {
      ...baseTransport,
      getTheaterFowSlice(majorPowerId, theaterCommandId, sideId, aoMarginHexes) {
        if (!stageOneSliceFailed) {
          stageOneSliceFailed = true;
          return Promise.resolve({
            ok: false,
            error: {
              code: "ENGINE_PROCESS_CRASHED",
              message: "Engine host terminated during Stage 1 theater slice.",
              retryable: false
            }
          });
        }
        return baseTransport.getTheaterFowSlice(majorPowerId, theaterCommandId, sideId, aoMarginHexes);
      }
    };
    const failureOutcome = await runMajorPowerTurn({
      matchId: "match_stage1_slice_err",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: wrappedFailingTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(failureOutcome.ok, false);
    assert.equal(failureOutcome.error.code, "ENGINE_PROCESS_CRASHED");
    assert.equal(
      baseTransport.calls.some((entry) => entry.method === "beginStage2"),
      false
    );

    const healthyOutcome = await runMajorPowerTurn({
      matchId: "match_stage1_slice_ok",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: createMockEngineTransport(),
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(healthyOutcome.ok, true);
    assert.equal(healthyOutcome.value.fallbackSummary.fallbackRoleSeats, 0);
  });

  /** CODE-013: Verifies short apiKeys ("uk", "or") scrub narratives without corrupting protocol IDs or TurnActions. */
  test("preserves validated protocol IDs and TurnAction fields while scrubbing narrative strings for short apiKeys", async () => {
    for (const shortApiKey of ["or", "uk"]) {
      const { adapter } = createHappyPathMockProvider({
        onRequest(request) {
          if (request.archetype === "high_command") {
            return {
              ok: true,
              value: createLlmResponse(
                createRoleJsonPayload("high_command", {
                  strategic_notes: [
                    { topic: "western_defense", priority: 5, summary: "Guard uk depot or forward railhead." }
                  ]
                })
              )
            };
          }
          return undefined;
        }
      });
      const transport = createMockEngineTransport();
      const outcome = await runMajorPowerTurn({
        matchId: `match_short_key_${shortApiKey}`,
        matchSeed: DEFAULT_MATCH_SEED,
        config: createRuntimeConfig({
          providers: {
            mock_primary: {
              providerId: "mock_primary",
              kind: "mock",
              baseUrl: "https://mock.openhex.invalid/v1",
              defaultModel: "mock-staff-model",
              apiKey: shortApiKey
            }
          }
        }),
        transport,
        providers: { mock_primary: adapter }
      });
      assert.equal(outcome.ok, true, shortApiKey);

      const appliedActions = transport.calls
        .filter((entry) => entry.method === "applyAction")
        .map((entry) => entry.payload);
      assert.equal(
        appliedActions.some(
          (action) => action.action.kind === "invest_research" && action.action.tech_track_id === "armor"
        ),
        true,
        shortApiKey
      );
      assert.equal(
        appliedActions.some(
          (action) => action.action.kind === "reinforce_ground_unit" && action.action.unit_id === "uk_inf_1"
        ),
        true,
        shortApiKey
      );

      const westPlanCall = transport.calls.find(
        (entry) => entry.method === "executeTheaterPlan" && entry.payload.theater_command_id === "theater_west"
      );
      assert.ok(westPlanCall && westPlanCall.payload.plan !== null, shortApiKey);
      assert.equal(westPlanCall.payload.plan.operational.major_power_id, "britain", shortApiKey);
      assert.equal(westPlanCall.payload.plan.operational.role_id, "uk_west_cmd", shortApiKey);
      assert.deepEqual(westPlanCall.payload.plan.operational.objectives[0].assigned_units, ["uk_inf_1"], shortApiKey);

      const highCommandDispatch = outcome.value.staffDispatches.find(
        (entry) => entry.kind === "stage2_strategic" && entry.archetype === "high_command"
      );
      assert.ok(highCommandDispatch, shortApiKey);
      const scrubbedNote = highCommandDispatch.strategicNotes.find((note) => note.topic === "western_defense");
      assert.ok(scrubbedNote && scrubbedNote.summary.includes("[REDACTED]"), shortApiKey);
    }
  });

  /** CODE-027: Verifies Stage 1 and Stage 3 redactedSummary use plain language instead of raw IDs or enum tokens. */
  test("formats Stage 1 and Stage 3 StaffDispatchEntry.redactedSummary in plain language without raw IDs or enum tokens", async () => {
    const { adapter } = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.stage_id === "stage_1_report" && request.correlation.role_id === "uk_west_cmd") {
          return {
            ok: true,
            value: createLlmResponse(
              createRoleJsonPayload("stage1_report", {
                sector_status: "pressured",
                frontline_assessment: "Western approaches are heavily contested."
              })
            )
          };
        }
        return undefined;
      }
    });
    const outcome = await runMajorPowerTurn({
      matchId: "match_plain_dispatches",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: createMockEngineTransport(),
      providers: { mock_primary: adapter }
    });
    assert.equal(outcome.ok, true);

    const stage1Dispatches = outcome.value.staffDispatches.filter((entry) => entry.kind === "stage1_report");
    const stage3Dispatches = outcome.value.staffDispatches.filter((entry) => entry.kind === "stage3_operational");
    assert.equal(stage1Dispatches.length, 2);
    assert.equal(stage3Dispatches.length, 2);

    for (const dispatch of [...stage1Dispatches, ...stage3Dispatches]) {
      assert.ok(dispatch.redactedSummary.trim().length > 0);
      assert.equal(dispatch.redactedSummary.includes("theater_west"), false, dispatch.redactedSummary);
      assert.equal(dispatch.redactedSummary.includes("theater_east"), false, dispatch.redactedSummary);
    }
    const westStage1 = stage1Dispatches.find((entry) => entry.theaterCommandId === "theater_west");
    assert.ok(westStage1);
    assert.equal(/\([a-z_]+\)/.test(westStage1.redactedSummary), false, westStage1.redactedSummary);
    assert.equal(westStage1.redactedSummary.includes("Western approaches are heavily contested."), true);
  });
});

/** Repair Round 2 regressions (G-2, INV-1, INV-3): Stage 1 MATCH_ENDED short-circuit and Stage 3 $.theater_slice CINV-2 isolation. */
describe("Coordinator lifecycle Repair Round 2 regressions (CODE-002, CODE-018)", () => {
  /** CODE-002: Verifies Stage 1 getTheaterFowSlice MATCH_ENDED skips beginStage2, finishStage2, and endTurn cleanly. */
  test("short-circuits before beginStage2, finishStage2, and endTurn when Stage 1 getTheaterFowSlice returns MATCH_ENDED", async () => {
    const matchEndedTransport = createMockEngineTransport({
      handlers: {
        getTheaterFowSlice() {
          return {
            ok: false,
            error: {
              code: "ENGINE_TRANSPORT_ERROR",
              causeCode: "FOW_ERROR",
              fowErrorCode: "MATCH_ENDED",
              message: "Match already ended.",
              retryable: false
            }
          };
        }
      }
    });
    const outcome = await runMajorPowerTurn({
      matchId: "match_stage1_ended",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: matchEndedTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(outcome.ok, true);
    assert.equal(outcome.value.matchEnded, true);
    assert.equal(outcome.value.endTurnResult, null);

    const beginStage2Calls = matchEndedTransport.calls.filter(
      (entry) => entry.method === "beginStage2"
    ).length;
    const finishStage2Calls = matchEndedTransport.calls.filter(
      (entry) => entry.method === "finishStage2"
    ).length;
    const endTurnCalls = matchEndedTransport.calls.filter(
      (entry) => entry.method === "endTurn"
    ).length;
    assert.equal(beginStage2Calls, 0);
    assert.equal(finishStage2Calls, 0);
    assert.equal(endTurnCalls, 0);

    const healthyTransport = createMockEngineTransport();
    const healthyOutcome = await runMajorPowerTurn({
      matchId: "match_stage1_healthy",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig(),
      transport: healthyTransport,
      providers: { mock_primary: createHappyPathMockProvider().adapter }
    });
    assert.equal(healthyOutcome.ok, true);
    assert.equal(healthyOutcome.value.matchEnded, false);
    assert.equal(
      healthyTransport.calls.filter((entry) => entry.method === "beginStage2").length,
      1
    );
  });

  /** CODE-018: Verifies Stage 3 $.theater_slice CINV-2 violation fails closed without semantic retry while LLM header hallucinations still retry. */
  test("fails closed on Stage 3 $.theater_slice CINV-2 violation on first attempt while retrying LLM header hallucinations", async () => {
    let stage3ProviderCalls = 0;
    let stage3ResponseEmitted = false;
    let postResponseNodeReads = 0;
    let triggerParityMismatch = false;
    let sliceFetchCount = 0;

    const baseTransport = createMockEngineTransport({ topologyVariant: "sparse" });
    const parityFaultTransport = {
      ...baseTransport,
      async getTheaterFowSlice(majorPowerId, theaterCommandId, sideId, aoMarginHexes) {
        sliceFetchCount += 1;
        const sliceResult = await baseTransport.getTheaterFowSlice(
          majorPowerId,
          theaterCommandId,
          sideId,
          aoMarginHexes
        );
        if (sliceFetchCount === 2 && sliceResult.ok) {
          const instrumentedSlice = { ...sliceResult.value };
          Object.defineProperty(instrumentedSlice, "theater_node_id", {
            enumerable: true,
            configurable: true,
            get() {
              if (stage3ResponseEmitted) {
                postResponseNodeReads += 1;
                if (postResponseNodeReads === 2) {
                  triggerParityMismatch = true;
                }
              }
              return theaterCommandId;
            }
          });
          Object.defineProperty(instrumentedSlice, "viewing_side", {
            enumerable: true,
            configurable: true,
            get() {
              if (triggerParityMismatch) {
                triggerParityMismatch = false;
                return "axis";
              }
              return "allies";
            }
          });
          return { ok: true, value: instrumentedSlice };
        }
        return sliceResult;
      }
    };

    const { adapter: parityAdapter } = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.stage_id === "stage_3_ops") {
          stage3ProviderCalls += 1;
          stage3ResponseEmitted = true;
          postResponseNodeReads = 0;
          return { ok: true, value: createLlmResponse(createRoleJsonPayload("theater_operational")) };
        }
        return undefined;
      }
    });

    const parityOutcome = await runMajorPowerTurn({
      matchId: "match_stage3_theater_slice_cinv2",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { maxSemanticRetries: 1 } }),
      transport: parityFaultTransport,
      providers: { mock_primary: parityAdapter }
    });
    assert.equal(parityOutcome.ok, false);
    assert.equal(parityOutcome.error.code, "CINV2_ISOLATION_VIOLATION");
    assert.equal(stage3ProviderCalls, 1);

    let neighborStage3Calls = 0;
    const { adapter: neighborAdapter } = createHappyPathMockProvider({
      onRequest(request) {
        if (request.correlation.stage_id === "stage_3_ops") {
          neighborStage3Calls += 1;
          if (neighborStage3Calls === 1) {
            return {
              ok: true,
              value: createLlmResponse(
                createRoleJsonPayload("theater_operational", {
                  side_id: "axis",
                  major_power_id: "germany"
                })
              )
            };
          }
          return { ok: true, value: createLlmResponse(createRoleJsonPayload("theater_operational")) };
        }
        return undefined;
      }
    });
    const neighborOutcome = await runMajorPowerTurn({
      matchId: "match_stage3_header_retry_neighbor",
      matchSeed: DEFAULT_MATCH_SEED,
      config: createRuntimeConfig({ limits: { maxSemanticRetries: 1 } }),
      transport: createMockEngineTransport({ topologyVariant: "sparse" }),
      providers: { mock_primary: neighborAdapter }
    });
    assert.equal(neighborOutcome.ok, true);
    assert.equal(neighborStage3Calls, 2);
    assert.equal(neighborOutcome.value.fallbackSummary.fallbackRoleSeats, 0);
  });
});
