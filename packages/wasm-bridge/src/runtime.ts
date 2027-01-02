/** The wrapper of one JavaScript context (design §2.2.1). Stub: no function is implemented. */

import type { BridgeRuntime, LoadRawModule } from "./bridge_types.js";

/**
 * Creates the functions of the main entry with a current instance and a generation count of their
 * own.
 *
 * @param loadRawModule - Makes a new WebAssembly instance and resolves to its raw exports object.
 * @returns The functions of the main entry, each of which throws until it is implemented.
 */
export function createBridgeRuntime(loadRawModule: LoadRawModule): BridgeRuntime {
  void loadRawModule;
  return {
    async initWasm() {
      throw new Error("not implemented: initWasm");
    },
    createTransportModule() {
      throw new Error("not implemented: createTransportModule");
    },
    createSharedRestore() {
      throw new Error("not implemented: createSharedRestore");
    }
  };
}
