/** Error classes of the package, and the errors that the wrapper itself raises (design §2.7.2). */

import type { BridgeErrorDto } from "@open-hex/protocol-types";

/** The bridge error codes that the wrapper raises without an answer of the module. */
export type WrapperErrorCode =
  | "MODULE_LOAD_FAILED"
  | "ABI_MISMATCH"
  | "INSTANCE_DEAD"
  | "INSTANCE_FREED"
  | "INVALID_REQUEST"
  | "INTERNAL_ERROR";

/** Fixed text for a developer's log: what was refused and what the caller does next. */
const WRAPPER_MESSAGES: Readonly<Record<WrapperErrorCode, string>> = {
  MODULE_LOAD_FAILED:
    "the .wasm file could not be fetched, compiled or instantiated; check wasmLocation and the build",
  ABI_MISMATCH:
    "the module and the TypeScript types come from different builds; rebuild the package and its types together",
  INSTANCE_DEAD:
    "this instance has trapped and is dead; make a fresh instance with initWasm() and load the last save",
  INSTANCE_FREED:
    "this instance or handle was freed or replaced; take the current instance with initWasm()",
  INVALID_REQUEST: "an argument has the wrong type; nothing was sent to the module",
  INTERNAL_ERROR: "the module gave a result that the wrapper cannot read"
};

/**
 * Builds the `BridgeErrorDto` of an error that the wrapper raises itself.
 *
 * @param code - The bridge error code.
 * @param overrides - Fields that differ from the standard details of that code, such as a more
 *   exact `message` or the two versions of `ABI_MISMATCH`.
 * @returns The details with every field present.
 */
export function wrapperErrorDetails(
  code: WrapperErrorCode,
  overrides: Partial<BridgeErrorDto> = {}
): BridgeErrorDto {
  return {
    code,
    message: WRAPPER_MESSAGES[code],
    scenario_error: null,
    fow_error_code: null,
    match_protocol_error_code: null,
    standard_ai_error_code: null,
    turn_discarded: false,
    match_closed: false,
    module_abi_version: null,
    types_abi_version: null,
    ...overrides
  };
}

/** A refused call of an instance, or an `initWasm` that made no instance. */
export class WasmBridgeError extends Error {
  /** The `BridgeErrorDto` of the failure. */
  readonly details: BridgeErrorDto;

  /**
   * @param details - The `BridgeErrorDto` of the failure; its `message` becomes the error's.
   * @param options - The `cause`, when another exception led to this one.
   */
  constructor(details: BridgeErrorDto, options?: ErrorOptions) {
    super(details.message, options);
    this.name = "WasmBridgeError";
    this.details = details;
  }
}

/**
 * A call on an instance that has trapped. It is a `WebAssembly.RuntimeError` because the
 * orchestrator starts its recovery on that class only.
 */
export class InstanceDeadError extends WebAssembly.RuntimeError {
  /** The `BridgeErrorDto` whose `code` is `INSTANCE_DEAD`. */
  readonly details: BridgeErrorDto;

  /**
   * @param thrownByModule - What came out of the call that killed the instance; given only on
   *   that call, where it becomes the `cause`.
   */
  constructor(...thrownByModule: [cause?: unknown]) {
    const details = wrapperErrorDetails("INSTANCE_DEAD");
    super(details.message);
    this.name = "InstanceDeadError";
    this.details = details;
    if (thrownByModule.length > 0) {
      this.cause = thrownByModule[0];
    }
  }
}

/** Builds the error of a call whose argument has a wrong type. */
export function invalidArgument(message: string): WasmBridgeError {
  return new WasmBridgeError(wrapperErrorDetails("INVALID_REQUEST", { message }));
}
