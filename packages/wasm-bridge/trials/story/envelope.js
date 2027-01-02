/** Envelope requests of the trials: one call, its expected kind of answer, and the state hash. */

/**
 * Sends one envelope request through an instance.
 *
 * @param instance - A `WasmBridgeInstance`.
 * @param request - The request as an object.
 * @returns The parsed answer, also when it is an `error`.
 */
export function send(instance, request) {
  return JSON.parse(instance.handleRequest(JSON.stringify(request)));
}

/**
 * Sends one envelope request that must succeed.
 *
 * @param instance - A `WasmBridgeInstance`.
 * @param request - The request as an object.
 * @param {string} expectedKind - The `kind` of the answer.
 * @returns The parsed answer.
 * @throws Error when the answer is of another kind; the message carries the engine's answer.
 */
export function sendAccepted(instance, request, expectedKind) {
  const response = send(instance, request);
  if (response.kind !== expectedKind) {
    throw new Error(`${request.op} answered ${JSON.stringify(response).slice(0, 400)}`);
  }
  return response;
}

/** Reads the state hash of the live match. */
export function stateHash(instance) {
  return sendAccepted(instance, { op: "get_state_summary" }, "state_summary").summary.state_hash;
}
