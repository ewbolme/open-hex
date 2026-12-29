/**
 * Protocol ABI verification, role output schemas, provider structured-output
 * projections, and CSP-safe Draft 2020-12 JSON Schema validation (`design.md` §2.2.1, §2.3.1).
 */

import type { RoleArchetype, StaffStagePhase } from "@open-hex/protocol-types";
import { PROTOCOL_ABI_VERSION } from "./constants.js";
import { validateAgainstJsonSchema } from "./json_schema_validator.js";
import { projectProviderStructuredOutputSchema } from "./provider_projection.js";
import { okResult, singleDetailError } from "./results.js";
import { buildRoleOutputSchema } from "./role_schemas.js";
import type {
  JsonSchemaObject,
  PromptMemoryResult,
  Stage2ActionPartition
} from "./types.js";

export { projectProviderStructuredOutputSchema, validateAgainstJsonSchema };

/**
 * Verifies that the caller's expected protocol ABI digest matches `PROTOCOL_ABI_VERSION`.
 * Returns `ok: true` on exact match or `ABI_VERSION_MISMATCH` without throwing.
 */
export function verifyProtocolAbiVersion(
  expectedAbiVersion: string
): PromptMemoryResult<void> {
  if (typeof expectedAbiVersion !== "string" || expectedAbiVersion !== PROTOCOL_ABI_VERSION) {
    return singleDetailError(
      "ABI_VERSION_MISMATCH",
      "Expected protocol ABI version does not match PROTOCOL_ABI_VERSION.",
      "$",
      "ABI_VERSION_MISMATCH",
      "Protocol ABI digest mismatch between caller expectation and @open-hex/protocol-types."
    );
  }
  return okResult(undefined);
}

/**
 * Returns the authoritative Draft 2020-12 local output validation schema for `(archetype, phase)`
 * with unreachable `$defs` pruned and Stage 2 actions filtered by `partition`.
 * Returns `INVALID_STAFF_STAGE` for incompatible `(archetype, phase)` pairs and
 * `INVALID_ACTION_PARTITION` when a supplied custom partition is invalid.
 */
export function getRoleOutputSchema(
  archetype: RoleArchetype,
  phase: StaffStagePhase,
  partition?: Stage2ActionPartition
): PromptMemoryResult<JsonSchemaObject> {
  return buildRoleOutputSchema(archetype, phase, partition);
}
