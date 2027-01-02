/**
 * Checks of the JavaScript types of arguments. They run before the module is called, so that a
 * caller's mistake never reaches the generated glue code and never kills an instance (INV-12).
 */

import { invalidArgument } from "./bridge_errors.js";

/** The largest turn number that the module's 32-bit argument holds. */
const LARGEST_TURN_NUMBER = 0xffff_ffff;

/**
 * Checks an argument that crosses as bytes.
 *
 * @param argument - What the caller gave.
 * @param argumentName - The name of the argument, for the message.
 * @returns The same `Uint8Array`.
 * @throws WasmBridgeError with `INVALID_REQUEST` when it is no `Uint8Array`.
 */
export function checkedBytes(argument: unknown, argumentName: string): Uint8Array {
  if (!(argument instanceof Uint8Array)) {
    throw invalidArgument(`${argumentName} must be a Uint8Array; nothing was sent to the module`);
  }
  return argument;
}

/**
 * Checks an argument that crosses as text.
 *
 * @param argument - What the caller gave.
 * @param argumentName - The name of the argument, for the message.
 * @returns The same string.
 * @throws WasmBridgeError with `INVALID_REQUEST` when it is no string.
 */
export function checkedText(argument: unknown, argumentName: string): string {
  if (typeof argument !== "string") {
    throw invalidArgument(`${argumentName} must be a string; nothing was sent to the module`);
  }
  return argument;
}

/**
 * Checks a turn number.
 *
 * @param argument - What the caller gave.
 * @param argumentName - The name of the argument, for the message.
 * @returns The same number.
 * @throws WasmBridgeError with `INVALID_REQUEST` when it is no whole number from 0 to 2^32 - 1.
 */
export function checkedTurnNumber(argument: unknown, argumentName: string): number {
  const isTurnNumber =
    typeof argument === "number" &&
    Number.isInteger(argument) &&
    argument >= 0 &&
    argument <= LARGEST_TURN_NUMBER;
  if (!isTurnNumber) {
    throw invalidArgument(
      `${argumentName} must be a whole number from 0 to 4294967295; nothing was sent to the module`
    );
  }
  return argument;
}

/**
 * Writes a structured argument as the JSON text that crosses into the module.
 *
 * @param argument - What the caller gave.
 * @param argumentName - The name of the argument, for the message.
 * @returns The JSON text.
 * @throws WasmBridgeError with `INVALID_REQUEST` when it is no object with named fields, or holds
 *   a value that JSON cannot carry, such as a `bigint`.
 */
export function checkedJson(argument: unknown, argumentName: string): string {
  const hasNamedFields =
    typeof argument === "object" &&
    argument !== null &&
    !Array.isArray(argument) &&
    !ArrayBuffer.isView(argument);
  if (!hasNamedFields) {
    throw invalidArgument(`${argumentName} must be an object; nothing was sent to the module`);
  }
  let jsonText: string | undefined;
  try {
    jsonText = JSON.stringify(argument);
  } catch {
    jsonText = undefined;
  }
  if (typeof jsonText !== "string") {
    throw invalidArgument(
      `${argumentName} cannot be written as JSON; a 64-bit number crosses as a string`
    );
  }
  return jsonText;
}
