/** The ready fallback policy (design §2.5.3). Stub: it gives no policy. */

import type { FallbackPolicy } from "@open-hex/llm-orchestrator";
import type { TransportModule } from "./bridge_types.js";

/** Options of `createStandardAiFallbackPolicy`. */
export interface StandardAiFallbackPolicyOptions {
  readonly transportModule: TransportModule;
  readonly trivialPolicy: FallbackPolicy;
}

/**
 * Creates the policy that answers a failed model call with the plans of the Standard AI.
 *
 * @param options - The transport module of the orchestrator it serves, and the policy to fall back to.
 * @returns Throws until it is implemented.
 */
export function createStandardAiFallbackPolicy(
  options: StandardAiFallbackPolicyOptions
): FallbackPolicy {
  void options;
  throw new Error("not implemented: createStandardAiFallbackPolicy");
}
