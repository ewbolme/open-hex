/**
 * The wrapper's one link to the raw module of an instance: it makes every call into the module,
 * knows whether the instance is live, dead or freed, and drops the module when it ends (design
 * §2.2.1, §2.7.2, §2.9.1).
 */

import { InstanceDeadError, WasmBridgeError, wrapperErrorDetails } from "./bridge_errors.js";
import type { RawArgument, RawMethodName, RawModule } from "./raw_module.js";

/** Where an instance is in its life (design §2.9.1). */
export type LifeState = "live" | "dead" | "freed";

/** The fields of a raw outcome, read and copied out of the module. */
export interface RawResult {
  /** The `BridgeErrorDto` of a refusal, as JSON text. */
  readonly errorJson: string | undefined;
  /** The text of a call that gives text. */
  readonly text: string | undefined;
  /** The bytes of a call that gives bytes. */
  readonly bytes: Uint8Array | undefined;
}

/** The link between the wrapper's objects of one instance and its raw module. */
export class ModuleLink {
  /** The raw module while the instance is live, so that the engine can reclaim it afterwards. */
  #rawModule: RawModule | null;
  /** Whether the instance is live, dead after a trap, or freed. */
  #lifeState: LifeState = "live";
  /** Whether a fresh instance has taken this one's place. */
  #isReplaced = false;

  /**
   * @param rawModule - The raw module of a new instance.
   */
  constructor(rawModule: RawModule) {
    this.#rawModule = rawModule;
  }

  /** Where the instance is in its life. */
  get lifeState(): LifeState {
    return this.#lifeState;
  }

  /** Whether a newer instance has become the current one of the JavaScript context. */
  get isReplaced(): boolean {
    return this.#isReplaced;
  }

  /**
   * Refuses a call on an instance that is no longer live.
   *
   * @throws InstanceDeadError on a dead instance.
   * @throws WasmBridgeError with `INSTANCE_FREED` on a freed one.
   */
  assertLive(): void {
    if (this.#lifeState === "dead") {
      throw new InstanceDeadError();
    }
    if (this.#lifeState === "freed") {
      throw new WasmBridgeError(wrapperErrorDetails("INSTANCE_FREED"));
    }
  }

  /**
   * Calls one raw method and copies its outcome out of the module.
   *
   * @param rawName - The raw method.
   * @param rawArguments - Its arguments, already checked.
   * @returns The fields of the outcome.
   * @throws InstanceDeadError on a dead instance, and when anything is thrown out of the module:
   *   the instance is then dead and the thrown value is the error's `cause`.
   * @throws WasmBridgeError with `INSTANCE_FREED` on a freed instance.
   */
  call(rawName: RawMethodName, rawArguments: readonly RawArgument[]): RawResult {
    this.assertLive();
    const rawModule = this.#rawModule as RawModule;
    try {
      const outcome = rawModule[rawName](...rawArguments);
      // The getters run in the module too, so they are read inside the same guard.
      const result = { errorJson: outcome.error_json, text: outcome.text, bytes: outcome.bytes };
      outcome.free();
      return result;
    } catch (thrownByModule) {
      this.#lifeState = "dead";
      this.#rawModule = null;
      throw new InstanceDeadError(thrownByModule);
    }
  }

  /** Frees the module of a live instance; on a dead or freed one it does nothing. */
  free(): void {
    if (this.#lifeState !== "live") {
      return;
    }
    const rawModule = this.#rawModule as RawModule;
    this.#lifeState = "freed";
    this.#rawModule = null;
    try {
      rawModule.free();
    } catch {
      // The instance is given up either way; a module that fails while it is freed changes nothing.
    }
  }

  /** Ends the instance because a newer one has become the current one. */
  retire(): void {
    this.free();
    this.#isReplaced = true;
  }
}
