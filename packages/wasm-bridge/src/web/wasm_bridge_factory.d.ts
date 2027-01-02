/**
 * Shape of `dist/web/wasm_bridge_factory.js`, which the build makes from the glue code that
 * `wasm-bindgen` generates for the web (`scripts/glue_factory.mjs`).
 */

import type { RawModule } from "../raw_module.js";

/** The glue code of one WebAssembly instance in a page or a worker. */
export interface WebGlue {
  /**
   * Fetches, compiles and instantiates the module. Without a location it takes
   * `wasm_bridge_bg.wasm` beside the glue code. It rejects when the file cannot be fetched,
   * compiled or instantiated.
   */
  init(location?: { readonly module_or_path: string | URL }): Promise<unknown>;
  /** The export class of the crate; making one gives the raw module of the instance. */
  readonly WasmBridgeExports: new () => RawModule;
  /** Returns the linear memory of the instance, once `init` has resolved. */
  linearMemory(): WebAssembly.Memory;
}

/**
 * Creates glue code with a state of its own, so that its instance has new linear memory.
 *
 * @returns The glue code, not yet initialized.
 */
export function createGlue(): WebGlue;
