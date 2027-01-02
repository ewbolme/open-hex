/**
 * Shared set-up of the tests of `@open-hex/wasm-bridge`: a small scenario with a match on it, a
 * view of the boundary to the raw module, and a language-model staff with canned replies.
 */

import assert from "node:assert/strict";
import { setImmediate } from "node:timers/promises";
import {
  createDefaultFallbackPolicy,
  createMockProviderAdapter,
  createWasmEngineTransport,
  runMajorPowerTurn
} from "@open-hex/llm-orchestrator";
import { packScenarioDirToOpenHexBytes } from "@open-hex/llm-orchestrator/node";
import { createStandardAiFallbackPolicy } from "@open-hex/wasm-bridge/fallback-policy";
import { createRuntimeConfig } from "../../llm-orchestrator/tests/config_fixtures.js";
import {
  createLlmResponse,
  createRoleJsonPayload
} from "../../llm-orchestrator/tests/coordinator_fixtures.js";
import { writeMinimalLandScenarioDirectory } from "../../llm-orchestrator/tests/scenario_fixtures.js";
import { createTemporaryDirectory } from "../../llm-orchestrator/tests/test_env_helpers.js";
import { loadNodeRawModule } from "../dist/node_loader.js";
import { createBridgeRuntime } from "../dist/runtime.js";

/** Start of a match in which both sides of the small scenario are played here. */
export const START_REQUEST = {
  match_seed: "0000000000000793",
  local_sides: ["allies", "axis"],
  match_id: "wasm-bridge-test"
};

/** Load of a save with the same local sides. */
export const LOAD_REQUEST = { local_sides: START_REQUEST.local_sides };

/** A legal order of Britain in the strategic stage. */
export const RESEARCH_ORDER = {
  domain: "economy",
  action: { kind: "invest_research", tech_track_id: "armor", ic_spend: 5 }
};

/** Answer of a language-model provider that refuses a call for good. */
export const MODEL_FAILURE = {
  ok: false,
  error: { code: "PROVIDER_TERMINAL_ERROR", message: "The model is gone.", retryable: false }
};

/** The `.openhex` archive of the small land scenario of the orchestrator's tests. */
export const MINI_ARCHIVE = await packMiniScenario();

/** Writes the small scenario into a temporary directory and packs it. */
async function packMiniScenario() {
  const temporary = createTemporaryDirectory("wasm-bridge-scenario");
  try {
    return unwrap(
      await packScenarioDirToOpenHexBytes(writeMinimalLandScenarioDirectory(temporary.directoryPath))
    );
  } finally {
    temporary.cleanup();
  }
}

/** Returns the value of an orchestrator result that must be a success. */
export function unwrap(result) {
  assert.equal(result.ok, true, JSON.stringify(result.error));
  return result.value;
}

/** Copies the three getters of a raw outcome; `free` of the raw module gives none. */
function readOutcome(outcome) {
  return { error_json: outcome?.error_json, text: outcome?.text, bytes: outcome?.bytes };
}

/** Builds a raw outcome in the module's place from the getters that are not `undefined`. */
export function rawOutcome(getters) {
  return { error_json: undefined, text: undefined, bytes: undefined, free() {}, ...getters };
}

/** Puts `boundary` in front of every method of a raw exports object. */
function observeRawExports(rawExports, boundary) {
  return new Proxy(
    {},
    {
      get(_target, rawName) {
        const member = rawExports[rawName];
        if (typeof member !== "function") {
          return member;
        }
        return (...callArguments) => {
          const call = { rawName, callArguments };
          boundary.calls.push(call);
          const replacement = boundary.onCall?.(call);
          if (replacement !== undefined) {
            return replacement;
          }
          const outcome = member.apply(rawExports, callArguments);
          call.outcome = readOutcome(outcome);
          return outcome;
        };
      }
    }
  );
}

/**
 * Creates a JavaScript context of its own whose calls into the raw module pass `boundary`:
 * `calls` lists them with the module's outcome, `rawExports` holds a weak reference to each
 * instance made, and `onCall` may throw, or answer a call in the module's place.
 */
export function createObservedRuntime() {
  const boundary = { calls: [], rawExports: [], onCall: null };
  const runtime = createBridgeRuntime(async (wasmLocation) => {
    const observed = observeRawExports(await loadNodeRawModule(wasmLocation), boundary);
    boundary.rawExports.push(new WeakRef(observed));
    return observed;
  });
  return { runtime, boundary };
}

/** Returns the operation of an envelope request that goes into the raw module, otherwise `null`. */
export function envelopeOperation({ rawName, callArguments }) {
  return rawName === "handle_request" || rawName === "handle_transport_request"
    ? JSON.parse(callArguments[0]).op
    : null;
}

/** Makes the next call of `trappingCall`, a raw method or an envelope operation, trap. */
export function trapOnce(boundary, trappingCall) {
  boundary.onCall = (call) => {
    if (call.rawName !== trappingCall && envelopeOperation(call) !== trappingCall) {
      return undefined;
    }
    boundary.onCall = null;
    throw new WebAssembly.RuntimeError("unreachable");
  };
}

/** Counts the calls of one raw method. */
export function countCalls(boundary, rawName) {
  return boundary.calls.filter((call) => call.rawName === rawName).length;
}

/** Starts a match on the small scenario in a new JavaScript context. */
export async function startMiniMatch() {
  const { runtime, boundary } = createObservedRuntime();
  const instance = await runtime.initWasm();
  instance.loadScenario(MINI_ARCHIVE);
  instance.startMatch(START_REQUEST);
  return { runtime, boundary, instance };
}

/** Sends one envelope request through an instance or a transport handle. */
export function sendRequest(receiver, request) {
  return JSON.parse(receiver.handleRequest(JSON.stringify(request)));
}

/** Reads the state hash of the live match. */
export function readStateHash(receiver) {
  return sendRequest(receiver, { op: "get_state_summary" }).summary.state_hash;
}

/** Builds the check that an exception is of `errorClass` and carries the bridge error `code`. */
export function bridgeError(errorClass, code) {
  return (thrown) => {
    assert.ok(thrown instanceof errorClass, `${thrown}`);
    assert.equal(thrown.details.code, code);
    return true;
  };
}

/**
 * Makes the client's shared restore, which loads the scenario and then `save`. It takes its time,
 * as a client does that reads the save from storage, so that calls can overlap.
 */
export function createRestoreOf(runtime, save) {
  return runtime.createSharedRestore(async (instance) => {
    await setImmediate();
    instance.loadScenario(MINI_ARCHIVE);
    return instance.loadMatch(save, LOAD_REQUEST);
  });
}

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
