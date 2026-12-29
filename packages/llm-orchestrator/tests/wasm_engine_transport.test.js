/**
 * Offline unit tests for browser-safe `createWasmEngineTransport` serialized queue,
 * ABI checks, `directory_path` packing bridge, `WebAssembly.RuntimeError` recovery,
 * and shutdown synchronization (`design.md` §2.3.4; covers `G-5`, `INV-5`, `INV-7`).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { PROTOCOL_ABI_VERSION } from "../../protocol-types/dist/index.js";
import { createWasmEngineTransport } from "../dist/browser/index.js";
import {
  SAMPLE_STATE_HASH,
  createEngineStateSummaryFixture,
  createFowViewFixture,
  createStage2aDeltaSummaryFixture
} from "./coordinator_fixtures.js";
import { DEFAULT_MATCH_SEED } from "./scenario_fixtures.js";

/** Returns true when a value is a non-null plain JSON object. */
function isPlainObject(candidate) {
  return candidate !== null && typeof candidate === "object" && !Array.isArray(candidate);
}

/** Creates a controllable mock Cut 14 `WasmBridgeModule` tracking instances and `.free()` calls. */
function createMockWasmBridgeModule(options = {}) {
  const initCalls = [];
  const createdInstances = [];

  const wasmModule = {
    async initWasm(initOptions) {
      const instanceIndex = createdInstances.length;
      initCalls.push(initOptions ?? {});
      const instanceRecord = {
        index: instanceIndex,
        freeCount: 0,
        abiVersion() {
          if (typeof options.abiVersionForInstance === "function") {
            return options.abiVersionForInstance(instanceIndex);
          }
          return options.abiVersion ?? PROTOCOL_ABI_VERSION;
        },
        handleRequest(requestJson) {
          const parsedRequest = JSON.parse(requestJson);
          if (typeof options.onRequest === "function") {
            const overrideResponse = options.onRequest(parsedRequest, instanceIndex, instanceRecord);
            if (overrideResponse !== undefined) {
              return overrideResponse;
            }
          }
          if (parsedRequest.op === "init_match") {
            const validBase64Source =
              parsedRequest.source?.kind === "open_hex_archive_base64" &&
              typeof parsedRequest.source.openhex_base64 === "string" &&
              typeof parsedRequest.abi_version === "string" &&
              typeof parsedRequest.match_seed === "string";
            if (!validBase64Source) {
              return JSON.stringify({
                kind: "error",
                error: {
                  code: "UNSUPPORTED_OPERATION",
                  validation_error: null,
                  fow_error_code: null,
                  message: "WASM init_match requires open_hex_archive_base64"
                }
              });
            }
          }
          if (
            (parsedRequest.op === "validate_action" || parsedRequest.op === "apply_action") &&
            !isPlainObject(parsedRequest.action)
          ) {
            return JSON.stringify({
              kind: "error",
              error: {
                code: "INVALID_REQUEST",
                validation_error: null,
                fow_error_code: null,
                message: `Missing action payload for op: ${String(parsedRequest.op)}`
              }
            });
          }
          if (parsedRequest.op === "execute_theater_plan" && !isPlainObject(parsedRequest.request)) {
            return JSON.stringify({
              kind: "error",
              error: {
                code: "INVALID_REQUEST",
                validation_error: null,
                fow_error_code: null,
                message: "Missing request payload for op: execute_theater_plan"
              }
            });
          }
          const responses = {
            abi_version: { kind: "abi_version", abi_version: instanceRecord.abiVersion() },
            init_match: { kind: "state_summary", summary: createEngineStateSummaryFixture() },
            get_state_summary: { kind: "state_summary", summary: createEngineStateSummaryFixture() },
            begin_stage2: { kind: "stage2_started", summary: createEngineStateSummaryFixture({ stage: "stage2_strategic" }) },
            get_stage2_delta_summary: { kind: "stage2_delta", delta: createStage2aDeltaSummaryFixture() },
            finish_stage2: { kind: "stage2_finished", view: createFowViewFixture(), delta: createStage2aDeltaSummaryFixture() },
            validate_action: { kind: "validation_ok" },
            apply_action: { kind: "action_applied", result: { events: [], combat_reports: [], visibility_expanded: false, state_hash: SAMPLE_STATE_HASH } },
            execute_theater_plan: {
              kind: "theater_plan_executed",
              result: { applied_actions: [], events: [], combat_reports: [], fallback_used: true, degraded_objectives: [], visibility_expanded: false, ai_steps_executed: 0, final_state_hash: SAMPLE_STATE_HASH, halted_error: null }
            },
            end_turn: {
              kind: "turn_ended",
              result: {
                completed_turn: 1,
                completed_power: "britain",
                completed_side_id: "allies",
                transient_reveals_cleared: false,
                turn_event_log: { viewing_side: "allies", turn: 1, truncated_count: 0, entries: [] },
                combat_reports: { viewing_side: "allies", turn: 1, truncated_count: 0, reports: [] },
                next_turn: 1,
                next_active_side: "axis",
                next_active_power: "germany",
                state_hash: SAMPLE_STATE_HASH
              }
            },
            shutdown: { kind: "shutdown_ack" }
          };
          return JSON.stringify(
            responses[parsedRequest.op] ?? {
              kind: "error",
              error: {
                code: "INVALID_REQUEST",
                validation_error: null,
                fow_error_code: null,
                message: `Unknown op: ${String(parsedRequest.op)}`
              }
            }
          );
        },
        free() {
          instanceRecord.freeCount += 1;
        }
      };
      createdInstances.push(instanceRecord);
      return instanceRecord;
    }
  };
  return { wasmModule, initCalls, createdInstances };
}

/** G-5, INV-5 & INV-7: startup checks, directory packing bridge, and normal RPC execution. */
describe("createWasmEngineTransport startup, packing bridge, and RPCs (G-5, INV-5, INV-7)", () => {
  /** Verifies absent optional wasm-bridge fails closed and startup ABI_VERSION_MISMATCH frees the instance. */
  test("fails closed when optional wasm-bridge is unavailable or startup ABI mismatches", async () => {
    const missingBridge = await createWasmEngineTransport({});
    assert.equal(missingBridge.ok, false);
    assert.equal(missingBridge.error.code, "ENGINE_TRANSPORT_ERROR");

    const mismatchMock = createMockWasmBridgeModule({ abiVersion: "0".repeat(64) });
    const mismatchResult = await createWasmEngineTransport({ wasmModule: mismatchMock.wasmModule });
    assert.equal(mismatchResult.ok, false);
    assert.equal(mismatchResult.error.code, "ABI_VERSION_MISMATCH");
    assert.equal(mismatchMock.createdInstances[0].freeCount, 1);
  });

  /** Verifies directory_path requires packScenarioDir and executes stage RPCs cleanly before freeing on shutdown. */
  test("supports directory_path with packScenarioDir, rejects without it, executes stage RPCs, and frees on shutdown", async () => {
    let noPackerInitRequests = 0;
    const noPackerMock = createMockWasmBridgeModule({
      onRequest(request) {
        if (request.op === "init_match") {
          noPackerInitRequests += 1;
        }
        return undefined;
      }
    });
    const noPackerTransport = await createWasmEngineTransport({ wasmModule: noPackerMock.wasmModule });
    assert.equal(noPackerTransport.ok, true);
    try {
      const rejected = await noPackerTransport.value.initMatch(
        { kind: "directory_path", path: "/virtual/scenario" },
        DEFAULT_MATCH_SEED
      );
      assert.equal(rejected.ok, false);
      assert.equal(rejected.error.code, "SCENARIO_ARCHIVE_ERROR");
      assert.equal(noPackerInitRequests, 0);
    } finally {
      await noPackerTransport.value.shutdown();
    }
    assert.equal(noPackerMock.createdInstances[0].freeCount, 1);

    const packedDirectories = [];
    let capturedInitRequest = null;
    const packedMock = createMockWasmBridgeModule({
      onRequest(request) {
        if (request.op === "init_match") {
          capturedInitRequest = request;
        }
        return undefined;
      }
    });
    const packedTransport = await createWasmEngineTransport({
      wasmModule: packedMock.wasmModule,
      async packScenarioDir(scenarioDirectory) {
        packedDirectories.push(scenarioDirectory);
        return { ok: true, value: new Uint8Array([0x50, 0x4b, 0x03, 0x04]) };
      }
    });
    assert.equal(packedTransport.ok, true);
    const transport = packedTransport.value;
    try {
      assert.equal((await transport.initMatch({ kind: "directory_path", path: "/virtual/scenario" }, DEFAULT_MATCH_SEED)).ok, true);
      assert.deepEqual(packedDirectories, ["/virtual/scenario"]);
      assert.ok(capturedInitRequest && capturedInitRequest.source.openhex_base64 === "UEsDBA==");
      assert.equal((await transport.beginStage2()).ok, true);
      assert.equal((await transport.getStage2DeltaSummary()).ok, true);
      assert.equal((await transport.finishStage2()).ok, true);
      assert.equal((await transport.validateAction({ domain: "ground", action: { kind: "entrench_unit", unit_id: "uk_inf_1" } })).ok, true);
      assert.equal((await transport.applyAction({ domain: "ground", action: { kind: "entrench_unit", unit_id: "uk_inf_1" } })).ok, true);
      assert.equal(
        (
          await transport.executeTheaterPlan({
            match_seed: DEFAULT_MATCH_SEED,
            major_power_id: "britain",
            role_id: "uk_west_cmd",
            theater_command_id: "theater_west",
            plan: null,
            fallback_mode: "hold",
            prior_plan: null
          })
        ).ok,
        true
      );
      assert.equal((await transport.endTurn()).ok, true);
    } finally {
      await transport.shutdown();
    }
    assert.equal(packedMock.createdInstances[0].freeCount, 1);
  });
});

/** G-5 & INV-7: WebAssembly.RuntimeError trap quarantine, direct restore handle, failures, and shutdown sync. */
describe("createWasmEngineTransport WebAssembly.RuntimeError recovery (G-5, INV-7)", () => {
  /** Verifies trap quarantines trapped instance without freeing, uses direct handle rejecting shutdown/poison, and recovers. */
  test("recovers from WebAssembly.RuntimeError without freeing trapped instance and invalidates direct handle after restore", async () => {
    let capturedHandle = null;
    const { wasmModule, initCalls, createdInstances } = createMockWasmBridgeModule({
      onRequest(request, instanceIndex) {
        if (instanceIndex === 0 && request.op === "get_state_summary") {
          throw new WebAssembly.RuntimeError("unreachable trap");
        }
        return undefined;
      }
    });

    const transportResult = await createWasmEngineTransport({
      wasmModule,
      async restoreSession(freshTransport) {
        capturedHandle = freshTransport;
        assert.equal((await freshTransport.shutdown()).ok, false);
        assert.throws(() =>
          freshTransport.poison({ code: "ABORTED", message: "forbidden", retryable: false })
        );
        return await freshTransport.initMatch(
          { kind: "open_hex_archive_base64", openhex_base64: "UEsDBA==" },
          DEFAULT_MATCH_SEED
        );
      }
    });
    assert.equal(transportResult.ok, true);
    const transport = transportResult.value;
    try {
      const [trappedResult, queuedResult] = await Promise.all([
        transport.getStateSummary(),
        transport.getStateSummary()
      ]);
      assert.equal(trappedResult.ok, false);
      assert.equal(trappedResult.error.code, "WASM_RUNTIME_RECOVERED");
      assert.equal(queuedResult.ok, false);
      assert.equal(queuedResult.error.code, "WASM_RUNTIME_RECOVERED");
      assert.equal(initCalls.length, 2);
      assert.equal(initCalls[1].forceFreshInstance, true);
      assert.equal(createdInstances[0].freeCount, 0);
      assert.equal((await capturedHandle.getStateSummary()).ok, false);
      assert.equal((await transport.getStateSummary()).ok, true);
    } finally {
      await transport.shutdown();
    }
    assert.equal(createdInstances[1].freeCount, 1);
  });

  /** Verifies recovery failures (missing restore, restore error, fresh ABI mismatch, trap inside restore) poison transport and free only untrapped instances. */
  test("poisons transport with WASM_RUNTIME_RECOVERY_FAILED and frees fresh instance only when it did not itself trap", async () => {
    const failureCases = [
      {
        label: "absent restoreSession",
        abiVersionForInstance: () => PROTOCOL_ABI_VERSION,
        trapFresh: false,
        restoreSession: undefined,
        expectedFreshFrees: 1
      },
      {
        label: "restoreSession returns error",
        abiVersionForInstance: () => PROTOCOL_ABI_VERSION,
        trapFresh: false,
        restoreSession: async () => ({
          ok: false,
          error: { code: "STORAGE_IO_ERROR", message: "No save", retryable: false }
        }),
        expectedFreshFrees: 1
      },
      {
        label: "fresh instance ABI mismatch",
        abiVersionForInstance: (index) => (index === 0 ? PROTOCOL_ABI_VERSION : "0".repeat(64)),
        trapFresh: false,
        restoreSession: async (freshTransport) => freshTransport.getStateSummary(),
        expectedFreshFrees: 1
      },
      {
        label: "trap inside restoreSession skips .free() and never recurses",
        abiVersionForInstance: () => PROTOCOL_ABI_VERSION,
        trapFresh: true,
        restoreSession: async (freshTransport) => freshTransport.getStateSummary(),
        expectedFreshFrees: 0
      }
    ];

    for (const failureCase of failureCases) {
      const mock = createMockWasmBridgeModule({
        abiVersionForInstance: failureCase.abiVersionForInstance,
        onRequest(request, instanceIndex) {
          if (request.op === "get_state_summary" && (instanceIndex === 0 || failureCase.trapFresh)) {
            throw new WebAssembly.RuntimeError("trap");
          }
          return undefined;
        }
      });
      const transportResult = await createWasmEngineTransport({
        wasmModule: mock.wasmModule,
        restoreSession: failureCase.restoreSession
      });
      assert.equal(transportResult.ok, true, failureCase.label);

      const failedOutcome = await transportResult.value.getStateSummary();
      assert.equal(failedOutcome.ok, false, failureCase.label);
      assert.equal(failedOutcome.error.code, "WASM_RUNTIME_RECOVERY_FAILED", failureCase.label);
      assert.equal(transportResult.value.isPoisoned, true, failureCase.label);
      assert.equal(mock.createdInstances[0].freeCount, 0, failureCase.label);
      if (failureCase.restoreSession === undefined) {
        assert.ok(mock.initCalls.length === 1 || mock.initCalls.length === 2, failureCase.label);
        if (mock.createdInstances.length === 2) {
          assert.equal(mock.createdInstances[1].freeCount, 1, failureCase.label);
        }
      } else {
        assert.equal(mock.initCalls.length, 2, failureCase.label);
        assert.equal(mock.createdInstances[1].freeCount, failureCase.expectedFreshFrees, failureCase.label);
      }

      const initCountAfterPoison = mock.initCalls.length;
      const freshFreeCountAfterPoison =
        mock.createdInstances.length === 2 ? mock.createdInstances[1].freeCount : null;
      const postPoisonResult = await transportResult.value.getStateSummary();
      assert.equal(postPoisonResult.ok, false, failureCase.label);
      assert.equal(postPoisonResult.error.code, "WASM_RUNTIME_RECOVERY_FAILED", failureCase.label);
      assert.equal(mock.initCalls.length, initCountAfterPoison, failureCase.label);
      assert.equal((await transportResult.value.shutdown()).ok, true, failureCase.label);
      assert.equal(mock.createdInstances[0].freeCount, 0, failureCase.label);
      if (freshFreeCountAfterPoison !== null) {
        assert.equal(mock.createdInstances[1].freeCount, freshFreeCountAfterPoison, failureCase.label);
      }
    }
  });

  /** Verifies shutdown() racing with an in-flight trap recovery synchronizes on the mutex and frees the fresh instance. */
  test("synchronizes concurrent shutdown() with in-flight trap recovery and frees the untrapped fresh instance", async () => {
    let releaseRestore;
    const restoreStarted = new Promise((resolveStarted) => {
      releaseRestore = resolveStarted;
    });
    let allowRestoreFinish;
    const restoreGate = new Promise((resolveFinish) => {
      allowRestoreFinish = resolveFinish;
    });

    const mock = createMockWasmBridgeModule({
      onRequest(request, instanceIndex) {
        if (instanceIndex === 0 && request.op === "get_state_summary") {
          throw new WebAssembly.RuntimeError("trap");
        }
        return undefined;
      }
    });
    const transportResult = await createWasmEngineTransport({
      wasmModule: mock.wasmModule,
      async restoreSession(freshTransport) {
        releaseRestore();
        await restoreGate;
        return await freshTransport.getStateSummary();
      }
    });
    assert.equal(transportResult.ok, true);

    const trapPromise = transportResult.value.getStateSummary();
    await restoreStarted;
    let shutdownSettled = false;
    const shutdownPromise = transportResult.value.shutdown().then((shutdownResult) => {
      shutdownSettled = true;
      return shutdownResult;
    });
    await new Promise((resolve) => setImmediate(resolve));
    assert.equal(shutdownSettled, false);

    allowRestoreFinish();
    const shutdownResult = await shutdownPromise;
    assert.equal(shutdownResult.ok, true);
    assert.equal(mock.createdInstances[0].freeCount, 0);
    assert.equal(mock.createdInstances[1].freeCount, 1);
    const trapOutcome = await trapPromise;
    assert.equal(trapOutcome.ok, false);
  });
});

/** Code Critic regressions: malformed error envelopes, late packScenarioDir after free, and mid-recovery poison. */
describe("WasmEngineTransport Code Critic regressions (CODE-024, CODE-025, CODE-076)", () => {
  /** CODE-024: Verifies malformed {"kind":"error"} envelopes return ENGINE_TRANSPORT_ERROR without TypeError. */
  test("returns ENGINE_TRANSPORT_ERROR without throwing TypeError on malformed error envelopes", async () => {
    const malformedResponses = [
      { label: "missing error object", raw: JSON.stringify({ kind: "error" }) },
      { label: "null error object", raw: JSON.stringify({ kind: "error", error: null }) }
    ];
    for (const responseCase of malformedResponses) {
      const mock = createMockWasmBridgeModule({
        onRequest(request) {
          if (request.op === "get_state_summary" || request.op === "validate_action") {
            return responseCase.raw;
          }
          return undefined;
        }
      });
      const transportResult = await createWasmEngineTransport({ wasmModule: mock.wasmModule });
      assert.equal(transportResult.ok, true, responseCase.label);
      try {
        const summaryResult = await transportResult.value.getStateSummary();
        assert.equal(summaryResult.ok, false, responseCase.label);
        assert.equal(summaryResult.error.code, "ENGINE_TRANSPORT_ERROR", responseCase.label);

        const validateResult = await transportResult.value.validateAction({
          domain: "ground",
          action: { kind: "entrench_unit", unit_id: "uk_inf_1" }
        });
        assert.equal(validateResult.ok, false, responseCase.label);
        assert.equal(validateResult.error.code, "ENGINE_TRANSPORT_ERROR", responseCase.label);
      } finally {
        await transportResult.value.shutdown();
      }
    }

    const healthyMock = createMockWasmBridgeModule();
    const healthyTransport = await createWasmEngineTransport({ wasmModule: healthyMock.wasmModule });
    assert.equal(healthyTransport.ok, true);
    try {
      assert.equal((await healthyTransport.value.getStateSummary()).ok, true);
    } finally {
      await healthyTransport.value.shutdown();
    }
  });

  /** CODE-025: Verifies late-settling packScenarioDir inside restoreSession never invokes a freed WasmBridgeInstance. */
  test("does not invoke freed WasmBridgeInstance when async packScenarioDir settles after restoreSession ends", async () => {
    let releaseLatePack;
    const latePackGate = new Promise((resolvePack) => {
      releaseLatePack = resolvePack;
    });
    let danglingInitPromise = null;
    let invokedAfterFreeCount = 0;

    const mock = createMockWasmBridgeModule({
      onRequest(request, instanceIndex, instanceRecord) {
        if (instanceIndex === 0 && request.op === "get_state_summary") {
          throw new WebAssembly.RuntimeError("trap");
        }
        if (instanceIndex === 1 && instanceRecord.freeCount > 0) {
          invokedAfterFreeCount += 1;
        }
        return undefined;
      }
    });
    const transportResult = await createWasmEngineTransport({
      wasmModule: mock.wasmModule,
      async packScenarioDir() {
        await latePackGate;
        return { ok: true, value: new Uint8Array([0x50, 0x4b, 0x03, 0x04]) };
      },
      async restoreSession(freshTransport) {
        danglingInitPromise = freshTransport.initMatch(
          { kind: "directory_path", path: "/late/scenario" },
          DEFAULT_MATCH_SEED
        );
        return {
          ok: false,
          error: { code: "STORAGE_IO_ERROR", message: "Restore abandoned early.", retryable: false }
        };
      }
    });
    assert.equal(transportResult.ok, true);

    const recoveryFailure = await transportResult.value.getStateSummary();
    assert.equal(recoveryFailure.ok, false);
    assert.equal(recoveryFailure.error.code, "WASM_RUNTIME_RECOVERY_FAILED");
    assert.equal(mock.createdInstances[1].freeCount, 1);

    releaseLatePack();
    const danglingOutcome = await danglingInitPromise;
    assert.equal(danglingOutcome.ok, false);
    assert.equal(invokedAfterFreeCount, 0);

    const awaitedMock = createMockWasmBridgeModule({
      onRequest(request, instanceIndex) {
        if (instanceIndex === 0 && request.op === "get_state_summary") {
          throw new WebAssembly.RuntimeError("trap");
        }
        return undefined;
      }
    });
    const awaitedTransport = await createWasmEngineTransport({
      wasmModule: awaitedMock.wasmModule,
      async packScenarioDir() {
        return { ok: true, value: new Uint8Array([0x50, 0x4b, 0x03, 0x04]) };
      },
      async restoreSession(freshTransport) {
        return await freshTransport.initMatch(
          { kind: "directory_path", path: "/valid/scenario" },
          DEFAULT_MATCH_SEED
        );
      }
    });
    assert.equal(awaitedTransport.ok, true);
    try {
      const recovered = await awaitedTransport.value.getStateSummary();
      assert.equal(recovered.ok, false);
      assert.equal(recovered.error.code, "WASM_RUNTIME_RECOVERED");
    } finally {
      await awaitedTransport.value.shutdown();
    }
  });

  /** CODE-076: Verifies transport.poison(reason) during in-flight trap recovery frees fresh instance and settles callers with reason. */
  test("frees fresh instance and settles waiting callers with poison reason when poison() occurs mid-recovery", async () => {
    let markRestoreStarted;
    const restoreStarted = new Promise((resolveStarted) => {
      markRestoreStarted = resolveStarted;
    });
    let releaseRestore;
    const restoreGate = new Promise((resolveFinish) => {
      releaseRestore = resolveFinish;
    });
    const mock = createMockWasmBridgeModule({
      onRequest(request, instanceIndex) {
        if (instanceIndex === 0 && request.op === "get_state_summary") {
          throw new WebAssembly.RuntimeError("trap");
        }
        return undefined;
      }
    });
    const transportResult = await createWasmEngineTransport({
      wasmModule: mock.wasmModule,
      async restoreSession(freshTransport) {
        markRestoreStarted();
        await restoreGate;
        return await freshTransport.getStateSummary();
      }
    });
    assert.equal(transportResult.ok, true);
    const transport = transportResult.value;

    const poisonReason = {
      code: "ABORTED",
      message: "Caller poisoned transport during trap recovery.",
      retryable: false
    };
    const trapPromise = transport.getStateSummary();
    await restoreStarted;
    transport.poison(poisonReason);
    releaseRestore();

    const trapOutcome = await trapPromise;
    assert.equal(trapOutcome.ok, false);
    assert.equal(trapOutcome.error.code, "ABORTED");
    assert.equal(trapOutcome.error.message, poisonReason.message);
    assert.equal(mock.createdInstances[0].freeCount, 0);
    assert.equal(mock.createdInstances[1].freeCount, 1);
    assert.equal(transport.isPoisoned, true);
    await transport.shutdown();

    const unpoisonedMock = createMockWasmBridgeModule({
      onRequest(request, instanceIndex) {
        if (instanceIndex === 0 && request.op === "get_state_summary") {
          throw new WebAssembly.RuntimeError("trap");
        }
        return undefined;
      }
    });
    const unpoisonedTransport = await createWasmEngineTransport({
      wasmModule: unpoisonedMock.wasmModule,
      async restoreSession(freshTransport) {
        return await freshTransport.getStateSummary();
      }
    });
    assert.equal(unpoisonedTransport.ok, true);
    try {
      const recovered = await unpoisonedTransport.value.getStateSummary();
      assert.equal(recovered.ok, false);
      assert.equal(recovered.error.code, "WASM_RUNTIME_RECOVERED");
      assert.equal(unpoisonedMock.createdInstances[1].freeCount, 0);
    } finally {
      await unpoisonedTransport.value.shutdown();
    }
  });
});

/** Repair Round 2 regressions (G-5, INV-7, CODE-004, CODE-020): shutdown during initWasm recovery and packScenarioDir rejections. */
describe("WasmEngineTransport Repair Round 2 regressions (CODE-004, CODE-020)", () => {
  /** CODE-004: Verifies shutdown() while initWasm({ forceFreshInstance: true }) is pending skips restoreSession and frees the fresh instance. */
  test("skips restoreSession and frees fresh instance when shutdown() races with pending recovery initWasm", async () => {
    let markFreshInitStarted;
    const freshInitStarted = new Promise((resolve) => {
      markFreshInitStarted = resolve;
    });
    let resolveFreshInitGate;
    const freshInitGate = new Promise((resolve) => {
      resolveFreshInitGate = resolve;
    });

    const baseMock = createMockWasmBridgeModule({
      onRequest(request, instanceIndex) {
        if (instanceIndex === 0 && request.op === "get_state_summary") {
          throw new WebAssembly.RuntimeError("trap");
        }
        return undefined;
      }
    });
    const gatedWasmModule = {
      async initWasm(initOptions) {
        if (initOptions?.forceFreshInstance) {
          markFreshInitStarted();
          await freshInitGate;
        }
        return await baseMock.wasmModule.initWasm(initOptions);
      }
    };

    let restoreCalls = 0;
    const transportResult = await createWasmEngineTransport({
      wasmModule: gatedWasmModule,
      async restoreSession(freshTransport) {
        restoreCalls += 1;
        return await freshTransport.getStateSummary();
      }
    });
    assert.equal(transportResult.ok, true);
    const transport = transportResult.value;

    const trappedCallPromise = transport.getStateSummary();
    await freshInitStarted;
    const shutdownPromise = transport.shutdown();
    resolveFreshInitGate();

    const [trappedOutcome, shutdownOutcome] = await Promise.all([
      trappedCallPromise,
      shutdownPromise
    ]);
    assert.equal(shutdownOutcome.ok, true);
    assert.equal(trappedOutcome.ok, false);
    assert.equal(trappedOutcome.error.code, "ENGINE_TRANSPORT_ERROR");
    assert.equal(restoreCalls, 0);
    assert.equal(baseMock.createdInstances.length, 2);
    assert.equal(baseMock.createdInstances[0].freeCount, 0);
    assert.equal(baseMock.createdInstances[1].freeCount, 1);

    let neighborRestoreCalls = 0;
    const neighborMock = createMockWasmBridgeModule({
      onRequest(request, instanceIndex) {
        if (instanceIndex === 0 && request.op === "get_state_summary") {
          throw new WebAssembly.RuntimeError("trap");
        }
        return undefined;
      }
    });
    const neighborTransport = await createWasmEngineTransport({
      wasmModule: neighborMock.wasmModule,
      async restoreSession(freshTransport) {
        neighborRestoreCalls += 1;
        return await freshTransport.getStateSummary();
      }
    });
    assert.equal(neighborTransport.ok, true);
    try {
      const recoveredOutcome = await neighborTransport.value.getStateSummary();
      assert.equal(recoveredOutcome.ok, false);
      assert.equal(recoveredOutcome.error.code, "WASM_RUNTIME_RECOVERED");
      assert.equal(neighborRestoreCalls, 1);
    } finally {
      await neighborTransport.value.shutdown();
    }
  });

  /** CODE-020: Verifies unexpected packScenarioDir rejections resolve to SCENARIO_ARCHIVE_ERROR without rejecting initMatch. */
  test("resolves SCENARIO_ARCHIVE_ERROR when packScenarioDir rejects unexpectedly while valid bytes succeed", async () => {
    const rejectingMock = createMockWasmBridgeModule();
    const rejectingTransport = await createWasmEngineTransport({
      wasmModule: rejectingMock.wasmModule,
      async packScenarioDir() {
        throw new Error("unexpected zip rejection");
      }
    });
    assert.equal(rejectingTransport.ok, true);
    try {
      const initOutcome = await rejectingTransport.value.initMatch(
        { kind: "directory_path", path: "/virtual/rejecting-scenario" },
        DEFAULT_MATCH_SEED
      );
      assert.equal(initOutcome.ok, false);
      assert.equal(initOutcome.error.code, "SCENARIO_ARCHIVE_ERROR");
      assert.equal(initOutcome.error.retryable, false);
    } finally {
      await rejectingTransport.value.shutdown();
    }

    const neighborMock = createMockWasmBridgeModule();
    const neighborTransport = await createWasmEngineTransport({
      wasmModule: neighborMock.wasmModule,
      async packScenarioDir() {
        return { ok: true, value: new Uint8Array([0x50, 0x4b, 0x03, 0x04]) };
      }
    });
    assert.equal(neighborTransport.ok, true);
    try {
      const neighborOutcome = await neighborTransport.value.initMatch(
        { kind: "directory_path", path: "/virtual/valid-scenario" },
        DEFAULT_MATCH_SEED
      );
      assert.equal(neighborOutcome.ok, true);
    } finally {
      await neighborTransport.value.shutdown();
    }
  });
});
