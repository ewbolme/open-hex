/**
 * Static-prefix-first role prompt assembly, typed phase prompt builders,
 * `CINV-2` input isolation validation, and allowlist inspection
 * (`design.md` §2.3.3, §4.3.1, `G-2`, `G-6`, `INV-1`, `INV-6`).
 */

import type {
  CommandNodeId,
  PlayableSide,
  RoleArchetype,
  StaffStagePhase
} from "@open-hex/protocol-types";
import {
  INTELLIGENCE_OUTPUT_ALLOWLIST,
  INTEL_MEMORY_BANK_ALLOWLIST,
  RETRY_FEEDBACK_ALLOWLIST,
  SCOPED_SECTOR_BRIEF_ALLOWLIST,
  STAGE1_REPORT_ALLOWLIST,
  STANDING_DIRECTIVES_SNAPSHOT_ALLOWLIST,
  STRATEGIC_MEMORY_BANK_ALLOWLIST,
  getProtocolInputAllowlistTables
} from "./allowlist_tables.js";
import {
  auditAgainstAllowlist,
  auditCombatReportLog,
  auditFowView,
  auditStage2aDeltaSummary,
  auditStrategicBankNestedScopes,
  auditTheaterFowSlice,
  auditTurnEventLog,
  verifyDualViewParity
} from "./audit.js";
import {
  packRolePromptContext,
  resolvePromptBudgetConfig
} from "./prompt_packing.js";
import {
  buildCompactPromptSchema,
  projectProviderStructuredOutputSchema
} from "./provider_projection.js";
import {
  canonicalJsonStringify,
  getOwnProperty,
  isPlainObject,
  okResult,
  singleDetailError
} from "./results.js";
import { buildRoleOutputSchema } from "./role_schemas.js";
import { resolveStaffCyclePlan, validatePowerRoleTopology } from "./topology.js";
import type {
  AssembledPrompt,
  BuildRolePromptInput,
  JsonSchemaObject,
  PromptMemoryResult
} from "./types.js";

export { getProtocolInputAllowlistTables };

/** Input accepted by `buildReportPrompt` (Stage 1 `theater_branch_commander`). */
export type BuildReportPromptInput = Omit<
  BuildRolePromptInput,
  | "stage1Reports"
  | "intelligenceOutput"
  | "sectorBrief"
  | "priorStage2Delta"
  | "actionPartition"
  | "intelBank"
>;

/** Input accepted by `buildIntelligencePrompt` (Stage 2 `intelligence_office`). */
export type BuildIntelligencePromptInput = Omit<
  BuildRolePromptInput,
  | "theaterSlice"
  | "intelligenceOutput"
  | "sectorBrief"
  | "standingDirectives"
  | "strategicBank"
  | "actionPartition"
>;

/** Input accepted by `buildCivilianLeadershipPrompt` (Stage 2 `civilian_leadership`). */
export type BuildCivilianLeadershipPromptInput = Omit<
  BuildRolePromptInput,
  "theaterSlice" | "sectorBrief"
>;

/** Input accepted by `buildHighCommandPrompt` (Stage 2 `high_command`). */
export type BuildHighCommandPromptInput = Omit<
  BuildRolePromptInput,
  "theaterSlice" | "sectorBrief"
>;

/** Input accepted by `buildOperationalPrompt` (Stage 3 `theater_branch_commander`). */
export type BuildOperationalPromptInput = Omit<
  BuildRolePromptInput,
  "stage1Reports" | "intelligenceOutput" | "priorStage2Delta" | "actionPartition"
>;

/** Static KV-cacheable doctrine instructions keyed strictly by `(phase, archetype)`. */
const STATIC_ROLE_DOCTRINES: Readonly<Record<string, string>> = {
  "report:theater_branch_commander": [
    "ROLE: Theater / Branch Commander (Stage 1 Situation Report).",
    "OBJECTIVE: Summarize frontline readiness, logistics, enemy contacts, priorities, and resource requests strictly for your assigned theater command subtree.",
    "CONSTRAINTS: Emit strictly one JSON object matching TheaterStaffReportOutput. Do not emit movement, attack, or strategic TurnActions. Rely exclusively on supplied Fog-of-War context."
  ].join("\n"),
  "strategic:intelligence_office": [
    "ROLE: National Intelligence Office (Stage 2 Read-Only Intelligence Synthesis).",
    "OBJECTIVE: Synthesize confirmed sightings, Stage 1 theater reports, and prior analytical notes into strategic assessments, whereabouts estimates, and theater-scoped briefs.",
    "CONSTRAINTS: Strictly read-only. Emit zero TurnActions and zero action fields. Output strictly one JSON object matching IntelligenceOfficeOutput."
  ].join("\n"),
  "strategic:civilian_leadership": [
    "ROLE: National Civilian Leadership (Stage 2 Industrial, Research & Diplomatic Command).",
    "OBJECTIVE: Direct industrial expansion, research investment, diplomatic alignment, and campaign decisions strictly within your assigned write-disjoint Stage 2 action partition.",
    "CONSTRAINTS: Emit strictly one JSON object matching CivilianLeadershipOutput. Emit zero tactical ground, air, or naval execution orders."
  ].join("\n"),
  "strategic:high_command": [
    "ROLE: National High Command (Stage 2 Force Generation, Reassignment & Standing Directives).",
    "OBJECTIVE: Queue production, reinforce/refit forces, reassign command hierarchy strictly within your write-disjoint Stage 2 action partition, and issue standing theater directives.",
    "CONSTRAINTS: Emit strictly one JSON object matching HighCommandOutput. Emit zero tactical movement, combat, or naval/air operational commands."
  ].join("\n"),
  "operational:theater_branch_commander": [
    "ROLE: Theater / Branch Commander (Stage 3 Operational Plan Bundle).",
    "OBJECTIVE: Translate standing High Command directives and scoped sector intelligence into ground, air, and naval plans strictly controlling entities owned within your theater command subtree.",
    "CONSTRAINTS: Emit strictly one JSON object matching TheaterOperationalOutput. Never command allied-in-AO units or entities outside your assigned subtree."
  ].join("\n")
};

/** Builds the deterministic KV-cache-invariant `staticPrefix` for `(archetype, phase, schemaInPrompt)`. */
function buildStaticPrefix(
  archetype: RoleArchetype,
  phase: StaffStagePhase,
  schemaInPrompt: "omit" | "compact",
  outputSchema: JsonSchemaObject
): string {
  const doctrine = STATIC_ROLE_DOCTRINES[`${phase}:${archetype}`]!;
  if (schemaInPrompt === "omit") {
    return doctrine;
  }
  const compactSchema = buildCompactPromptSchema(outputSchema);
  return `${doctrine}\nOUTPUT_SCHEMA:\n${canonicalJsonStringify(compactSchema)}`;
}

/** Rejects phase-inappropriate optional inputs on `buildRolePrompt` with `INVALID_CONFIGURATION`. */
function validatePhaseOptionalInputs(
  input: BuildRolePromptInput,
  archetype: RoleArchetype,
  phase: StaffStagePhase
): PromptMemoryResult<void> {
  const isPresent = (value: unknown): boolean => value !== undefined && value !== null;

  if (archetype === "theater_branch_commander") {
    if (!isPresent(input.fowView) && !isPresent(input.theaterSlice)) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Theater prompt builders require either fowView or theaterSlice.",
        "$",
        "MISSING_VIEW",
        "Supply at least one of fowView or theaterSlice for theater roles."
      );
    }
    if (
      isPresent(input.stage1Reports) ||
      isPresent(input.intelligenceOutput) ||
      isPresent(input.priorStage2Delta) ||
      isPresent(input.actionPartition)
    ) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Theater prompt builder received a national-only optional input.",
        "$",
        "PHASE_INAPPROPRIATE_INPUT",
        "stage1Reports, intelligenceOutput, priorStage2Delta, and actionPartition are forbidden on theater roles."
      );
    }
    if (phase === "report" && (isPresent(input.sectorBrief) || isPresent(input.intelBank))) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Stage 1 report prompt builder does not accept sectorBrief or intelBank.",
        "$",
        "PHASE_INAPPROPRIATE_INPUT",
        "sectorBrief and intelBank are permitted only on operational or intelligence stages."
      );
    }
    return okResult(undefined);
  }

  if (!isPresent(input.fowView) || isPresent(input.theaterSlice)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "National prompt builders require fowView and forbid theaterSlice.",
      "$",
      "INVALID_VIEW_CONFIGURATION",
      "National roles must provide fowView and must not provide theaterSlice."
    );
  }
  if (isPresent(input.sectorBrief)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "National prompt builders do not accept theater-scoped sectorBrief.",
      "$",
      "PHASE_INAPPROPRIATE_INPUT",
      "sectorBrief is permitted only for Stage 3 theater operational prompts."
    );
  }
  if (
    archetype === "intelligence_office" &&
    (isPresent(input.intelligenceOutput) ||
      isPresent(input.standingDirectives) ||
      isPresent(input.strategicBank) ||
      isPresent(input.actionPartition))
  ) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Intelligence Office prompt builder received a forbidden strategic-command input.",
      "$",
      "PHASE_INAPPROPRIATE_INPUT",
      "intelligenceOutput, standingDirectives, strategicBank, and actionPartition are forbidden for intelligence_office."
    );
  }
  return okResult(undefined);
}

/** Audits and verifies scope alignment across views, handoffs, memory banks, logs, and retry feedback. */
function auditAndValidatePromptInputs(params: {
  readonly input: BuildRolePromptInput;
  readonly archetype: RoleArchetype;
  readonly phase: StaffStagePhase;
  readonly targetSideId: string;
  readonly targetCommandNodeId: CommandNodeId;
  readonly powerTopology: BuildRolePromptInput["roleTopology"]["major_powers"][string];
}): PromptMemoryResult<{ readonly viewingPlayableSide: PlayableSide }> {
  const { input, archetype, phase, targetSideId, targetCommandNodeId, powerTopology } = params;
  let viewingPlayableSide: PlayableSide | null = null;

  if (input.fowView !== undefined) {
    const fowAudit = auditFowView(input.fowView);
    if (!fowAudit.ok) {
      return fowAudit;
    }
    viewingPlayableSide = fowAudit.value.viewingPlayableSide;
  }

  if (input.theaterSlice !== undefined) {
    const sliceAudit = auditTheaterFowSlice(input.theaterSlice);
    if (!sliceAudit.ok) {
      return sliceAudit;
    }
    viewingPlayableSide = sliceAudit.value.viewingPlayableSide;
  }

  if (input.fowView !== undefined && input.theaterSlice !== undefined) {
    const parityCheck = verifyDualViewParity(input.fowView, input.theaterSlice);
    if (!parityCheck.ok) {
      return parityCheck;
    }
  }

  const activeView = input.theaterSlice ?? input.fowView!;
  if (activeView.viewing_side !== targetSideId) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Active view viewing_side does not match target power side_id.",
      "$.viewing_side",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "View belongs to a different faction side."
    );
  }

  const viewPowerEntry = getOwnProperty(activeView.diplomacy.major_powers, input.majorPowerId);
  if (viewPowerEntry === undefined || viewPowerEntry.side_id !== targetSideId) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Target major power side_id disagrees between diplomacy view and RoleTopology.",
      "$.diplomacy.major_powers",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Major power side alignment check failed."
    );
  }

  if (input.theaterSlice !== undefined) {
    if (input.theaterSlice.major_power_id !== input.majorPowerId) {
      return singleDetailError(
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "TheaterFowSlice belongs to a different major power.",
        "$.theater_slice.major_power_id",
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "theaterSlice major_power_id does not match target majorPowerId."
      );
    }
    if (input.theaterSlice.theater_node_id !== targetCommandNodeId) {
      return singleDetailError(
        "UNKNOWN_ROLE_OR_POWER",
        "TheaterFowSlice theater_node_id does not match target role binding.",
        "$.theater_slice.theater_node_id",
        "THEATER_MISMATCH",
        "theaterSlice targets a different theater command node."
      );
    }
  }

  const activeTurn = activeView.turn;

  if (input.stage1Reports !== undefined) {
    if (!Array.isArray(input.stage1Reports)) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "stage1Reports must be an array.",
        "$.stage1_reports",
        "INVALID_STAGE1_REPORTS",
        "Expected an array of Stage 1 theater staff reports."
      );
    }
    const seenTheaters = new Set<string>();
    for (let index = 0; index < input.stage1Reports.length; index += 1) {
      const report = input.stage1Reports[index]!;
      const audit = auditAgainstAllowlist(
        report,
        STAGE1_REPORT_ALLOWLIST,
        `$.stage1_reports[${index}]`
      );
      if (!audit.ok) {
        return audit;
      }
      if (report.side_id !== targetSideId || report.major_power_id !== input.majorPowerId) {
        return singleDetailError(
          "CROSS_FACTION_ISOLATION_VIOLATION",
          "Stage 1 report belongs to a different faction or major power.",
          `$.stage1_reports[${index}]`,
          "CROSS_FACTION_ISOLATION_VIOLATION",
          "Stage 1 report scope does not match target role."
        );
      }
      const seatBinding = getOwnProperty(powerTopology.roles, report.role_id);
      if (
        seatBinding === undefined ||
        seatBinding.archetype !== "theater_branch_commander" ||
        seatBinding.command_node_id !== report.theater_command_id
      ) {
        return singleDetailError(
          "UNKNOWN_ROLE_OR_POWER",
          "Stage 1 report role_id and theater_command_id do not match an active theater seat.",
          `$.stage1_reports[${index}]`,
          "UNBOUND_THEATER_SEAT",
          "Stage 1 report seat binding is absent or mismatched in RoleTopology."
        );
      }
      if (seenTheaters.has(report.theater_command_id)) {
        return singleDetailError(
          "SCHEMA_VALIDATION_FAILED",
          "Duplicate theater_command_id found in stage1Reports.",
          `$.stage1_reports[${index}].theater_command_id`,
          "DUPLICATE_THEATER_REPORT",
          "Each active theater may supply at most one Stage 1 report."
        );
      }
      seenTheaters.add(report.theater_command_id);
      if (report.turn !== activeTurn) {
        return singleDetailError(
          "SCHEMA_VALIDATION_FAILED",
          "Stage 1 report turn does not match active view turn.",
          `$.stage1_reports[${index}].turn`,
          "TURN_MISMATCH",
          "Stage 1 report turn differs from active view turn."
        );
      }
    }
  }

  if (input.intelligenceOutput !== undefined && input.intelligenceOutput !== null) {
    const audit = auditAgainstAllowlist(
      input.intelligenceOutput,
      INTELLIGENCE_OUTPUT_ALLOWLIST,
      "$.intelligence_output"
    );
    if (!audit.ok) {
      return audit;
    }
    if (
      input.intelligenceOutput.side_id !== targetSideId ||
      input.intelligenceOutput.major_power_id !== input.majorPowerId
    ) {
      return singleDetailError(
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "intelligenceOutput belongs to a different faction or major power.",
        "$.intelligence_output",
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "intelligenceOutput scope does not match target role."
      );
    }
    if (input.intelligenceOutput.turn !== activeTurn) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "intelligenceOutput turn does not match active view turn.",
        "$.intelligence_output.turn",
        "TURN_MISMATCH",
        "intelligenceOutput turn differs from active view turn."
      );
    }
  }

  if (input.sectorBrief !== undefined && input.sectorBrief !== null) {
    const audit = auditAgainstAllowlist(
      input.sectorBrief,
      SCOPED_SECTOR_BRIEF_ALLOWLIST,
      "$.sector_brief"
    );
    if (!audit.ok) {
      return audit;
    }
    if (
      input.sectorBrief.side_id !== targetSideId ||
      input.sectorBrief.major_power_id !== input.majorPowerId
    ) {
      return singleDetailError(
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "sectorBrief belongs to a different faction or major power.",
        "$.sector_brief",
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "sectorBrief scope does not match target role."
      );
    }
    if (input.sectorBrief.brief.theater_command_id !== targetCommandNodeId) {
      return singleDetailError(
        "UNKNOWN_ROLE_OR_POWER",
        "sectorBrief targets a different theater command node.",
        "$.sector_brief.brief.theater_command_id",
        "THEATER_MISMATCH",
        "sectorBrief theater_command_id does not match target theater."
      );
    }
    if (input.sectorBrief.turn !== activeTurn) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "sectorBrief turn does not match active view turn.",
        "$.sector_brief.turn",
        "TURN_MISMATCH",
        "sectorBrief turn differs from active view turn."
      );
    }
  }

  if (input.standingDirectives !== undefined && input.standingDirectives !== null) {
    const audit = auditAgainstAllowlist(
      input.standingDirectives,
      STANDING_DIRECTIVES_SNAPSHOT_ALLOWLIST,
      "$.standing_directives"
    );
    if (!audit.ok) {
      return audit;
    }
    if (
      input.standingDirectives.side_id !== targetSideId ||
      input.standingDirectives.major_power_id !== input.majorPowerId
    ) {
      return singleDetailError(
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "standingDirectives belongs to a different faction or major power.",
        "$.standing_directives",
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "standingDirectives scope does not match target role."
      );
    }
  }

  if (input.intelBank !== undefined && input.intelBank !== null) {
    const audit = auditAgainstAllowlist(
      input.intelBank,
      INTEL_MEMORY_BANK_ALLOWLIST,
      "$.intel_bank"
    );
    if (!audit.ok) {
      return audit;
    }
    if (
      input.intelBank.bank_kind !== "intel" ||
      input.intelBank.side_id !== targetSideId ||
      input.intelBank.major_power_id !== input.majorPowerId
    ) {
      return singleDetailError(
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "intelBank scope does not match target role.",
        "$.intel_bank",
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "intelBank belongs to a different faction, power, or bank kind."
      );
    }
  }

  if (input.strategicBank !== undefined && input.strategicBank !== null) {
    const audit = auditAgainstAllowlist(
      input.strategicBank,
      STRATEGIC_MEMORY_BANK_ALLOWLIST,
      "$.strategic_bank"
    );
    if (!audit.ok) {
      return audit;
    }
    if (
      input.strategicBank.bank_kind !== "strategic" ||
      input.strategicBank.side_id !== targetSideId ||
      input.strategicBank.major_power_id !== input.majorPowerId
    ) {
      return singleDetailError(
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "strategicBank scope does not match target role.",
        "$.strategic_bank",
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "strategicBank belongs to a different faction, power, or bank kind."
      );
    }
    const nestedCheck = auditStrategicBankNestedScopes(
      input.strategicBank,
      "CROSS_FACTION_ISOLATION_VIOLATION"
    );
    if (!nestedCheck.ok) {
      return nestedCheck;
    }
  }

  if (input.priorStage2Delta !== undefined && input.priorStage2Delta !== null) {
    const deltaAudit = auditStage2aDeltaSummary(
      input.priorStage2Delta,
      input.majorPowerId,
      activeTurn
    );
    if (!deltaAudit.ok) {
      return deltaAudit;
    }
  }

  if (input.turnEventLog !== undefined && input.turnEventLog !== null) {
    const eventAudit = auditTurnEventLog(
      input.turnEventLog,
      targetSideId,
      activeView.diplomacy
    );
    if (!eventAudit.ok) {
      return eventAudit;
    }
  }

  if (input.combatReportLog !== undefined && input.combatReportLog !== null) {
    const combatAudit = auditCombatReportLog(
      input.combatReportLog,
      targetSideId,
      viewingPlayableSide!
    );
    if (!combatAudit.ok) {
      return combatAudit;
    }
  }

  if (input.retryFeedback !== undefined && input.retryFeedback !== null) {
    const audit = auditAgainstAllowlist(
      input.retryFeedback,
      RETRY_FEEDBACK_ALLOWLIST,
      "$.retry_feedback"
    );
    if (!audit.ok) {
      return audit;
    }
    if (
      input.retryFeedback.side_id !== targetSideId ||
      input.retryFeedback.major_power_id !== input.majorPowerId
    ) {
      return singleDetailError(
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "retryFeedback belongs to a different faction or major power.",
        "$.retry_feedback",
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "retryFeedback faction or power does not match target role."
      );
    }
    const expectedTheaterId =
      archetype === "theater_branch_commander" ? targetCommandNodeId : null;
    if (
      input.retryFeedback.role_id !== input.roleId ||
      input.retryFeedback.theater_command_id !== expectedTheaterId
    ) {
      return singleDetailError(
        "UNKNOWN_ROLE_OR_POWER",
        "retryFeedback seat binding does not match target role.",
        "$.retry_feedback",
        "RETRY_SEAT_MISMATCH",
        "retryFeedback role_id or theater_command_id differs from target seat."
      );
    }
    if (input.retryFeedback.phase !== phase) {
      return singleDetailError(
        "INVALID_STAFF_STAGE",
        "retryFeedback phase does not match target staff stage phase.",
        "$.retry_feedback.phase",
        "INVALID_STAFF_STAGE",
        "retryFeedback phase disagrees with active stage phase."
      );
    }
    if (input.retryFeedback.turn !== activeTurn) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "retryFeedback turn does not match active view turn.",
        "$.retry_feedback.turn",
        "TURN_MISMATCH",
        "retryFeedback turn differs from active view turn."
      );
    }
  }

  return okResult({ viewingPlayableSide: viewingPlayableSide! });
}

/** Internal shared prompt builder supporting optional expected `(archetype, phase)` guard for typed wrappers. */
function buildRolePromptInternal(
  input: BuildRolePromptInput,
  expectedRoleConstraint?: {
    readonly archetype: RoleArchetype;
    readonly phase: StaffStagePhase;
  }
): PromptMemoryResult<AssembledPrompt> {
  if (!isPlainObject(input)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "buildRolePrompt input must be a plain object.",
      "$",
      "INVALID_CONFIGURATION",
      "Expected a BuildRolePromptInput object."
    );
  }

  const budgetConfigResult = resolvePromptBudgetConfig(input.budgetConfig);
  if (!budgetConfigResult.ok) {
    return budgetConfigResult;
  }

  const planResult = resolveStaffCyclePlan(input.roleTopology, input.majorPowerId);
  if (!planResult.ok) {
    return planResult;
  }

  const powerTopology = input.roleTopology.major_powers[input.majorPowerId]!;
  const powerValidation = validatePowerRoleTopology(powerTopology);
  if (!powerValidation.ok) {
    return powerValidation;
  }

  const roleBinding = getOwnProperty(powerTopology.roles, input.roleId);
  if (roleBinding === undefined) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Requested roleId is absent from the major power's RoleTopology.",
      "$.roleId",
      "UNKNOWN_ROLE_OR_POWER",
      "roleId was not found in powerTopology.roles."
    );
  }

  const stage = planResult.value.stages.find((entry) => entry.stageId === input.stageId);
  if (stage === undefined) {
    return singleDetailError(
      "INVALID_STAFF_STAGE",
      "Requested stageId is absent from RoleTopology.staff_cycle.",
      "$.stageId",
      "INVALID_STAFF_STAGE",
      "stageId does not match any configured wave in staff_cycle."
    );
  }

  const seat = stage.seats.find((entry) => entry.roleId === input.roleId);
  if (seat === undefined) {
    return singleDetailError(
      "INVALID_STAFF_STAGE",
      "Requested roleId is not scheduled in the requested staff stage.",
      "$.stageId",
      "INVALID_STAFF_STAGE",
      "Role archetype does not execute during this stage wave."
    );
  }

  if (
    expectedRoleConstraint !== undefined &&
    (seat.archetype !== expectedRoleConstraint.archetype ||
      stage.phase !== expectedRoleConstraint.phase)
  ) {
    return singleDetailError(
      "INVALID_STAFF_STAGE",
      "Resolved role seat and stage phase disagree with the invoked typed prompt builder.",
      "$.stageId",
      "INVALID_STAFF_STAGE",
      "Target stage phase or seat archetype does not match this typed prompt helper."
    );
  }

  const optionalCheck = validatePhaseOptionalInputs(input, seat.archetype, stage.phase);
  if (!optionalCheck.ok) {
    return optionalCheck;
  }

  const inputAudit = auditAndValidatePromptInputs({
    input,
    archetype: seat.archetype,
    phase: stage.phase,
    targetSideId: powerTopology.side_id,
    targetCommandNodeId: roleBinding.command_node_id,
    powerTopology
  });
  if (!inputAudit.ok) {
    return inputAudit;
  }

  const outputSchemaResult = buildRoleOutputSchema(
    seat.archetype,
    stage.phase,
    input.actionPartition
  );
  if (!outputSchemaResult.ok) {
    return outputSchemaResult;
  }
  const providerSchemaResult = projectProviderStructuredOutputSchema(outputSchemaResult.value);
  if (!providerSchemaResult.ok) {
    return providerSchemaResult;
  }

  const staticPrefix = buildStaticPrefix(
    seat.archetype,
    stage.phase,
    budgetConfigResult.value.schemaInPrompt,
    outputSchemaResult.value
  );

  const packedResult = packRolePromptContext({
    input,
    archetype: seat.archetype,
    phase: stage.phase,
    powerTopology,
    commandNodeId: roleBinding.command_node_id,
    activeTheaterIds: powerValidation.value.activeTheaterIds,
    staticPrefix,
    budgetConfig: budgetConfigResult.value
  });
  if (!packedResult.ok) {
    return packedResult;
  }

  return okResult({
    staticPrefix,
    dynamicContext: packedResult.value.dynamicContext,
    outputSchema: outputSchemaResult.value,
    providerOutputSchema: providerSchemaResult.value,
    budgetReport: packedResult.value.budgetReport
  });
}

/**
 * Assembles a deterministic static-prefix-first prompt, output schemas, and token
 * budget report for any configured role seat in `RoleTopology`.
 * Fails closed on unknown roles/stages, taint/cross-faction violations, invalid configuration,
 * subtree cycles, or insufficient prompt budget.
 */
export function buildRolePrompt(
  input: BuildRolePromptInput
): PromptMemoryResult<AssembledPrompt> {
  return buildRolePromptInternal(input);
}

/**
 * Assembles a Stage 1 `report` prompt for a `theater_branch_commander` seat.
 * Returns `INVALID_STAFF_STAGE` if the resolved stage or seat does not match `report` / `theater_branch_commander`.
 */
export function buildReportPrompt(
  input: BuildReportPromptInput
): PromptMemoryResult<AssembledPrompt> {
  return buildRolePromptInternal(input, {
    archetype: "theater_branch_commander",
    phase: "report"
  });
}

/**
 * Assembles a Stage 2 `strategic` prompt for an `intelligence_office` seat.
 * Returns `INVALID_STAFF_STAGE` if the resolved stage or seat does not match `strategic` / `intelligence_office`.
 */
export function buildIntelligencePrompt(
  input: BuildIntelligencePromptInput
): PromptMemoryResult<AssembledPrompt> {
  return buildRolePromptInternal(input, {
    archetype: "intelligence_office",
    phase: "strategic"
  });
}

/**
 * Assembles a Stage 2 `strategic` prompt for a `civilian_leadership` seat.
 * Returns `INVALID_STAFF_STAGE` if the resolved stage or seat does not match `strategic` / `civilian_leadership`.
 */
export function buildCivilianLeadershipPrompt(
  input: BuildCivilianLeadershipPromptInput
): PromptMemoryResult<AssembledPrompt> {
  return buildRolePromptInternal(input, {
    archetype: "civilian_leadership",
    phase: "strategic"
  });
}

/**
 * Assembles a Stage 2 `strategic` prompt for a `high_command` seat.
 * Returns `INVALID_STAFF_STAGE` if the resolved stage or seat does not match `strategic` / `high_command`.
 */
export function buildHighCommandPrompt(
  input: BuildHighCommandPromptInput
): PromptMemoryResult<AssembledPrompt> {
  return buildRolePromptInternal(input, {
    archetype: "high_command",
    phase: "strategic"
  });
}

/**
 * Assembles a Stage 3 `operational` prompt for a `theater_branch_commander` seat.
 * Returns `INVALID_STAFF_STAGE` if the resolved stage or seat does not match `operational` / `theater_branch_commander`.
 */
export function buildOperationalPrompt(
  input: BuildOperationalPromptInput
): PromptMemoryResult<AssembledPrompt> {
  return buildRolePromptInternal(input, {
    archetype: "theater_branch_commander",
    phase: "operational"
  });
}
