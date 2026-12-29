/**
 * Shared result constructors, non-reflecting error helpers, UTF-8 byte measurement
 * and code-point-safe truncation, prototype-safe plain-object guards, strict JSON
 * equality, canonical JSON serialization, and deep-freeze/clone utilities.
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

/** Prototype-polluting property names rejected across schemas, allowlists, and lookups. */
const PROTOTYPE_POLLUTING_KEYS = new Set<string>([
  "__proto__",
  "constructor",
  "prototype"
]);

/** UTF-8 byte width and UTF-16 code-unit span for one Unicode code point at a string offset. */
interface Utf8CodePointStep {
  readonly bytes: number;
  readonly units: number;
}

/**
 * Constructs a successful `PromptMemoryResult` wrapping `value`.
 *
 * @param value - Payload value returned to the caller on success.
 * @returns Discriminated `{ ok: true, value }` result.
 */
export function okResult<Value>(value: Value): PromptMemoryResult<Value> {
  return { ok: true, value };
}

/**
 * Constructs a failed `PromptMemoryResult` carrying strictly non-reflecting diagnostics.
 *
 * @param code - Machine-readable `PromptMemoryErrorCode`.
 * @param message - Static non-reflecting summary message safe for retry prompts.
 * @param details - Optional array of canonical-path diagnostic detail records.
 * @returns Discriminated `{ ok: false, error }` result.
 */
export function errorResult<Value = never>(
  code: PromptMemoryErrorCode,
  message: string,
  details: readonly PromptMemoryErrorDetail[] = []
): PromptMemoryResult<Value> {
  const error: PromptMemoryError = { code, message, details };
  return { ok: false, error };
}

/**
 * Constructs a failed `PromptMemoryResult` carrying exactly one non-reflecting detail entry.
 *
 * @param code - Machine-readable top-level error code.
 * @param message - Static non-reflecting top-level error message.
 * @param path - Canonical schema property path (never interpolating unknown keys or values).
 * @param detailCode - Machine-readable sub-code identifying the specific failure.
 * @param summary - Static non-reflecting detail summary.
 * @returns Discriminated `{ ok: false, error }` result with one detail element.
 */
export function singleDetailError<Value = never>(
  code: PromptMemoryErrorCode,
  message: string,
  path: string,
  detailCode: string,
  summary: string
): PromptMemoryResult<Value> {
  return errorResult(code, message, [{ path, code: detailCode, summary }]);
}

/**
 * Compares two strings strictly in UTF-16 code-point order without locale dependency.
 *
 * @param left - First string operand.
 * @param right - Second string operand.
 * @returns `-1` if `left < right`, `1` if `left > right`, or `0` if equal.
 */
export function compareCodePoints(left: string, right: string): number {
  if (left < right) {
    return -1;
  }
  if (left > right) {
    return 1;
  }
  return 0;
}

/**
 * Reports whether `key` is a prototype-polluting object property name (`__proto__`,
 * `constructor`, or `prototype`).
 *
 * @param key - Property key string to inspect.
 * @returns `true` when `key` must be rejected from schema, allowlist, or map lookups.
 */
export function isPrototypePollutingKey(key: string): boolean {
  return PROTOTYPE_POLLUTING_KEYS.has(key);
}

/**
 * Reports whether `candidate` is a non-null plain object (excluding arrays and class instances).
 *
 * @param candidate - Arbitrary runtime value to inspect.
 * @returns `true` when `candidate` has `Object.prototype` or `null` prototype.
 */
export function isPlainObject(candidate: unknown): candidate is Record<string, unknown> {
  if (typeof candidate !== "object" || candidate === null || Array.isArray(candidate)) {
    return false;
  }
  const prototype = Object.getPrototypeOf(candidate);
  return prototype === Object.prototype || prototype === null;
}

/**
 * Performs a prototype-safe own-property lookup that rejects prototype-polluting keys.
 *
 * @param record - Plain record object to read from.
 * @param key - Property key to resolve.
 * @returns The own property value if present and safe, or `undefined` otherwise.
 */
export function getOwnProperty<Value>(
  record: Readonly<Record<string, Value>>,
  key: string
): Value | undefined {
  if (isPrototypePollutingKey(key) || !Object.hasOwn(record, key)) {
    return undefined;
  }
  return record[key];
}

/**
 * Reports whether `candidate` is a non-polluting string matching `IDENTIFIER_PATTERN`.
 *
 * @param candidate - Runtime value to check.
 * @returns `true` when `candidate` is a valid lowercase protocol identifier string.
 */
export function isValidIdentifier(candidate: unknown): candidate is string {
  return (
    typeof candidate === "string" &&
    !isPrototypePollutingKey(candidate) &&
    IDENTIFIER_PATTERN.test(candidate)
  );
}

/**
 * Reports whether `candidate` is a safe integer within the unsigned 32-bit range `[0, 4_294_967_295]`.
 *
 * @param candidate - Runtime value to check.
 * @returns `true` when `candidate` is an integer in `[0, 4_294_967_295]`.
 */
export function isSafeUint32(candidate: unknown): candidate is number {
  return (
    typeof candidate === "number" &&
    Number.isInteger(candidate) &&
    candidate >= 0 &&
    candidate <= 4_294_967_295
  );
}

/**
 * Reports whether `candidate` is a JavaScript safe integer within `[minimum, maximum]`.
 *
 * @param candidate - Runtime value to check.
 * @param minimum - Inclusive lower bound.
 * @param maximum - Inclusive upper bound.
 * @returns `true` when `candidate` is a safe integer inside `[minimum, maximum]`.
 */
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

/** Measures the UTF-8 byte width and UTF-16 unit length of one code point starting at `index`. */
function measureCodePointUtf8Step(text: string, index: number): Utf8CodePointStep {
  const codeUnit = text.charCodeAt(index);
  if (codeUnit < 0x80) {
    return { bytes: 1, units: 1 };
  }
  if (codeUnit < 0x800) {
    return { bytes: 2, units: 1 };
  }
  if (codeUnit >= 0xd800 && codeUnit <= 0xdbff && index + 1 < text.length) {
    const nextUnit = text.charCodeAt(index + 1);
    if (nextUnit >= 0xdc00 && nextUnit <= 0xdfff) {
      return { bytes: 4, units: 2 };
    }
  }
  return { bytes: 3, units: 1 };
}

/**
 * Computes the exact UTF-8 byte length of `text` without allocating an encoded byte buffer.
 *
 * @param text - UTF-16 string to measure.
 * @returns Exact non-negative UTF-8 byte count.
 */
export function utf8ByteLength(text: string): number {
  let totalBytes = 0;
  for (let index = 0; index < text.length; ) {
    const step = measureCodePointUtf8Step(text, index);
    totalBytes += step.bytes;
    index += step.units;
  }
  return totalBytes;
}

/**
 * Counts Unicode scalar values (code points) in `text` for Draft 2020-12 string length rules.
 *
 * @param text - UTF-16 string to measure.
 * @returns Count of Unicode code points (treating valid surrogate pairs as length 1).
 */
export function unicodeCodePointLength(text: string): number {
  let count = 0;
  for (let index = 0; index < text.length; ) {
    const step = measureCodePointUtf8Step(text, index);
    count += 1;
    index += step.units;
  }
  return count;
}

/**
 * Truncates `text` strictly on UTF-8 code-point boundaries so its UTF-8 byte length never
 * exceeds `maxBytes` and no surrogate pair is split.
 *
 * @param text - Source string to truncate.
 * @param maxBytes - Maximum permitted UTF-8 byte length (`<= 0` returns `""`).
 * @returns Prefix of `text` whose UTF-8 byte length is `<= maxBytes`.
 */
export function truncateUtf8ToBytes(text: string, maxBytes: number): string {
  if (maxBytes <= 0 || text.length === 0) {
    return "";
  }
  let usedBytes = 0;
  let endIndex = 0;
  for (let index = 0; index < text.length; ) {
    const step = measureCodePointUtf8Step(text, index);
    if (usedBytes + step.bytes > maxBytes) {
      break;
    }
    usedBytes += step.bytes;
    endIndex = index + step.units;
    index += step.units;
  }
  return text.slice(0, endIndex);
}

/** Traverses one value checking UTF-16 string well-formedness, acyclicity, and container depth. */
function inspectWellFormedStringsNode(
  current: unknown,
  containerDepth: number,
  maxDepth: number,
  activeAncestors: Set<object>
): boolean {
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
  try {
    if (Array.isArray(current)) {
      for (let index = 0; index < current.length; index += 1) {
        if (!inspectWellFormedStringsNode(current[index], nextDepth, maxDepth, activeAncestors)) {
          return false;
        }
      }
      return true;
    }
    const record = current as Record<string, unknown>;
    const keys = Object.keys(record);
    for (let index = 0; index < keys.length; index += 1) {
      const key = keys[index]!;
      if (!key.isWellFormed()) {
        return false;
      }
      if (!inspectWellFormedStringsNode(record[key], nextDepth, maxDepth, activeAncestors)) {
        return false;
      }
    }
    return true;
  } finally {
    activeAncestors.delete(current);
  }
}

/**
 * Recursively verifies that every string value and object key in `candidate` is well-formed
 * UTF-16, acyclic, and within `maxDepth` container levels.
 *
 * @param candidate - Arbitrary value or object graph to inspect.
 * @param maxDepth - Maximum permitted container nesting depth (defaults to `MAX_JSON_DEPTH`).
 * @returns `true` if all strings/keys are well-formed within `maxDepth` without cycles; `false` otherwise.
 */
export function hasWellFormedStringsDeep(
  candidate: unknown,
  maxDepth: number = MAX_JSON_DEPTH
): boolean {
  return inspectWellFormedStringsNode(candidate, 0, maxDepth, new Set<object>());
}

/** Recursively checks whether a container graph exceeds `maxDepth` or contains reference cycles. */
function checkExceedsDepthNode(
  current: unknown,
  containerDepth: number,
  maxDepth: number,
  activeAncestors: Set<object>
): boolean {
  if (current === null || typeof current !== "object") {
    return false;
  }
  const nextDepth = containerDepth + 1;
  if (nextDepth > maxDepth || activeAncestors.has(current)) {
    return true;
  }
  activeAncestors.add(current);
  try {
    if (Array.isArray(current)) {
      for (let index = 0; index < current.length; index += 1) {
        if (checkExceedsDepthNode(current[index], nextDepth, maxDepth, activeAncestors)) {
          return true;
        }
      }
      return false;
    }
    const record = current as Record<string, unknown>;
    const keys = Object.keys(record);
    for (let index = 0; index < keys.length; index += 1) {
      if (checkExceedsDepthNode(record[keys[index]!], nextDepth, maxDepth, activeAncestors)) {
        return true;
      }
    }
    return false;
  } finally {
    activeAncestors.delete(current);
  }
}

/**
 * Reports whether `candidate` exceeds `maxDepth` container nesting levels or contains any
 * circular object reference (shared acyclic DAG references are permitted).
 *
 * @param candidate - Arbitrary runtime value to inspect.
 * @param maxDepth - Inclusive maximum container nesting depth (defaults to `MAX_JSON_DEPTH`).
 * @returns `true` when `candidate` exceeds `maxDepth` or contains a cycle; `false` otherwise.
 */
export function exceedsJsonDepth(
  candidate: unknown,
  maxDepth: number = MAX_JSON_DEPTH
): boolean {
  return checkExceedsDepthNode(candidate, 0, maxDepth, new Set<object>());
}

/** Serializes one node canonically with code-point sorted keys, depth bounds, and cycle rejection. */
function serializeCanonicalNode(
  current: unknown,
  containerDepth: number,
  maxDepth: number,
  activeAncestors: Set<object>
): string {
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
  try {
    if (Array.isArray(current)) {
      const serializedItems: string[] = [];
      for (let index = 0; index < current.length; index += 1) {
        const element = current[index];
        serializedItems.push(
          element === undefined
            ? "null"
            : serializeCanonicalNode(element, nextDepth, maxDepth, activeAncestors)
        );
      }
      return `[${serializedItems.join(",")}]`;
    }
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
        `${JSON.stringify(key)}:${serializeCanonicalNode(propertyValue, nextDepth, maxDepth, activeAncestors)}`
      );
    }
    return `{${serializedEntries.join(",")}}`;
  } finally {
    activeAncestors.delete(current as object);
  }
}

/**
 * Serializes a JSON-compatible value deterministically with UTF-16 code-point sorted object keys.
 *
 * @param value - JSON-compatible value to serialize.
 * @param maxDepth - Maximum container nesting depth (defaults to `MAX_JSON_DEPTH`).
 * @returns Canonical minified JSON string.
 * @throws {RangeError} When `value` exceeds `maxDepth` or contains a circular reference.
 */
export function canonicalJsonStringify(
  value: unknown,
  maxDepth: number = MAX_JSON_DEPTH
): string {
  return serializeCanonicalNode(value, 0, maxDepth, new Set<object>());
}

/** Compares two arrays element-by-element under strict JSON equality without sparse holes. */
function compareStrictJsonArrays(
  leftArray: readonly unknown[],
  rightArray: readonly unknown[],
  nextDepth: number,
  maxDepth: number,
  leftAncestors: Set<object>,
  rightAncestors: Set<object>
): boolean {
  if (leftArray.length !== rightArray.length) {
    return false;
  }
  for (let index = 0; index < leftArray.length; index += 1) {
    if (
      !Object.hasOwn(leftArray, index) ||
      !Object.hasOwn(rightArray, index) ||
      !compareStrictJsonNodes(
        leftArray[index],
        rightArray[index],
        nextDepth,
        maxDepth,
        leftAncestors,
        rightAncestors
      )
    ) {
      return false;
    }
  }
  return true;
}

/** Compares two plain objects by exact own-key sets and strict JSON property values. */
function compareStrictJsonObjects(
  left: Record<string, unknown>,
  right: Record<string, unknown>,
  nextDepth: number,
  maxDepth: number,
  leftAncestors: Set<object>,
  rightAncestors: Set<object>
): boolean {
  const leftKeys = Object.keys(left);
  const rightKeys = Object.keys(right);
  if (leftKeys.length !== rightKeys.length) {
    return false;
  }
  for (let index = 0; index < leftKeys.length; index += 1) {
    const key = leftKeys[index]!;
    if (isPrototypePollutingKey(key) || !Object.hasOwn(right, key)) {
      return false;
    }
    if (
      !compareStrictJsonNodes(
        left[key],
        right[key],
        nextDepth,
        maxDepth,
        leftAncestors,
        rightAncestors
      )
    ) {
      return false;
    }
  }
  return true;
}

/** Recursively compares two strict JSON values without lossy coercion of non-JSON JS types. */
function compareStrictJsonNodes(
  left: unknown,
  right: unknown,
  containerDepth: number,
  maxDepth: number,
  leftAncestors: Set<object>,
  rightAncestors: Set<object>
): boolean {
  if (left === null || right === null) {
    return left === right;
  }
  const leftType = typeof left;
  if (leftType !== typeof right) {
    return false;
  }
  if (leftType === "boolean" || leftType === "string") {
    return left === right;
  }
  if (leftType === "number") {
    return Number.isFinite(left as number) && Number.isFinite(right as number) && left === right;
  }
  if (leftType !== "object") {
    return false;
  }

  const nextDepth = containerDepth + 1;
  const leftObject = left as object;
  const rightObject = right as object;
  if (nextDepth > maxDepth || leftAncestors.has(leftObject) || rightAncestors.has(rightObject)) {
    throw new RangeError("Exceeded maximum strict JSON comparison depth.");
  }

  const leftIsArray = Array.isArray(left);
  if (leftIsArray !== Array.isArray(right)) {
    return false;
  }

  leftAncestors.add(leftObject);
  rightAncestors.add(rightObject);
  try {
    if (leftIsArray) {
      return compareStrictJsonArrays(
        left as readonly unknown[],
        right as readonly unknown[],
        nextDepth,
        maxDepth,
        leftAncestors,
        rightAncestors
      );
    }
    if (!isPlainObject(left) || !isPlainObject(right)) {
      return false;
    }
    return compareStrictJsonObjects(
      left,
      right,
      nextDepth,
      maxDepth,
      leftAncestors,
      rightAncestors
    );
  } finally {
    leftAncestors.delete(leftObject);
    rightAncestors.delete(rightObject);
  }
}

/**
 * Performs strict JSON-value deep equality without lossy coercion, rejecting `undefined`,
 * `NaN`, `Infinity`, functions, symbols, non-plain objects, prototype-polluting keys, and
 * extra own `undefined`-valued object properties.
 *
 * @param left - First JSON candidate value.
 * @param right - Second JSON candidate value.
 * @param maxDepth - Maximum container nesting depth (defaults to `MAX_JSON_DEPTH`).
 * @returns `true` if both operands are strictly valid, structurally equal JSON values.
 * @throws {RangeError} When either operand exceeds `maxDepth` or contains a reference cycle.
 */
export function areJsonValuesEqual(
  left: unknown,
  right: unknown,
  maxDepth: number = MAX_JSON_DEPTH
): boolean {
  return compareStrictJsonNodes(
    left,
    right,
    0,
    maxDepth,
    new Set<object>(),
    new Set<object>()
  );
}

/** Serializes one strict JSON node to an injective canonical string, returning `null` for non-JSON values. */
function serializeStrictJsonNode(
  current: unknown,
  containerDepth: number,
  maxDepth: number,
  activeAncestors: Set<object>
): string | null {
  if (current === null) {
    return "null";
  }
  const valueType = typeof current;
  if (valueType === "boolean" || valueType === "string") {
    return JSON.stringify(current);
  }
  if (valueType === "number") {
    return Number.isFinite(current as number) ? JSON.stringify(current) : null;
  }
  if (valueType !== "object") {
    return null;
  }

  const nextDepth = containerDepth + 1;
  const container = current as object;
  if (nextDepth > maxDepth || activeAncestors.has(container)) {
    throw new RangeError("Exceeded maximum strict JSON key depth.");
  }

  activeAncestors.add(container);
  try {
    if (Array.isArray(current)) {
      const renderedItems: string[] = [];
      for (let index = 0; index < current.length; index += 1) {
        if (!Object.hasOwn(current, index)) {
          return null;
        }
        const rendered = serializeStrictJsonNode(
          current[index],
          nextDepth,
          maxDepth,
          activeAncestors
        );
        if (rendered === null) {
          return null;
        }
        renderedItems.push(rendered);
      }
      return `[${renderedItems.join(",")}]`;
    }

    if (!isPlainObject(current)) {
      return null;
    }
    const sortedKeys = Object.keys(current).sort(compareCodePoints);
    const renderedEntries: string[] = [];
    for (let index = 0; index < sortedKeys.length; index += 1) {
      const key = sortedKeys[index]!;
      if (isPrototypePollutingKey(key)) {
        return null;
      }
      const renderedValue = serializeStrictJsonNode(
        current[key],
        nextDepth,
        maxDepth,
        activeAncestors
      );
      if (renderedValue === null) {
        return null;
      }
      renderedEntries.push(`${JSON.stringify(key)}:${renderedValue}`);
    }
    return `{${renderedEntries.join(",")}}`;
  } finally {
    activeAncestors.delete(container);
  }
}

/**
 * Serializes a strictly valid JSON value into an injective canonical string key suitable for
 * $O(n)$ `uniqueItems` deduplication. Returns `null` if `value` contains any non-JSON type
 * (`undefined`, `NaN`, `Infinity`, symbol, function, non-plain object, prototype-polluting key,
 * or own `undefined` property).
 *
 * @param value - Candidate value to encode.
 * @param maxDepth - Maximum container nesting depth (defaults to `MAX_JSON_DEPTH`).
 * @returns Canonical JSON string key, or `null` when `value` is not strictly JSON-compatible.
 * @throws {RangeError} When `value` exceeds `maxDepth` or contains a circular reference.
 */
export function strictJsonCanonicalKey(
  value: unknown,
  maxDepth: number = MAX_JSON_DEPTH
): string | null {
  return serializeStrictJsonNode(value, 0, maxDepth, new Set<object>());
}

/** Recursively freezes one reachable object node and all its own properties. */
function freezeObjectNode(current: unknown, visited: Set<object>): void {
  if (current === null || typeof current !== "object" || visited.has(current)) {
    return;
  }
  visited.add(current);
  if (Array.isArray(current)) {
    for (let index = 0; index < current.length; index += 1) {
      freezeObjectNode(current[index], visited);
    }
  } else {
    const record = current as Record<string, unknown>;
    const keys = Object.keys(record);
    for (let index = 0; index < keys.length; index += 1) {
      freezeObjectNode(record[keys[index]!], visited);
    }
  }
  Object.freeze(current);
}

/**
 * Recursively freezes an object graph in place (cycle-safe) so callers cannot mutate cached
 * schemas, partitions, or allowlist tables.
 *
 * @param target - Root value or object graph to freeze.
 * @returns The same `target` reference after recursive freezing.
 */
export function deepFreeze<Target>(target: Target): Target {
  freezeObjectNode(target, new Set<object>());
  return target;
}

/** Clones one acyclic JSON node with depth bounds and prototype-safe property definition. */
function cloneJsonNode(
  source: unknown,
  containerDepth: number,
  maxDepth: number,
  activeAncestors: Set<object>
): unknown {
  if (source === null || typeof source !== "object") {
    return source;
  }
  const nextDepth = containerDepth + 1;
  const container = source as object;
  if (nextDepth > maxDepth || activeAncestors.has(container)) {
    throw new RangeError("Exceeded maximum cloneJsonValue depth or encountered a cycle.");
  }
  activeAncestors.add(container);
  try {
    if (Array.isArray(source)) {
      const clonedArray: unknown[] = new Array(source.length);
      for (let index = 0; index < source.length; index += 1) {
        clonedArray[index] = cloneJsonNode(source[index], nextDepth, maxDepth, activeAncestors);
      }
      return clonedArray;
    }
    const clonedObject: Record<string, unknown> = {};
    const record = source as Record<string, unknown>;
    const keys = Object.keys(record);
    for (let index = 0; index < keys.length; index += 1) {
      const key = keys[index]!;
      if (isPrototypePollutingKey(key)) {
        throw new TypeError("Cannot clone object containing a prototype-polluting key.");
      }
      Object.defineProperty(clonedObject, key, {
        value: cloneJsonNode(record[key], nextDepth, maxDepth, activeAncestors),
        enumerable: true,
        writable: true,
        configurable: true
      });
    }
    return clonedObject;
  } finally {
    activeAncestors.delete(container);
  }
}

/**
 * Returns a deep structural clone of an acyclic plain JSON-compatible value while guarding
 * against cycles, depth overflow, and prototype-polluting keys via `Object.defineProperty`.
 *
 * @param source - Value or object graph to clone.
 * @param maxDepth - Maximum container nesting depth (defaults to `MAX_JSON_DEPTH`).
 * @returns Deep structural copy of `source`.
 * @throws {RangeError} When `source` exceeds `maxDepth` or contains a circular reference.
 * @throws {TypeError} When `source` contains a prototype-polluting property key.
 */
export function cloneJsonValue<Target>(
  source: Target,
  maxDepth: number = MAX_JSON_DEPTH
): Target {
  return cloneJsonNode(source, 0, maxDepth, new Set<object>()) as Target;
}
