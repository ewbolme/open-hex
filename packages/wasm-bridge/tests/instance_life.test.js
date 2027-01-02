/**
 * Making, sharing, retiring and freeing instances in one JavaScript context (design §2.2.1;
 * INV-8, INV-9).
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { setImmediate } from "node:timers/promises";
import { fileURLToPath, pathToFileURL } from "node:url";
import { setFlagsFromString } from "node:v8";
import { runInNewContext } from "node:vm";
import { WasmBridgeError } from "@open-hex/wasm-bridge";
import { PROTOCOL_ABI_VERSION } from "@open-hex/protocol-types";
import { createTemporaryDirectory } from "../../llm-orchestrator/tests/test_env_helpers.js";
import { loadNodeRawModule } from "../dist/node_loader.js";
import { createBridgeRuntime } from "../dist/runtime.js";
import {
  bridgeError,
  countCalls,
  createObservedRuntime,
  rawOutcome,
  startMiniMatch,
  trapInstance
} from "./bridge_fixtures.js";

/** The module that the build puts beside the Node wrapper. */
const BUILT_MODULE = fileURLToPath(new URL("../dist/nodejs/wasm_bridge_bg.wasm", import.meta.url));

setFlagsFromString("--expose-gc");
const collectGarbage = runInNewContext("gc");

/** INV-8: one live instance per JavaScript context, and calls served in the order made. */
describe("initWasm", () => {
  /** The current instance is kept while it is neither dead nor freed. */
  test("returns the live instance again", async () => {
    const { runtime } = createObservedRuntime();
    assert.equal(await runtime.initWasm(), await runtime.initWasm());
  });

  /** Calls that overlap wait for one creation. */
  test("overlapping calls share one creation", async () => {
    const { runtime, boundary } = createObservedRuntime();
    const [first, second] = await Promise.all([runtime.initWasm(), runtime.initWasm()]);
    assert.equal(first, second);
    assert.equal(boundary.rawExports.length, 1);
  });

  /** A forced call does not join the creation in flight. */
  test("a forced call waits for the creation in flight and then makes its own instance", async () => {
    const { runtime } = createObservedRuntime();
    const [first, forced] = await Promise.all([
      runtime.initWasm(),
      runtime.initWasm({ forceFreshInstance: true })
    ]);
    assert.deepEqual([first.generation, forced.generation], [1, 2]);
    assert.equal(await runtime.initWasm(), forced);
  });

  /** A fresh instance shares no slot with the former one. */
  test("a forced fresh instance starts without a scenario", async () => {
    const { runtime } = await startMiniMatch();
    const fresh = await runtime.initWasm({ forceFreshInstance: true });
    assert.throws(
      () => fresh.getScenarioSummary(),
      bridgeError(WasmBridgeError, "SCENARIO_NOT_LOADED")
    );
  });

  /** After `free()` there is no live instance to return. */
  test("makes the next generation after the current instance was freed", async () => {
    const { runtime } = createObservedRuntime();
    (await runtime.initWasm()).free();
    assert.equal((await runtime.initWasm()).generation, 2);
  });
});

/** Design §2.2.1, retiring: what is left of a former instance. */
describe("an instance that was freed or retired", () => {
  /** Both ends of a live instance look the same to its holder. */
  const endings = {
    freed: (_runtime, instance) => instance.free(),
    retired: (runtime) => runtime.initWasm({ forceFreshInstance: true })
  };

  for (const [ending, endInstance] of Object.entries(endings)) {
    /** Checks a typed method, the envelope and a second `free()`. */
    test(`throws INSTANCE_FREED from every call but free() once it is ${ending}`, async () => {
      const { runtime, instance } = await startMiniMatch();
      await endInstance(runtime, instance);
      const isFreed = bridgeError(WasmBridgeError, "INSTANCE_FREED");
      assert.throws(() => instance.getMatchStatus(), isFreed);
      assert.throws(() => instance.handleRequest("{}"), isFreed);
      assert.doesNotThrow(() => instance.free());
    });

    /** Design §2.2.1: a wrapper that only drops its references has freed nothing. */
    test(`has freed the module exactly once when it is ${ending}`, async () => {
      const { runtime, boundary, instance } = await startMiniMatch();
      await endInstance(runtime, instance);
      assert.equal(countCalls(boundary, "free"), 1);
      instance.free();
      assert.equal(countCalls(boundary, "free"), 1);
    });
  }

  const reclaimedEndings = {
    ...endings,
    dead: (_runtime, instance, boundary) => trapInstance({ boundary, instance })
  };

  for (const [ending, endInstance] of Object.entries(reclaimedEndings)) {
    /** INV-8: the wrapper keeps no reference, though the client still holds its object. */
    test(`lets the engine reclaim the module instance once it is ${ending}`, async () => {
      const { runtime, boundary, instance } = await startMiniMatch();
      assert.equal(boundary.memories.length, 1);
      await endInstance(runtime, instance, boundary);
      await setImmediate();
      collectGarbage();
      assert.equal(boundary.rawExports[0].deref(), undefined);
      assert.equal(boundary.memories[0].deref(), undefined);
      assert.equal(instance.generation, 1);
    });
  }
});

/** INV-9 and design §2.2.1: an instance that cannot be made, or has the wrong version. */
describe("a creation that fails", () => {
  /** Gives the module another version than the generated types have. */
  function answerAnotherVersion({ rawName }) {
    return rawName === "abi_version" ? rawOutcome({ text: "another version" }) : undefined;
  }

  /** The details name both versions, so that a developer sees which build is old. */
  test("rejects a module of another version with ABI_MISMATCH and both versions", async () => {
    const { runtime, boundary } = createObservedRuntime();
    boundary.onCall = answerAnotherVersion;
    await assert.rejects(runtime.initWasm(), (thrown) => {
      bridgeError(WasmBridgeError, "ABI_MISMATCH")(thrown);
      assert.equal(thrown.details.module_abi_version, "another version");
      assert.equal(thrown.details.types_abi_version, PROTOCOL_ABI_VERSION);
      return true;
    });
  });

  /** RSK-126: the version is read from an instance that no caller will ever get. */
  test("frees the module of another version", async () => {
    const { runtime, boundary } = createObservedRuntime();
    boundary.onCall = answerAnotherVersion;
    await assert.rejects(runtime.initWasm(), WasmBridgeError);
    assert.equal(countCalls(boundary, "free"), 1);
  });

  /** One file cannot be read, the other cannot be compiled. */
  test("rejects a missing file and a file of junk with MODULE_LOAD_FAILED", async () => {
    const temporary = createTemporaryDirectory("wasm-junk");
    try {
      const junkModule = path.join(temporary.directoryPath, "junk.wasm");
      fs.writeFileSync(junkModule, "no WebAssembly");
      for (const wasmLocation of [`${junkModule}.missing`, junkModule]) {
        await assert.rejects(
          createObservedRuntime().runtime.initWasm({ wasmLocation }),
          bridgeError(WasmBridgeError, "MODULE_LOAD_FAILED")
        );
      }
    } finally {
      temporary.cleanup();
    }
  });

  /** A wrapper that kept the rejected creation would fail until the page is loaded again. */
  test("does not stop the next call from making a working instance", async () => {
    const { runtime } = createObservedRuntime();
    await assert.rejects(
      runtime.initWasm({ wasmLocation: `${BUILT_MODULE}.missing` }),
      bridgeError(WasmBridgeError, "MODULE_LOAD_FAILED")
    );
    const instance = await runtime.initWasm({ wasmLocation: BUILT_MODULE });
    assert.equal(instance.abiVersion(), PROTOCOL_ABI_VERSION);
  });

  /** The former instance is retired only after the new one has passed its checks. */
  test("leaves the live instance current when the fresh one fails its version check", async () => {
    const { runtime, boundary, instance } = await startMiniMatch();
    boundary.onCall = answerAnotherVersion;
    await assert.rejects(runtime.initWasm({ forceFreshInstance: true }), WasmBridgeError);
    boundary.onCall = null;
    assert.equal(instance.getMatchStatus().turn_seq, 0);
    assert.equal(await runtime.initWasm(), instance);
  });
});

/** Design §2.2.1, `wasmLocation`: where the module is loaded from. */
describe("wasmLocation", () => {
  /** Makes a runtime on the real loader that records each location the loader is asked for. */
  function createLocationRecordingRuntime() {
    const usedLocations = [];
    const runtime = createBridgeRuntime((wasmLocation) => {
      usedLocations.push(wasmLocation);
      return loadNodeRawModule(wasmLocation);
    });
    return { runtime, usedLocations };
  }

  /** Node takes a path, and a URL as an object or as text. */
  test("loads the module from a file path and from a URL", async () => {
    const temporary = createTemporaryDirectory("wasm-location");
    try {
      const copiedModule = path.join(temporary.directoryPath, "copied.wasm");
      fs.copyFileSync(BUILT_MODULE, copiedModule);
      const moduleUrl = pathToFileURL(copiedModule);
      for (const wasmLocation of [copiedModule, moduleUrl, moduleUrl.href]) {
        const { runtime } = createObservedRuntime();
        const instance = await runtime.initWasm({ wasmLocation });
        assert.equal(instance.abiVersion(), PROTOCOL_ABI_VERSION);
      }
    } finally {
      temporary.cleanup();
    }
  });

  /** A location given while an instance is live waits for the next instance. */
  test("the last location given is used for every instance made from then on", async () => {
    const { runtime, usedLocations } = createLocationRecordingRuntime();
    await runtime.initWasm();
    await runtime.initWasm({ wasmLocation: BUILT_MODULE });
    await runtime.initWasm({ forceFreshInstance: true });
    await runtime.initWasm({ forceFreshInstance: true });
    assert.deepEqual(usedLocations.slice(1), [BUILT_MODULE, BUILT_MODULE]);
  });

  /** Otherwise one wrong location would stop every later call that names none. */
  test("a location that failed to load gives way to the one before it", async () => {
    const { runtime, usedLocations } = createLocationRecordingRuntime();
    const missingModule = `${BUILT_MODULE}.missing`;
    await runtime.initWasm({ wasmLocation: BUILT_MODULE });
    await assert.rejects(
      runtime.initWasm({ forceFreshInstance: true, wasmLocation: missingModule }),
      bridgeError(WasmBridgeError, "MODULE_LOAD_FAILED")
    );
    await assert.doesNotReject(runtime.initWasm({ forceFreshInstance: true }));
    assert.deepEqual(usedLocations, [BUILT_MODULE, missingModule, BUILT_MODULE]);
  });
});
