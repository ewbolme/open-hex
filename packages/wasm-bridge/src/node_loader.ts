/** Loader of the raw module in Node (design §2.9.3). Stub: it loads nothing. */

/**
 * Makes a new WebAssembly instance with new linear memory.
 *
 * @param wasmLocation - Where the `.wasm` file is; absent for the file of the package's own build.
 * @returns Rejects until it is implemented.
 */
export async function loadNodeRawModule(wasmLocation?: string | URL): Promise<object> {
  void wasmLocation;
  throw new Error("not implemented: loadNodeRawModule");
}
