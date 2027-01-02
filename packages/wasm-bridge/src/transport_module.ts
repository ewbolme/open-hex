/** `createTransportModule` and its borrowed handles (design §2.2.1, §2.7.2). */

import { InstanceDeadError, WasmBridgeError, wrapperErrorDetails } from "./bridge_errors.js";
import type { InitWasmOptions, TransportHandle, TransportModule } from "./bridge_types.js";
import { answerEnvelope } from "./envelope_call.js";
import { registerFallbackPlanners } from "./fallback_planners.js";
import type { InstanceKeeper, KeptInstance } from "./instance_keeper.js";
import type { ModuleLink } from "./module_link.js";
import { textOf } from "./raw_results.js";

/**
 * A handle on one instance. It is bound to that instance and never follows a later one. The
 * interface `TransportHandle` says what each method does.
 */
class BorrowedHandle implements TransportHandle {
  /** The link to the raw module of the instance that this handle borrows. */
  readonly #link: ModuleLink;
  /** Whether `free()` has ended this handle. */
  #isDetached = false;

  /**
   * @param link - The link to the raw module of the instance that is live now.
   */
  constructor(link: ModuleLink) {
    this.#link = link;
  }

  /**
   * Refuses a call through a handle that has ended, for the handle's own reason: a dead or
   * replaced instance looks dead, so that the orchestrator starts its recovery.
   */
  #assertBound(): void {
    if (this.#isDetached) {
      throw new WasmBridgeError(wrapperErrorDetails("INSTANCE_FREED"));
    }
    if (this.#link.isReplaced) {
      throw new InstanceDeadError();
    }
    this.#link.assertLive();
  }

  /** @inheritDoc */
  abiVersion(): string {
    this.#assertBound();
    return textOf(this.#link.call("abi_version", []));
  }

  /** @inheritDoc */
  handleRequest(requestJson: string): string {
    this.#assertBound();
    return answerEnvelope(this.#link, "handle_transport_request", requestJson);
  }

  /** @inheritDoc */
  free(): void {
    this.#isDetached = true;
  }
}

/** Tells whether the planners of a kept instance may still be called. */
function isLiveAndCurrent({ link }: KeptInstance): boolean {
  return link.lifeState === "live" && !link.isReplaced;
}

/**
 * Creates a module object for the orchestrator's option `wasmModule`.
 *
 * @param keeper - The keeper of the JavaScript context whose current instance the handles borrow.
 * @returns The module. Its `initWasm` never retires a live instance; it rejects with a
 *   `WasmBridgeError` as the main `initWasm` does when no instance can be made.
 */
export function createTransportModule(keeper: InstanceKeeper): TransportModule {
  let newestBorrowed: KeptInstance | null = null;
  const transportModule: TransportModule = {
    /** @inheritDoc */
    async initWasm(options?: InitWasmOptions): Promise<TransportHandle> {
      const kept = await keeper.obtain({ wasmLocation: options?.wasmLocation });
      newestBorrowed = kept;
      return new BorrowedHandle(kept.link);
    }
  };
  registerFallbackPlanners(transportModule, () =>
    newestBorrowed !== null && isLiveAndCurrent(newestBorrowed) ? newestBorrowed.instance : null
  );
  return transportModule;
}
