/**
 * The current instance of one JavaScript context: when one is made, which number it gets and how
 * the former one is retired (design §2.2.1; INV-8, INV-9).
 */

import { PROTOCOL_ABI_VERSION } from "@open-hex/protocol-types";
import { WasmBridgeError, wrapperErrorDetails } from "./bridge_errors.js";
import type { InitWasmOptions, WasmBridgeInstance } from "./bridge_types.js";
import { createInstance } from "./instance.js";
import { ModuleLink } from "./module_link.js";
import type { LoadRawModule } from "./raw_module.js";
import { textOf } from "./raw_results.js";

/** One instance as the wrapper keeps it: the owner's object and the link to its raw module. */
export interface KeptInstance {
  /** The object that `initWasm` hands out. */
  readonly instance: WasmBridgeInstance;
  /** The link to the raw module, which knows whether the instance is live. */
  readonly link: ModuleLink;
}

/** Keeps the one live instance of a JavaScript context and serves the calls for it in order. */
export class InstanceKeeper {
  /** The loader of the environment, Node or web. */
  readonly #loadRawModule: LoadRawModule;
  /**
   * Where the next instance is loaded from: the newest `wasmLocation` a caller gave, unless no
   * instance could be made from it. `undefined` means the file beside the glue code.
   */
  #wasmLocation: string | URL | undefined;
  /** How many instances of this context have passed their checks. */
  #generationCount = 0;
  /** The instance that `obtain` hands out while it is live. */
  #current: KeptInstance | null = null;
  /** Settles when every call made so far has been served; it never rejects. */
  #served: Promise<unknown> = Promise.resolve();

  /**
   * @param loadRawModule - Makes a new WebAssembly instance and resolves to its raw module.
   */
  constructor(loadRawModule: LoadRawModule) {
    this.#loadRawModule = loadRawModule;
  }

  /**
   * Resolves to the current instance, or to a new one when `forceFreshInstance` is set or the
   * current one is dead, freed or absent. Calls are served in the order made.
   *
   * The keeper sets no deadline on the loading of the module: while a load has not settled,
   * every later call waits behind it, a forced fresh instance too. The client supplies the
   * deadline, and treats a load that does not settle as a page that failed to load.
   *
   * @param options - The options of `initWasm`.
   * @returns The instance that is current once this call is served.
   * @throws WasmBridgeError with `MODULE_LOAD_FAILED` or `ABI_MISMATCH` (as a rejection) when no
   *   instance could be made; an instance that was live then stays the current one, and a
   *   `wasmLocation` of that call is forgotten.
   */
  obtain(options: InitWasmOptions = {}): Promise<KeptInstance> {
    const kept = this.#served.then(() => this.#serve(options));
    this.#served = kept.catch(() => undefined);
    return kept;
  }

  /** Serves one call once all earlier ones are served. */
  async #serve({ forceFreshInstance, wasmLocation }: InitWasmOptions): Promise<KeptInstance> {
    const formerLocation = this.#wasmLocation;
    if (wasmLocation !== undefined) {
      this.#wasmLocation = wasmLocation;
    }
    const current = this.#current;
    if (forceFreshInstance !== true && current?.link.lifeState === "live") {
      return current;
    }
    try {
      return await this.#makeCurrent();
    } catch (failure) {
      // Recovery after a trap names no location, so it must find the last one that worked.
      this.#wasmLocation = formerLocation;
      throw failure;
    }
  }

  /** Makes a new instance, checks it, and only then retires the former one. */
  async #makeCurrent(): Promise<KeptInstance> {
    const link = await this.#loadCheckedModule();
    const former = this.#current;
    this.#generationCount += 1;
    this.#current = { instance: createInstance(link, this.#generationCount), link };
    former?.link.retire();
    return this.#current;
  }

  /** Loads a raw module and frees it again when it has another version than the types. */
  async #loadCheckedModule(): Promise<ModuleLink> {
    let link: ModuleLink;
    let moduleAbiVersion: string;
    try {
      link = new ModuleLink(await this.#loadRawModule(this.#wasmLocation));
      moduleAbiVersion = textOf(link.call("abi_version", []));
    } catch (cause) {
      throw new WasmBridgeError(wrapperErrorDetails("MODULE_LOAD_FAILED"), { cause });
    }
    if (moduleAbiVersion !== PROTOCOL_ABI_VERSION) {
      link.free();
      throw new WasmBridgeError(
        wrapperErrorDetails("ABI_MISMATCH", {
          module_abi_version: moduleAbiVersion,
          types_abi_version: PROTOCOL_ABI_VERSION
        })
      );
    }
    return link;
  }
}
