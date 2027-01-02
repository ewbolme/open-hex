/** The envelope call that an instance and a transport handle share (design §2.2.2, §2.7.2). */

import type { ModuleLink } from "./module_link.js";
import { textOf } from "./raw_results.js";

/** The answer to a request that is no text; it has the shape of the envelope's `error` response. */
const REQUEST_IS_NO_TEXT = JSON.stringify({
  kind: "error",
  error: {
    code: "INVALID_REQUEST",
    validation_error: null,
    fow_error_code: null,
    message: "the request must be JSON text; nothing was sent to the module"
  }
});

/**
 * Sends one envelope request into the module.
 *
 * @param link - The link to the raw module of a live instance.
 * @param rawName - The raw method: the owner's, or the one of a borrowed transport, for which
 *   `shutdown` closes nothing.
 * @param requestJson - The request as JSON text.
 * @returns The answer as JSON text. A request that is no string is answered here with
 *   `INVALID_REQUEST` and never reaches the module.
 * @throws InstanceDeadError when the call traps.
 */
export function answerEnvelope(
  link: ModuleLink,
  rawName: "handle_request" | "handle_transport_request",
  requestJson: string
): string {
  if (typeof requestJson !== "string") {
    return REQUEST_IS_NO_TEXT;
  }
  return textOf(link.call(rawName, [requestJson]));
}
