/**
 * `createTransportModule` and its borrowed handles (design §2.2.1, §2.7.2): what passes through,
 * what a handle is bound to, and how it ends.
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { InstanceDeadError, WasmBridgeError } from "@open-hex/wasm-bridge";
import { PROTOCOL_ABI_VERSION } from "@open-hex/protocol-types";
import {
  bridgeError,
  createObservedRuntime,
  readStateHash,
  sendRequest,
  startMiniMatch,
  trapOnce
} from "./bridge_fixtures.js";

/** Starts a match and borrows a handle on its instance. */
async function borrowHandle() {
  const match = await startMiniMatch();
  const transportModule = match.runtime.createTransportModule();
  const handle = await transportModule.initWasm();
  return { ...match, transportModule, handle };
}

/** Lets a typed method of the client's instance trap. */
function trapInstance({ boundary, instance }) {
  trapOnce(boundary, "get_match_status");
  assert.throws(() => instance.getMatchStatus(), InstanceDeadError);
}

/** Design §2.2.1: a handle is borrowed access to the client's own match. */
describe("a handle of the transport module", () => {
  /** The orchestrator checks the version and then sends requests. */
  test("passes the version and the requests through to the client's match", async () => {
    const { instance, handle } = await borrowHandle();
    assert.equal(handle.abiVersion(), PROTOCOL_ABI_VERSION);
    assert.equal(sendRequest(handle, { op: "begin_stage2" }).kind, "stage2_started");
    assert.equal(instance.getMatchStatus().stage, "stage2_strategic");
  });

  /** An orchestrator that shuts its transport down must not end the person's match. */
  test("answers shutdown with shutdown_ack and leaves the match open", async () => {
    const { instance, handle } = await borrowHandle();
    assert.equal(sendRequest(handle, { op: "shutdown" }).kind, "shutdown_ack");
    assert.equal(instance.getMatchStatus().turn_seq, 0);
  });

  /** A handle has the same rule for its argument as an instance. */
  test("answers a request that is no text inside the envelope", async () => {
    const { boundary, handle } = await borrowHandle();
    boundary.calls.length = 0;
    assert.equal(JSON.parse(handle.handleRequest(undefined)).error.code, "INVALID_REQUEST");
    assert.deepEqual(boundary.calls, []);
  });

  /** Detaching is the only thing that `free()` of a handle does. */
  test("free() leaves the instance and its match alive and can be repeated", async () => {
    const { instance, handle } = await borrowHandle();
    handle.free();
    assert.doesNotThrow(() => handle.free());
    assert.equal(instance.getMatchStatus().turn_seq, 0);
  });

  /** The client owns an instance that a trap met through a handle has killed. */
  test("a trap met through the handle kills the client's instance", async () => {
    const { boundary, instance, handle } = await borrowHandle();
    trapOnce(boundary, "end_turn");
    assert.throws(
      () => sendRequest(handle, { op: "end_turn" }),
      bridgeError(InstanceDeadError, "INSTANCE_DEAD")
    );
    assert.throws(
      () => instance.getMatchStatus(),
      bridgeError(InstanceDeadError, "INSTANCE_DEAD")
    );
  });
});

/** What befalls a handle or its instance, and the error of each later call through the handle. */
const ENDINGS = [
  {
    ending: "its instance is dead",
    endHandle: trapInstance,
    error: bridgeError(InstanceDeadError, "INSTANCE_DEAD")
  },
  {
    ending: "its instance was replaced while live",
    endHandle: ({ runtime }) => runtime.initWasm({ forceFreshInstance: true }),
    error: bridgeError(InstanceDeadError, "INSTANCE_DEAD")
  },
  {
    ending: "its instance is freed and not yet replaced",
    endHandle: ({ instance }) => instance.free(),
    error: bridgeError(WasmBridgeError, "INSTANCE_FREED")
  },
  {
    ending: "its instance was freed and then replaced",
    async endHandle({ runtime, instance }) {
      instance.free();
      await runtime.initWasm();
    },
    error: bridgeError(InstanceDeadError, "INSTANCE_DEAD")
  },
  {
    ending: "it is detached",
    endHandle: ({ handle }) => handle.free(),
    error: bridgeError(WasmBridgeError, "INSTANCE_FREED")
  },
  {
    ending: "it is detached and its instance is dead",
    endHandle(borrowed) {
      borrowed.handle.free();
      trapInstance(borrowed);
    },
    error: bridgeError(WasmBridgeError, "INSTANCE_FREED")
  }
];

/** Design §2.7.2: a handle fails as the instance it is bound to, never as a later one. */
describe("calls through a handle that has ended", () => {
  for (const { ending, endHandle, error } of ENDINGS) {
    /** Checks both members that can fail. */
    test(`fail for the handle's own reason when ${ending}`, async () => {
      const borrowed = await borrowHandle();
      await endHandle(borrowed);
      assert.throws(() => borrowed.handle.handleRequest('{"op":"get_state_summary"}'), error);
      assert.throws(() => borrowed.handle.abiVersion(), error);
    });
  }

  /** Only `initWasm` makes instances. */
  test("make no instance", async () => {
    const borrowed = await borrowHandle();
    trapInstance(borrowed);
    assert.throws(() => borrowed.handle.abiVersion(), InstanceDeadError);
    assert.equal(borrowed.boundary.rawExports.length, 1);
  });
});

/** Design §2.2.1: when `initWasm` of the transport module makes an instance. */
describe("initWasm of the transport module", () => {
  /** The client gets and owns what the module made. */
  test("makes the current instance of the context when there is none", async () => {
    const { runtime, boundary } = createObservedRuntime();
    await runtime.createTransportModule().initWasm();
    assert.equal((await runtime.initWasm()).generation, 1);
    assert.equal(boundary.rawExports.length, 1);
  });

  /** A recovery of the orchestrator must not throw away a match that the client has restored. */
  test("gives a handle on the live instance when a fresh one is forced", async () => {
    const { runtime, transportModule, instance } = await borrowHandle();
    const stateHash = readStateHash(instance);
    const forced = await transportModule.initWasm({ forceFreshInstance: true });
    assert.equal(readStateHash(forced), stateHash);
    assert.equal(await runtime.initWasm(), instance);
  });

  /** Here the orchestrator met the trap first. */
  test("makes a fresh instance when one is forced and the current one is dead", async () => {
    const borrowed = await borrowHandle();
    trapInstance(borrowed);
    const forced = await borrowed.transportModule.initWasm({ forceFreshInstance: true });
    assert.equal(forced.abiVersion(), PROTOCOL_ABI_VERSION);
    assert.equal((await borrowed.runtime.initWasm()).generation, 2);
  });
});
