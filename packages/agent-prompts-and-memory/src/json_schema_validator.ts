/**
 * Pure-TypeScript, CSP-safe (zero `eval`/`new Function`) Draft 2020-12 JSON Schema
 * validator bounded by `MAX_JSON_DEPTH` with prototype-safe key lookups, RFC 6901
 * `#/$defs/...` unescaping, cycle guards, and $O(n)$ canonical `uniqueItems`
 * (`design.md` §2.3.1, `INV-2`, `INV-7`).
 */

import { MAX_JSON_DEPTH } from "./constants.js";
import {
  canonicalJsonStringify,
  errorResult,
  isPlainObject,
  isPrototypePollutingKey,
  okResult,
  singleDetailError,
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

/** Cache of compiled Unicode-mode regular expressions keyed by schema `pattern` string. */
const PATTERN_CACHE = new Map<string, RegExp>();

/** Prefix required on all supported local Draft 2020-12 JSON Pointer `$ref` targets. */
export const LOCAL_DEFS_REF_PREFIX = "#/$defs/";

/** Unescapes a single RFC 6901 JSON Pointer reference token (`~1` -> `/`, then `~0` -> `~`). */
export function unescapeJsonPointerSegment(encodedSegment: string): string {
  return encodedSegment.replaceAll("~1", "/").replaceAll("~0", "~");
}

/** Resolves a local `#/$defs/...` reference against `rootSchema.$defs`, returning `null` if invalid. */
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

/** Compiles and caches a schema `pattern` string, returning `null` on invalid regex syntax. */
function compileSchemaPattern(patternText: string): RegExp | null {
  const cached = PATTERN_CACHE.get(patternText);
  if (cached !== undefined) {
    return cached;
  }
  try {
    const compiled = new RegExp(patternText, "u");
    PATTERN_CACHE.set(patternText, compiled);
    return compiled;
  } catch {
    return null;
  }
}

/** Validates a single schema node's keywords and child subschemas against the supported subset. */
export function validateSchemaStructure(
  rootSchema: unknown
): PromptMemoryResult<void> {
  if (!isPlainObject(rootSchema)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Schema root must be a JSON Schema object.",
      "$",
      "INVALID_SCHEMA",
      "Expected a plain object for the root JSON Schema."
    );
  }

  const visitedNodes = new Set<object>();

  /** Recursively verifies keywords, formats, patterns, and local `$ref` targets. */
  function inspectNode(
    schemaNode: unknown,
    nodePath: string,
    depth: number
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
    if (depth > MAX_JSON_DEPTH) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "JSON Schema exceeds maximum nesting depth.",
        nodePath,
        "SCHEMA_DEPTH_EXCEEDED",
        "Schema nesting depth exceeds MAX_JSON_DEPTH."
      );
    }
    if (visitedNodes.has(schemaNode)) {
      return okResult(undefined);
    }
    visitedNodes.add(schemaNode);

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

    const keywordCheck = inspectNodeKeywordValues(
      rootSchema as JsonSchemaObject,
      schemaNode,
      nodePath,
      depth,
      inspectNode
    );
    if (!keywordCheck.ok) {
      return keywordCheck;
    }

    return okResult(undefined);
  }

  return inspectNode(rootSchema, "$", 1);
}

/** Validates typed values and recursive children of all supported keywords on a schema node. */
function inspectNodeKeywordValues(
  rootSchema: JsonSchemaObject,
  schemaNode: Record<string, unknown>,
  nodePath: string,
  depth: number,
  inspectNode: (
    node: unknown,
    path: string,
    nextDepth: number
  ) => PromptMemoryResult<void>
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

  if (Object.hasOwn(schemaNode, "properties")) {
    if (!isPlainObject(schemaNode.properties)) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Schema properties keyword must be an object.",
        nodePath,
        "INVALID_SCHEMA",
        "Expected an object map for properties."
      );
    }
    const propertyKeys = Object.keys(schemaNode.properties);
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
      const childResult = inspectNode(
        schemaNode.properties[propertyName],
        `${nodePath}.properties.${propertyName}`,
        depth + 1
      );
      if (!childResult.ok) {
        return childResult;
      }
    }
  }

  if (Object.hasOwn(schemaNode, "additionalProperties")) {
    const additional = schemaNode.additionalProperties;
    if (typeof additional !== "boolean") {
      const childResult = inspectNode(
        additional,
        `${nodePath}.additionalProperties`,
        depth + 1
      );
      if (!childResult.ok) {
        return childResult;
      }
    }
  }

  if (Object.hasOwn(schemaNode, "propertyNames")) {
    const childResult = inspectNode(
      schemaNode.propertyNames,
      `${nodePath}.propertyNames`,
      depth + 1
    );
    if (!childResult.ok) {
      return childResult;
    }
  }

  if (Object.hasOwn(schemaNode, "items")) {
    const childResult = inspectNode(schemaNode.items, `${nodePath}.items`, depth + 1);
    if (!childResult.ok) {
      return childResult;
    }
  }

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
        const branchResult = inspectNode(
          branches[index],
          `${nodePath}.${unionKeyword}[${index}]`,
          depth + 1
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
      const definitionResult = inspectNode(
        schemaNode.$defs[definitionName],
        `${nodePath}.$defs`,
        depth + 1
      );
      if (!definitionResult.ok) {
        return definitionResult;
      }
    }
  }

  return okResult(undefined);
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

/** Internal validation outcome distinguishing schema configuration errors from candidate failures. */
type InternalValidationOutcome =
  | { readonly ok: true }
  | { readonly ok: false; readonly isConfigError: boolean; readonly details: readonly PromptMemoryErrorDetail[] };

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

/** Validates numeric keywords (`format`, `minimum`, `maximum`) on a number candidate. */
function validateNumberConstraints(
  schemaNode: Record<string, unknown>,
  candidate: number,
  path: string
): InternalValidationOutcome {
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

/**
 * Validates `candidate` against a bounded Draft 2020-12 `schema` without dynamic code
 * generation, enforcing `MAX_JSON_DEPTH` and prototype-safe key lookups.
 * Returns `SCHEMA_VALIDATION_FAILED` on candidate faults or `INVALID_CONFIGURATION` on unsupported schema keywords.
 */
export function validateAgainstJsonSchema(
  schema: JsonSchemaObject,
  candidate: unknown
): PromptMemoryResult<void> {
  const structureCheck = validateSchemaStructure(schema);
  if (!structureCheck.ok) {
    return structureCheck;
  }

  const activeCandidateAncestors = new Set<object>();

  /** Validates one candidate value against one schema node at the given container nesting depth. */
  function validateNode(
    schemaNode: Record<string, unknown>,
    value: unknown,
    path: string,
    containerDepth: number,
    activeReferences: Set<string>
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
      if (activeReferences.has(schemaNode.$ref)) {
        return configFail(
          path,
          "CYCLIC_SCHEMA_REF",
          "Schema contains a direct non-terminating $ref cycle."
        );
      }
      const resolved = resolveLocalDefReference(schema, schemaNode.$ref);
      if (resolved === null) {
        return configFail(path, "INVALID_SCHEMA_REF", "Schema $ref target could not be resolved.");
      }
      activeReferences.add(schemaNode.$ref);
      const referenceOutcome = validateNode(
        resolved.targetSchema,
        value,
        path,
        containerDepth,
        activeReferences
      );
      activeReferences.delete(schemaNode.$ref);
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

    if (Object.hasOwn(schemaNode, "const")) {
      try {
        if (canonicalJsonStringify(value) !== canonicalJsonStringify(schemaNode.const)) {
          return candidateFail(path, "CONST_MISMATCH", "Value does not match the required constant.");
        }
      } catch {
        return candidateFail(path, "MAX_DEPTH_EXCEEDED", "Value exceeds maximum depth for constant comparison.");
      }
    }

    if (Array.isArray(schemaNode.enum)) {
      let matchedEnum = false;
      try {
        const serializedCandidate = canonicalJsonStringify(value);
        for (let index = 0; index < schemaNode.enum.length; index += 1) {
          if (serializedCandidate === canonicalJsonStringify(schemaNode.enum[index])) {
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

    if (typeof value === "number") {
      const numberOutcome = validateNumberConstraints(schemaNode, value, path);
      if (!numberOutcome.ok) {
        return numberOutcome;
      }
    }

    if (typeof value === "string") {
      const stringOutcome = validateStringConstraints(schemaNode, value, path);
      if (!stringOutcome.ok) {
        return stringOutcome;
      }
    }

    if (Array.isArray(value)) {
      const arrayOutcome = validateArrayNode(schemaNode, value, path, containerDepth);
      if (!arrayOutcome.ok) {
        return arrayOutcome;
      }
    }

    if (isPlainObject(value)) {
      const objectOutcome = validateObjectNode(schemaNode, value, path, containerDepth);
      if (!objectOutcome.ok) {
        return objectOutcome;
      }
    }

    if (Array.isArray(schemaNode.oneOf)) {
      let matchCount = 0;
      for (let index = 0; index < schemaNode.oneOf.length; index += 1) {
        const branchOutcome = validateNode(
          schemaNode.oneOf[index] as Record<string, unknown>,
          value,
          path,
          containerDepth,
          new Set(activeReferences)
        );
        if (branchOutcome.ok) {
          matchCount += 1;
        } else if (branchOutcome.isConfigError) {
          return branchOutcome;
        }
      }
      if (matchCount !== 1) {
        return candidateFail(
          path,
          "ONEOF_MISMATCH",
          "Value must match exactly one schema variant."
        );
      }
    }

    if (Array.isArray(schemaNode.anyOf)) {
      let matchedAny = false;
      for (let index = 0; index < schemaNode.anyOf.length; index += 1) {
        const branchOutcome = validateNode(
          schemaNode.anyOf[index] as Record<string, unknown>,
          value,
          path,
          containerDepth,
          new Set(activeReferences)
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
        return candidateFail(
          path,
          "ANYOF_MISMATCH",
          "Value did not match any permitted schema branch."
        );
      }
    }

    return { ok: true };
  }

  /** Validates array length, element schemas, and $O(n)$ canonical uniqueness. */
  function validateArrayNode(
    schemaNode: Record<string, unknown>,
    items: readonly unknown[],
    path: string,
    containerDepth: number
  ): InternalValidationOutcome {
    if (activeCandidateAncestors.has(items)) {
      return candidateFail(path, "CYCLIC_CANDIDATE", "Candidate contains a circular object reference.");
    }
    if (typeof schemaNode.minItems === "number" && items.length < schemaNode.minItems) {
      return candidateFail(path, "MIN_ITEMS_VIOLATION", "Array has fewer elements than required.");
    }
    if (typeof schemaNode.maxItems === "number" && items.length > schemaNode.maxItems) {
      return candidateFail(path, "MAX_ITEMS_VIOLATION", "Array exceeds the maximum allowed element count.");
    }

    activeCandidateAncestors.add(items);
    const seenCanonical = schemaNode.uniqueItems === true ? new Set<string>() : null;
    const itemSchema = isPlainObject(schemaNode.items) ? schemaNode.items : null;

    for (let index = 0; index < items.length; index += 1) {
      const element = items[index];
      const elementPath = `${path}[${index}]`;
      if (itemSchema !== null) {
        const childDepth =
          element !== null && typeof element === "object" ? containerDepth + 1 : containerDepth;
        const itemOutcome = validateNode(itemSchema, element, elementPath, childDepth, new Set());
        if (!itemOutcome.ok) {
          activeCandidateAncestors.delete(items);
          return itemOutcome;
        }
      }
      if (seenCanonical !== null) {
        let canonicalItem: string;
        try {
          canonicalItem = canonicalJsonStringify(element);
        } catch {
          activeCandidateAncestors.delete(items);
          return candidateFail(
            elementPath,
            "MAX_DEPTH_EXCEEDED",
            "Array item exceeds maximum depth for uniqueness comparison."
          );
        }
        if (seenCanonical.has(canonicalItem)) {
          activeCandidateAncestors.delete(items);
          return candidateFail(
            elementPath,
            "UNIQUE_ITEMS_VIOLATION",
            "Array contains duplicate items where uniqueItems is required."
          );
        }
        seenCanonical.add(canonicalItem);
      }
    }

    activeCandidateAncestors.delete(items);
    return { ok: true };
  }

  /** Validates object keys, prototype safety, required fields, property schemas, and maps. */
  function validateObjectNode(
    schemaNode: Record<string, unknown>,
    record: Record<string, unknown>,
    path: string,
    containerDepth: number
  ): InternalValidationOutcome {
    if (activeCandidateAncestors.has(record)) {
      return candidateFail(path, "CYCLIC_CANDIDATE", "Candidate contains a circular object reference.");
    }
    const ownKeys = Object.keys(record);
    for (let index = 0; index < ownKeys.length; index += 1) {
      if (isPrototypePollutingKey(ownKeys[index]!)) {
        return candidateFail(
          path,
          "FORBIDDEN_KEY",
          "Object contains a forbidden reserved key."
        );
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

    activeCandidateAncestors.add(record);
    for (let index = 0; index < ownKeys.length; index += 1) {
      const key = ownKeys[index]!;
      if (propertyNamesSchema !== null) {
        const keyOutcome = validateNode(propertyNamesSchema, key, path, containerDepth, new Set());
        if (!keyOutcome.ok) {
          activeCandidateAncestors.delete(record);
          return keyOutcome;
        }
      }

      const propertyValue = record[key];
      const childDepth =
        propertyValue !== null && typeof propertyValue === "object"
          ? containerDepth + 1
          : containerDepth;

      if (properties !== null && Object.hasOwn(properties, key)) {
        const propertySchema = properties[key] as Record<string, unknown>;
        const propertyOutcome = validateNode(
          propertySchema,
          propertyValue,
          `${path}.${key}`,
          childDepth,
          new Set()
        );
        if (!propertyOutcome.ok) {
          activeCandidateAncestors.delete(record);
          return propertyOutcome;
        }
      } else if (additionalProperties === false) {
        activeCandidateAncestors.delete(record);
        return candidateFail(
          path,
          "ADDITIONAL_PROPERTY",
          "Object contains an unexpected property."
        );
      } else if (isPlainObject(additionalProperties)) {
        const mapValueOutcome = validateNode(
          additionalProperties,
          propertyValue,
          path,
          childDepth,
          new Set()
        );
        if (!mapValueOutcome.ok) {
          activeCandidateAncestors.delete(record);
          return mapValueOutcome;
        }
      }
    }

    activeCandidateAncestors.delete(record);
    return { ok: true };
  }

  const initialDepth = candidate !== null && typeof candidate === "object" ? 1 : 0;
  const outcome = validateNode(schema, candidate, "$", initialDepth, new Set());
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
