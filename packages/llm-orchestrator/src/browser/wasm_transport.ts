/**
 * Browser-safe `createWasmEngineTransport` implementing all 12 Cut 5 RPCs,
 * serialized single-operation queueing, `directory_path` archive packing bridge,
 * quarantined `WebAssembly.RuntimeError` recovery, and mutex-synchronized
 * `shutdown()` (`design.md` §2.3.4; covers `G-5`, `INV-5`, `INV-7`).
 */

import type {
  EngineTransportRequest,
  EngineTransportResponse,
  MatchSeedHex,
  ScenarioLoadSource
} from "@open-hex/protocol-types";
import { PROTOCOL_ABI_VERSION } from "./constants.js";
import { buildEngineTransportRpcMethods, validateWireResponseEnvelope } from "./engine_wire.js";
import {
  createOrchestratorError,
  encodeUint8ArrayToBase64,
  errorResult,
  isPlainObject,
  okResult,
  parseJsonSafely
} from "./shared_helpers.js";
import type {
  EngineTransport,
  OrchestratorError,
  OrchestratorResult,
  WasmBridgeInstance,
  WasmBridgeModule,
  WasmTransportOptions
} from "./types.js";

/** Queued serialized RPC operation awaiting execution against the live WASM instance. */
interface QueuedWasmOperation {
  readonly request: EngineTransportRequest;
  readonly resolve: (result: OrchestratorResult<EngineTransportResponse>) => void;
}

/** Attempts dynamic import of optional peer `@open-hex/wasm-bridge` when no module is injected. */
async function resolveWasmBridgeModule(
  injectedModule?: WasmBridgeModule
): Promise<OrchestratorResult<WasmBridgeModule>> {
  if (injectedModule !== undefined) {
    return okResult(injectedModule);
  }
  try {
    const imported = (await import("@open-hex/wasm-bridge")) as unknown;
    if (isPlainObject(imported) && typeof imported.initWasm === "function") {
      return okResult(imported as unknown as WasmBridgeModule);
    }
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      "Optional @open-hex/wasm-bridge module does not export initWasm().",
      false
    );
  } catch {
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      "Optional @open-hex/wasm-bridge peer dependency is unavailable in this runtime.",
      false
    );
  }
}

/** Safely invokes `.free()` on an untrapped WASM instance without throwing. */
function freeUntrappedInstance(instance: WasmBridgeInstance | null): void {
  if (instance === null) {
    return;
  }
  try {
    instance.free();
  } catch {
    // Ignore secondary cleanup errors on teardown.
  }
}

/** Dispatches one Cut 5 request directly onto `instance` without touching outer queue state. */
function invokeWasmInstanceDirect(
  instance: WasmBridgeInstance,
  request: EngineTransportRequest
):
  | { readonly kind: "response"; readonly result: OrchestratorResult<EngineTransportResponse> }
  | { readonly kind: "trapped" } {
  let rawResponse: string;
  try {
    rawResponse = instance.handleRequest(JSON.stringify(request));
  } catch (caughtError) {
    if (caughtError instanceof WebAssembly.RuntimeError) {
      return { kind: "trapped" };
    }
    return {
      kind: "response",
      result: errorResult(
        "ENGINE_TRANSPORT_ERROR",
        "WebAssembly engine host threw a non-trap execution error.",
        false
      )
    };
  }

  const parsed = parseJsonSafely(rawResponse);
  if (!parsed.ok) {
    return {
      kind: "response",
      result: errorResult(
        "ENGINE_TRANSPORT_ERROR",
        "WebAssembly engine host returned malformed JSON.",
        false
      )
    };
  }
  return { kind: "response", result: validateWireResponseEnvelope(parsed.value) };
}

/**
 * Builds the recovery-scoped direct `EngineTransport` handle passed into `restoreSession`.
 *
 * Bypasses the outer queue/mutex, forbids `shutdown()`/`poison()`, maps any trap straight to
 * `WASM_RUNTIME_RECOVERY_FAILED` without recursion, and invalidates itself once recovery settles.
 */
function createRecoveryDirectTransport(
  freshInstance: WasmBridgeInstance,
  packScenarioDir: WasmTransportOptions["packScenarioDir"]
): {
  readonly transport: EngineTransport;
  readonly invalidate: () => void;
  readonly didTrap: () => boolean;
} {
  let active = true;
  let freshTrapped = false;

  const dispatchDirect = async (
    request: EngineTransportRequest
  ): Promise<OrchestratorResult<EngineTransportResponse>> => {
    if (!active) {
      return errorResult(
        "ENGINE_TRANSPORT_ERROR",
        "Recovery-scoped WASM transport handle is no longer active.",
        false
      );
    }
    if (freshTrapped) {
      return errorResult(
        "WASM_RUNTIME_RECOVERY_FAILED",
        "Fresh WebAssembly instance trapped during session restoration.",
        false
      );
    }
    if (request.op === "init_match" && request.source.kind === "directory_path") {
      if (packScenarioDir === undefined) {
        return errorResult(
          "SCENARIO_ARCHIVE_ERROR",
          "WASM transport requires packScenarioDir to load directory_path scenarios.",
          false
        );
      }
      const packed = await packScenarioDir(request.source.path);
      if (!packed.ok) {
        return packed;
      }
      request = {
        ...request,
        source: {
          kind: "open_hex_archive_base64",
          openhex_base64: encodeUint8ArrayToBase64(packed.value)
        }
      };
    }

    const invocation = invokeWasmInstanceDirect(freshInstance, request);
    if (invocation.kind === "trapped") {
      freshTrapped = true;
      return errorResult(
        "WASM_RUNTIME_RECOVERY_FAILED",
        "Fresh WebAssembly instance trapped during session restoration.",
        false
      );
    }
    return invocation.result;
  };

  const rpcMethods = buildEngineTransportRpcMethods(dispatchDirect);
  const directTransport: EngineTransport = {
    runtimeKind: "wasm",
    get isPoisoned(): boolean {
      return freshTrapped || !active;
    },
    poison(): void {
      throw new Error("poison() is forbidden on recovery-scoped WASM transport handles.");
    },
    ...rpcMethods,
    async shutdown(): Promise<OrchestratorResult<void>> {
      return errorResult(
        "ENGINE_TRANSPORT_ERROR",
        "shutdown() is forbidden on recovery-scoped WASM transport handles.",
        false
      );
    }
  };

  return {
    transport: directTransport,
    invalidate: () => {
      active = false;
    },
    didTrap: () => freshTrapped
  };
}

/**
 * Initializes the shared browser-safe WebAssembly `EngineTransport` wrapping optional
 * `@open-hex/wasm-bridge` with ABI verification, serialized execution, `directory_path`
 * archive packing support, and quarantined `WebAssembly.RuntimeError` recovery.
 *
 * @param options - Optional injected WASM module, storage adapter, directory packer, and restore hook.
 * @returns Initialized `EngineTransport` on success, or `ENGINE_TRANSPORT_ERROR` /
 * `ABI_VERSION_MISMATCH` on failure.
 */
export async function createWasmEngineTransport(
  options: WasmTransportOptions = {}
): Promise<OrchestratorResult<EngineTransport>> {
  const moduleResult = await resolveWasmBridgeModule(options.wasmModule);
  if (!moduleResult.ok) {
    return moduleResult;
  }
  const wasmModule = moduleResult.value;

  let initialInstance: WasmBridgeInstance;
  try {
    initialInstance = await wasmModule.initWasm();
  } catch {
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      "Failed to initialize WebAssembly engine instance.",
      false
    );
  }

  let initialAbi: string;
  try {
    initialAbi = initialInstance.abiVersion();
  } catch (caughtError) {
    if (!(caughtError instanceof WebAssembly.RuntimeError)) {
      freeUntrappedInstance(initialInstance);
    }
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      "WebAssembly instance failed startup ABI version check.",
      false
    );
  }
  if (initialAbi !== PROTOCOL_ABI_VERSION) {
    freeUntrappedInstance(initialInstance);
    return errorResult(
      "ABI_VERSION_MISMATCH",
      `WASM engine ABI "${initialAbi}" does not match expected "${PROTOCOL_ABI_VERSION}".`,
      false
    );
  }

  let currentInstance: WasmBridgeInstance | null = initialInstance;
  let poisonedReason: OrchestratorError | null = null;
  let shutDown = false;
  let shutdownRequested = false;
  let processingQueue = false;
  let inFlightRecovery: Promise<void> | null = null;
  const pendingQueue: QueuedWasmOperation[] = [];

  /** Resolves all currently queued callers with `error`. */
  const failAllQueued = (error: OrchestratorError): void => {
    const drained = pendingQueue.splice(0, pendingQueue.length);
    for (const queued of drained) {
      queued.resolve({ ok: false, error });
    }
  };

  /** Executes quarantined single-flight trap recovery after `WebAssembly.RuntimeError`. */
  const recoverFromTrap = async (affectedCallers: QueuedWasmOperation[]): Promise<void> => {
    const failRecovery = (message: string): void => {
      const failureError = createOrchestratorError(
        "WASM_RUNTIME_RECOVERY_FAILED",
        message,
        false
      );
      if (poisonedReason === null) {
        poisonedReason = failureError;
      }
      for (const caller of affectedCallers) {
        caller.resolve({ ok: false, error: poisonedReason });
      }
      failAllQueued(poisonedReason);
    };

    if (options.restoreSession === undefined) {
      failRecovery("WebAssembly runtime trapped and no restoreSession callback was configured.");
      return;
    }

    let freshInstance: WasmBridgeInstance;
    try {
      freshInstance = await wasmModule.initWasm({ forceFreshInstance: true });
    } catch {
      failRecovery("Failed to instantiate fresh WebAssembly instance during trap recovery.");
      return;
    }

    let freshAbi = "";
    try {
      freshAbi = freshInstance.abiVersion();
    } catch (caughtError) {
      if (!(caughtError instanceof WebAssembly.RuntimeError)) {
        freeUntrappedInstance(freshInstance);
      }
      failRecovery("Fresh WebAssembly instance failed abiVersion() during trap recovery.");
      return;
    }
    if (freshAbi !== PROTOCOL_ABI_VERSION) {
      freeUntrappedInstance(freshInstance);
      failRecovery(
        `Fresh WebAssembly instance ABI "${freshAbi}" mismatched expected "${PROTOCOL_ABI_VERSION}".`
      );
      return;
    }

    const directRecovery = createRecoveryDirectTransport(
      freshInstance,
      options.packScenarioDir
    );
    let restoreSucceeded = false;
    try {
      const restoreOutcome = await options.restoreSession(
        directRecovery.transport,
        options.storage
      );
      restoreSucceeded = restoreOutcome.ok && !directRecovery.didTrap();
    } catch {
      restoreSucceeded = false;
    } finally {
      directRecovery.invalidate();
    }

    if (shutdownRequested) {
      if (!directRecovery.didTrap()) {
        freeUntrappedInstance(freshInstance);
      }
      currentInstance = null;
      const shutdownError = createOrchestratorError(
        "ENGINE_TRANSPORT_ERROR",
        "WASM transport shut down while trap recovery was in progress.",
        false
      );
      for (const caller of affectedCallers) {
        caller.resolve({ ok: false, error: shutdownError });
      }
      failAllQueued(shutdownError);
      return;
    }

    if (!restoreSucceeded) {
      if (!directRecovery.didTrap()) {
        freeUntrappedInstance(freshInstance);
      }
      failRecovery("WebAssembly trap recovery failed while restoring pre-turn session state.");
      return;
    }

    currentInstance = freshInstance;
    const recoveredError = createOrchestratorError(
      "WASM_RUNTIME_RECOVERED",
      "WebAssembly runtime trapped and was recovered cleanly to pre-turn state.",
      false
    );
    const queuedDuringRecovery = pendingQueue.splice(0, pendingQueue.length);
    for (const caller of [...affectedCallers, ...queuedDuringRecovery]) {
      caller.resolve({ ok: false, error: recoveredError });
    }
  };

  /** Drains serialized WASM operations one by one with exclusive trap recovery coordination. */
  const pumpQueue = async (): Promise<void> => {
    if (processingQueue) {
      return;
    }
    processingQueue = true;
    try {
      while (pendingQueue.length > 0) {
        const currentOperation = pendingQueue.shift()!;
        if (shutDown || shutdownRequested) {
          currentOperation.resolve(
            errorResult("ENGINE_TRANSPORT_ERROR", "WASM engine transport has been shut down.", false)
          );
          continue;
        }
        if (poisonedReason !== null) {
          currentOperation.resolve({ ok: false, error: poisonedReason });
          continue;
        }
        if (currentInstance === null) {
          currentOperation.resolve(
            errorResult(
              "WASM_RUNTIME_RECOVERY_FAILED",
              "No live WebAssembly instance is available.",
              false
            )
          );
          continue;
        }

        const invocation = invokeWasmInstanceDirect(currentInstance, currentOperation.request);
        if (invocation.kind === "response") {
          currentOperation.resolve(invocation.result);
          continue;
        }

        // Quarantine trapped instance immediately (never call .free() on a trapped instance).
        currentInstance = null;
        const affectedCallers = [currentOperation, ...pendingQueue.splice(0, pendingQueue.length)];
        const recoveryTask = recoverFromTrap(affectedCallers);
        inFlightRecovery = recoveryTask;
        try {
          await recoveryTask;
        } finally {
          inFlightRecovery = null;
        }
      }
    } finally {
      processingQueue = false;
    }
  };

  /** Enqueues one Cut 5 request onto the serialized WASM transport queue. */
  const dispatchQueued = async (
    request: EngineTransportRequest
  ): Promise<OrchestratorResult<EngineTransportResponse>> => {
    if (shutDown || shutdownRequested) {
      return errorResult(
        "ENGINE_TRANSPORT_ERROR",
        "WASM engine transport has been shut down.",
        false
      );
    }
    if (poisonedReason !== null) {
      return { ok: false, error: poisonedReason };
    }
    return await new Promise<OrchestratorResult<EngineTransportResponse>>((resolve) => {
      pendingQueue.push({ request, resolve });
      void pumpQueue();
    });
  };

  const baseRpcMethods = buildEngineTransportRpcMethods(dispatchQueued);

  const transport: EngineTransport = {
    runtimeKind: "wasm",
    get isPoisoned(): boolean {
      return poisonedReason !== null;
    },
    poison(reason: OrchestratorError): void {
      if (poisonedReason === null) {
        poisonedReason = reason;
      }
      failAllQueued(poisonedReason);
    },
    ...baseRpcMethods,

    async initMatch(source: ScenarioLoadSource, matchSeed: MatchSeedHex) {
      if (shutDown || shutdownRequested) {
        return errorResult(
          "ENGINE_TRANSPORT_ERROR",
          "WASM engine transport has been shut down.",
          false
        );
      }
      if (poisonedReason !== null) {
        return { ok: false, error: poisonedReason };
      }
      if (source.kind === "directory_path") {
        if (options.packScenarioDir === undefined) {
          return errorResult(
            "SCENARIO_ARCHIVE_ERROR",
            "WASM transport requires packScenarioDir to load directory_path scenarios.",
            false
          );
        }
        const packed = await options.packScenarioDir(source.path);
        if (!packed.ok) {
          return packed;
        }
        const convertedSource: ScenarioLoadSource = {
          kind: "open_hex_archive_base64",
          openhex_base64: encodeUint8ArrayToBase64(packed.value)
        };
        return await baseRpcMethods.initMatch(convertedSource, matchSeed);
      }
      return await baseRpcMethods.initMatch(source, matchSeed);
    },

    async shutdown(): Promise<OrchestratorResult<void>> {
      if (shutDown) {
        return okResult(undefined);
      }
      shutdownRequested = true;
      failAllQueued(
        createOrchestratorError(
          "ENGINE_TRANSPORT_ERROR",
          "WASM engine transport is shutting down.",
          false
        )
      );
      if (inFlightRecovery !== null) {
        await inFlightRecovery;
      }
      if (currentInstance !== null) {
        freeUntrappedInstance(currentInstance);
        currentInstance = null;
      }
      shutDown = true;
      return okResult(undefined);
    }
  };

  return okResult(transport);
}
