/** Main entry of the package for pages and workers (design §2.9.3). It imports nothing from Node. */

import { createBridgeRuntime } from "./runtime.js";
import { loadWebRawModule } from "./web_loader.js";

export { InstanceDeadError, WasmBridgeError } from "./bridge_errors.js";
export type * from "./bridge_types.js";

export const { initWasm, createTransportModule, createSharedRestore } =
  createBridgeRuntime(loadWebRawModule);
