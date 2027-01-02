/** The functions of the main entry for one JavaScript context (design §2.2.1, §2.9.4). */

import type { InitWasmOptions, TransportModule, WasmBridgeInstance } from "./bridge_types.js";
import { InstanceKeeper } from "./instance_keeper.js";
import type { LoadRawModule } from "./raw_module.js";
import { createSharedRestore } from "./shared_restore.js";
import { createTransportModule } from "./transport_module.js";

/** The functions that the main entry offers, with a current instance of their own. */
export interface BridgeRuntime {
  /**
   * Resolves to the current instance of the JavaScript context, or makes one (design §2.2.1).
   * It rejects with a `WasmBridgeError` whose code is `MODULE_LOAD_FAILED` or `ABI_MISMATCH`.
   */
  initWasm(options?: InitWasmOptions): Promise<WasmBridgeInstance>;
  /** Creates a module object for the orchestrator's option `wasmModule`. */
  createTransportModule(): TransportModule;
  /**
   * Creates the function that loads the client's kept save once for each dead instance
   * (design §2.9.4). `restoreMatch` loads the save into the instance it is given.
   */
  createSharedRestore<Report>(
    restoreMatch: (instance: WasmBridgeInstance) => Report | Promise<Report>
  ): () => Promise<Report>;
}

/**
 * Creates the functions of the main entry with a current instance and a generation count of their
 * own.
 *
 * @param loadRawModule - Makes a new WebAssembly instance and resolves to its raw module.
 * @returns The three functions of the main entry.
 */
export function createBridgeRuntime(loadRawModule: LoadRawModule): BridgeRuntime {
  const keeper = new InstanceKeeper(loadRawModule);
  const initWasm = async (options?: InitWasmOptions): Promise<WasmBridgeInstance> =>
    (await keeper.obtain(options)).instance;
  return {
    initWasm,
    createTransportModule: () => createTransportModule(keeper),
    createSharedRestore: (restoreMatch) => createSharedRestore(() => initWasm(), restoreMatch)
  };
}
