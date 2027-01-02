/**
 * The methods of an instance over the real module (design §2.2.2): what goes into the raw module,
 * what comes back, and copies of bytes (INV-7).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { WasmBridgeError, initWasm } from "@open-hex/wasm-bridge";
import { PROTOCOL_ABI_VERSION } from "@open-hex/protocol-types";
import {
  LOAD_REQUEST,
  MINI_ARCHIVE,
  START_REQUEST,
  bridgeError,
  sendRequest,
  startMiniMatch
} from "./bridge_fixtures.js";

/** Scope of a planner request for Britain's first turn. */
const BRITISH_TURN = { side_id: "allies", major_power_id: "uk", turn: 1 };

/** A dispatch of the British High Command. */
const DISPATCH_REQUEST = {
  side_id: "allies",
  major_power_id: "uk",
  role_id: "high_cmd",
  stage_id: "stage_strat_hc",
  summary_text: "Hold the line.",
  provenance: {
    provider_id: "local",
    model_id: "staff-model",
    prompt_static_hash: "a".repeat(64),
    schema_hash: "b".repeat(64),
    input_tokens: 10,
    output_tokens: 5,
    cached_input_tokens: 0,
    attempts: 1,
    fallback_used: false,
    fallback_cause: null
  }
};

/**
 * Every typed method in the order of one client's session, with what the caller gets: the parsed
 * `value`, the `text` or the `bytes` of the module, `nothing`, or its `refusal`.
 */
const SESSION = [
  { method: "getMemoryStatistics", gives: "value" },
  { method: "loadScenario", callArguments: [MINI_ARCHIVE], gives: "value" },
  { method: "getScenarioSummary", gives: "value" },
  { method: "getScenarioReference", gives: "value" },
  { method: "getAssetManifest", gives: "value" },
  { method: "getAssetPng", callArguments: ["no_atlas"], gives: "refusal" },
  { method: "startMatch", callArguments: [START_REQUEST], gives: "value" },
  { method: "getMatchStatus", gives: "value" },
  { method: "recordStaffDispatch", callArguments: [DISPATCH_REQUEST], gives: "nothing" },
  { method: "setMemoryEnvelope", callArguments: ["allies", { bank: 1 }], gives: "refusal" },
  {
    method: "getStaffRecords",
    callArguments: [{ source: "live", side_id: "allies" }],
    gives: "value"
  },
  {
    method: "getRenderData",
    callArguments: [
      { source: "live", viewer: { kind: "side", side_id: "allies" }, held_chunks: [] }
    ],
    gives: "value"
  },
  { method: "planStrategicFallback", callArguments: [BRITISH_TURN], gives: "value" },
  {
    method: "planTheaterFallback",
    callArguments: [{ ...BRITISH_TURN, theater_command_id: "uk_theater_west" }],
    gives: "value"
  },
  { method: "saveMatch", gives: "bytes" },
  { method: "playStandardAiTurn", callArguments: [{}], gives: "value" },
  { method: "exportTurnBundle", callArguments: [1], gives: "text" },
  { method: "importTurnBundle", callArguments: ["{}"], gives: "refusal" },
  { method: "closeMatch", gives: "nothing" },
  { method: "inspectSave", callArguments: ["finished save"], gives: "value" },
  { method: "loadMatch", callArguments: ["finished save", LOAD_REQUEST], gives: "value" },
  { method: "openReplayFromMatch", gives: "value" },
  { method: "openReplayFromSave", callArguments: ["finished save"], gives: "value" },
  { method: "moveReplay", callArguments: [{ kind: "step_forward" }], gives: "value" },
  { method: "getReplayStatus", gives: "value" },
  { method: "getReplayFowView", callArguments: ["allies"], gives: "value" },
  { method: "getObserverView", callArguments: ["live"], gives: "value" },
  { method: "closeReplay", gives: "nothing" }
];

/** Plays the small scenario to its last round without orders and saves it. */
async function saveFinishedMatch() {
  const { instance } = await startMiniMatch();
  while (instance.getMatchStatus().victor === null) {
    assert.equal(sendRequest(instance, { op: "end_turn" }).kind, "turn_ended");
  }
  return instance.saveMatch();
}

/** Turns the JSON text of a raw argument back into the structured value that the caller gave. */
function parseLike(callArgument, rawArgument) {
  const isStructured = typeof callArgument === "object" && !(callArgument instanceof Uint8Array);
  return isStructured ? JSON.parse(rawArgument) : rawArgument;
}

/** Calls one typed method and compares both directions with what crossed the raw boundary. */
function checkTypedCall({ instance, boundary }, { method, callArguments, gives }) {
  boundary.calls.length = 0;
  let returned;
  let thrown = null;
  try {
    returned = instance[method](...callArguments);
  } catch (caughtError) {
    thrown = caughtError;
  }
  const [call] = boundary.calls;
  assert.equal(call?.rawName, method.replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`));
  assert.deepEqual(
    callArguments.map((argument, i) => parseLike(argument, call.callArguments[i])),
    callArguments
  );
  if (gives === "refusal") {
    assert.ok(thrown instanceof WasmBridgeError, `${thrown}`);
    assert.deepEqual(thrown.details, JSON.parse(call.outcome.error_json));
    return;
  }
  assert.equal(thrown, null);
  const expected = {
    value: () => JSON.parse(call.outcome.text),
    text: () => call.outcome.text,
    bytes: () => call.outcome.bytes,
    nothing: () => undefined
  }[gives]();
  assert.deepEqual(returned, expected);
}

/** Design §2.2.2: structured values cross as JSON text and reach the caller parsed. */
describe("typed methods of an instance", () => {
  let preparation;

  /** Prepares, once for all tests, a finished match to load and the instance of the session. */
  async function prepareSession() {
    return { finishedSave: await saveFinishedMatch(), match: await startMiniMatch() };
  }

  for (const { method, callArguments = [], gives } of SESSION) {
    /** Compares one method with the raw call that it makes. */
    test(`${method} passes its arguments on and gives the caller the result: ${gives}`, async () => {
      preparation ??= prepareSession();
      const { finishedSave, match } = await preparation;
      const givenArguments = callArguments.map((argument) =>
        argument === "finished save" ? finishedSave : argument
      );
      checkTypedCall(match, { method, callArguments: givenArguments, gives });
    });
  }
});

/** Design §2.2.2, §2.2.3 and §2.7.2: the envelope, the version and the shape of an error. */
describe("an instance of the main entry", () => {
  /** Runs the package as a consumer imports it. */
  test("abiVersion equals the version of the generated types", async () => {
    const instance = await initWasm();
    assert.equal(instance.abiVersion(), PROTOCOL_ABI_VERSION);
  });

  /** A failure of the envelope is an answer, never an exception. */
  test("handleRequest answers a failure inside the envelope", async () => {
    const instance = await initWasm();
    assert.equal(sendRequest(instance, { op: "get_state_summary" }).kind, "error");
  });

  /** The exception is an ordinary `Error` that carries the `BridgeErrorDto`. */
  test("a refused typed method throws a WasmBridgeError with the code of the refusal", async () => {
    const instance = await initWasm();
    assert.throws(() => instance.getMatchStatus(), Error);
    assert.throws(() => instance.getMatchStatus(), bridgeError(WasmBridgeError, "MATCH_NOT_OPEN"));
  });
});

/** INV-7: no returned value changes when linear memory changes or is freed. */
describe("bytes that an instance returns", () => {
  /** Overwrites and grows the memory that the save came from, then frees the instance. */
  test("a save stays as it was when the module works on and the instance is freed", async () => {
    const { instance } = await startMiniMatch();
    const save = instance.saveMatch();
    const savedBytes = Buffer.from(save);
    instance.loadScenario(MINI_ARCHIVE);
    instance.startMatch(START_REQUEST);
    instance.free();
    assert.deepEqual(Buffer.from(save), savedBytes);
  });
});
