/**
 * Transitive `$defs` pruning, compact prompt schema serialization, and strict
 * provider structured-output projection compatible with OpenAI (`strict: true`)
 * and Anthropic Claude (`output_config.format`) (`design.md` §2.3.1, §2.3.3).
 */

import {
  LOCAL_DEFS_REF_PREFIX,
  resolveLocalDefReference,
  unescapeJsonPointerSegment,
  validateSchemaStructure
} from "./json_schema_validator.js";
import {
  cloneJsonValue,
  compareCodePoints,
  deepFreeze,
  isPlainObject,
  okResult,
  singleDetailError
} from "./results.js";
import type { JsonSchemaObject, PromptMemoryResult } from "./types.js";

/** Discriminator property names hoisted first on projected tagged `anyOf` branches. */
const DISCRIMINATOR_KEYS = new Set<string>(["domain", "kind"]);

/** Collects all `$defs` definition names transitively reachable from `rootSchema`. */
function collectReachableDefinitionNames(rootSchema: JsonSchemaObject): Set<string> {
  const definitions = isPlainObject(rootSchema.$defs) ? rootSchema.$defs : {};
  const reachable = new Set<string>();
  const pendingNodes: unknown[] = [rootSchema];

  while (pendingNodes.length > 0) {
    const current = pendingNodes.pop();
    if (current === null || typeof current !== "object") {
      continue;
    }
    if (Array.isArray(current)) {
      for (let index = 0; index < current.length; index += 1) {
        pendingNodes.push(current[index]);
      }
      continue;
    }
    const record = current as Record<string, unknown>;
    const keys = Object.keys(record);
    for (let index = 0; index < keys.length; index += 1) {
      const keyword = keys[index]!;
      if (keyword === "$defs" && current === rootSchema) {
        continue;
      }
      const childValue = record[keyword];
      if (
        keyword === "$ref" &&
        typeof childValue === "string" &&
        childValue.startsWith(LOCAL_DEFS_REF_PREFIX)
      ) {
        const definitionName = unescapeJsonPointerSegment(
          childValue.slice(LOCAL_DEFS_REF_PREFIX.length)
        );
        if (!reachable.has(definitionName)) {
          reachable.add(definitionName);
          if (Object.hasOwn(definitions, definitionName)) {
            pendingNodes.push(definitions[definitionName]);
          }
        }
      } else {
        pendingNodes.push(childValue);
      }
    }
  }

  return reachable;
}

/** Returns a cloned copy of `rootSchema` with all unreachable `$defs` pruned and sorted. */
export function pruneUnreachableDefinitions(
  rootSchema: JsonSchemaObject
): JsonSchemaObject {
  const cloned = cloneJsonValue(rootSchema) as Record<string, unknown>;
  if (!isPlainObject(cloned.$defs)) {
    return cloned;
  }

  const reachable = collectReachableDefinitionNames(cloned);
  const prunedDefinitions: Record<string, unknown> = {};
  const sortedNames = Object.keys(cloned.$defs).sort(compareCodePoints);
  for (let index = 0; index < sortedNames.length; index += 1) {
    const definitionName = sortedNames[index]!;
    if (reachable.has(definitionName)) {
      prunedDefinitions[definitionName] = cloned.$defs[definitionName];
    }
  }

  if (Object.keys(prunedDefinitions).length > 0) {
    cloned.$defs = prunedDefinitions;
  } else {
    delete cloned.$defs;
  }
  return cloned;
}

/** Returns a pruned copy of `schema` stripped of `description` and `title` annotations for compact prompts. */
export function buildCompactPromptSchema(schema: JsonSchemaObject): JsonSchemaObject {
  /** Recursively strips verbose documentation annotations while preserving structure. */
  function stripAnnotations(node: unknown): unknown {
    if (node === null || typeof node !== "object") {
      return node;
    }
    if (Array.isArray(node)) {
      return node.map((element) => stripAnnotations(element));
    }
    const record = node as Record<string, unknown>;
    const compacted: Record<string, unknown> = {};
    const sortedKeys = Object.keys(record).sort(compareCodePoints);
    for (let index = 0; index < sortedKeys.length; index += 1) {
      const key = sortedKeys[index]!;
      if (key === "description" || key === "title") {
        continue;
      }
      compacted[key] = stripAnnotations(record[key]);
    }
    return compacted;
  }

  const stripped = stripAnnotations(schema) as JsonSchemaObject;
  return pruneUnreachableDefinitions(stripped);
}

/** Makes a projected schema node accept `null` when converted from an optional property. */
function makeProjectedSchemaNullable(projected: Record<string, unknown>): Record<string, unknown> {
  if (Object.hasOwn(projected, "$ref")) {
    return { anyOf: [{ $ref: projected.$ref }, { type: "null" }] };
  }
  if (Array.isArray(projected.anyOf)) {
    const alreadyNullable = projected.anyOf.some(
      (branch) => isPlainObject(branch) && branch.type === "null"
    );
    if (alreadyNullable) {
      return projected;
    }
    return { ...projected, anyOf: [...projected.anyOf, { type: "null" }] };
  }
  if (projected.type === "null") {
    return projected;
  }
  if (Array.isArray(projected.type)) {
    if (projected.type.includes("null")) {
      return projected;
    }
    return { ...projected, type: [...projected.type, "null"] };
  }
  if (typeof projected.type === "string") {
    return { ...projected, type: [projected.type, "null"] };
  }
  return { anyOf: [projected, { type: "null" }] };
}

/** Finds the single-value literal discriminator key (`"domain"` or `"kind"`) on an object schema branch. */
function findBranchDiscriminatorKey(branch: Record<string, unknown>): string | null {
  if (!isPlainObject(branch.properties)) {
    return null;
  }
  const propertyNames = Object.keys(branch.properties);
  for (let index = 0; index < propertyNames.length; index += 1) {
    const propertyName = propertyNames[index]!;
    if (!DISCRIMINATOR_KEYS.has(propertyName)) {
      continue;
    }
    const propertySchema = branch.properties[propertyName];
    if (!isPlainObject(propertySchema)) {
      continue;
    }
    if (typeof propertySchema.const === "string") {
      return propertyName;
    }
    if (
      Array.isArray(propertySchema.enum) &&
      propertySchema.enum.length === 1 &&
      typeof propertySchema.enum[0] === "string"
    ) {
      return propertyName;
    }
  }
  return null;
}

/** Returns true when every `oneOf` branch is a string `const` literal. */
function isStringConstOneOf(branches: readonly unknown[]): boolean {
  return (
    branches.length > 0 &&
    branches.every(
      (branch) =>
        isPlainObject(branch) &&
        branch.type === "string" &&
        typeof branch.const === "string"
    )
  );
}

/**
 * Projects a Draft 2020-12 role output schema into the common-denominator strict
 * structured-output subset accepted by OpenAI (`strict: true`) and Anthropic (`output_config.format`).
 * Returns `INVALID_CONFIGURATION` on unsupported keywords, malformed `$ref`, or unprojectable constructs.
 */
export function projectProviderStructuredOutputSchema(
  schema: JsonSchemaObject
): PromptMemoryResult<JsonSchemaObject> {
  const structureCheck = validateSchemaStructure(schema);
  if (!structureCheck.ok) {
    return structureCheck;
  }

  /** Projects a single schema node recursively into the strict provider subset. */
  function projectNode(
    schemaNode: Record<string, unknown>,
    nodePath: string,
    preferredFirstProperty: string | null
  ): PromptMemoryResult<Record<string, unknown>> {
    if (Object.hasOwn(schemaNode, "propertyNames")) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Provider structured outputs do not support propertyNames.",
        nodePath,
        "UNPROJECTABLE_PROPERTY_NAMES",
        "Schema propertyNames cannot be projected to strict provider schemas."
      );
    }

    if (typeof schemaNode.$ref === "string") {
      if (resolveLocalDefReference(schema, schemaNode.$ref) === null) {
        return singleDetailError(
          "INVALID_CONFIGURATION",
          "Schema contains an unresolved $ref.",
          nodePath,
          "INVALID_SCHEMA_REF",
          "Unable to resolve local $defs reference during provider projection."
        );
      }
      return okResult({ $ref: schemaNode.$ref });
    }

    if (Array.isArray(schemaNode.oneOf)) {
      return projectOneOfNode(schemaNode, nodePath);
    }

    if (schemaNode.type === "array") {
      return projectArrayNode(schemaNode, nodePath);
    }

    if (schemaNode.type === "object" || Object.hasOwn(schemaNode, "properties")) {
      return projectObjectNode(schemaNode, nodePath, preferredFirstProperty);
    }

    const projected: Record<string, unknown> = {};
    if (typeof schemaNode.title === "string") {
      projected.title = schemaNode.title;
    }
    if (typeof schemaNode.description === "string") {
      projected.description = schemaNode.description;
    }
    if (Object.hasOwn(schemaNode, "type")) {
      projected.type = cloneJsonValue(schemaNode.type);
    }
    if (Object.hasOwn(schemaNode, "const")) {
      projected.enum = [cloneJsonValue(schemaNode.const)];
    } else if (Array.isArray(schemaNode.enum)) {
      projected.enum = cloneJsonValue(schemaNode.enum);
    }

    if (Array.isArray(schemaNode.anyOf)) {
      const projectedBranches: Record<string, unknown>[] = [];
      for (let index = 0; index < schemaNode.anyOf.length; index += 1) {
        const rawBranch = schemaNode.anyOf[index] as Record<string, unknown>;
        const discriminatorKey = findBranchDiscriminatorKey(rawBranch);
        const branchResult = projectNode(
          rawBranch,
          `${nodePath}.anyOf[${index}]`,
          discriminatorKey
        );
        if (!branchResult.ok) {
          return branchResult;
        }
        projectedBranches.push(branchResult.value);
      }
      projected.anyOf = projectedBranches;
    }

    return okResult(projected);
  }

  /** Projects a `oneOf` union into either a string `enum` or a discriminator-ordered `anyOf`. */
  function projectOneOfNode(
    schemaNode: Record<string, unknown>,
    nodePath: string
  ): PromptMemoryResult<Record<string, unknown>> {
    const branches = schemaNode.oneOf as readonly unknown[];
    if (isStringConstOneOf(branches)) {
      const projected: Record<string, unknown> = {};
      if (typeof schemaNode.title === "string") {
        projected.title = schemaNode.title;
      }
      if (typeof schemaNode.description === "string") {
        projected.description = schemaNode.description;
      }
      projected.type = "string";
      projected.enum = branches.map(
        (branch) => (branch as Record<string, unknown>).const as string
      );
      return okResult(projected);
    }

    const projectedBranches: Record<string, unknown>[] = [];
    for (let index = 0; index < branches.length; index += 1) {
      const rawBranch = branches[index];
      if (!isPlainObject(rawBranch) || rawBranch.type !== "object") {
        return singleDetailError(
          "INVALID_CONFIGURATION",
          "Cannot project non-discriminated oneOf union to strict provider schema.",
          nodePath,
          "UNPROJECTABLE_ONEOF",
          "Every object oneOf branch must declare a literal domain or kind discriminator."
        );
      }
      const discriminatorKey = findBranchDiscriminatorKey(rawBranch);
      if (discriminatorKey === null) {
        return singleDetailError(
          "INVALID_CONFIGURATION",
          "Cannot project non-discriminated object oneOf union to strict provider schema.",
          nodePath,
          "UNPROJECTABLE_ONEOF",
          "Every object oneOf branch must declare a single-value literal domain or kind discriminator."
        );
      }
      const projectedBranch = projectNode(
        rawBranch,
        `${nodePath}.oneOf[${index}]`,
        discriminatorKey
      );
      if (!projectedBranch.ok) {
        return projectedBranch;
      }
      projectedBranches.push(projectedBranch.value);
    }

    const projected: Record<string, unknown> = {};
    if (typeof schemaNode.title === "string") {
      projected.title = schemaNode.title;
    }
    if (typeof schemaNode.description === "string") {
      projected.description = schemaNode.description;
    }
    projected.anyOf = projectedBranches;
    return okResult(projected);
  }

  /** Projects an array schema, converting zero-action `maxItems: 0` arrays to a strict empty-array hint. */
  function projectArrayNode(
    schemaNode: Record<string, unknown>,
    nodePath: string
  ): PromptMemoryResult<Record<string, unknown>> {
    if (!Object.hasOwn(schemaNode, "items")) {
      if (schemaNode.maxItems === 0) {
        return okResult({
          type: "array",
          items: { type: "string" },
          description: "Must be an empty array []."
        });
      }
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Array schema without items cannot be projected to strict provider schema.",
        nodePath,
        "UNPROJECTABLE_ARRAY",
        "Every projected array schema must declare an items subschema."
      );
    }

    const itemsResult = projectNode(
      schemaNode.items as Record<string, unknown>,
      `${nodePath}.items`,
      null
    );
    if (!itemsResult.ok) {
      return itemsResult;
    }
    const projected: Record<string, unknown> = {};
    if (typeof schemaNode.title === "string") {
      projected.title = schemaNode.title;
    }
    if (typeof schemaNode.description === "string") {
      projected.description = schemaNode.description;
    }
    projected.type = "array";
    projected.items = itemsResult.value;
    return okResult(projected);
  }

  /** Projects a closed object schema enforcing `additionalProperties: false` and required-nullable optionals. */
  function projectObjectNode(
    schemaNode: Record<string, unknown>,
    nodePath: string,
    preferredFirstProperty: string | null
  ): PromptMemoryResult<Record<string, unknown>> {
    if (
      Object.hasOwn(schemaNode, "additionalProperties") &&
      schemaNode.additionalProperties !== false
    ) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Provider structured outputs forbid open or schema-valued additionalProperties.",
        nodePath,
        "UNPROJECTABLE_ADDITIONAL_PROPERTIES",
        "Strict provider schemas require additionalProperties to be false."
      );
    }

    const rawProperties = isPlainObject(schemaNode.properties) ? schemaNode.properties : {};
    const originalRequired = new Set<string>(
      Array.isArray(schemaNode.required)
        ? schemaNode.required.filter((entry): entry is string => typeof entry === "string")
        : []
    );

    const propertyNames = Object.keys(rawProperties).sort(compareCodePoints);
    const orderedKeys =
      preferredFirstProperty !== null && Object.hasOwn(rawProperties, preferredFirstProperty)
        ? [
            preferredFirstProperty,
            ...propertyNames.filter((propertyName) => propertyName !== preferredFirstProperty)
          ]
        : propertyNames;

    const projectedProperties: Record<string, unknown> = {};
    for (let index = 0; index < orderedKeys.length; index += 1) {
      const propertyName = orderedKeys[index]!;
      const projectedChild = projectNode(
        rawProperties[propertyName] as Record<string, unknown>,
        `${nodePath}.properties.${propertyName}`,
        null
      );
      if (!projectedChild.ok) {
        return projectedChild;
      }
      projectedProperties[propertyName] = originalRequired.has(propertyName)
        ? projectedChild.value
        : makeProjectedSchemaNullable(projectedChild.value);
    }

    const projected: Record<string, unknown> = {};
    if (typeof schemaNode.title === "string") {
      projected.title = schemaNode.title;
    }
    if (typeof schemaNode.description === "string") {
      projected.description = schemaNode.description;
    }
    projected.type = "object";
    projected.properties = projectedProperties;
    projected.required = orderedKeys;
    projected.additionalProperties = false;
    return okResult(projected);
  }

  const rootProjected = projectNode(schema, "$", null);
  if (!rootProjected.ok) {
    return rootProjected;
  }

  if (isPlainObject(schema.$defs)) {
    const reachableNames = collectReachableDefinitionNames(schema);
    const projectedDefinitions: Record<string, unknown> = {};
    const sortedDefinitionNames = Object.keys(schema.$defs).sort(compareCodePoints);
    for (let index = 0; index < sortedDefinitionNames.length; index += 1) {
      const definitionName = sortedDefinitionNames[index]!;
      if (!reachableNames.has(definitionName)) {
        continue;
      }
      const definitionResult = projectNode(
        schema.$defs[definitionName] as Record<string, unknown>,
        `$.$defs.${definitionName}`,
        null
      );
      if (!definitionResult.ok) {
        return definitionResult;
      }
      projectedDefinitions[definitionName] = definitionResult.value;
    }
    if (Object.keys(projectedDefinitions).length > 0) {
      rootProjected.value.$defs = projectedDefinitions;
    }
  }

  const pruned = pruneUnreachableDefinitions(rootProjected.value);
  return okResult(deepFreeze(pruned));
}
