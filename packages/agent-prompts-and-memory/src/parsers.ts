/**
 * Stage 1–3 structured LLM output parsers, Stage 2 strategic-action translation,
 * and pre-move Stage 3 `TheaterPlanBundle` subtree validation
 * (`design.md` §2.3.4, `G-3`, `G-4`, `INV-2`, `INV-3`).
 */

import type { RoleTopology, TurnAction } from "@open-hex/protocol-types";
import {
  DEFAULT_MAX_STAGE1_REPORT_BYTES,
  MAX_JSON_DEPTH,
  MAX_RAW_LLM_OUTPUT_BYTES,
  MAX_STAGE2_ACTIONS_PER_ROLE
} from "./constants.js";
import { validateAgainstJsonSchema } from "./json_schema_validator.js";
import {
  canonicalJsonStringify,
  exceedsJsonDepth,
  getOwnProperty,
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

/** Parses `rawJson` safely into a depth-bounded plain JSON object. */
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

/**
 * Parses and validates a raw Stage 1 theater staff report JSON string against size ceilings,
 * Draft 2020-12 schema constraints, and `expectedScope`.
 * Returns `INVALID_JSON`, `PAYLOAD_TOO_LARGE`, `STAGE1_REPORT_TOO_LARGE`, `SCHEMA_VALIDATION_FAILED`,
 * `CROSS_FACTION_ISOLATION_VIOLATION`, `UNKNOWN_ROLE_OR_POWER`, or `INVALID_CONFIGURATION` on failure.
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
 * Parses and validates a Stage 2 `intelligence_office` output while enforcing upfront
 * `roleTopology` RBAC, strict zero-action isolation (`INTELLIGENCE_ACTION_FORBIDDEN`),
 * and active-theater validation on `sector_briefs`.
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
  const activeTheaterSet = new Set<string>(powerCheck.value.activeTheaterIds);
  const seenBriefTheaters = new Set<string>();
  for (let index = 0; index < output.sector_briefs.length; index += 1) {
    const theaterId = output.sector_briefs[index]!.theater_command_id;
    if (!activeTheaterSet.has(theaterId)) {
      return singleDetailError(
        "UNKNOWN_ROLE_OR_POWER",
        "sector_briefs references an unknown or foreign theater command node.",
        `$.sector_briefs[${index}].theater_command_id`,
        "UNKNOWN_ROLE_OR_POWER",
        "sector_briefs theater_command_id must be an active theater of this major power."
      );
    }
    if (seenBriefTheaters.has(theaterId)) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "sector_briefs contains duplicate theater_command_id entries.",
        `$.sector_briefs[${index}].theater_command_id`,
        "DUPLICATE_THEATER_BRIEF",
        "Each active theater may appear at most once in sector_briefs."
      );
    }
    seenBriefTheaters.add(theaterId);
  }

  return okResult(output);
}

/**
 * Parses, validates, and translates a Stage 2 `civilian_leadership` or `high_command` output,
 * enforcing upfront RBAC, pre-union action count limits, and write-disjoint Stage 2 action partitioning.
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

  const planResult = resolveStaffCyclePlan(
    roleTopology,
    expectedScope.major_power_id,
    partition
  );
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

  const parsedResult = parseRawLlmJsonObject(rawJson);
  if (!parsedResult.ok) {
    return parsedResult;
  }
  const parsed = parsedResult.value;

  const scopePreCheck = verifyNationalScopeHeaders(parsed, expectedScope);
  if (!scopePreCheck.ok) {
    return scopePreCheck;
  }

  // Enforce MAX_STAGE2_ACTIONS_PER_ROLE BEFORE per-element TurnAction union/partition checks.
  const rawActions = parsed.strategic_actions;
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
  const allowedActionSet = new Set<Stage2ActionKind>(
    partitionResult.value.byArchetype[expectedScope.archetype]
  );
  for (let index = 0; index < rawActions.length; index += 1) {
    const candidateAction = rawActions[index];
    const canonicalCheck = validateAgainstJsonSchema(TURN_ACTION_SCHEMA, candidateAction);
    if (!canonicalCheck.ok) {
      return canonicalCheck;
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

  const roleSchemaResult = buildRoleOutputSchema(expectedScope.archetype, "strategic", partition);
  if (!roleSchemaResult.ok) {
    return roleSchemaResult;
  }
  const roleValidation = validateAgainstJsonSchema(roleSchemaResult.value, parsed);
  if (!roleValidation.ok) {
    return roleValidation;
  }

  if (expectedScope.archetype === "civilian_leadership") {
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
  const activeTheaterSet = new Set<string>(powerCheck.value.activeTheaterIds);
  const seenDirectiveTheaters = new Set<string>();
  const directives = output.standing_directives.theater_directives;
  for (let index = 0; index < directives.length; index += 1) {
    const theaterId = directives[index]!.theater_command_id;
    if (!activeTheaterSet.has(theaterId)) {
      return singleDetailError(
        "UNKNOWN_ROLE_OR_POWER",
        "standing_directives references an unknown or foreign theater command node.",
        `$.standing_directives.theater_directives[${index}].theater_command_id`,
        "UNKNOWN_ROLE_OR_POWER",
        "theater_directives theater_command_id must be an active theater of this major power."
      );
    }
    if (seenDirectiveTheaters.has(theaterId)) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "standing_directives contains duplicate theater_command_id entries.",
        `$.standing_directives.theater_directives[${index}].theater_command_id`,
        "DUPLICATE_THEATER_DIRECTIVE",
        "Each active theater may appear at most once in theater_directives."
      );
    }
    seenDirectiveTheaters.add(theaterId);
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
 * Parses a Stage 3 `TheaterOperationalOutput`, normalizes optional nullable fields,
 * and validates root preconditions, header parity, cycle-guarded subtree ownership,
 * all sub-plan domain rules, and `MAX_PLAN_*` caps against `context`.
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
