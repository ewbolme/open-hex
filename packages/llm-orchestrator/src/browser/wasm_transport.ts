/**
 * Browser-safe `createWasmEngineTransport` implementing all 13 Cut 5 RPCs,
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
import { scrubSecrets } from "./security.js";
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

/** Mutable lifecycle state owned by a single `WasmEngineTransport` instance. */
interface WasmTransportState {
  currentInstance: WasmBridgeInstance | null;
  poisonedReason: OrchestratorError | null;
  shutDown: boolean;
  shutdownRequested: boolean;
  processingQueue: boolean;
  inFlightRecovery: Promise<void> | null;
  readonly pendingQueue: QueuedWasmOperation[];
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

/** Converts a `directory_path` scenario source into `open_hex_archive_base64` via `packScenarioDir`. */
async function packDirectorySourceIfNeeded(
  source: ScenarioLoadSource,
  packScenarioDir: WasmTransportOptions["packScenarioDir"]
): Promise<OrchestratorResult<ScenarioLoadSource>> {
  if (source.kind !== "directory_path") {
    return okResult(source);
  }
  if (packScenarioDir === undefined) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "WASM transport requires packScenarioDir to load directory_path scenarios.",
      false
    );
  }
  let packed: OrchestratorResult<Uint8Array>;
  try {
    packed = await packScenarioDir(source.path);
  } catch (caughtError) {
    const rawDetail =
      caughtError instanceof Error
        ? caughtError.message
        : "Unexpected error while packing scenario directory.";
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      scrubSecrets(`Failed to pack scenario directory: ${rawDetail}`, {}),
      false
    );
  }
  if (!packed.ok) {
    return packed;
  }
  return okResult({
    kind: "open_hex_archive_base64",
    openhex_base64: encodeUint8ArrayToBase64(packed.value)
  });
}

/** Instantiates a WASM bridge instance and verifies exact Cut 5 `PROTOCOL_ABI_VERSION` parity. */
async function initializeVerifiedWasmInstance(
  wasmModule: WasmBridgeModule,
  forceFreshInstance: boolean
): Promise<OrchestratorResult<WasmBridgeInstance>> {
  let instance: WasmBridgeInstance;
  try {
    instance = forceFreshInstance
      ? await wasmModule.initWasm({ forceFreshInstance: true })
      : await wasmModule.initWasm();
  } catch {
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      "Failed to initialize WebAssembly engine instance.",
      false
    );
  }

  let reportedAbi: string;
  try {
    reportedAbi = instance.abiVersion();
  } catch (caughtError) {
    if (!(caughtError instanceof WebAssembly.RuntimeError)) {
      freeUntrappedInstance(instance);
    }
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      "WebAssembly instance failed ABI version check.",
      false
    );
  }
  if (reportedAbi !== PROTOCOL_ABI_VERSION) {
    freeUntrappedInstance(instance);
    return errorResult(
      "ABI_VERSION_MISMATCH",
      `WASM engine ABI "${reportedAbi}" does not match expected "${PROTOCOL_ABI_VERSION}".`,
      false
    );
  }
  return okResult(instance);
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
 * `WASM_RUNTIME_RECOVERY_FAILED` without recursion, and re-checks handle liveness after any
 * async `packScenarioDir` await before invoking `freshInstance`.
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

  const checkDirectHandleLiveness = (): OrchestratorResult<void> => {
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
    return okResult(undefined);
  };

  const dispatchDirect = async (
    request: EngineTransportRequest
  ): Promise<OrchestratorResult<EngineTransportResponse>> => {
    const initialLiveness = checkDirectHandleLiveness();
    if (!initialLiveness.ok) {
      return initialLiveness;
    }

    let effectiveRequest = request;
    if (request.op === "init_match" && request.source.kind === "directory_path") {
      const packedSource = await packDirectorySourceIfNeeded(request.source, packScenarioDir);
      if (!packedSource.ok) {
        return packedSource;
      }
      // Re-check liveness after async packing so a late settlement never invokes a freed instance.
      const postPackLiveness = checkDirectHandleLiveness();
      if (!postPackLiveness.ok) {
        return postPackLiveness;
      }
      effectiveRequest = { ...request, source: packedSource.value };
    }

    const invocation = invokeWasmInstanceDirect(freshInstance, effectiveRequest);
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

/** Resolves and drains every caller waiting on `state.pendingQueue` with `error`. */
function failAllQueued(state: WasmTransportState, error: OrchestratorError): void {
  const drained = state.pendingQueue.splice(0, state.pendingQueue.length);
  for (const queued of drained) {
    queued.resolve({ ok: false, error });
  }
}

/** Settles `affectedCallers` and any newly queued callers with `error`. */
function settleRecoveryCallers(
  state: WasmTransportState,
  affectedCallers: readonly QueuedWasmOperation[],
  error: OrchestratorError
): void {
  for (const caller of affectedCallers) {
    caller.resolve({ ok: false, error });
  }
  failAllQueued(state, error);
}

/** Frees an untrapped recovery instance and settles callers when shutdown raced with recovery. */
function settleRecoveryForShutdown(
  state: WasmTransportState,
  freshInstance: WasmBridgeInstance,
  instanceTrapped: boolean,
  affectedCallers: readonly QueuedWasmOperation[]
): void {
  if (!instanceTrapped) {
    freeUntrappedInstance(freshInstance);
  }
  state.currentInstance = null;
  settleRecoveryCallers(
    state,
    affectedCallers,
    createOrchestratorError(
      "ENGINE_TRANSPORT_ERROR",
      "WASM transport shut down while trap recovery was in progress.",
      false
    )
  );
}

/** Executes quarantined single-flight trap recovery after `WebAssembly.RuntimeError`. */
async function recoverFromTrap(
  state: WasmTransportState,
  wasmModule: WasmBridgeModule,
  options: WasmTransportOptions,
  affectedCallers: readonly QueuedWasmOperation[]
): Promise<void> {
  const failRecovery = (message: string): void => {
    const failureError = createOrchestratorError("WASM_RUNTIME_RECOVERY_FAILED", message, false);
    if (state.poisonedReason === null) {
      state.poisonedReason = failureError;
    }
    settleRecoveryCallers(state, affectedCallers, state.poisonedReason);
  };

  if (options.restoreSession === undefined) {
    failRecovery("WebAssembly runtime trapped and no restoreSession callback was configured.");
    return;
  }

  const freshInstanceResult = await initializeVerifiedWasmInstance(wasmModule, true);
  if (!freshInstanceResult.ok) {
    failRecovery(freshInstanceResult.error.message);
    return;
  }
  const freshInstance = freshInstanceResult.value;

  if (state.shutdownRequested) {
    settleRecoveryForShutdown(state, freshInstance, false, affectedCallers);
    return;
  }

  if (state.poisonedReason !== null) {
    freeUntrappedInstance(freshInstance);
    state.currentInstance = null;
    settleRecoveryCallers(state, affectedCallers, state.poisonedReason);
    return;
  }

  const directRecovery = createRecoveryDirectTransport(freshInstance, options.packScenarioDir);
  let restoreSucceeded = false;
  try {
    const restoreOutcome = await options.restoreSession(directRecovery.transport, options.storage);
    restoreSucceeded = restoreOutcome.ok && !directRecovery.didTrap();
  } catch {
    restoreSucceeded = false;
  } finally {
    directRecovery.invalidate();
  }

  if (state.shutdownRequested) {
    settleRecoveryForShutdown(state, freshInstance, directRecovery.didTrap(), affectedCallers);
    return;
  }

  if (state.poisonedReason !== null) {
    if (!directRecovery.didTrap()) {
      freeUntrappedInstance(freshInstance);
    }
    state.currentInstance = null;
    settleRecoveryCallers(state, affectedCallers, state.poisonedReason);
    return;
  }

  if (!restoreSucceeded) {
    if (!directRecovery.didTrap()) {
      freeUntrappedInstance(freshInstance);
    }
    failRecovery("WebAssembly trap recovery failed while restoring pre-turn session state.");
    return;
  }

  state.currentInstance = freshInstance;
  settleRecoveryCallers(
    state,
    affectedCallers,
    createOrchestratorError(
      "WASM_RUNTIME_RECOVERED",
      "WebAssembly runtime trapped and was recovered cleanly to pre-turn state.",
      false
    )
  );
}

/** Creates the serialized queue pump and request dispatcher bound to `state`. */
function createQueuedDispatcher(
  state: WasmTransportState,
  wasmModule: WasmBridgeModule,
  options: WasmTransportOptions
): (request: EngineTransportRequest) => Promise<OrchestratorResult<EngineTransportResponse>> {
  const pumpQueue = async (): Promise<void> => {
    if (state.processingQueue) {
      return;
    }
    state.processingQueue = true;
    try {
      while (state.pendingQueue.length > 0) {
        const currentOperation = state.pendingQueue.shift()!;
        if (state.shutDown || state.shutdownRequested) {
          currentOperation.resolve(
            errorResult(
              "ENGINE_TRANSPORT_ERROR",
              "WASM engine transport has been shut down.",
              false
            )
          );
          continue;
        }
        if (state.poisonedReason !== null) {
          currentOperation.resolve({ ok: false, error: state.poisonedReason });
          continue;
        }
        if (state.currentInstance === null) {
          currentOperation.resolve(
            errorResult(
              "WASM_RUNTIME_RECOVERY_FAILED",
              "No live WebAssembly instance is available.",
              false
            )
          );
          continue;
        }

        const invocation = invokeWasmInstanceDirect(
          state.currentInstance,
          currentOperation.request
        );
        if (invocation.kind === "response") {
          currentOperation.resolve(invocation.result);
          continue;
        }

        // Quarantine trapped instance immediately (never call .free() on a trapped instance).
        state.currentInstance = null;
        const affectedCallers = [
          currentOperation,
          ...state.pendingQueue.splice(0, state.pendingQueue.length)
        ];
        const recoveryTask = recoverFromTrap(state, wasmModule, options, affectedCallers);
        state.inFlightRecovery = recoveryTask;
        try {
          await recoveryTask;
        } finally {
          state.inFlightRecovery = null;
        }
      }
    } finally {
      state.processingQueue = false;
    }
  };

  return async (
    request: EngineTransportRequest
  ): Promise<OrchestratorResult<EngineTransportResponse>> => {
    if (state.shutDown || state.shutdownRequested) {
      return errorResult(
        "ENGINE_TRANSPORT_ERROR",
        "WASM engine transport has been shut down.",
        false
      );
    }
    if (state.poisonedReason !== null) {
      return { ok: false, error: state.poisonedReason };
    }
    return await new Promise<OrchestratorResult<EngineTransportResponse>>((resolve) => {
      state.pendingQueue.push({ request, resolve });
      void pumpQueue();
    });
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

  const initialInstanceResult = await initializeVerifiedWasmInstance(wasmModule, false);
  if (!initialInstanceResult.ok) {
    return initialInstanceResult;
  }

  const state: WasmTransportState = {
    currentInstance: initialInstanceResult.value,
    poisonedReason: null,
    shutDown: false,
    shutdownRequested: false,
    processingQueue: false,
    inFlightRecovery: null,
    pendingQueue: []
  };

  const dispatchQueued = createQueuedDispatcher(state, wasmModule, options);
  const baseRpcMethods = buildEngineTransportRpcMethods(dispatchQueued);

  const transport: EngineTransport = {
    runtimeKind: "wasm",
    get isPoisoned(): boolean {
      return state.poisonedReason !== null;
    },
    poison(reason: OrchestratorError): void {
      if (state.poisonedReason === null) {
        state.poisonedReason = reason;
      }
      failAllQueued(state, state.poisonedReason);
    },
    ...baseRpcMethods,

    async initMatch(source: ScenarioLoadSource, matchSeed: MatchSeedHex) {
      if (state.shutDown || state.shutdownRequested) {
        return errorResult(
          "ENGINE_TRANSPORT_ERROR",
          "WASM engine transport has been shut down.",
          false
        );
      }
      if (state.poisonedReason !== null) {
        return { ok: false, error: state.poisonedReason };
      }
      const normalizedSource = await packDirectorySourceIfNeeded(source, options.packScenarioDir);
      if (!normalizedSource.ok) {
        return normalizedSource;
      }
      return await baseRpcMethods.initMatch(normalizedSource.value, matchSeed);
    },

    async shutdown(): Promise<OrchestratorResult<void>> {
      if (state.shutDown) {
        return okResult(undefined);
      }
      state.shutdownRequested = true;
      failAllQueued(
        state,
        createOrchestratorError(
          "ENGINE_TRANSPORT_ERROR",
          "WASM engine transport is shutting down.",
          false
        )
      );
      if (state.inFlightRecovery !== null) {
        await state.inFlightRecovery;
      }
      if (state.currentInstance !== null) {
        freeUntrappedInstance(state.currentInstance);
        state.currentInstance = null;
      }
      state.shutDown = true;
      return okResult(undefined);
    }
  };

  return okResult(transport);
}
