/** Public types of the package (design §2.2.1). Stub: the typed methods of an instance are missing. */

/** Options of `initWasm`. */
export interface InitWasmOptions {
  readonly forceFreshInstance?: boolean;
  readonly wasmLocation?: string | URL;
}

/** Borrowed access of the orchestrator to one instance. */
export interface TransportHandle {
  abiVersion(): string;
  handleRequest(requestJson: string): string;
  free(): void;
}

/** One WebAssembly instance with its three slots. */
export interface WasmBridgeInstance extends TransportHandle {
  readonly generation: number;
}

/** Module object for the orchestrator's option `wasmModule`. */
export interface TransportModule {
  initWasm(options?: InitWasmOptions): Promise<TransportHandle>;
}

/** The functions that the main entry offers for one JavaScript context. */
export interface BridgeRuntime {
  initWasm(options?: InitWasmOptions): Promise<WasmBridgeInstance>;
  createTransportModule(): TransportModule;
  createSharedRestore<Report>(
    restoreMatch: (instance: WasmBridgeInstance) => Report | Promise<Report>
  ): () => Promise<Report>;
}

/** Makes a new WebAssembly instance and resolves to its raw exports object. */
export type LoadRawModule = (wasmLocation?: string | URL) => Promise<object>;
