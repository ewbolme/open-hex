/**
 * Shape of `dist/nodejs/wasm_bridge_factory.js`, which the build makes from the glue code that
 * `wasm-bindgen` generates for Node (`scripts/glue_factory.mjs`).
 */

import type { RawModule } from "../raw_module.js";

/** The glue code of one WebAssembly instance in Node. */
export interface NodeGlue {
  /** The export class of the crate; making one gives the raw module of the instance. */
  readonly WasmBridgeExports: new () => RawModule;
  /** Returns the linear memory of the instance. */
  linearMemory(): WebAssembly.Memory;
}

/**
 * Compiles and instantiates a module with new linear memory.
 *
 * @param wasmBytes - The bytes of `wasm_bridge_bg.wasm`.
 * @returns The glue code of the new instance.
 * @throws WebAssembly.CompileError or WebAssembly.LinkError when the bytes are no such module.
 */
export function createGlue(wasmBytes: Uint8Array): NodeGlue;
