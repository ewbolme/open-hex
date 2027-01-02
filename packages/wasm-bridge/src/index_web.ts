/** Main entry of the package for pages and workers (design §2.9.3). It imports nothing from Node. */

import { createBridgeRuntime } from "./runtime.js";
import { loadWebRawModule } from "./web_loader.js";

export { InstanceDeadError, WasmBridgeError } from "./bridge_errors.js";
export type * from "./bridge_types.js";

const runtime = createBridgeRuntime(loadWebRawModule);

/**
 * Resolves to the current instance of the JavaScript context, or makes one when there is none,
 * when the current one is dead or freed, or when `forceFreshInstance` is set (design §2.2.1).
 *
 * @param options - Optional: `forceFreshInstance`, and `wasmLocation` for a moved `.wasm` file.
 * @returns The live instance; its `abiVersion()` equals the version of the generated types.
 * @throws WasmBridgeError (as a rejection) with `MODULE_LOAD_FAILED` when the module cannot be
 *   loaded, and with `ABI_MISMATCH` when its version differs; a live instance then stays current.
 */
export const initWasm = runtime.initWasm;

/**
 * Creates the module object for the orchestrator's option `wasmModule` (design §2.2.1). Its
 * `initWasm` gives the orchestrator a handle that borrows the current instance, so that the
 * client and the orchestrator work on the same match.
 *
 * @returns The transport module; it throws nothing itself.
 */
export const createTransportModule = runtime.createTransportModule;

/**
 * Creates the function that restores the client's match after a trap (design §2.9.4), for the
 * client's own recovery and for the `restoreSession` callback that it gives the orchestrator.
 *
 * @param restoreMatch - The client's function that loads its kept save into the instance given.
 * @returns A function without parameters. Each call takes the current instance and runs
 *   `restoreMatch` on it, unless that instance is restored already or is being restored: the
 *   call then gets that restore's result. A failed restore rejects for its callers, and the
 *   next call runs again.
 */
export const createSharedRestore = runtime.createSharedRestore;
