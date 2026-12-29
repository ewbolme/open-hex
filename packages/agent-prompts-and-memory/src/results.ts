/**
 * Shared result constructors, non-reflecting error helpers, UTF-8 byte measurement
 * and code-point-safe truncation, prototype-safe plain-object guards, canonical
 * JSON serialization, and deep-freeze utilities.
 */

import { MAX_JSON_DEPTH } from "./constants.js";
import type {
  PromptMemoryError,
  PromptMemoryErrorCode,
  PromptMemoryErrorDetail,
  PromptMemoryResult
} from "./types.js";

/** Canonical identifier regex shared across `@open-hex/protocol-types` IDs. */
export const IDENTIFIER_PATTERN = /^[a-z][a-z0-9_-]{0,63}$/u;

/** Lowercase 64-character hexadecimal SHA-256 digest regex. */
export const DIGEST_HEX_PATTERN = /^[0-9a-f]{64}$/u;

/** Prototype-polluting property names rejected across schemas, allowlists, and lookups. */
const PROTOTYPE_POLLUTING_KEYS = new Set<string>([
  "__proto__",
  "constructor",
  "prototype"
]);

/** Constructs a successful `PromptMemoryResult`. */
export function okResult<Value>(value: Value): PromptMemoryResult<Value> {
  return { ok: true, value };
}

/** Constructs a failed `PromptMemoryResult` with non-reflecting diagnostics. */
export function errorResult<Value = never>(
  code: PromptMemoryErrorCode,
  message: string,
  details: readonly PromptMemoryErrorDetail[] = []
): PromptMemoryResult<Value> {
  const error: PromptMemoryError = { code, message, details };
  return { ok: false, error };
}

/** Constructs a failed `PromptMemoryResult` carrying one non-reflecting detail entry. */
export function singleDetailError<Value = never>(
  code: PromptMemoryErrorCode,
  message: string,
  path: string,
  detailCode: string,
  summary: string
): PromptMemoryResult<Value> {
  return errorResult(code, message, [{ path, code: detailCode, summary }]);
}

/** Compares two strings strictly in UTF-16 code-point order without locale dependency. */
export function compareCodePoints(left: string, right: string): number {
  if (left < right) {
    return -1;
  }
  if (left > right) {
    return 1;
  }
  return 0;
}

/** Returns true when `key` is a prototype-polluting object property name. */
export function isPrototypePollutingKey(key: string): boolean {
  return PROTOTYPE_POLLUTING_KEYS.has(key);
}

/** Returns true when `candidate` is a non-null plain object (excluding arrays and class instances). */
export function isPlainObject(candidate: unknown): candidate is Record<string, unknown> {
  if (typeof candidate !== "object" || candidate === null || Array.isArray(candidate)) {
    return false;
  }
  const prototype = Object.getPrototypeOf(candidate);
  return prototype === Object.prototype || prototype === null;
}

/** Prototype-safe own property lookup that rejects prototype-polluting keys. */
export function getOwnProperty<Value>(
  record: Readonly<Record<string, Value>>,
  key: string
): Value | undefined {
  if (isPrototypePollutingKey(key) || !Object.hasOwn(record, key)) {
    return undefined;
  }
  return record[key];
}

/** Returns true when `candidate` is a string matching the protocol identifier regex. */
export function isValidIdentifier(candidate: unknown): candidate is string {
  return (
    typeof candidate === "string" &&
    !isPrototypePollutingKey(candidate) &&
    IDENTIFIER_PATTERN.test(candidate)
  );
}

/** Returns true when `candidate` is a safe integer within `[0, 4_294_967_295]`. */
export function isSafeUint32(candidate: unknown): candidate is number {
  return (
    typeof candidate === "number" &&
    Number.isInteger(candidate) &&
    candidate >= 0 &&
    candidate <= 4_294_967_295
  );
}

/** Returns true when `candidate` is a safe integer within `[0, 65_535]`. */
export function isSafeUint16(candidate: unknown): candidate is number {
  return (
    typeof candidate === "number" &&
    Number.isInteger(candidate) &&
    candidate >= 0 &&
    candidate <= 65_535
  );
}

/** Returns true when `candidate` is a safe integer within `[minimum, maximum]`. */
export function isSafeIntegerInRange(
  candidate: unknown,
  minimum: number,
  maximum: number
): candidate is number {
  return (
    typeof candidate === "number" &&
    Number.isSafeInteger(candidate) &&
    candidate >= minimum &&
    candidate <= maximum
  );
}

/** Computes the exact UTF-8 byte length of `text` without allocating a byte buffer. */
export function utf8ByteLength(text: string): number {
  let totalBytes = 0;
  for (let index = 0; index < text.length; index += 1) {
    const codeUnit = text.charCodeAt(index);
    if (codeUnit < 0x80) {
      totalBytes += 1;
    } else if (codeUnit < 0x800) {
      totalBytes += 2;
    } else if (
      codeUnit >= 0xd800 &&
      codeUnit <= 0xdbff &&
      index + 1 < text.length
    ) {
      const nextUnit = text.charCodeAt(index + 1);
      if (nextUnit >= 0xdc00 && nextUnit <= 0xdfff) {
        totalBytes += 4;
        index += 1;
      } else {
        totalBytes += 3;
      }
    } else {
      totalBytes += 3;
    }
  }
  return totalBytes;
}

/** Counts Unicode scalar values (code points) in `text` for JSON Schema string length checks. */
export function unicodeCodePointLength(text: string): number {
  let count = 0;
  for (let index = 0; index < text.length; index += 1) {
    const codeUnit = text.charCodeAt(index);
    if (
      codeUnit >= 0xd800 &&
      codeUnit <= 0xdbff &&
      index + 1 < text.length
    ) {
      const nextUnit = text.charCodeAt(index + 1);
      if (nextUnit >= 0xdc00 && nextUnit <= 0xdfff) {
        index += 1;
      }
    }
    count += 1;
  }
  return count;
}

/** Truncates `text` strictly on UTF-8 code-point boundaries so its byte length never exceeds `maxBytes`. */
export function truncateUtf8ToBytes(text: string, maxBytes: number): string {
  if (maxBytes <= 0 || text.length === 0) {
    return "";
  }
  let usedBytes = 0;
  let endIndex = 0;
  for (let index = 0; index < text.length; index += 1) {
    const codeUnit = text.charCodeAt(index);
    let stepBytes = 3;
    let stepUnits = 1;
    if (codeUnit < 0x80) {
      stepBytes = 1;
    } else if (codeUnit < 0x800) {
      stepBytes = 2;
    } else if (
      codeUnit >= 0xd800 &&
      codeUnit <= 0xdbff &&
      index + 1 < text.length
    ) {
      const nextUnit = text.charCodeAt(index + 1);
      if (nextUnit >= 0xdc00 && nextUnit <= 0xdfff) {
        stepBytes = 4;
        stepUnits = 2;
      }
    }
    if (usedBytes + stepBytes > maxBytes) {
      break;
    }
    usedBytes += stepBytes;
    endIndex = index + stepUnits;
    if (stepUnits === 2) {
      index += 1;
    }
  }
  return text.slice(0, endIndex);
}

/** Recursively verifies that every string in `candidate` is well-formed UTF-16 within `maxDepth`. */
export function hasWellFormedStringsDeep(
  candidate: unknown,
  maxDepth: number = MAX_JSON_DEPTH
): boolean {
  const activeAncestors = new Set<object>();

  /** Traverses one value checking string well-formedness, cycles, and nesting depth. */
  function inspect(current: unknown, containerDepth: number): boolean {
    if (typeof current === "string") {
      return current.isWellFormed();
    }
    if (current === null || typeof current !== "object") {
      return true;
    }
    const nextDepth = containerDepth + 1;
    if (nextDepth > maxDepth || activeAncestors.has(current)) {
      return false;
    }
    activeAncestors.add(current);
    if (Array.isArray(current)) {
      for (let index = 0; index < current.length; index += 1) {
        if (!inspect(current[index], nextDepth)) {
          activeAncestors.delete(current);
          return false;
        }
      }
    } else {
      const keys = Object.keys(current as Record<string, unknown>);
      for (let index = 0; index < keys.length; index += 1) {
        const key = keys[index]!;
        if (!key.isWellFormed()) {
          activeAncestors.delete(current);
          return false;
        }
        if (!inspect((current as Record<string, unknown>)[key], nextDepth)) {
          activeAncestors.delete(current);
          return false;
        }
      }
    }
    activeAncestors.delete(current);
    return true;
  }

  return inspect(candidate, 0);
}

/** Measures whether `candidate` stays within `maxDepth` container nesting levels without cycles. */
export function exceedsJsonDepth(
  candidate: unknown,
  maxDepth: number = MAX_JSON_DEPTH
): boolean {
  const activeAncestors = new Set<object>();

  /** Recursively checks container depth and reference acyclicity. */
  function check(current: unknown, containerDepth: number): boolean {
    if (current === null || typeof current !== "object") {
      return false;
    }
    const nextDepth = containerDepth + 1;
    if (nextDepth > maxDepth || activeAncestors.has(current)) {
      return true;
    }
    activeAncestors.add(current);
    if (Array.isArray(current)) {
      for (let index = 0; index < current.length; index += 1) {
        if (check(current[index], nextDepth)) {
          activeAncestors.delete(current);
          return true;
        }
      }
    } else {
      const keys = Object.keys(current as Record<string, unknown>);
      for (let index = 0; index < keys.length; index += 1) {
        if (check((current as Record<string, unknown>)[keys[index]!], nextDepth)) {
          activeAncestors.delete(current);
          return true;
        }
      }
    }
    activeAncestors.delete(current);
    return false;
  }

  return check(candidate, 0);
}

/** Serializes a JSON-compatible value deterministically with UTF-16 code-point sorted object keys. */
export function canonicalJsonStringify(
  value: unknown,
  maxDepth: number = MAX_JSON_DEPTH
): string {
  const activeAncestors = new Set<object>();

  /** Serializes a single node with bounded container depth and sorted keys. */
  function serialize(current: unknown, containerDepth: number): string {
    if (current === null) {
      return "null";
    }
    const valueType = typeof current;
    if (valueType === "boolean" || valueType === "string") {
      return JSON.stringify(current);
    }
    if (valueType === "number") {
      return Number.isFinite(current as number) ? JSON.stringify(current) : "null";
    }
    if (valueType !== "object") {
      return "null";
    }
    const nextDepth = containerDepth + 1;
    if (nextDepth > maxDepth || activeAncestors.has(current as object)) {
      throw new RangeError("Exceeded maximum canonical JSON serialization depth.");
    }
    activeAncestors.add(current as object);
    let rendered: string;
    if (Array.isArray(current)) {
      const serializedItems: string[] = [];
      for (let index = 0; index < current.length; index += 1) {
        const element = current[index];
        serializedItems.push(
          element === undefined ? "null" : serialize(element, nextDepth)
        );
      }
      rendered = `[${serializedItems.join(",")}]`;
    } else {
      const record = current as Record<string, unknown>;
      const sortedKeys = Object.keys(record).sort(compareCodePoints);
      const serializedEntries: string[] = [];
      for (let index = 0; index < sortedKeys.length; index += 1) {
        const key = sortedKeys[index]!;
        const propertyValue = record[key];
        if (propertyValue === undefined) {
          continue;
        }
        serializedEntries.push(
          `${JSON.stringify(key)}:${serialize(propertyValue, nextDepth)}`
        );
      }
      rendered = `{${serializedEntries.join(",")}}`;
    }
    activeAncestors.delete(current as object);
    return rendered;
  }

  return serialize(value, 0);
}

/** Recursively freezes an object graph in place so callers cannot mutate cached structures. */
export function deepFreeze<Target>(target: Target): Target {
  const visited = new Set<object>();

  /** Freezes a single object node and all reachable child objects. */
  function freezeNode(current: unknown): void {
    if (current === null || typeof current !== "object" || visited.has(current)) {
      return;
    }
    visited.add(current);
    if (Array.isArray(current)) {
      for (let index = 0; index < current.length; index += 1) {
        freezeNode(current[index]);
      }
    } else {
      const record = current as Record<string, unknown>;
      const keys = Object.keys(record);
      for (let index = 0; index < keys.length; index += 1) {
        freezeNode(record[keys[index]!]);
      }
    }
    Object.freeze(current);
  }

  freezeNode(target);
  return target;
}

/** Returns a deep structural clone of a plain JSON-compatible value without using prototypes. */
export function cloneJsonValue<Target>(source: Target): Target {
  if (source === null || typeof source !== "object") {
    return source;
  }
  if (Array.isArray(source)) {
    return source.map((element) => cloneJsonValue(element)) as unknown as Target;
  }
  const cloned: Record<string, unknown> = {};
  const record = source as Record<string, unknown>;
  const keys = Object.keys(record);
  for (let index = 0; index < keys.length; index += 1) {
    const key = keys[index]!;
    cloned[key] = cloneJsonValue(record[key]);
  }
  return cloned as Target;
}
