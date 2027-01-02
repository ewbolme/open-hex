/** Loader of the raw module in Node (design §2.2.1, §2.9.3). */

/// <reference types="node" />

import { readFile } from "node:fs/promises";
import { createGlue } from "./nodejs/wasm_bridge_factory.js";
import type { RawModule } from "./raw_module.js";

/** The module that the build puts beside the Node wrapper. */
const BUILT_MODULE = new URL("./nodejs/wasm_bridge_bg.wasm", import.meta.url);

/** Turns a location into what the file system reads: a `file:` URL, also as text, or a path. */
function fileOf(wasmLocation: string | URL): string | URL {
  const isUrlText = typeof wasmLocation === "string" && wasmLocation.startsWith("file:");
  return isUrlText ? new URL(wasmLocation) : wasmLocation;
}

/**
 * Makes a new WebAssembly instance with new linear memory.
 *
 * @param wasmLocation - Where the `.wasm` file is, as a file path or a `file:` URL; absent for
 *   the file of the package's own build.
 * @returns The raw module of the new instance, with its linear memory as the member `memory`.
 * @throws Error (as a rejection) when the file cannot be read, compiled or instantiated.
 */
export async function loadNodeRawModule(wasmLocation?: string | URL): Promise<RawModule> {
  const wasmBytes = await readFile(fileOf(wasmLocation ?? BUILT_MODULE));
  const glue = createGlue(wasmBytes);
  return Object.assign(new glue.WasmBridgeExports(), { memory: glue.linearMemory() });
}
