/** Error classes of the package (design §2.7.2). Stub: only what the tests need in order to load. */

/** A refused call of an instance, or an `initWasm` that made no instance. */
export class WasmBridgeError extends Error {
  /** The `BridgeErrorDto` of the failure; typed once that type is generated. */
  declare readonly details: unknown;
}

/** A call on an instance that has trapped. The orchestrator starts its recovery on this class. */
export class InstanceDeadError extends WebAssembly.RuntimeError {
  /** The `BridgeErrorDto` whose `code` is `INSTANCE_DEAD`; typed once that type is generated. */
  declare readonly details: unknown;
}
