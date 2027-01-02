/**
 * Set-up of the tests with a language-model staff: the orchestrator connected to the small match
 * of `bridge_fixtures.js`, and a model provider with canned replies.
 */

import {
  createDefaultFallbackPolicy,
  createMockProviderAdapter,
  createWasmEngineTransport,
  runMajorPowerTurn
} from "@open-hex/llm-orchestrator";
import { createStandardAiFallbackPolicy } from "@open-hex/wasm-bridge/fallback-policy";
import { createRuntimeConfig } from "../../llm-orchestrator/tests/config_fixtures.js";
import {
  createLlmResponse,
  createRoleJsonPayload
} from "../../llm-orchestrator/tests/coordinator_fixtures.js";
import { RESEARCH_ORDER, START_REQUEST, unwrap } from "./bridge_fixtures.js";

/** Answer of a language-model provider that refuses a call for good. */
export const MODEL_FAILURE = {
  ok: false,
  error: { code: "PROVIDER_TERMINAL_ERROR", message: "The model is gone.", retryable: false }
};

/** Connects the orchestrator and the ready policy to the match over a new transport module. */
export async function connectStaff(runtime, restoreMatch) {
  const transportModule = runtime.createTransportModule();
  const transport = unwrap(
    await createWasmEngineTransport({
      wasmModule: transportModule,
      async restoreSession(freshTransport) {
        await restoreMatch();
        return await freshTransport.getStateSummary();
      }
    })
  );
  const fallbackPolicy = createStandardAiFallbackPolicy({
    transportModule,
    trivialPolicy: createDefaultFallbackPolicy("hold")
  });
  return { transport, fallbackPolicy };
}

/** Builds the fields by which a canned reply of each role differs from the shared fixtures. */
function repliesForMiniScenario(scope, theaterCommandId) {
  const { side_id: _sideId, ...planScope } = scope;
  return {
    theater_staff_report: { theater_command_id: theaterCommandId },
    intelligence_office_output: { estimated_whereabouts: [], sector_briefs: [] },
    civilian_leadership_output: { strategic_actions: [RESEARCH_ORDER] },
    high_command_output: {
      strategic_actions: [],
      standing_directives: {
        national_intent: "Hold the line.",
        theater_directives: [
          {
            theater_command_id: theaterCommandId,
            posture_guidance: "defensive",
            priority: 5,
            objectives_summary: "Hold.",
            constraints: []
          }
        ]
      }
    },
    theater_operational_output: {
      theater_command_id: theaterCommandId,
      plan_bundle: {
        operational: {
          ...planScope,
          theater_command_id: theaterCommandId,
          posture: "defensive",
          objectives: [],
          notes: "Hold."
        },
        air: null,
        naval: null
      }
    }
  };
}

/** Answers a model call with a valid reply; only Britain's civilian leadership gives an order. */
function replyAsStaff({ correlation, schemaName }) {
  const isGermany = correlation.major_power_id === "germany";
  const scope = {
    side_id: isGermany ? "axis" : "allies",
    major_power_id: correlation.major_power_id,
    role_id: correlation.role_id,
    turn: correlation.turn_seq
  };
  const replies = repliesForMiniScenario(scope, isGermany ? "ger_theater_west" : "uk_theater_west");
  return createLlmResponse(
    createRoleJsonPayload(schemaName.replace("_output", ""), { ...scope, ...replies[schemaName] })
  );
}

/**
 * Plays the active power's turn with a language-model staff. `onModelCall` may answer a call in
 * the staff's place.
 */
export function runStaffTurn(staff, { onModelCall, ...turnOptions } = {}) {
  const provider = createMockProviderAdapter(
    async (request) =>
      (await onModelCall?.(request)) ?? { ok: true, value: replyAsStaff(request) },
    { providerId: "mock_primary" }
  );
  return runMajorPowerTurn({
    matchId: START_REQUEST.match_id,
    matchSeed: START_REQUEST.match_seed,
    config: createRuntimeConfig({
      powerProviderMap: { uk: "mock_primary", germany: "mock_primary" }
    }),
    providers: { mock_primary: provider },
    ...staff,
    ...turnOptions
  });
}
