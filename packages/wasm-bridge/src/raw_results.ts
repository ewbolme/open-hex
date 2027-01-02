/** Turns the outcome of a raw call into what a method of an instance gives its caller. */

import type { BridgeErrorDto } from "@open-hex/protocol-types";
import { WasmBridgeError, wrapperErrorDetails } from "./bridge_errors.js";
import type { RawResult } from "./module_link.js";

/** Throws the refusal of the module, when the outcome is one. */
function throwIfRefused(result: RawResult): void {
  if (result.errorJson !== undefined) {
    throw new WasmBridgeError(parseModuleJson<BridgeErrorDto>(result.errorJson));
  }
}

/** Parses JSON text that the module wrote. */
function parseModuleJson<Value>(jsonText: string): Value {
  try {
    return JSON.parse(jsonText) as Value;
  } catch (cause) {
    throw new WasmBridgeError(wrapperErrorDetails("INTERNAL_ERROR"), { cause });
  }
}

/** Builds the error of an outcome that lacks the field its method gives. */
function missingResult(): WasmBridgeError {
  return new WasmBridgeError(wrapperErrorDetails("INTERNAL_ERROR"));
}

/**
 * Reads the text of a call that gives text.
 *
 * @throws WasmBridgeError with the module's refusal, or `INTERNAL_ERROR` when there is no text.
 */
export function textOf(result: RawResult): string {
  throwIfRefused(result);
  if (result.text === undefined) {
    throw missingResult();
  }
  return result.text;
}

/**
 * Reads the structured value of a call, which crosses as JSON text.
 *
 * @throws WasmBridgeError with the module's refusal, or `INTERNAL_ERROR` when there is no value.
 */
export function valueOf<Value>(result: RawResult): Value {
  return parseModuleJson<Value>(textOf(result));
}

/**
 * Reads the bytes of a call that gives bytes. They are a copy outside linear memory.
 *
 * @throws WasmBridgeError with the module's refusal, or `INTERNAL_ERROR` when there are no bytes.
 */
export function bytesOf(result: RawResult): Uint8Array {
  throwIfRefused(result);
  if (result.bytes === undefined) {
    throw missingResult();
  }
  return result.bytes;
}

/**
 * Ends a call that gives nothing.
 *
 * @throws WasmBridgeError with the module's refusal.
 */
export function nothingOf(result: RawResult): void {
  throwIfRefused(result);
}
