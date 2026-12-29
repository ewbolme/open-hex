/**
 * Transitive `$defs` pruning, compact prompt schema serialization, and strict
 * provider structured-output projection compatible with OpenAI (`strict: true`)
 * and Anthropic Claude (`output_config.format`) (`design.md` §2.3.1, §2.3.3).
 */

import { MAX_JSON_DEPTH } from "./constants.js";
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

/** Shared projection traversal state carrying root `$defs` and active ancestor cycle guard. */
interface ProjectionContext {
  readonly rootSchema: JsonSchemaObject;
  readonly activeAncestors: Set<object>;
}

/** Collects all `$defs` definition names transitively reachable from `rootSchema` with cycle guards. */
function collectReachableDefinitionNames(rootSchema: JsonSchemaObject): Set<string> {
  const definitions = isPlainObject(rootSchema.$defs) ? rootSchema.$defs : {};
  const reachable = new Set<string>();
  const visitedNodes = new Set<object>();
  const pendingNodes: unknown[] = [rootSchema];

  while (pendingNodes.length > 0) {
    const current = pendingNodes.pop();
    if (current === null || typeof current !== "object" || visitedNodes.has(current)) {
      continue;
    }
    visitedNodes.add(current);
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

/** Prunes unreachable `$defs` directly on a freshly constructed root schema object in sorted key order. */
function pruneUnreachableDefinitionsInPlace(
  targetSchema: Record<string, unknown>
): JsonSchemaObject {
  if (!isPlainObject(targetSchema.$defs)) {
    return targetSchema;
  }

  const reachable = collectReachableDefinitionNames(targetSchema);
  const prunedDefinitions: Record<string, unknown> = {};
  const sortedNames = Object.keys(targetSchema.$defs).sort(compareCodePoints);
  for (let index = 0; index < sortedNames.length; index += 1) {
    const definitionName = sortedNames[index]!;
    if (reachable.has(definitionName)) {
      prunedDefinitions[definitionName] = targetSchema.$defs[definitionName];
    }
  }

  if (Object.keys(prunedDefinitions).length > 0) {
    targetSchema.$defs = prunedDefinitions;
  } else {
    delete targetSchema.$defs;
  }
  return targetSchema;
}

/**
 * Returns a defensive clone of `rootSchema` with all unreachable `$defs` pruned transitively
 * and remaining `$defs` keys sorted in UTF-16 code-point order.
 *
 * @param rootSchema - Acyclic Draft 2020-12 JSON Schema object within `MAX_JSON_DEPTH`.
 * @returns Cloned schema containing strictly reachable `$defs`.
 * @throws {RangeError} When `rootSchema` exceeds `MAX_JSON_DEPTH` or contains a cycle.
 */
export function pruneUnreachableDefinitions(
  rootSchema: JsonSchemaObject
): JsonSchemaObject {
  const cloned = cloneJsonValue(rootSchema) as Record<string, unknown>;
  return pruneUnreachableDefinitionsInPlace(cloned);
}

/** Recursively strips verbose `description` and `title` annotations with cycle and depth bounds. */
function stripSchemaAnnotationsNode(
  node: unknown,
  containerDepth: number,
  activeAncestors: Set<object>
): unknown {
  if (node === null || typeof node !== "object") {
    return node;
  }
  const nextDepth = containerDepth + 1;
  if (nextDepth > MAX_JSON_DEPTH || activeAncestors.has(node)) {
    throw new RangeError("Exceeded maximum schema annotation stripping depth or hit a cycle.");
  }
  activeAncestors.add(node);
  try {
    if (Array.isArray(node)) {
      return node.map((element) =>
        stripSchemaAnnotationsNode(element, nextDepth, activeAncestors)
      );
    }
    const record = node as Record<string, unknown>;
    const compacted: Record<string, unknown> = {};
    const sortedKeys = Object.keys(record).sort(compareCodePoints);
    for (let index = 0; index < sortedKeys.length; index += 1) {
      const key = sortedKeys[index]!;
      if (key === "description" || key === "title") {
        continue;
      }
      compacted[key] = stripSchemaAnnotationsNode(record[key], nextDepth, activeAncestors);
    }
    return compacted;
  } finally {
    activeAncestors.delete(node);
  }
}

/**
 * Returns a pruned, key-sorted copy of `schema` with `description` and `title` annotations
 * removed for compact prompt embedding (`schemaInPrompt: "compact"`).
 *
 * @param schema - Authoritative acyclic JSON Schema object within `MAX_JSON_DEPTH`.
 * @returns Compacted schema with unreachable `$defs` pruned.
 * @throws {RangeError} When `schema` exceeds `MAX_JSON_DEPTH` or contains a cycle.
 */
export function buildCompactPromptSchema(schema: JsonSchemaObject): JsonSchemaObject {
  const stripped = stripSchemaAnnotationsNode(schema, 0, new Set<object>()) as JsonSchemaObject;
  return pruneUnreachableDefinitions(stripped);
}

/** Copies optional `title` and `description` metadata strings onto a projected target node. */
function copyOptionalAnnotations(
  sourceNode: Record<string, unknown>,
  targetNode: Record<string, unknown>
): void {
  if (typeof sourceNode.title === "string") {
    targetNode.title = sourceNode.title;
  }
  if (typeof sourceNode.description === "string") {
    targetNode.description = sourceNode.description;
  }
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
  if (Array.isArray(projected.enum)) {
    if (projected.enum.includes(null)) {
      return projected;
    }
    return { anyOf: [projected, { type: "null" }] };
  }
  if (projected.type === "null") {
    return projected;
  }
  if (projected.type === "array" || projected.type === "object") {
    return { anyOf: [projected, { type: "null" }] };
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

/** Projects a `oneOf` union into either a string `enum` or a discriminator-ordered `anyOf`. */
function projectOneOfNode(
  schemaNode: Record<string, unknown>,
  nodePath: string,
  depth: number,
  context: ProjectionContext
): PromptMemoryResult<Record<string, unknown>> {
  const branches = schemaNode.oneOf as readonly unknown[];
  if (isStringConstOneOf(branches)) {
    const projected: Record<string, unknown> = {};
    copyOptionalAnnotations(schemaNode, projected);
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
    const projectedBranch = projectSchemaNode(
      rawBranch,
      `${nodePath}.oneOf[${index}]`,
      discriminatorKey,
      depth + 1,
      context
    );
    if (!projectedBranch.ok) {
      return projectedBranch;
    }
    projectedBranches.push(projectedBranch.value);
  }

  const projected: Record<string, unknown> = {};
  copyOptionalAnnotations(schemaNode, projected);
  projected.anyOf = projectedBranches;
  return okResult(projected);
}

/** Projects an array schema, converting zero-action `maxItems: 0` arrays to a strict empty-array hint. */
function projectArrayNode(
  schemaNode: Record<string, unknown>,
  nodePath: string,
  depth: number,
  context: ProjectionContext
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

  const itemsResult = projectSchemaNode(
    schemaNode.items as Record<string, unknown>,
    `${nodePath}.items`,
    null,
    depth + 1,
    context
  );
  if (!itemsResult.ok) {
    return itemsResult;
  }
  const projected: Record<string, unknown> = {};
  copyOptionalAnnotations(schemaNode, projected);
  projected.type = "array";
  projected.items = itemsResult.value;
  return okResult(projected);
}

/** Projects a closed object schema enforcing `additionalProperties: false` and required-nullable optionals. */
function projectObjectNode(
  schemaNode: Record<string, unknown>,
  nodePath: string,
  preferredFirstProperty: string | null,
  depth: number,
  context: ProjectionContext
): PromptMemoryResult<Record<string, unknown>> {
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
    const projectedChild = projectSchemaNode(
      rawProperties[propertyName] as Record<string, unknown>,
      `${nodePath}.properties.${propertyName}`,
      null,
      depth + 1,
      context
    );
    if (!projectedChild.ok) {
      return projectedChild;
    }
    projectedProperties[propertyName] = originalRequired.has(propertyName)
      ? projectedChild.value
      : makeProjectedSchemaNullable(projectedChild.value);
  }

  const projected: Record<string, unknown> = {};
  copyOptionalAnnotations(schemaNode, projected);
  projected.type = "object";
  projected.properties = projectedProperties;
  projected.required = orderedKeys;
  projected.additionalProperties = false;
  return okResult(projected);
}

/** Projects an array-valued `type` containing `"array"` or `"object"` into a strict `anyOf` union. */
function projectContainerTypeUnionNode(
  schemaNode: Record<string, unknown>,
  nodePath: string,
  preferredFirstProperty: string | null,
  depth: number,
  context: ProjectionContext
): PromptMemoryResult<Record<string, unknown>> {
  const uniqueTypes = [...new Set(schemaNode.type as readonly string[])];
  const projectedBranches: Record<string, unknown>[] = [];

  for (let index = 0; index < uniqueTypes.length; index += 1) {
    const memberType = uniqueTypes[index]!;
    if (memberType === "array") {
      const arrayBranch: Record<string, unknown> = { type: "array" };
      if (Object.hasOwn(schemaNode, "items")) {
        arrayBranch.items = schemaNode.items;
      }
      if (Object.hasOwn(schemaNode, "maxItems")) {
        arrayBranch.maxItems = schemaNode.maxItems;
      }
      const arrayProjected = projectArrayNode(arrayBranch, nodePath, depth, context);
      if (!arrayProjected.ok) {
        return arrayProjected;
      }
      projectedBranches.push(arrayProjected.value);
    } else if (memberType === "object") {
      const objectBranch: Record<string, unknown> = { type: "object" };
      if (Object.hasOwn(schemaNode, "properties")) {
        objectBranch.properties = schemaNode.properties;
      }
      if (Object.hasOwn(schemaNode, "required")) {
        objectBranch.required = schemaNode.required;
      }
      if (Object.hasOwn(schemaNode, "additionalProperties")) {
        objectBranch.additionalProperties = schemaNode.additionalProperties;
      }
      const objectProjected = projectObjectNode(
        objectBranch,
        nodePath,
        preferredFirstProperty,
        depth,
        context
      );
      if (!objectProjected.ok) {
        return objectProjected;
      }
      projectedBranches.push(objectProjected.value);
    } else {
      projectedBranches.push({ type: memberType });
    }
  }

  if (projectedBranches.length === 1) {
    const singleBranch = { ...projectedBranches[0]! };
    copyOptionalAnnotations(schemaNode, singleBranch);
    return okResult(singleBranch);
  }

  const projected: Record<string, unknown> = {};
  copyOptionalAnnotations(schemaNode, projected);
  projected.anyOf = projectedBranches;
  return okResult(projected);
}

/** Clones an embedded `type`, `const`, or `enum` value safely without letting `RangeError` escape. */
function cloneEmbeddedProjectionValue(
  sourceValue: unknown,
  nodePath: string
): PromptMemoryResult<unknown> {
  try {
    return okResult(cloneJsonValue(sourceValue));
  } catch {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Schema embedded value exceeds maximum nesting depth during provider projection.",
      nodePath,
      "SCHEMA_DEPTH_EXCEEDED",
      "Embedded value inside type, const, or enum exceeds MAX_JSON_DEPTH."
    );
  }
}

/** Projects a primitive, enum, const, or `anyOf` schema node into the strict provider subset. */
function projectPrimitiveOrAnyOfNode(
  schemaNode: Record<string, unknown>,
  nodePath: string,
  depth: number,
  context: ProjectionContext
): PromptMemoryResult<Record<string, unknown>> {
  const projected: Record<string, unknown> = {};
  copyOptionalAnnotations(schemaNode, projected);
  if (Object.hasOwn(schemaNode, "type")) {
    const clonedType = cloneEmbeddedProjectionValue(schemaNode.type, `${nodePath}.type`);
    if (!clonedType.ok) {
      return clonedType;
    }
    projected.type = clonedType.value;
  }
  if (Object.hasOwn(schemaNode, "const")) {
    const clonedConst = cloneEmbeddedProjectionValue(schemaNode.const, `${nodePath}.const`);
    if (!clonedConst.ok) {
      return clonedConst;
    }
    projected.enum = [clonedConst.value];
  } else if (Array.isArray(schemaNode.enum)) {
    const clonedEnum = cloneEmbeddedProjectionValue(schemaNode.enum, `${nodePath}.enum`);
    if (!clonedEnum.ok) {
      return clonedEnum;
    }
    projected.enum = clonedEnum.value;
  }

  if (Array.isArray(schemaNode.anyOf)) {
    const projectedBranches: Record<string, unknown>[] = [];
    for (let index = 0; index < schemaNode.anyOf.length; index += 1) {
      const rawBranch = schemaNode.anyOf[index] as Record<string, unknown>;
      const discriminatorKey = findBranchDiscriminatorKey(rawBranch);
      const branchResult = projectSchemaNode(
        rawBranch,
        `${nodePath}.anyOf[${index}]`,
        discriminatorKey,
        depth + 1,
        context
      );
      if (!branchResult.ok) {
        return branchResult;
      }
      projectedBranches.push(branchResult.value);
    }
    projected.anyOf = projectedBranches;
  }

  if (
    Array.isArray(projected.type) &&
    projected.type.includes("null") &&
    Array.isArray(projected.enum) &&
    !projected.enum.includes(null)
  ) {
    const nonNullTypes = projected.type.filter((entry) => entry !== "null");
    const nonNullBranch: Record<string, unknown> = {
      ...projected,
      type: nonNullTypes.length === 1 ? nonNullTypes[0] : nonNullTypes
    };
    delete nonNullBranch.title;
    delete nonNullBranch.description;
    const nullableWrapper: Record<string, unknown> = {};
    copyOptionalAnnotations(schemaNode, nullableWrapper);
    nullableWrapper.anyOf = [nonNullBranch, { type: "null" }];
    return okResult(nullableWrapper);
  }

  return okResult(projected);
}

/** Rejects cycles, depth overflow, `propertyNames`, and open/schema-valued `additionalProperties`. */
function guardProjectableSchemaNode(
  schemaNode: Record<string, unknown>,
  nodePath: string,
  depth: number,
  context: ProjectionContext
): PromptMemoryResult<void> {
  if (context.activeAncestors.has(schemaNode)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Schema contains a circular object reference during provider projection.",
      nodePath,
      "CYCLIC_SCHEMA_OBJECT",
      "Schema object graph must be acyclic for provider projection."
    );
  }
  if (depth > MAX_JSON_DEPTH) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Schema exceeds maximum nesting depth during provider projection.",
      nodePath,
      "SCHEMA_DEPTH_EXCEEDED",
      "Schema nesting depth exceeds MAX_JSON_DEPTH."
    );
  }
  if (Object.hasOwn(schemaNode, "propertyNames")) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Provider structured outputs do not support propertyNames.",
      nodePath,
      "UNPROJECTABLE_PROPERTY_NAMES",
      "Schema propertyNames cannot be projected to strict provider schemas."
    );
  }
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
  return okResult(undefined);
}

/** Projects a single schema node recursively with active-ancestor cycle and depth guards. */
function projectSchemaNode(
  schemaNode: Record<string, unknown>,
  nodePath: string,
  preferredFirstProperty: string | null,
  depth: number,
  context: ProjectionContext
): PromptMemoryResult<Record<string, unknown>> {
  const guardCheck = guardProjectableSchemaNode(schemaNode, nodePath, depth, context);
  if (!guardCheck.ok) {
    return guardCheck;
  }

  context.activeAncestors.add(schemaNode);
  try {
    if (typeof schemaNode.$ref === "string") {
      if (resolveLocalDefReference(context.rootSchema, schemaNode.$ref) === null) {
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
      return projectOneOfNode(schemaNode, nodePath, depth, context);
    }
    if (
      Array.isArray(schemaNode.type) &&
      (schemaNode.type.includes("array") || schemaNode.type.includes("object"))
    ) {
      return projectContainerTypeUnionNode(
        schemaNode,
        nodePath,
        preferredFirstProperty,
        depth,
        context
      );
    }
    if (schemaNode.type === "array") {
      return projectArrayNode(schemaNode, nodePath, depth, context);
    }
    if (schemaNode.type === "object" || Object.hasOwn(schemaNode, "properties")) {
      return projectObjectNode(schemaNode, nodePath, preferredFirstProperty, depth, context);
    }
    return projectPrimitiveOrAnyOfNode(schemaNode, nodePath, depth, context);
  } finally {
    context.activeAncestors.delete(schemaNode);
  }
}

/**
 * Projects a Draft 2020-12 role output schema into a deep-frozen, deterministic
 * common-denominator strict structured-output schema accepted by both OpenAI
 * (`strict: true`) and Anthropic Claude (`output_config.format`).
 *
 * @param schema - Authoritative Draft 2020-12 JSON Schema object to project.
 * @returns Deep-frozen strict provider schema on success, or `INVALID_CONFIGURATION` when
 * `schema` contains unsupported keywords, cycles, `propertyNames`, open/schema-valued
 * `additionalProperties`, malformed `$ref`, or non-discriminated `oneOf` unions.
 */
export function projectProviderStructuredOutputSchema(
  schema: JsonSchemaObject
): PromptMemoryResult<JsonSchemaObject> {
  const structureCheck = validateSchemaStructure(schema);
  if (!structureCheck.ok) {
    return structureCheck;
  }

  const context: ProjectionContext = {
    rootSchema: schema,
    activeAncestors: new Set<object>()
  };
  const rootProjected = projectSchemaNode(schema, "$", null, 1, context);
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
      const definitionResult = projectSchemaNode(
        schema.$defs[definitionName] as Record<string, unknown>,
        `$.$defs.${definitionName}`,
        null,
        2,
        context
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

  // `rootProjected.value` is already freshly constructed; prune `$defs` without re-running depth-32 cloning.
  const pruned = pruneUnreachableDefinitionsInPlace(rootProjected.value);
  return okResult(deepFreeze(pruned));
}
