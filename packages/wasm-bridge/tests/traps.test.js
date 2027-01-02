/**
 * INV-12 and design §2.7.2: an exception out of the raw module kills the instance, and an
 * argument of a wrong type never reaches the module.
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { InstanceDeadError, WasmBridgeError } from "@open-hex/wasm-bridge";
import {
  LOAD_REQUEST,
  MINI_ARCHIVE,
  START_REQUEST,
  bridgeError,
  readStateHash,
  sendRequest,
  startMiniMatch,
  trapInstance
} from "./bridge_fixtures.js";

/** What can come out of the raw module, and the call it comes out of. */
const THROWN_BY_THE_MODULE = [
  {
    label: "a trap in an envelope request",
    thrown: new WebAssembly.RuntimeError("unreachable"),
    callModule: (instance) => instance.handleRequest('{"op":"get_state_summary"}')
  },
  {
    label: "a RangeError in a typed method",
    thrown: new RangeError("Maximum call stack size exceeded"),
    callModule: (instance) => instance.getMatchStatus()
  },
  {
    label: "a plain Error in a method that gives bytes",
    thrown: new Error("null pointer passed to rust"),
    callModule: (instance) => instance.saveMatch()
  },
  {
    label: "a thrown value that is no Error",
    thrown: "a string",
    callModule: (instance) => instance.loadScenario(MINI_ARCHIVE)
  }
];

/** INV-12: fail closed. */
describe("an exception out of the raw module", () => {
  for (const { label, thrown, callModule } of THROWN_BY_THE_MODULE) {
    /** The orchestrator recovers only from a `WebAssembly.RuntimeError`, so the class matters. */
    test(`${label} makes that same call throw InstanceDeadError with the cause`, async () => {
      const { boundary, instance } = await startMiniMatch();
      boundary.onCall = () => {
        throw thrown;
      };
      assert.throws(
        () => callModule(instance),
        (caughtError) => {
          bridgeError(InstanceDeadError, "INSTANCE_DEAD")(caughtError);
          assert.ok(caughtError instanceof WebAssembly.RuntimeError);
          assert.equal(caughtError.cause, thrown);
          return true;
        }
      );
    });
  }

  /** The getters of an outcome run in the module too. */
  test("an exception while the outcome is read kills the instance as well", async () => {
    const { boundary, instance } = await startMiniMatch();
    boundary.onCall = () => ({
      error_json: undefined,
      bytes: undefined,
      get text() {
        throw new WebAssembly.RuntimeError("unreachable");
      }
    });
    const isDead = bridgeError(InstanceDeadError, "INSTANCE_DEAD");
    assert.throws(() => instance.getMatchStatus(), isDead);
    boundary.onCall = null;
    assert.throws(() => instance.getMatchStatus(), isDead);
  });
});

/** Design §2.9.1, the state "Dead". */
describe("a dead instance", () => {
  /** Starts a match and lets a typed method trap. */
  async function startDeadMatch() {
    const match = await startMiniMatch();
    const save = match.instance.saveMatch();
    trapInstance(match);
    return { ...match, save };
  }

  /** Nothing may run in a module whose memory a trap left half changed. */
  test("refuses every later call but free() without calling the module", async () => {
    const { boundary, instance } = await startDeadMatch();
    boundary.calls.length = 0;
    const isDead = bridgeError(InstanceDeadError, "INSTANCE_DEAD");
    assert.throws(() => instance.saveMatch(), isDead);
    assert.throws(() => instance.handleRequest('{"op":"get_state_summary"}'), isDead);
    assert.doesNotThrow(() => instance.free());
    assert.deepEqual(boundary.calls, []);
  });

  /** A dead instance was not live when it was retired, so it does not become a freed one. */
  test("still throws InstanceDeadError once a fresh instance has replaced it", async () => {
    const { runtime, instance } = await startDeadMatch();
    await runtime.initWasm();
    assert.throws(
      () => instance.getMatchStatus(),
      bridgeError(InstanceDeadError, "INSTANCE_DEAD")
    );
  });

  /** Recovery needs no forced call, and the save kept outside brings the match back. */
  test("is replaced by initWasm, and the kept save restores the match there", async () => {
    const { runtime, save } = await startDeadMatch();
    const fresh = await runtime.initWasm();
    assert.equal(fresh.generation, 2);
    fresh.loadScenario(MINI_ARCHIVE);
    const report = fresh.loadMatch(save, LOAD_REQUEST);
    assert.equal(readStateHash(fresh), report.state_hash);
  });
});

/** Calls with an argument that the glue code would convert, or break on. */
const WRONG_ARGUMENTS = [
  { method: "loadScenario", callArguments: ["bytes as text"] },
  { method: "getAssetPng", callArguments: [7] },
  { method: "startMatch", callArguments: [JSON.stringify(START_REQUEST)] },
  { method: "startMatch", callArguments: [{ ...START_REQUEST, match_seed: 1939n }] },
  { method: "getRenderData", callArguments: [null] },
  { method: "getObserverView", callArguments: [{ source: "live" }] },
  { method: "getReplayFowView", callArguments: [] },
  { method: "playStandardAiTurn", callArguments: [] },
  { method: "planStrategicFallback", callArguments: [1] },
  { method: "planTheaterFallback", callArguments: ["uk_theater_west"] },
  { method: "inspectSave", callArguments: [null] },
  { method: "loadMatch", callArguments: [new Uint8Array(4)] },
  { method: "loadMatch", callArguments: ["a save", LOAD_REQUEST] },
  { method: "openReplayFromSave", callArguments: [{}] },
  { method: "exportTurnBundle", callArguments: ["1"] },
  { method: "exportTurnBundle", callArguments: [1.5] },
  { method: "exportTurnBundle", callArguments: [-1] },
  { method: "exportTurnBundle", callArguments: [2 ** 32 + 1] },
  { method: "importTurnBundle", callArguments: [{}] },
  { method: "moveReplay", callArguments: ["step_forward"] },
  { method: "recordStaffDispatch", callArguments: [undefined] },
  { method: "setMemoryEnvelope", callArguments: [1, {}] },
  { method: "setMemoryEnvelope", callArguments: ["allies", "a bank"] },
  { method: "getStaffRecords", callArguments: ["allies"] }
];

/** INV-12: a caller's mistake never reaches the generated glue code and never kills an instance. */
describe("an argument of a wrong type", () => {
  /** One table over every typed method that takes an argument. */
  test("is refused with INVALID_REQUEST before the module is called", async (suite) => {
    const { boundary, instance } = await startMiniMatch();
    for (const { method, callArguments } of WRONG_ARGUMENTS) {
      await suite.test(`${method}(${callArguments.map((argument) => typeof argument)})`, () => {
        boundary.calls.length = 0;
        assert.throws(
          () => instance[method](...callArguments),
          bridgeError(WasmBridgeError, "INVALID_REQUEST")
        );
        assert.deepEqual(boundary.calls, []);
      });
    }
    assert.equal(instance.getMatchStatus().turn_seq, 0);
  });

  /** The envelope has its own way to refuse. */
  test("is answered inside the envelope by handleRequest", async () => {
    const { boundary, instance } = await startMiniMatch();
    boundary.calls.length = 0;
    const response = JSON.parse(instance.handleRequest({ op: "end_turn" }));
    assert.equal(response.kind, "error");
    assert.equal(response.error.code, "INVALID_REQUEST");
    assert.deepEqual(boundary.calls, []);
    assert.equal(sendRequest(instance, { op: "get_state_summary" }).kind, "state_summary");
  });
});
