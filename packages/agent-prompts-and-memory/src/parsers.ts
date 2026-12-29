/**
 * Stage 1–3 structured LLM output parsers, Stage 2 strategic-action translation,
 * and pre-move Stage 3 `TheaterPlanBundle` subtree validation
 * (`design.md` §2.3.4, `G-3`, `G-4`, `INV-2`, `INV-3`).
 */

import type { CommandNodeId, RoleTopology, TurnAction } from "@open-hex/protocol-types";
import {
  DEFAULT_MAX_STAGE1_REPORT_BYTES,
  MAX_JSON_DEPTH,
  MAX_RAW_LLM_OUTPUT_BYTES,
  MAX_STAGE2_ACTIONS_PER_ROLE
} from "./constants.js";
import { validateAgainstJsonSchema } from "./json_schema_validator.js";
import {
  canonicalJsonStringify,
  errorResult,
  exceedsJsonDepth,
  getOwnProperty,
  hasWellFormedStringsDeep,
  isPlainObject,
  isSafeIntegerInRange,
  isValidIdentifier,
  okResult,
  singleDetailError,
  utf8ByteLength
} from "./results.js";
import { TURN_ACTION_SCHEMA, buildRoleOutputSchema } from "./role_schemas.js";
import {
  validateStage3Context,
  validateStage3OperationalPlan
} from "./stage3_validator.js";
import {
  DEFAULT_STAGE2_ACTION_PARTITION,
  resolveStaffCyclePlan,
  validatePowerRoleTopology,
  validateStage2ActionPartition
} from "./topology.js";
import type {
  CivilianLeadershipOutput,
  HighCommandOutput,
  IntelligenceOfficeOutput,
  NationalRoleScope,
  PromptMemoryErrorDetail,
  PromptMemoryResult,
  ReportLimitsConfig,
  Stage2ActionKind,
  Stage2ActionPartition,
  Stage3ValidationContext,
  StrategicRoleScope,
  TheaterOperationalOutput,
  TheaterRoleScope,
  TheaterStaffReportOutput,
  TranslatedStage2Output
} from "./types.js";

/** Forbidden action property names on Stage 2 `IntelligenceOfficeOutput`. */
const FORBIDDEN_INTEL_ACTION_KEYS: readonly string[] = [
  "strategic_actions",
  "actions",
  "turn_actions"
];

/** Runs shared pre-`JSON.parse` well-formedness and UTF-8 byte ceiling checks. */
function checkPreParseRawPayload(rawJson: string): PromptMemoryResult<void> {
  if (typeof rawJson !== "string" || !rawJson.isWellFormed()) {
    return singleDetailError(
      "INVALID_JSON",
      "Raw LLM output is not a well-formed UTF-16 string.",
      "$",
      "INVALID_JSON",
      "Input text contains unpaired UTF-16 surrogates or is not a string."
    );
  }
  if (utf8ByteLength(rawJson) > MAX_RAW_LLM_OUTPUT_BYTES) {
    return singleDetailError(
      "PAYLOAD_TOO_LARGE",
      "Raw LLM output exceeds MAX_RAW_LLM_OUTPUT_BYTES.",
      "$",
      "PAYLOAD_TOO_LARGE",
      "Raw JSON text exceeds maximum allowed UTF-8 byte ceiling prior to parsing."
    );
  }
  return okResult(undefined);
}

/** Parses `rawJson` safely into a depth-bounded plain JSON object with post-parse surrogate checks. */
function parseRawLlmJsonObject(rawJson: string): PromptMemoryResult<Record<string, unknown>> {
  const preCheck = checkPreParseRawPayload(rawJson);
  if (!preCheck.ok) {
    return preCheck;
  }

  let parsed: unknown;
  try {
    parsed = JSON.parse(rawJson);
  } catch (caughtError) {
    if (caughtError instanceof RangeError) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "Raw LLM output exceeded safe JSON parsing recursion depth.",
        "$",
        "MAX_DEPTH_EXCEEDED",
        "Parsed JSON nesting depth exceeds safe parser limits."
      );
    }
    return singleDetailError(
      "INVALID_JSON",
      "Raw LLM output is not valid JSON.",
      "$",
      "INVALID_JSON",
      "JSON syntax error while parsing raw LLM output."
    );
  }

  if (!isPlainObject(parsed)) {
    return singleDetailError(
      "INVALID_JSON",
      "Raw LLM output must be a top-level JSON object.",
      "$",
      "INVALID_JSON",
      "Expected a JSON object at the root of the LLM response."
    );
  }

  if (exceedsJsonDepth(parsed, MAX_JSON_DEPTH)) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "Parsed LLM output exceeds MAX_JSON_DEPTH.",
      "$",
      "MAX_DEPTH_EXCEEDED",
      "JSON object nesting exceeds MAX_JSON_DEPTH."
    );
  }

  // Reject JSON-escaped lone surrogates (e.g. "\ud800") decoded by JSON.parse.
  if (!hasWellFormedStringsDeep(parsed, MAX_JSON_DEPTH)) {
    return singleDetailError(
      "INVALID_JSON",
      "Parsed LLM output contains ill-formed UTF-16 strings.",
      "$",
      "ILL_FORMED_UTF16",
      "Decoded JSON strings must not contain unpaired UTF-16 surrogates."
    );
  }

  return okResult(parsed);
}

/** Verifies parsed national-scope headers (`side_id`, `major_power_id`, `role_id`, `turn`). */
function verifyNationalScopeHeaders(
  parsed: Record<string, unknown>,
  expectedScope: NationalRoleScope
): PromptMemoryResult<void> {
  if (
    typeof parsed.side_id === "string" &&
    isValidIdentifier(parsed.side_id) &&
    parsed.side_id !== expectedScope.side_id
  ) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Output side_id does not match expectedScope.side_id.",
      "$.side_id",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Parsed output belongs to a different faction side."
    );
  }
  if (
    typeof parsed.major_power_id === "string" &&
    isValidIdentifier(parsed.major_power_id) &&
    parsed.major_power_id !== expectedScope.major_power_id
  ) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Output major_power_id does not match expectedScope.major_power_id.",
      "$.major_power_id",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Parsed output belongs to a different major power."
    );
  }
  if (
    typeof parsed.role_id === "string" &&
    isValidIdentifier(parsed.role_id) &&
    parsed.role_id !== expectedScope.role_id
  ) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Output role_id does not match expectedScope.role_id.",
      "$.role_id",
      "UNKNOWN_ROLE_OR_POWER",
      "Parsed output targets a different staff role."
    );
  }
  if (typeof parsed.turn === "number" && parsed.turn !== expectedScope.turn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "Output turn does not match expectedScope.turn.",
      "$.turn",
      "TURN_MISMATCH",
      "Parsed output turn disagrees with expected campaign turn."
    );
  }
  return okResult(undefined);
}

/** Re-prefixes a schema validation detail path from root `$` onto `containerPrefix`. */
function prefixErrorDetailPath(detailPath: string, containerPrefix: string): string {
  if (detailPath === "$") {
    return containerPrefix;
  }
  if (detailPath.startsWith("$.") || detailPath.startsWith("$[")) {
    return `${containerPrefix}${detailPath.slice(1)}`;
  }
  return `${containerPrefix}.${detailPath}`;
}

/** Validates upfront `RoleTopology` RBAC for an `intelligence_office` national seat. */
function verifyIntelligenceRoleBinding(
  expectedScope: NationalRoleScope,
  roleTopology: RoleTopology
): PromptMemoryResult<readonly CommandNodeId[]> {
  const planResult = resolveStaffCyclePlan(roleTopology, expectedScope.major_power_id);
  if (!planResult.ok) {
    return planResult;
  }
  const powerTopology = roleTopology.major_powers[expectedScope.major_power_id]!;
  const powerCheck = validatePowerRoleTopology(powerTopology);
  if (!powerCheck.ok) {
    return powerCheck;
  }
  if (powerTopology.side_id !== expectedScope.side_id) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Expected intelligence scope side_id disagrees with RoleTopology.",
      "$.expectedScope.side_id",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Target side_id does not match powerTopology.side_id."
    );
  }
  const roleBinding = getOwnProperty(powerTopology.roles, expectedScope.role_id);
  if (
    roleBinding === undefined ||
    roleBinding.archetype !== "intelligence_office" ||
    roleBinding.command_node_id !== powerTopology.national_high_command
  ) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Expected role is not a valid intelligence_office seat bound to national_high_command.",
      "$.expectedScope.role_id",
      "UNKNOWN_ROLE_OR_POWER",
      "role_id must bind as intelligence_office to national_high_command."
    );
  }
  return okResult(powerCheck.value.activeTheaterIds);
}

/** Validates active-theater membership and uniqueness on an array of theater-keyed entries. */
function validateUniqueActiveTheaterReferences(
  entries: readonly { readonly theater_command_id: CommandNodeId }[],
  activeTheaterIds: readonly CommandNodeId[],
  arrayPath: string,
  duplicateCode: string
): PromptMemoryResult<void> {
  const activeTheaterSet = new Set<string>(activeTheaterIds);
  const seenTheaters = new Set<string>();
  for (let index = 0; index < entries.length; index += 1) {
    const theaterId = entries[index]!.theater_command_id;
    if (!activeTheaterSet.has(theaterId)) {
      return singleDetailError(
        "UNKNOWN_ROLE_OR_POWER",
        "Theater reference targets an unknown or foreign theater command node.",
        `${arrayPath}[${index}].theater_command_id`,
        "UNKNOWN_ROLE_OR_POWER",
        "theater_command_id must be an active theater of this major power."
      );
    }
    if (seenTheaters.has(theaterId)) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "Duplicate theater_command_id entries are forbidden.",
        `${arrayPath}[${index}].theater_command_id`,
        duplicateCode,
        "Each active theater may appear at most once."
      );
    }
    seenTheaters.add(theaterId);
  }
  return okResult(undefined);
}

/** Validates upfront `RoleTopology` RBAC for a Stage 2 strategic (`civilian_leadership` / `high_command`) seat. */
function verifyStrategicRoleBinding(
  expectedScope: StrategicRoleScope,
  roleTopology: RoleTopology,
  partition?: Stage2ActionPartition
): PromptMemoryResult<readonly CommandNodeId[]> {
  const planResult = resolveStaffCyclePlan(roleTopology, expectedScope.major_power_id, partition);
  if (!planResult.ok) {
    return planResult;
  }
  const powerTopology = roleTopology.major_powers[expectedScope.major_power_id]!;
  const powerCheck = validatePowerRoleTopology(powerTopology);
  if (!powerCheck.ok) {
    return powerCheck;
  }
  if (powerTopology.side_id !== expectedScope.side_id) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Expected Stage 2 scope side_id disagrees with RoleTopology.",
      "$.expectedScope.side_id",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Target side_id does not match powerTopology.side_id."
    );
  }
  const roleBinding = getOwnProperty(powerTopology.roles, expectedScope.role_id);
  if (roleBinding === undefined) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Expected Stage 2 role_id is absent from RoleTopology.",
      "$.expectedScope.role_id",
      "UNKNOWN_ROLE_OR_POWER",
      "role_id was not found in powerTopology.roles."
    );
  }
  if (roleBinding.archetype === "intelligence_office") {
    return singleDetailError(
      "INTELLIGENCE_ACTION_FORBIDDEN",
      "Intelligence Office role cannot emit Stage 2 strategic actions.",
      "$.expectedScope.role_id",
      "INTELLIGENCE_ACTION_FORBIDDEN",
      "intelligence_office seats are strictly read-only."
    );
  }
  if (roleBinding.archetype === "theater_branch_commander") {
    return singleDetailError(
      "DISALLOWED_ACTION_FOR_ROLE",
      "Theater commander role cannot emit Stage 2 strategic actions.",
      "$.expectedScope.role_id",
      "DISALLOWED_ACTION_FOR_ROLE",
      "theater_branch_commander seats cannot execute Stage 2 strategic action outputs."
    );
  }
  if (
    roleBinding.archetype !== expectedScope.archetype ||
    roleBinding.command_node_id !== powerTopology.national_high_command
  ) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Expected Stage 2 archetype disagrees with RoleTopology role binding.",
      "$.expectedScope.role_id",
      "UNKNOWN_ROLE_OR_POWER",
      "Role binding archetype or command_node_id disagrees with expectedScope."
    );
  }
  return okResult(powerCheck.value.activeTheaterIds);
}

/** Validates Stage 2 `strategic_actions` count, canonical `TurnAction` schema, and role partition membership. */
function validateStage2StrategicActions(
  rawActions: unknown,
  allowedActions: readonly Stage2ActionKind[]
): PromptMemoryResult<void> {
  // Enforce MAX_STAGE2_ACTIONS_PER_ROLE BEFORE per-element TurnAction union/partition checks.
  if (!Array.isArray(rawActions) || rawActions.length > MAX_STAGE2_ACTIONS_PER_ROLE) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "strategic_actions must be an array within MAX_STAGE2_ACTIONS_PER_ROLE.",
      "$.strategic_actions",
      "MAX_ITEMS_VIOLATION",
      "strategic_actions is missing, not an array, or exceeds MAX_STAGE2_ACTIONS_PER_ROLE."
    );
  }

  // Check canonical TurnAction schema & partition membership BEFORE partition-filtered role schema.
  const allowedActionSet = new Set<Stage2ActionKind>(allowedActions);
  for (let index = 0; index < rawActions.length; index += 1) {
    const candidateAction = rawActions[index];
    const canonicalCheck = validateAgainstJsonSchema(TURN_ACTION_SCHEMA, candidateAction);
    if (!canonicalCheck.ok) {
      const actionPrefix = `$.strategic_actions[${index}]`;
      const prefixedDetails: PromptMemoryErrorDetail[] = canonicalCheck.error.details.map(
        (detail) => ({
          ...detail,
          path: prefixErrorDetailPath(detail.path, actionPrefix)
        })
      );
      return errorResult(
        canonicalCheck.error.code,
        canonicalCheck.error.message,
        prefixedDetails
      );
    }
    const typedAction = candidateAction as TurnAction;
    const actionKey = `${typedAction.domain}:${typedAction.action.kind}` as Stage2ActionKind;
    if (!allowedActionSet.has(actionKey)) {
      return singleDetailError(
        "DISALLOWED_ACTION_FOR_ROLE",
        "Stage 2 strategic action is outside this role's write-disjoint action partition.",
        `$.strategic_actions[${index}]`,
        "DISALLOWED_ACTION_FOR_ROLE",
        "Action is tactical or owned by another strategic role archetype."
      );
    }
  }
  return okResult(undefined);
}

/**
 * Parses and validates a raw Stage 1 theater staff report JSON string against pre-parse size
 * ceilings, UTF-16 well-formedness (including decoded JSON escapes), post-parse canonical
 * minified byte caps, Draft 2020-12 schema constraints, and `expectedScope`.
 *
 * @param rawJson - Raw JSON text emitted by a Stage 1 `theater_branch_commander`.
 * @param expectedScope - Expected `(side_id, major_power_id, theater_command_id, role_id, turn)`.
 * @param config - Optional `maxStage1ReportBytes` ceiling override.
 * @returns Validated `TheaterStaffReportOutput` on success, or `INVALID_CONFIGURATION`,
 * `INVALID_JSON`, `PAYLOAD_TOO_LARGE`, `STAGE1_REPORT_TOO_LARGE`, `SCHEMA_VALIDATION_FAILED`,
 * `CROSS_FACTION_ISOLATION_VIOLATION`, or `UNKNOWN_ROLE_OR_POWER` on failure.
 */
export function parseTheaterStaffReport(
  rawJson: string,
  expectedScope: TheaterRoleScope,
  config?: ReportLimitsConfig
): PromptMemoryResult<TheaterStaffReportOutput> {
  const maxReportBytes = config?.maxStage1ReportBytes ?? DEFAULT_MAX_STAGE1_REPORT_BYTES;
  if (!isSafeIntegerInRange(maxReportBytes, 1, Number.MAX_SAFE_INTEGER)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "maxStage1ReportBytes must be a positive safe integer.",
      "$.config.maxStage1ReportBytes",
      "INVALID_CONFIGURATION",
      "Report byte limit must be at least 1 byte."
    );
  }

  const parsedResult = parseRawLlmJsonObject(rawJson);
  if (!parsedResult.ok) {
    return parsedResult;
  }
  const parsed = parsedResult.value;

  const canonicalSerialized = canonicalJsonStringify(parsed, MAX_JSON_DEPTH);
  if (utf8ByteLength(canonicalSerialized) > maxReportBytes) {
    return singleDetailError(
      "STAGE1_REPORT_TOO_LARGE",
      "Stage 1 theater staff report exceeds maxStage1ReportBytes.",
      "$",
      "STAGE1_REPORT_TOO_LARGE",
      "Canonical minified Stage 1 report exceeds configured UTF-8 byte ceiling."
    );
  }

  const schemaResult = buildRoleOutputSchema("theater_branch_commander", "report");
  if (!schemaResult.ok) {
    return schemaResult;
  }
  const validation = validateAgainstJsonSchema(schemaResult.value, parsed);
  if (!validation.ok) {
    return validation;
  }

  const report = parsed as unknown as TheaterStaffReportOutput;
  if (
    report.side_id !== expectedScope.side_id ||
    report.major_power_id !== expectedScope.major_power_id
  ) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Stage 1 report faction scope does not match expectedScope.",
      "$",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Report side_id or major_power_id disagrees with expectedScope."
    );
  }
  if (
    report.role_id !== expectedScope.role_id ||
    report.theater_command_id !== expectedScope.theater_command_id
  ) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Stage 1 report theater seat does not match expectedScope.",
      "$",
      "UNKNOWN_ROLE_OR_POWER",
      "Report role_id or theater_command_id disagrees with expectedScope."
    );
  }
  if (report.turn !== expectedScope.turn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "Stage 1 report turn does not match expectedScope.turn.",
      "$.turn",
      "TURN_MISMATCH",
      "Report turn disagrees with expected campaign turn."
    );
  }

  return okResult(report);
}

/**
 * Parses and validates a Stage 2 `intelligence_office` output while enforcing pre-parse limits,
 * upfront `roleTopology` RBAC, strict zero-action isolation (`INTELLIGENCE_ACTION_FORBIDDEN`),
 * Draft 2020-12 schema conformance, and active-theater uniqueness on `sector_briefs`.
 *
 * @param rawJson - Raw JSON text emitted by the read-only `intelligence_office` role.
 * @param expectedScope - Expected `(side_id, major_power_id, role_id, turn)` scope.
 * @param roleTopology - Scenario role topology verifying seat binding and active theaters.
 * @returns Validated `IntelligenceOfficeOutput` on success, or `INVALID_JSON`, `PAYLOAD_TOO_LARGE`,
 * `INTELLIGENCE_ACTION_FORBIDDEN`, `CROSS_FACTION_ISOLATION_VIOLATION`, `UNKNOWN_ROLE_OR_POWER`,
 * `INVALID_STAFF_STAGE`, or `SCHEMA_VALIDATION_FAILED` on failure.
 */
export function parseIntelligenceOfficeOutput(
  rawJson: string,
  expectedScope: NationalRoleScope,
  roleTopology: RoleTopology
): PromptMemoryResult<IntelligenceOfficeOutput> {
  const preCheck = checkPreParseRawPayload(rawJson);
  if (!preCheck.ok) {
    return preCheck;
  }

  const activeTheatersResult = verifyIntelligenceRoleBinding(expectedScope, roleTopology);
  if (!activeTheatersResult.ok) {
    return activeTheatersResult;
  }

  const parsedResult = parseRawLlmJsonObject(rawJson);
  if (!parsedResult.ok) {
    return parsedResult;
  }
  const parsed = parsedResult.value;

  for (let index = 0; index < FORBIDDEN_INTEL_ACTION_KEYS.length; index += 1) {
    if (Object.hasOwn(parsed, FORBIDDEN_INTEL_ACTION_KEYS[index]!)) {
      return singleDetailError(
        "INTELLIGENCE_ACTION_FORBIDDEN",
        "Intelligence Office output must not include any TurnAction fields.",
        "$",
        "INTELLIGENCE_ACTION_FORBIDDEN",
        "Read-only Intelligence Office role is strictly forbidden from emitting action fields."
      );
    }
  }

  const scopePreCheck = verifyNationalScopeHeaders(parsed, expectedScope);
  if (!scopePreCheck.ok) {
    return scopePreCheck;
  }

  const schemaResult = buildRoleOutputSchema("intelligence_office", "strategic");
  if (!schemaResult.ok) {
    return schemaResult;
  }
  const validation = validateAgainstJsonSchema(schemaResult.value, parsed);
  if (!validation.ok) {
    return validation;
  }

  const output = parsed as unknown as IntelligenceOfficeOutput;
  const briefsCheck = validateUniqueActiveTheaterReferences(
    output.sector_briefs,
    activeTheatersResult.value,
    "$.sector_briefs",
    "DUPLICATE_THEATER_BRIEF"
  );
  if (!briefsCheck.ok) {
    return briefsCheck;
  }

  return okResult(output);
}

/** Translates a schema-validated `CivilianLeadershipOutput` or `HighCommandOutput` into `TranslatedStage2Output`. */
function translateValidatedStage2Output(
  parsed: Record<string, unknown>,
  archetype: StrategicRoleScope["archetype"],
  activeTheaterIds: readonly CommandNodeId[]
): PromptMemoryResult<TranslatedStage2Output> {
  if (archetype === "civilian_leadership") {
    const output = parsed as unknown as CivilianLeadershipOutput;
    return okResult({
      archetype: "civilian_leadership",
      actions: output.strategic_actions,
      summary: output.policy_summary,
      industrialOutlook: output.industrial_outlook,
      strategicNotes: output.strategic_notes
    });
  }

  const output = parsed as unknown as HighCommandOutput;
  const directivesCheck = validateUniqueActiveTheaterReferences(
    output.standing_directives.theater_directives,
    activeTheaterIds,
    "$.standing_directives.theater_directives",
    "DUPLICATE_THEATER_DIRECTIVE"
  );
  if (!directivesCheck.ok) {
    return directivesCheck;
  }

  return okResult({
    archetype: "high_command",
    actions: output.strategic_actions,
    summary: output.standing_directives.national_intent,
    standingDirectives: output.standing_directives,
    strategicNotes: output.strategic_notes
  });
}

/**
 * Parses, validates, and translates a Stage 2 `civilian_leadership` or `high_command` output,
 * enforcing upfront RBAC, `MAX_STAGE2_ACTIONS_PER_ROLE`, canonical `TurnAction` validation with
 * `$.strategic_actions[index]` error paths, write-disjoint action partitioning, and High Command
 * active-theater directive checks.
 *
 * @param rawJson - Raw JSON text emitted by `civilian_leadership` or `high_command`.
 * @param expectedScope - Expected `(side_id, major_power_id, role_id, turn, archetype)` scope.
 * @param roleTopology - Scenario role topology verifying seat binding and active theaters.
 * @param partition - Optional custom write-disjoint Stage 2 action partition.
 * @returns `TranslatedStage2Output` on success, or `INVALID_JSON`, `PAYLOAD_TOO_LARGE`,
 * `INVALID_ACTION_PARTITION`, `INTELLIGENCE_ACTION_FORBIDDEN`, `DISALLOWED_ACTION_FOR_ROLE`,
 * `CROSS_FACTION_ISOLATION_VIOLATION`, `UNKNOWN_ROLE_OR_POWER`, `INVALID_STAFF_STAGE`, or
 * `SCHEMA_VALIDATION_FAILED` on failure.
 */
export function parseAndTranslateStage2Output(
  rawJson: string,
  expectedScope: StrategicRoleScope,
  roleTopology: RoleTopology,
  partition?: Stage2ActionPartition
): PromptMemoryResult<TranslatedStage2Output> {
  const preCheck = checkPreParseRawPayload(rawJson);
  if (!preCheck.ok) {
    return preCheck;
  }

  const partitionResult = validateStage2ActionPartition(
    partition ?? DEFAULT_STAGE2_ACTION_PARTITION
  );
  if (!partitionResult.ok) {
    return partitionResult;
  }

  const activeTheatersResult = verifyStrategicRoleBinding(expectedScope, roleTopology, partition);
  if (!activeTheatersResult.ok) {
    return activeTheatersResult;
  }

  const parsedResult = parseRawLlmJsonObject(rawJson);
  if (!parsedResult.ok) {
    return parsedResult;
  }
  const parsed = parsedResult.value;

  const scopePreCheck = verifyNationalScopeHeaders(parsed, expectedScope);
  if (!scopePreCheck.ok) {
    return scopePreCheck;
  }

  const actionsCheck = validateStage2StrategicActions(
    parsed.strategic_actions,
    partitionResult.value.byArchetype[expectedScope.archetype]
  );
  if (!actionsCheck.ok) {
    return actionsCheck;
  }

  const roleSchemaResult = buildRoleOutputSchema(expectedScope.archetype, "strategic", partition);
  if (!roleSchemaResult.ok) {
    return roleSchemaResult;
  }
  const roleValidation = validateAgainstJsonSchema(roleSchemaResult.value, parsed);
  if (!roleValidation.ok) {
    return roleValidation;
  }

  return translateValidatedStage2Output(
    parsed,
    expectedScope.archetype,
    activeTheatersResult.value
  );
}

/**
 * Parses a Stage 3 `TheaterOperationalOutput`, normalizes omitted nullable fields to `null`,
 * audits supplied views, and verifies root preconditions, outer/inner header parity, cycle-guarded
 * subtree ownership, all 8 `NavalObjective` custody rules, map bounds, and `MAX_PLAN_*` caps.
 *
 * @param rawJson - Raw JSON text emitted by a Stage 3 `theater_branch_commander`.
 * @param context - Validation context providing `roleTopology`, `expectedScope`, views, and optional `mapBounds`.
 * @returns Normalized, verified `TheaterOperationalOutput` on success, or structured non-reflecting
 * `PromptMemoryError` (`INVALID_JSON`, `PAYLOAD_TOO_LARGE`, `INVALID_CONFIGURATION`,
 * `TAINTED_GROUND_TRUTH_FIELD`, `CROSS_FACTION_ISOLATION_VIOLATION`, `UNKNOWN_ROLE_OR_POWER`,
 * `SCHEMA_VALIDATION_FAILED`, or `SUBTREE_OWNERSHIP_VIOLATION`) on failure.
 */
export function parseAndValidateTheaterOperationalOutput(
  rawJson: string,
  context: Stage3ValidationContext
): PromptMemoryResult<TheaterOperationalOutput> {
  const preCheck = checkPreParseRawPayload(rawJson);
  if (!preCheck.ok) {
    return preCheck;
  }

  const contextResult = validateStage3Context(context);
  if (!contextResult.ok) {
    return contextResult;
  }

  const parsedResult = parseRawLlmJsonObject(rawJson);
  if (!parsedResult.ok) {
    return parsedResult;
  }

  const schemaResult = buildRoleOutputSchema("theater_branch_commander", "operational");
  if (!schemaResult.ok) {
    return schemaResult;
  }
  const schemaCheck = validateAgainstJsonSchema(schemaResult.value, parsedResult.value);
  if (!schemaCheck.ok) {
    return schemaCheck;
  }

  return validateStage3OperationalPlan(
    parsedResult.value as unknown as TheaterOperationalOutput,
    context,
    contextResult.value
  );
}
