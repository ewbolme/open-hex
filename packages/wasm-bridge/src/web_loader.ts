/** Loader of the raw module in a page or a worker (design §2.2.1, §2.9.3). */

import type { RawModule } from "./raw_module.js";
import { createGlue } from "./web/wasm_bridge_factory.js";

/**
 * Makes a new WebAssembly instance with new linear memory.
 *
 * @param wasmLocation - The address of the `.wasm` file; absent for the file beside the glue
 *   code of the package's own build.
 * @returns The raw module of the new instance, with its linear memory as the member `memory`.
 * @throws Error (as a rejection) when the file cannot be fetched, compiled or instantiated.
 */
export async function loadWebRawModule(wasmLocation?: string | URL): Promise<RawModule> {
  const glue = createGlue();
  await glue.init(wasmLocation === undefined ? undefined : { module_or_path: wasmLocation });
  return Object.assign(new glue.WasmBridgeExports(), { memory: glue.linearMemory() });
}
