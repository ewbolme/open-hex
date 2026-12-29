/**
 * Pure-TypeScript, CSP-safe (zero `eval`/`new Function`) Draft 2020-12 JSON Schema
 * validator bounded by `MAX_JSON_DEPTH` with prototype-safe key lookups, RFC 6901
 * `#/$defs/...` unescaping, cycle guards, strict JSON value equality, and $O(n)$
 * `uniqueItems` validation (`design.md` §2.3.1, `INV-2`, `INV-7`).
 */

import { MAX_JSON_DEPTH } from "./constants.js";
import {
  areJsonValuesEqual,
  errorResult,
  isPlainObject,
  isPrototypePollutingKey,
  okResult,
  singleDetailError,
  strictJsonCanonicalKey,
  unicodeCodePointLength
} from "./results.js";
import type {
  JsonSchemaObject,
  PromptMemoryErrorDetail,
  PromptMemoryResult
} from "./types.js";

/** Complete set of Draft 2020-12 keywords supported by Cut 6's validator. */
export const SUPPORTED_SCHEMA_KEYWORDS = new Set<string>([
  "$schema",
  "title",
  "description",
  "default",
  "$defs",
  "$ref",
  "type",
  "properties",
  "required",
  "additionalProperties",
  "propertyNames",
  "oneOf",
  "anyOf",
  "const",
  "enum",
  "items",
  "uniqueItems",
  "minItems",
  "maxItems",
  "minimum",
  "maximum",
  "minLength",
  "maxLength",
  "pattern",
  "format"
]);

/** Supported integer `format` annotations emitted by `schemars 1.2.3`. */
export const SUPPORTED_INTEGER_FORMATS = new Set<string>([
  "uint8",
  "uint16",
  "uint32",
  "int32",
  "int64"
]);

/** Supported JSON Schema primitive and structural `type` keywords. */
const VALID_SCHEMA_TYPES = new Set<string>([
  "null",
  "boolean",
  "integer",
  "number",
  "string",
  "array",
  "object"
]);

/** Prefix required on all supported local Draft 2020-12 JSON Pointer `$ref` targets. */
export const LOCAL_DEFS_REF_PREFIX = "#/$defs/";

/** Maximum number of compiled regular expressions retained in `PATTERN_CACHE`. */
const MAX_PATTERN_CACHE_ENTRIES = 512;

/** Bounded FIFO cache of compiled Unicode-mode regular expressions keyed by schema `pattern`. */
const PATTERN_CACHE = new Map<string, RegExp>();

/** Shared traversal state for validating a schema object graph. */
interface SchemaInspectionState {
  readonly rootSchema: JsonSchemaObject;
  readonly activeAncestors: Set<object>;
  readonly verifiedMaxDepth: Map<object, number>;
}

/** Shared traversal state for validating a candidate value against a root schema. */
interface CandidateValidationState {
  readonly rootSchema: JsonSchemaObject;
  readonly activeCandidateAncestors: Set<object>;
}

/** Internal validation outcome distinguishing schema configuration errors from candidate failures. */
type InternalValidationOutcome =
  | { readonly ok: true }
  | {
      readonly ok: false;
      readonly isConfigError: boolean;
      readonly details: readonly PromptMemoryErrorDetail[];
    };

/**
 * Unescapes a single RFC 6901 JSON Pointer reference token (`~1` -> `/`, then `~0` -> `~`).
 *
 * @param encodedSegment - Single encoded JSON Pointer segment without `/` separators.
 * @returns Decoded definition or property name.
 */
export function unescapeJsonPointerSegment(encodedSegment: string): string {
  return encodedSegment.replaceAll("~1", "/").replaceAll("~0", "~");
}

/**
 * Resolves a local `#/$defs/...` JSON Pointer reference against `rootSchema.$defs`.
 * Rejects external URIs, nested pointers, prototype-polluting keys, and non-object targets.
 *
 * @param rootSchema - Root Draft 2020-12 JSON Schema object containing `$defs`.
 * @param reference - Local `$ref` string expected to start with `#/$defs/`.
 * @returns Resolved `{ definitionName, targetSchema }` pair, or `null` when invalid or missing.
 */
export function resolveLocalDefReference(
  rootSchema: JsonSchemaObject,
  reference: string
): { readonly definitionName: string; readonly targetSchema: JsonSchemaObject } | null {
  if (!reference.startsWith(LOCAL_DEFS_REF_PREFIX)) {
    return null;
  }
  const encodedSegment = reference.slice(LOCAL_DEFS_REF_PREFIX.length);
  if (encodedSegment.length === 0 || encodedSegment.includes("/")) {
    return null;
  }
  const definitionName = unescapeJsonPointerSegment(encodedSegment);
  if (isPrototypePollutingKey(definitionName)) {
    return null;
  }
  const definitions = rootSchema.$defs;
  if (!isPlainObject(definitions) || !Object.hasOwn(definitions, definitionName)) {
    return null;
  }
  const targetSchema = definitions[definitionName];
  if (!isPlainObject(targetSchema)) {
    return null;
  }
  return { definitionName, targetSchema };
}

/** Compiles and caches a schema `pattern` string with bounded FIFO eviction, returning `null` if invalid. */
function compileSchemaPattern(patternText: string): RegExp | null {
  const cached = PATTERN_CACHE.get(patternText);
  if (cached !== undefined) {
    return cached;
  }
  try {
    const compiled = new RegExp(patternText, "u");
    if (PATTERN_CACHE.size >= MAX_PATTERN_CACHE_ENTRIES) {
      const oldestKey = PATTERN_CACHE.keys().next().value;
      if (oldestKey !== undefined) {
        PATTERN_CACHE.delete(oldestKey);
      }
    }
    PATTERN_CACHE.set(patternText, compiled);
    return compiled;
  } catch {
    return null;
  }
}

/** Recursively inspects a plain object inside a `const`, `enum`, or `default` keyword. */
function inspectEmbeddedJsonObject(
  record: Record<string, unknown>,
  nodePath: string,
  nextDepth: number,
  activeAncestors: Set<object>
): PromptMemoryResult<void> {
  const keys = Object.keys(record);
  for (let index = 0; index < keys.length; index += 1) {
    const key = keys[index]!;
    if (isPrototypePollutingKey(key)) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Schema value keyword contains a forbidden reserved key.",
        nodePath,
        "FORBIDDEN_SCHEMA_KEY",
        "Values inside const, enum, and default must not declare prototype-related keys."
      );
    }
    const entryResult = inspectEmbeddedJsonValue(
      record[key],
      nodePath,
      nextDepth,
      activeAncestors
    );
    if (!entryResult.ok) {
      return entryResult;
    }
  }
  return okResult(undefined);
}

/** Inspects an embedded `const`, `enum`, or `default` value for acyclicity, depth, and key safety. */
function inspectEmbeddedJsonValue(
  value: unknown,
  nodePath: string,
  containerDepth: number,
  activeAncestors: Set<object>
): PromptMemoryResult<void> {
  if (value === null || typeof value !== "object") {
    return okResult(undefined);
  }
  if (activeAncestors.has(value)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Schema value keyword contains a circular object reference.",
      nodePath,
      "CYCLIC_SCHEMA_VALUE",
      "Values inside const, enum, and default must be acyclic."
    );
  }
  const nextDepth = containerDepth + 1;
  if (nextDepth > MAX_JSON_DEPTH) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Schema value keyword exceeds maximum nesting depth.",
      nodePath,
      "SCHEMA_DEPTH_EXCEEDED",
      "Embedded value inside const, enum, or default exceeds MAX_JSON_DEPTH."
    );
  }
  if (!Array.isArray(value) && !isPlainObject(value)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Schema value keyword contains a non-JSON object instance.",
      nodePath,
      "INVALID_SCHEMA_VALUE",
      "Values inside const, enum, and default must be plain JSON values."
    );
  }

  activeAncestors.add(value);
  try {
    if (Array.isArray(value)) {
      for (let index = 0; index < value.length; index += 1) {
        const itemResult = inspectEmbeddedJsonValue(
          value[index],
          `${nodePath}[${index}]`,
          nextDepth,
          activeAncestors
        );
        if (!itemResult.ok) {
          return itemResult;
        }
      }
      return okResult(undefined);
    }
    return inspectEmbeddedJsonObject(value, nodePath, nextDepth, activeAncestors);
  } finally {
    activeAncestors.delete(value);
  }
}

/** Validates `$ref`, `format`, `type`, `pattern`, and scalar annotation keywords on one schema node. */
function inspectScalarSchemaKeywords(
  rootSchema: JsonSchemaObject,
  schemaNode: Record<string, unknown>,
  nodePath: string
): PromptMemoryResult<void> {
  if (Object.hasOwn(schemaNode, "$ref")) {
    if (
      typeof schemaNode.$ref !== "string" ||
      resolveLocalDefReference(rootSchema, schemaNode.$ref) === null
    ) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Schema contains an unsupported or unresolved $ref.",
        nodePath,
        "INVALID_SCHEMA_REF",
        "Only local #/$defs references pointing to existing definitions are supported."
      );
    }
  }

  if (Object.hasOwn(schemaNode, "format")) {
    if (
      typeof schemaNode.format !== "string" ||
      !SUPPORTED_INTEGER_FORMATS.has(schemaNode.format)
    ) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Schema specifies an unsupported format annotation.",
        nodePath,
        "UNSUPPORTED_SCHEMA_FORMAT",
        "Only uint8, uint16, uint32, int32, and int64 formats are supported."
      );
    }
  }

  if (Object.hasOwn(schemaNode, "type")) {
    const typeValue = schemaNode.type;
    const validType =
      (typeof typeValue === "string" && VALID_SCHEMA_TYPES.has(typeValue)) ||
      (Array.isArray(typeValue) &&
        typeValue.length > 0 &&
        typeValue.every((item) => typeof item === "string" && VALID_SCHEMA_TYPES.has(item)));
    if (!validType) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Schema specifies an invalid type keyword.",
        nodePath,
        "INVALID_SCHEMA_TYPE",
        "Expected a supported JSON Schema type string or non-empty type array."
      );
    }
  }

  if (Object.hasOwn(schemaNode, "pattern")) {
    if (
      typeof schemaNode.pattern !== "string" ||
      compileSchemaPattern(schemaNode.pattern) === null
    ) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Schema specifies an invalid regex pattern.",
        nodePath,
        "INVALID_SCHEMA_PATTERN",
        "Schema pattern must be a valid Unicode regular expression string."
      );
    }
  }

  return okResult(undefined);
}

/** Validates numeric, length, `uniqueItems`, and `required` constraint keywords on one schema node. */
function inspectBoundAndRequiredKeywords(
  schemaNode: Record<string, unknown>,
  nodePath: string
): PromptMemoryResult<void> {
  for (const boundKeyword of ["minimum", "maximum"] as const) {
    if (Object.hasOwn(schemaNode, boundKeyword)) {
      const boundValue = schemaNode[boundKeyword];
      if (typeof boundValue !== "number" || !Number.isFinite(boundValue)) {
        return singleDetailError(
          "INVALID_CONFIGURATION",
          "Schema numeric bound keyword must be a finite number.",
          nodePath,
          "INVALID_SCHEMA_BOUND",
          "minimum and maximum must be finite numbers."
        );
      }
    }
  }

  for (const lengthKeyword of ["minItems", "maxItems", "minLength", "maxLength"] as const) {
    if (Object.hasOwn(schemaNode, lengthKeyword)) {
      const lengthValue = schemaNode[lengthKeyword];
      if (
        typeof lengthValue !== "number" ||
        !Number.isSafeInteger(lengthValue) ||
        lengthValue < 0
      ) {
        return singleDetailError(
          "INVALID_CONFIGURATION",
          "Schema length or item bound must be a non-negative safe integer.",
          nodePath,
          "INVALID_SCHEMA_BOUND",
          "minItems, maxItems, minLength, and maxLength must be non-negative safe integers."
        );
      }
    }
  }

  if (Object.hasOwn(schemaNode, "uniqueItems") && typeof schemaNode.uniqueItems !== "boolean") {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Schema uniqueItems keyword must be a boolean.",
      nodePath,
      "INVALID_SCHEMA",
      "Expected a boolean for uniqueItems."
    );
  }

  if (Object.hasOwn(schemaNode, "required")) {
    const requiredKeys = schemaNode.required;
    if (
      !Array.isArray(requiredKeys) ||
      !requiredKeys.every((entry) => typeof entry === "string" && !isPrototypePollutingKey(entry))
    ) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Schema required keyword must be an array of safe property names.",
        nodePath,
        "INVALID_SCHEMA",
        "Expected an array of non-reserved strings for required."
      );
    }
  }

  return okResult(undefined);
}

/** Validates embedded value keywords (`const`, `default`, `enum`) on one schema node. */
function inspectEmbeddedValueKeywords(
  schemaNode: Record<string, unknown>,
  nodePath: string,
  depth: number,
  activeAncestors: Set<object>
): PromptMemoryResult<void> {
  if (Object.hasOwn(schemaNode, "const")) {
    const constCheck = inspectEmbeddedJsonValue(
      schemaNode.const,
      `${nodePath}.const`,
      depth,
      activeAncestors
    );
    if (!constCheck.ok) {
      return constCheck;
    }
  }

  if (Object.hasOwn(schemaNode, "default")) {
    const defaultCheck = inspectEmbeddedJsonValue(
      schemaNode.default,
      `${nodePath}.default`,
      depth,
      activeAncestors
    );
    if (!defaultCheck.ok) {
      return defaultCheck;
    }
  }

  if (Object.hasOwn(schemaNode, "enum")) {
    if (!Array.isArray(schemaNode.enum)) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Schema enum keyword must be an array.",
        nodePath,
        "INVALID_SCHEMA",
        "Expected an array of allowed values for enum."
      );
    }
    for (let index = 0; index < schemaNode.enum.length; index += 1) {
      const enumItemCheck = inspectEmbeddedJsonValue(
        schemaNode.enum[index],
        `${nodePath}.enum[${index}]`,
        depth,
        activeAncestors
      );
      if (!enumItemCheck.ok) {
        return enumItemCheck;
      }
    }
  }

  return okResult(undefined);
}

/** Validates auxiliary bound, required, boolean, and embedded-value keywords on one schema node. */
function inspectAuxiliaryKeywords(
  schemaNode: Record<string, unknown>,
  nodePath: string,
  depth: number,
  activeAncestors: Set<object>
): PromptMemoryResult<void> {
  const boundCheck = inspectBoundAndRequiredKeywords(schemaNode, nodePath);
  if (!boundCheck.ok) {
    return boundCheck;
  }
  return inspectEmbeddedValueKeywords(schemaNode, nodePath, depth, activeAncestors);
}

/** Validates a schema node's `properties` map entries recursively. */
function inspectPropertiesSubschemas(
  properties: unknown,
  nodePath: string,
  depth: number,
  state: SchemaInspectionState
): PromptMemoryResult<void> {
  if (!isPlainObject(properties)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Schema properties keyword must be an object.",
      nodePath,
      "INVALID_SCHEMA",
      "Expected an object map for properties."
    );
  }
  const propertyKeys = Object.keys(properties);
  for (let index = 0; index < propertyKeys.length; index += 1) {
    const propertyName = propertyKeys[index]!;
    if (isPrototypePollutingKey(propertyName)) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Schema defines a forbidden reserved property name.",
        nodePath,
        "FORBIDDEN_SCHEMA_KEY",
        "Schema properties must not declare reserved prototype-related keys."
      );
    }
    const childResult = inspectSchemaNode(
      properties[propertyName],
      `${nodePath}.properties.${propertyName}`,
      depth + 1,
      state
    );
    if (!childResult.ok) {
      return childResult;
    }
  }
  return okResult(undefined);
}

/** Validates recursive child subschema keywords (`properties`, `additionalProperties`, `propertyNames`, `items`). */
function inspectContainerSubschemas(
  schemaNode: Record<string, unknown>,
  nodePath: string,
  depth: number,
  state: SchemaInspectionState
): PromptMemoryResult<void> {
  if (Object.hasOwn(schemaNode, "properties")) {
    const propertiesCheck = inspectPropertiesSubschemas(
      schemaNode.properties,
      nodePath,
      depth,
      state
    );
    if (!propertiesCheck.ok) {
      return propertiesCheck;
    }
  }

  if (Object.hasOwn(schemaNode, "additionalProperties")) {
    const additional = schemaNode.additionalProperties;
    if (typeof additional !== "boolean") {
      const childResult = inspectSchemaNode(
        additional,
        `${nodePath}.additionalProperties`,
        depth + 1,
        state
      );
      if (!childResult.ok) {
        return childResult;
      }
    }
  }

  if (Object.hasOwn(schemaNode, "propertyNames")) {
    const childResult = inspectSchemaNode(
      schemaNode.propertyNames,
      `${nodePath}.propertyNames`,
      depth + 1,
      state
    );
    if (!childResult.ok) {
      return childResult;
    }
  }

  if (Object.hasOwn(schemaNode, "items")) {
    const childResult = inspectSchemaNode(
      schemaNode.items,
      `${nodePath}.items`,
      depth + 1,
      state
    );
    if (!childResult.ok) {
      return childResult;
    }
  }

  return okResult(undefined);
}

/** Validates recursive `oneOf`, `anyOf`, and `$defs` subschema branches on one schema node. */
function inspectUnionAndDefSubschemas(
  schemaNode: Record<string, unknown>,
  nodePath: string,
  depth: number,
  state: SchemaInspectionState
): PromptMemoryResult<void> {
  for (const unionKeyword of ["oneOf", "anyOf"] as const) {
    if (Object.hasOwn(schemaNode, unionKeyword)) {
      const branches = schemaNode[unionKeyword];
      if (!Array.isArray(branches) || branches.length === 0) {
        return singleDetailError(
          "INVALID_CONFIGURATION",
          "Schema union keyword must be a non-empty array.",
          nodePath,
          "INVALID_SCHEMA",
          "Expected a non-empty array of branch schemas."
        );
      }
      for (let index = 0; index < branches.length; index += 1) {
        const branchResult = inspectSchemaNode(
          branches[index],
          `${nodePath}.${unionKeyword}[${index}]`,
          depth + 1,
          state
        );
        if (!branchResult.ok) {
          return branchResult;
        }
      }
    }
  }

  if (Object.hasOwn(schemaNode, "$defs")) {
    if (!isPlainObject(schemaNode.$defs)) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Schema $defs keyword must be an object.",
        nodePath,
        "INVALID_SCHEMA",
        "Expected an object map for $defs."
      );
    }
    const definitionKeys = Object.keys(schemaNode.$defs);
    for (let index = 0; index < definitionKeys.length; index += 1) {
      const definitionName = definitionKeys[index]!;
      if (isPrototypePollutingKey(definitionName)) {
        return singleDetailError(
          "INVALID_CONFIGURATION",
          "Schema $defs contains a forbidden reserved key.",
          nodePath,
          "FORBIDDEN_SCHEMA_KEY",
          "Schema $defs must not declare reserved keys."
        );
      }
      const definitionResult = inspectSchemaNode(
        schemaNode.$defs[definitionName],
        `${nodePath}.$defs`,
        depth + 1,
        state
      );
      if (!definitionResult.ok) {
        return definitionResult;
      }
    }
  }

  return okResult(undefined);
}

/** Verifies every own key on `schemaNode` is a supported, non-reserved Draft 2020-12 keyword. */
function inspectSupportedKeywords(
  schemaNode: Record<string, unknown>,
  nodePath: string
): PromptMemoryResult<void> {
  const keys = Object.keys(schemaNode);
  for (let index = 0; index < keys.length; index += 1) {
    const keyword = keys[index]!;
    if (isPrototypePollutingKey(keyword) || !SUPPORTED_SCHEMA_KEYWORDS.has(keyword)) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Schema contains an unsupported Draft 2020-12 keyword.",
        nodePath,
        "UNSUPPORTED_SCHEMA_KEYWORD",
        "Encountered an unsupported or disallowed JSON Schema keyword."
      );
    }
  }
  return okResult(undefined);
}

/** Recursively inspects a single schema node tracking active ancestors separately from completed nodes. */
function inspectSchemaNode(
  schemaNode: unknown,
  nodePath: string,
  depth: number,
  state: SchemaInspectionState
): PromptMemoryResult<void> {
  if (!isPlainObject(schemaNode)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Encountered non-object JSON Schema node.",
      nodePath,
      "INVALID_SCHEMA",
      "Expected a plain object for every schema node."
    );
  }
  if (state.activeAncestors.has(schemaNode)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "JSON Schema contains a circular object reference.",
      nodePath,
      "CYCLIC_SCHEMA_OBJECT",
      "Schema object graph must be acyclic."
    );
  }
  if (depth > MAX_JSON_DEPTH) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "JSON Schema exceeds maximum nesting depth.",
      nodePath,
      "SCHEMA_DEPTH_EXCEEDED",
      "Schema nesting depth exceeds MAX_JSON_DEPTH."
    );
  }
  const previousVerifiedDepth = state.verifiedMaxDepth.get(schemaNode);
  if (previousVerifiedDepth !== undefined && previousVerifiedDepth >= depth) {
    return okResult(undefined);
  }

  state.activeAncestors.add(schemaNode);
  try {
    const keywordCheck = inspectSupportedKeywords(schemaNode, nodePath);
    if (!keywordCheck.ok) {
      return keywordCheck;
    }
    const scalarCheck = inspectScalarSchemaKeywords(state.rootSchema, schemaNode, nodePath);
    if (!scalarCheck.ok) {
      return scalarCheck;
    }
    const auxiliaryCheck = inspectAuxiliaryKeywords(
      schemaNode,
      nodePath,
      depth,
      state.activeAncestors
    );
    if (!auxiliaryCheck.ok) {
      return auxiliaryCheck;
    }
    const containerCheck = inspectContainerSubschemas(schemaNode, nodePath, depth, state);
    if (!containerCheck.ok) {
      return containerCheck;
    }
    const unionAndDefCheck = inspectUnionAndDefSubschemas(schemaNode, nodePath, depth, state);
    if (!unionAndDefCheck.ok) {
      return unionAndDefCheck;
    }

    if (previousVerifiedDepth === undefined || depth > previousVerifiedDepth) {
      state.verifiedMaxDepth.set(schemaNode, depth);
    }
    return okResult(undefined);
  } finally {
    state.activeAncestors.delete(schemaNode);
  }
}

/**
 * Validates that `rootSchema` conforms strictly to Cut 6's supported Draft 2020-12 keyword
 * subset, has zero JS object cycles, stays within `MAX_JSON_DEPTH`, and contains zero
 * prototype-polluting keys or malformed bounds/values.
 *
 * @param rootSchema - Candidate JSON Schema root object.
 * @returns `ok: true` when valid, or `INVALID_CONFIGURATION` on unsupported or malformed schemas.
 */
export function validateSchemaStructure(rootSchema: unknown): PromptMemoryResult<void> {
  if (!isPlainObject(rootSchema)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Schema root must be a JSON Schema object.",
      "$",
      "INVALID_SCHEMA",
      "Expected a plain object for the root JSON Schema."
    );
  }

  const state: SchemaInspectionState = {
    rootSchema: rootSchema as JsonSchemaObject,
    activeAncestors: new Set<object>(),
    verifiedMaxDepth: new Map<object, number>()
  };
  return inspectSchemaNode(rootSchema, "$", 1, state);
}

/** Checks whether `candidate` satisfies one primitive or structural JSON Schema `type` keyword. */
function matchesSingleType(candidate: unknown, schemaType: string): boolean {
  switch (schemaType) {
    case "null":
      return candidate === null;
    case "boolean":
      return typeof candidate === "boolean";
    case "integer":
      return (
        typeof candidate === "number" &&
        Number.isFinite(candidate) &&
        Number.isInteger(candidate)
      );
    case "number":
      return typeof candidate === "number" && Number.isFinite(candidate);
    case "string":
      return typeof candidate === "string";
    case "array":
      return Array.isArray(candidate);
    case "object":
      return isPlainObject(candidate);
    default:
      return false;
  }
}

/** Checks whether numeric `candidate` satisfies one supported `schemars` integer format. */
function matchesIntegerFormat(candidate: number, format: string): boolean {
  if (!Number.isFinite(candidate) || !Number.isInteger(candidate)) {
    return false;
  }
  switch (format) {
    case "uint8":
      return candidate >= 0 && candidate <= 255;
    case "uint16":
      return candidate >= 0 && candidate <= 65_535;
    case "uint32":
      return candidate >= 0 && candidate <= 4_294_967_295;
    case "int32":
      return candidate >= -2_147_483_648 && candidate <= 2_147_483_647;
    case "int64":
      return Number.isSafeInteger(candidate);
    default:
      return false;
  }
}

/** Creates an internal candidate validation failure. */
function candidateFail(
  path: string,
  code: string,
  summary: string
): InternalValidationOutcome {
  return { ok: false, isConfigError: false, details: [{ path, code, summary }] };
}

/** Creates an internal schema configuration failure (e.g., direct `$ref` cycle). */
function configFail(
  path: string,
  code: string,
  summary: string
): InternalValidationOutcome {
  return { ok: false, isConfigError: true, details: [{ path, code, summary }] };
}

/** Recursively enforces finite numbers, `MAX_JSON_DEPTH`, acyclicity, and prototype-key safety even on open schemas. */
function validateCandidateBoundsAndKeys(
  current: unknown,
  containerDepth: number,
  activeAncestors: Set<object>
): InternalValidationOutcome {
  if (typeof current === "number" && !Number.isFinite(current)) {
    return candidateFail("$", "INVALID_NUMBER", "Numeric value must be a finite JSON number.");
  }
  if (current === null || typeof current !== "object") {
    return { ok: true };
  }
  const nextDepth = containerDepth + 1;
  if (activeAncestors.has(current)) {
    return candidateFail("$", "CYCLIC_CANDIDATE", "Candidate contains a circular object reference.");
  }
  if (nextDepth > MAX_JSON_DEPTH) {
    return candidateFail(
      "$",
      "MAX_DEPTH_EXCEEDED",
      "Candidate exceeds maximum permitted JSON nesting depth."
    );
  }

  activeAncestors.add(current);
  try {
    if (Array.isArray(current)) {
      for (let index = 0; index < current.length; index += 1) {
        const elementCheck = validateCandidateBoundsAndKeys(
          current[index],
          nextDepth,
          activeAncestors
        );
        if (!elementCheck.ok) {
          return elementCheck;
        }
      }
      return { ok: true };
    }

    if (!isPlainObject(current)) {
      return { ok: true };
    }
    const keys = Object.keys(current);
    for (let index = 0; index < keys.length; index += 1) {
      const key = keys[index]!;
      if (isPrototypePollutingKey(key)) {
        return candidateFail("$", "FORBIDDEN_KEY", "Object contains a forbidden reserved key.");
      }
      const propertyCheck = validateCandidateBoundsAndKeys(
        current[key],
        nextDepth,
        activeAncestors
      );
      if (!propertyCheck.ok) {
        return propertyCheck;
      }
    }
    return { ok: true };
  } finally {
    activeAncestors.delete(current);
  }
}

/** Validates numeric keywords (`format`, `minimum`, `maximum`) on a finite number candidate. */
function validateNumberConstraints(
  schemaNode: Record<string, unknown>,
  candidate: number,
  path: string
): InternalValidationOutcome {
  if (!Number.isFinite(candidate)) {
    return candidateFail(path, "INVALID_NUMBER", "Numeric value must be a finite JSON number.");
  }
  if (typeof schemaNode.format === "string" && !matchesIntegerFormat(candidate, schemaNode.format)) {
    return candidateFail(path, "FORMAT_MISMATCH", "Numeric value is outside the declared integer format range.");
  }
  if (typeof schemaNode.minimum === "number" && candidate < schemaNode.minimum) {
    return candidateFail(path, "MINIMUM_VIOLATION", "Numeric value is smaller than the allowed minimum.");
  }
  if (typeof schemaNode.maximum === "number" && candidate > schemaNode.maximum) {
    return candidateFail(path, "MAXIMUM_VIOLATION", "Numeric value exceeds the allowed maximum.");
  }
  return { ok: true };
}

/** Validates string keywords (`minLength`, `maxLength`, `pattern`) on a string candidate. */
function validateStringConstraints(
  schemaNode: Record<string, unknown>,
  candidate: string,
  path: string
): InternalValidationOutcome {
  if (typeof schemaNode.minLength === "number" || typeof schemaNode.maxLength === "number") {
    const length = unicodeCodePointLength(candidate);
    if (typeof schemaNode.minLength === "number" && length < schemaNode.minLength) {
      return candidateFail(path, "MIN_LENGTH_VIOLATION", "String is shorter than the allowed minimum length.");
    }
    if (typeof schemaNode.maxLength === "number" && length > schemaNode.maxLength) {
      return candidateFail(path, "MAX_LENGTH_VIOLATION", "String exceeds the allowed maximum length.");
    }
  }
  if (typeof schemaNode.pattern === "string") {
    const compiled = compileSchemaPattern(schemaNode.pattern);
    if (compiled === null) {
      return configFail(path, "INVALID_SCHEMA_PATTERN", "Schema regex pattern could not be compiled.");
    }
    if (!compiled.test(candidate)) {
      return candidateFail(path, "PATTERN_MISMATCH", "String does not match the required pattern.");
    }
  }
  return { ok: true };
}

/** Validates `const` and `enum` keywords using strict non-lossy JSON value equality. */
function validateConstantAndEnumConstraints(
  schemaNode: Record<string, unknown>,
  value: unknown,
  path: string
): InternalValidationOutcome {
  if (Object.hasOwn(schemaNode, "const")) {
    try {
      if (!areJsonValuesEqual(value, schemaNode.const, MAX_JSON_DEPTH)) {
        return candidateFail(path, "CONST_MISMATCH", "Value does not match the required constant.");
      }
    } catch {
      return candidateFail(path, "MAX_DEPTH_EXCEEDED", "Value exceeds maximum depth for constant comparison.");
    }
  }

  if (Array.isArray(schemaNode.enum)) {
    let matchedEnum = false;
    try {
      for (let index = 0; index < schemaNode.enum.length; index += 1) {
        if (areJsonValuesEqual(value, schemaNode.enum[index], MAX_JSON_DEPTH)) {
          matchedEnum = true;
          break;
        }
      }
    } catch {
      return candidateFail(path, "MAX_DEPTH_EXCEEDED", "Value exceeds maximum depth for enum comparison.");
    }
    if (!matchedEnum) {
      return candidateFail(path, "ENUM_MISMATCH", "Value is not one of the allowed enumerated values.");
    }
  }

  return { ok: true };
}

/** Validates array length, element schemas, and strict $O(n)$ `uniqueItems` semantics. */
function validateArrayNode(
  schemaNode: Record<string, unknown>,
  items: readonly unknown[],
  path: string,
  containerDepth: number,
  state: CandidateValidationState
): InternalValidationOutcome {
  if (state.activeCandidateAncestors.has(items)) {
    return candidateFail(path, "CYCLIC_CANDIDATE", "Candidate contains a circular object reference.");
  }
  if (typeof schemaNode.minItems === "number" && items.length < schemaNode.minItems) {
    return candidateFail(path, "MIN_ITEMS_VIOLATION", "Array has fewer elements than required.");
  }
  if (typeof schemaNode.maxItems === "number" && items.length > schemaNode.maxItems) {
    return candidateFail(path, "MAX_ITEMS_VIOLATION", "Array exceeds the maximum allowed element count.");
  }

  state.activeCandidateAncestors.add(items);
  try {
    const seenByKey = schemaNode.uniqueItems === true ? new Map<string, unknown>() : null;
    const itemSchema = isPlainObject(schemaNode.items) ? schemaNode.items : null;

    for (let index = 0; index < items.length; index += 1) {
      const element = items[index];
      const elementPath = `${path}[${index}]`;
      if (itemSchema !== null) {
        const childDepth =
          element !== null && typeof element === "object" ? containerDepth + 1 : containerDepth;
        const itemOutcome = validateCandidateNode(
          itemSchema,
          element,
          elementPath,
          childDepth,
          new Set(),
          state
        );
        if (!itemOutcome.ok) {
          return itemOutcome;
        }
      }
      if (seenByKey !== null) {
        let canonicalKey: string | null;
        try {
          canonicalKey = strictJsonCanonicalKey(element, MAX_JSON_DEPTH);
        } catch {
          return candidateFail(
            elementPath,
            "MAX_DEPTH_EXCEEDED",
            "Array item exceeds maximum depth for uniqueness comparison."
          );
        }
        if (canonicalKey === null) {
          return candidateFail(
            elementPath,
            "INVALID_JSON_VALUE",
            "Array item is not a valid JSON value for uniqueItems comparison."
          );
        }
        const existingItem = seenByKey.get(canonicalKey);
        if (existingItem !== undefined && areJsonValuesEqual(existingItem, element, MAX_JSON_DEPTH)) {
          return candidateFail(
            elementPath,
            "UNIQUE_ITEMS_VIOLATION",
            "Array contains duplicate items where uniqueItems is required."
          );
        }
        seenByKey.set(canonicalKey, element);
      }
    }

    return { ok: true };
  } finally {
    state.activeCandidateAncestors.delete(items);
  }
}

/** Validates one own property entry against `propertyNames`, `properties`, and `additionalProperties`. */
function validateObjectPropertyEntry(
  key: string,
  propertyValue: unknown,
  properties: Record<string, unknown> | null,
  additionalProperties: unknown,
  propertyNamesSchema: Record<string, unknown> | null,
  path: string,
  containerDepth: number,
  state: CandidateValidationState
): InternalValidationOutcome {
  if (propertyNamesSchema !== null) {
    const keyOutcome = validateCandidateNode(
      propertyNamesSchema,
      key,
      path,
      containerDepth,
      new Set(),
      state
    );
    if (!keyOutcome.ok) {
      return keyOutcome;
    }
  }

  const childDepth =
    propertyValue !== null && typeof propertyValue === "object"
      ? containerDepth + 1
      : containerDepth;

  if (properties !== null && Object.hasOwn(properties, key)) {
    return validateCandidateNode(
      properties[key] as Record<string, unknown>,
      propertyValue,
      `${path}.${key}`,
      childDepth,
      new Set(),
      state
    );
  }
  if (additionalProperties === false) {
    return candidateFail(path, "ADDITIONAL_PROPERTY", "Object contains an unexpected property.");
  }
  if (isPlainObject(additionalProperties)) {
    return validateCandidateNode(
      additionalProperties,
      propertyValue,
      path,
      childDepth,
      new Set(),
      state
    );
  }
  return { ok: true };
}

/** Validates object keys, prototype safety, required fields, property schemas, and maps. */
function validateObjectNode(
  schemaNode: Record<string, unknown>,
  record: Record<string, unknown>,
  path: string,
  containerDepth: number,
  state: CandidateValidationState
): InternalValidationOutcome {
  if (state.activeCandidateAncestors.has(record)) {
    return candidateFail(path, "CYCLIC_CANDIDATE", "Candidate contains a circular object reference.");
  }
  const ownKeys = Object.keys(record);
  for (let index = 0; index < ownKeys.length; index += 1) {
    if (isPrototypePollutingKey(ownKeys[index]!)) {
      return candidateFail(path, "FORBIDDEN_KEY", "Object contains a forbidden reserved key.");
    }
  }

  if (Array.isArray(schemaNode.required)) {
    for (let index = 0; index < schemaNode.required.length; index += 1) {
      const requiredKey = schemaNode.required[index];
      if (typeof requiredKey === "string" && !Object.hasOwn(record, requiredKey)) {
        return candidateFail(
          `${path}.${requiredKey}`,
          "MISSING_REQUIRED_PROPERTY",
          "Required property is missing."
        );
      }
    }
  }

  const properties = isPlainObject(schemaNode.properties) ? schemaNode.properties : null;
  const additionalProperties = schemaNode.additionalProperties;
  const propertyNamesSchema = isPlainObject(schemaNode.propertyNames)
    ? schemaNode.propertyNames
    : null;

  state.activeCandidateAncestors.add(record);
  try {
    for (let index = 0; index < ownKeys.length; index += 1) {
      const key = ownKeys[index]!;
      const entryOutcome = validateObjectPropertyEntry(
        key,
        record[key],
        properties,
        additionalProperties,
        propertyNamesSchema,
        path,
        containerDepth,
        state
      );
      if (!entryOutcome.ok) {
        return entryOutcome;
      }
    }
    return { ok: true };
  } finally {
    state.activeCandidateAncestors.delete(record);
  }
}

/** Validates `oneOf` (exact 1 matching branch) and `anyOf` (at least 1 matching branch) keywords. */
function validateUnionKeywords(
  schemaNode: Record<string, unknown>,
  value: unknown,
  path: string,
  containerDepth: number,
  activeReferences: Set<string>,
  state: CandidateValidationState
): InternalValidationOutcome {
  if (Array.isArray(schemaNode.oneOf)) {
    let matchCount = 0;
    for (let index = 0; index < schemaNode.oneOf.length; index += 1) {
      const branchOutcome = validateCandidateNode(
        schemaNode.oneOf[index] as Record<string, unknown>,
        value,
        path,
        containerDepth,
        new Set(activeReferences),
        state
      );
      if (branchOutcome.ok) {
        matchCount += 1;
      } else if (branchOutcome.isConfigError) {
        return branchOutcome;
      }
    }
    if (matchCount !== 1) {
      return candidateFail(path, "ONEOF_MISMATCH", "Value must match exactly one schema variant.");
    }
  }

  if (Array.isArray(schemaNode.anyOf)) {
    let matchedAny = false;
    for (let index = 0; index < schemaNode.anyOf.length; index += 1) {
      const branchOutcome = validateCandidateNode(
        schemaNode.anyOf[index] as Record<string, unknown>,
        value,
        path,
        containerDepth,
        new Set(activeReferences),
        state
      );
      if (branchOutcome.ok) {
        matchedAny = true;
        break;
      }
      if (branchOutcome.isConfigError) {
        return branchOutcome;
      }
    }
    if (!matchedAny) {
      return candidateFail(path, "ANYOF_MISMATCH", "Value did not match any permitted schema branch.");
    }
  }

  return { ok: true };
}

/** Resolves and validates a local `#/$defs/...` `$ref` while rejecting direct non-terminating cycles. */
function validateCandidateRef(
  reference: string,
  value: unknown,
  path: string,
  containerDepth: number,
  activeReferences: Set<string>,
  state: CandidateValidationState
): InternalValidationOutcome {
  if (activeReferences.has(reference)) {
    return configFail(
      path,
      "CYCLIC_SCHEMA_REF",
      "Schema contains a direct non-terminating $ref cycle."
    );
  }
  const resolved = resolveLocalDefReference(state.rootSchema, reference);
  if (resolved === null) {
    return configFail(path, "INVALID_SCHEMA_REF", "Schema $ref target could not be resolved.");
  }
  activeReferences.add(reference);
  try {
    return validateCandidateNode(
      resolved.targetSchema,
      value,
      path,
      containerDepth,
      activeReferences,
      state
    );
  } finally {
    activeReferences.delete(reference);
  }
}

/** Validates one candidate value against one schema node at the given container nesting depth. */
function validateCandidateNode(
  schemaNode: Record<string, unknown>,
  value: unknown,
  path: string,
  containerDepth: number,
  activeReferences: Set<string>,
  state: CandidateValidationState
): InternalValidationOutcome {
  const isContainer = value !== null && typeof value === "object";
  if (isContainer && containerDepth > MAX_JSON_DEPTH) {
    return candidateFail(
      path,
      "MAX_DEPTH_EXCEEDED",
      "Candidate exceeds maximum permitted JSON nesting depth."
    );
  }

  if (typeof schemaNode.$ref === "string") {
    const referenceOutcome = validateCandidateRef(
      schemaNode.$ref,
      value,
      path,
      containerDepth,
      activeReferences,
      state
    );
    if (!referenceOutcome.ok) {
      return referenceOutcome;
    }
  }

  if (Object.hasOwn(schemaNode, "type")) {
    const schemaType = schemaNode.type;
    const typeMatched =
      typeof schemaType === "string"
        ? matchesSingleType(value, schemaType)
        : Array.isArray(schemaType) &&
          schemaType.some((entry) => matchesSingleType(value, entry));
    if (!typeMatched) {
      return candidateFail(path, "TYPE_MISMATCH", "Value does not match the expected JSON type.");
    }
  }

  const constantAndEnumOutcome = validateConstantAndEnumConstraints(schemaNode, value, path);
  if (!constantAndEnumOutcome.ok) {
    return constantAndEnumOutcome;
  }

  if (typeof value === "number") {
    const numberOutcome = validateNumberConstraints(schemaNode, value, path);
    if (!numberOutcome.ok) {
      return numberOutcome;
    }
  } else if (typeof value === "string") {
    const stringOutcome = validateStringConstraints(schemaNode, value, path);
    if (!stringOutcome.ok) {
      return stringOutcome;
    }
  } else if (Array.isArray(value)) {
    const arrayOutcome = validateArrayNode(schemaNode, value, path, containerDepth, state);
    if (!arrayOutcome.ok) {
      return arrayOutcome;
    }
  } else if (isPlainObject(value)) {
    const objectOutcome = validateObjectNode(schemaNode, value, path, containerDepth, state);
    if (!objectOutcome.ok) {
      return objectOutcome;
    }
  }

  return validateUnionKeywords(schemaNode, value, path, containerDepth, activeReferences, state);
}

/**
 * Validates `candidate` against a bounded Draft 2020-12 `schema` without dynamic code
 * generation, enforcing `MAX_JSON_DEPTH`, acyclicity, strict JSON equality, and
 * prototype-safe key lookups (including on open `{}` schemas).
 *
 * @param schema - Authoritative or projected Draft 2020-12 JSON Schema object.
 * @param candidate - Arbitrary value to validate against `schema`.
 * @returns `ok: true` when `candidate` satisfies `schema`; `INVALID_CONFIGURATION` when
 * `schema` uses unsupported keywords, malformed bounds, or cycles; `SCHEMA_VALIDATION_FAILED`
 * with non-reflecting diagnostics when `candidate` fails validation.
 */
export function validateAgainstJsonSchema(
  schema: JsonSchemaObject,
  candidate: unknown
): PromptMemoryResult<void> {
  const structureCheck = validateSchemaStructure(schema);
  if (!structureCheck.ok) {
    return structureCheck;
  }

  const candidateHygieneCheck = validateCandidateBoundsAndKeys(candidate, 0, new Set<object>());
  if (!candidateHygieneCheck.ok) {
    return errorResult(
      "SCHEMA_VALIDATION_FAILED",
      "Candidate failed JSON Schema validation.",
      candidateHygieneCheck.details
    );
  }

  const state: CandidateValidationState = {
    rootSchema: schema,
    activeCandidateAncestors: new Set<object>()
  };
  const initialDepth = candidate !== null && typeof candidate === "object" ? 1 : 0;
  const outcome = validateCandidateNode(schema, candidate, "$", initialDepth, new Set(), state);
  if (outcome.ok) {
    return okResult(undefined);
  }
  if (outcome.isConfigError) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Schema configuration is invalid.",
      outcome.details
    );
  }
  return errorResult(
    "SCHEMA_VALIDATION_FAILED",
    "Candidate failed JSON Schema validation.",
    outcome.details
  );
}
