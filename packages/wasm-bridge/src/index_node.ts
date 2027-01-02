/** Main entry of the package in Node (design §2.9.3). */

import { loadNodeRawModule } from "./node_loader.js";
import { createBridgeRuntime } from "./runtime.js";

export { InstanceDeadError, WasmBridgeError } from "./bridge_errors.js";
export type * from "./bridge_types.js";

export const { initWasm, createTransportModule, createSharedRestore } =
  createBridgeRuntime(loadNodeRawModule);
