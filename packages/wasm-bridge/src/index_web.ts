/** Main entry of the package for pages and workers (design §2.9.3). Stub: it has no loader yet. */

import { createBridgeRuntime } from "./runtime.js";

export { InstanceDeadError, WasmBridgeError } from "./bridge_errors.js";
export type * from "./bridge_types.js";

export const { initWasm, createTransportModule, createSharedRestore } = createBridgeRuntime(
  async () => {
    throw new Error("not implemented: the web loader");
  }
);
