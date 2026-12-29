/**
 * Static-prefix-first role prompt assembly, typed phase prompt builders,
 * `CINV-2` input isolation validation, and allowlist inspection
 * (`design.md` §2.3.3, §4.3.1, `G-2`, `G-6`, `INV-1`, `INV-6`).
 */

import type {
  CommandNodeId,
  FowView,
  PlayableSide,
  PowerRoleTopology,
  RoleArchetype,
  StaffStagePhase,
  TheaterFowSlice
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
  type ResolvedPromptBudgetConfig,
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
  IntelligenceOfficeOutput,
  JsonSchemaObject,
  PromptMemoryResult,
  RetryErrorFeedback,
  ScopedTheaterSectorBrief,
  StandingDirectivesSnapshot,
  TheaterStaffReportOutput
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

/** Closed set of valid `SectorStatus` values accepted on audited Stage 1 reports. */
const VALID_SECTOR_STATUSES = new Set<string>([
  "advancing",
  "holding",
  "pressured",
  "critical",
  "inactive"
]);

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

/** Context shared across per-artifact prompt input audit helpers. */
interface PromptAuditContext {
  readonly input: BuildRolePromptInput;
  readonly archetype: RoleArchetype;
  readonly phase: StaffStagePhase;
  readonly targetSideId: string;
  readonly targetCommandNodeId: CommandNodeId;
  readonly powerTopology: PowerRoleTopology;
}

/** Expected `(archetype, phase)` guard passed by typed prompt wrapper functions. */
interface ExpectedRoleConstraint {
  readonly archetype: RoleArchetype;
  readonly phase: StaffStagePhase;
}

/** Resolved seat, stage, and topology metadata needed for auditing and prompt packing. */
interface ResolvedPromptSeatContext {
  readonly archetype: RoleArchetype;
  readonly phase: StaffStagePhase;
  readonly commandNodeId: CommandNodeId;
  readonly powerTopology: PowerRoleTopology;
  readonly activeTheaterIds: readonly CommandNodeId[];
}

/** Reports whether an optional prompt input value is neither `undefined` nor `null`. */
function isDefinedAndNonNull(value: unknown): boolean {
  return value !== undefined && value !== null;
}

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

/** Validates phase-specific optional input presence rules for theater commander prompts. */
function validateTheaterPhaseOptionalInputs(
  input: BuildRolePromptInput,
  phase: StaffStagePhase
): PromptMemoryResult<void> {
  if (!isDefinedAndNonNull(input.fowView) && !isDefinedAndNonNull(input.theaterSlice)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Theater prompt builders require either fowView or theaterSlice.",
      "$",
      "MISSING_VIEW",
      "Supply at least one of fowView or theaterSlice for theater roles."
    );
  }
  if (
    isDefinedAndNonNull(input.stage1Reports) ||
    isDefinedAndNonNull(input.intelligenceOutput) ||
    isDefinedAndNonNull(input.priorStage2Delta) ||
    isDefinedAndNonNull(input.actionPartition)
  ) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Theater prompt builder received a national-only optional input.",
      "$",
      "PHASE_INAPPROPRIATE_INPUT",
      "stage1Reports, intelligenceOutput, priorStage2Delta, and actionPartition are forbidden on theater roles."
    );
  }
  if (
    phase === "report" &&
    (isDefinedAndNonNull(input.sectorBrief) || isDefinedAndNonNull(input.intelBank))
  ) {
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

/** Validates phase-specific optional input presence rules for national role prompts. */
function validateNationalPhaseOptionalInputs(
  input: BuildRolePromptInput,
  archetype: RoleArchetype
): PromptMemoryResult<void> {
  if (!isDefinedAndNonNull(input.fowView) || isDefinedAndNonNull(input.theaterSlice)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "National prompt builders require fowView and forbid theaterSlice.",
      "$",
      "INVALID_VIEW_CONFIGURATION",
      "National roles must provide fowView and must not provide theaterSlice."
    );
  }
  if (isDefinedAndNonNull(input.sectorBrief)) {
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
    (isDefinedAndNonNull(input.intelligenceOutput) ||
      isDefinedAndNonNull(input.standingDirectives) ||
      isDefinedAndNonNull(input.strategicBank) ||
      isDefinedAndNonNull(input.actionPartition))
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

/** Rejects phase-inappropriate optional inputs on `buildRolePrompt` with `INVALID_CONFIGURATION`. */
function validatePhaseOptionalInputs(
  input: BuildRolePromptInput,
  archetype: RoleArchetype,
  phase: StaffStagePhase
): PromptMemoryResult<void> {
  return archetype === "theater_branch_commander"
    ? validateTheaterPhaseOptionalInputs(input, phase)
    : validateNationalPhaseOptionalInputs(input, archetype);
}

/** Audits `fowView` and `theaterSlice`, enforces dual-view parity, and verifies side/theater alignment. */
function auditViewsAndSideAlignment(context: PromptAuditContext): PromptMemoryResult<{
  readonly viewingPlayableSide: PlayableSide;
  readonly activeView: FowView | TheaterFowSlice;
}> {
  const { input, targetSideId, targetCommandNodeId } = context;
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
  return okResult({ viewingPlayableSide: viewingPlayableSide!, activeView });
}

/** Verifies every element of a Stage 1 report string list is a string primitive. */
function areAllStringItems(items: readonly unknown[]): boolean {
  for (let index = 0; index < items.length; index += 1) {
    if (typeof items[index] !== "string") {
      return false;
    }
  }
  return true;
}

/** Verifies `sector_status`, narrative strings, and list elements of one audited Stage 1 report. */
function validateStage1ReportContentFields(
  report: TheaterStaffReportOutput,
  reportPath: string
): PromptMemoryResult<void> {
  if (
    typeof report.sector_status !== "string" ||
    !VALID_SECTOR_STATUSES.has(report.sector_status) ||
    typeof report.frontline_assessment !== "string" ||
    typeof report.logistics_and_supply_summary !== "string" ||
    typeof report.enemy_activity_summary !== "string" ||
    !Array.isArray(report.recommended_priorities) ||
    !areAllStringItems(report.recommended_priorities) ||
    !Array.isArray(report.resource_requests) ||
    !areAllStringItems(report.resource_requests)
  ) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "Stage 1 report contains missing or invalid status or narrative fields.",
      reportPath,
      "INVALID_STAGE1_REPORT_FIELDS",
      "Stage 1 report must declare valid sector_status and string narrative/list fields."
    );
  }
  return okResult(undefined);
}

/** Audits one Stage 1 theater report for allowlist compliance, scope, seat binding, uniqueness, and field types. */
function auditSingleStage1Report(
  report: TheaterStaffReportOutput,
  index: number,
  context: PromptAuditContext,
  activeTurn: number,
  seenTheaters: Set<string>
): PromptMemoryResult<void> {
  const reportPath = `$.stage1_reports[${index}]`;
  const allowlistCheck = auditAgainstAllowlist(report, STAGE1_REPORT_ALLOWLIST, reportPath);
  if (!allowlistCheck.ok) {
    return allowlistCheck;
  }
  if (
    report.side_id !== context.targetSideId ||
    report.major_power_id !== context.input.majorPowerId
  ) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Stage 1 report belongs to a different faction or major power.",
      reportPath,
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Stage 1 report scope does not match target role."
    );
  }
  const seatBinding =
    typeof report.role_id === "string"
      ? getOwnProperty(context.powerTopology.roles, report.role_id)
      : undefined;
  if (
    typeof report.theater_command_id !== "string" ||
    seatBinding === undefined ||
    seatBinding.archetype !== "theater_branch_commander" ||
    seatBinding.command_node_id !== report.theater_command_id
  ) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Stage 1 report role_id and theater_command_id do not match an active theater seat.",
      reportPath,
      "UNBOUND_THEATER_SEAT",
      "Stage 1 report seat binding is absent or mismatched in RoleTopology."
    );
  }
  if (seenTheaters.has(report.theater_command_id)) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "Duplicate theater_command_id found in stage1Reports.",
      `${reportPath}.theater_command_id`,
      "DUPLICATE_THEATER_REPORT",
      "Each active theater may supply at most one Stage 1 report."
    );
  }
  seenTheaters.add(report.theater_command_id);
  if (report.turn !== activeTurn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "Stage 1 report turn does not match active view turn.",
      `${reportPath}.turn`,
      "TURN_MISMATCH",
      "Stage 1 report turn differs from active view turn."
    );
  }
  return validateStage1ReportContentFields(report, reportPath);
}

/** Audits optional `stage1Reports` array elements and theater-report uniqueness. */
function auditStage1ReportsInput(
  stage1Reports: readonly TheaterStaffReportOutput[] | undefined,
  context: PromptAuditContext,
  activeTurn: number
): PromptMemoryResult<void> {
  if (stage1Reports === undefined) {
    return okResult(undefined);
  }
  if (!Array.isArray(stage1Reports)) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "stage1Reports must be an array.",
      "$.stage1_reports",
      "INVALID_STAGE1_REPORTS",
      "Expected an array of Stage 1 theater staff reports."
    );
  }
  const seenTheaters = new Set<string>();
  for (let index = 0; index < stage1Reports.length; index += 1) {
    const reportAudit = auditSingleStage1Report(
      stage1Reports[index]!,
      index,
      context,
      activeTurn,
      seenTheaters
    );
    if (!reportAudit.ok) {
      return reportAudit;
    }
  }
  return okResult(undefined);
}

/** Audits optional `intelligenceOutput` for allowlist compliance, faction/power scope, and turn parity. */
function auditIntelligenceOutputInput(
  intelligenceOutput: IntelligenceOfficeOutput | null | undefined,
  context: PromptAuditContext,
  activeTurn: number
): PromptMemoryResult<void> {
  if (!isDefinedAndNonNull(intelligenceOutput)) {
    return okResult(undefined);
  }
  const output = intelligenceOutput!;
  const allowlistCheck = auditAgainstAllowlist(
    output,
    INTELLIGENCE_OUTPUT_ALLOWLIST,
    "$.intelligence_output"
  );
  if (!allowlistCheck.ok) {
    return allowlistCheck;
  }
  if (output.side_id !== context.targetSideId || output.major_power_id !== context.input.majorPowerId) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "intelligenceOutput belongs to a different faction or major power.",
      "$.intelligence_output",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "intelligenceOutput scope does not match target role."
    );
  }
  if (output.turn !== activeTurn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "intelligenceOutput turn does not match active view turn.",
      "$.intelligence_output.turn",
      "TURN_MISMATCH",
      "intelligenceOutput turn differs from active view turn."
    );
  }
  return okResult(undefined);
}

/** Audits optional `sectorBrief` for allowlist compliance, non-null brief, scope, theater binding, and turn parity. */
function auditSectorBriefInput(
  sectorBrief: ScopedTheaterSectorBrief | null | undefined,
  context: PromptAuditContext,
  activeTurn: number
): PromptMemoryResult<void> {
  if (!isDefinedAndNonNull(sectorBrief)) {
    return okResult(undefined);
  }
  const scopedBrief = sectorBrief!;
  const allowlistCheck = auditAgainstAllowlist(
    scopedBrief,
    SCOPED_SECTOR_BRIEF_ALLOWLIST,
    "$.sector_brief"
  );
  if (!allowlistCheck.ok) {
    return allowlistCheck;
  }
  if (
    scopedBrief.side_id !== context.targetSideId ||
    scopedBrief.major_power_id !== context.input.majorPowerId
  ) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "sectorBrief belongs to a different faction or major power.",
      "$.sector_brief",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "sectorBrief scope does not match target role."
    );
  }
  if (!isPlainObject(scopedBrief.brief)) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "sectorBrief.brief must be a non-null theater sector brief object.",
      "$.sector_brief.brief",
      "INVALID_SECTOR_BRIEF",
      "Expected a plain TheaterSectorBrief object."
    );
  }
  if (scopedBrief.brief.theater_command_id !== context.targetCommandNodeId) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "sectorBrief targets a different theater command node.",
      "$.sector_brief.brief.theater_command_id",
      "THEATER_MISMATCH",
      "sectorBrief theater_command_id does not match target theater."
    );
  }
  if (scopedBrief.turn !== activeTurn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "sectorBrief turn does not match active view turn.",
      "$.sector_brief.turn",
      "TURN_MISMATCH",
      "sectorBrief turn differs from active view turn."
    );
  }
  return okResult(undefined);
}

/** Audits optional `standingDirectives` for allowlist compliance and faction/power scope alignment. */
function auditStandingDirectivesInput(
  standingDirectives: StandingDirectivesSnapshot | null | undefined,
  context: PromptAuditContext
): PromptMemoryResult<void> {
  if (!isDefinedAndNonNull(standingDirectives)) {
    return okResult(undefined);
  }
  const directives = standingDirectives!;
  const allowlistCheck = auditAgainstAllowlist(
    directives,
    STANDING_DIRECTIVES_SNAPSHOT_ALLOWLIST,
    "$.standing_directives"
  );
  if (!allowlistCheck.ok) {
    return allowlistCheck;
  }
  if (
    directives.side_id !== context.targetSideId ||
    directives.major_power_id !== context.input.majorPowerId
  ) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "standingDirectives belongs to a different faction or major power.",
      "$.standing_directives",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "standingDirectives scope does not match target role."
    );
  }
  return okResult(undefined);
}

/** Audits optional `intelBank` and `strategicBank` allowlists, bank kinds, and nested directive scopes. */
function auditMemoryBanksInput(context: PromptAuditContext): PromptMemoryResult<void> {
  const { input, targetSideId } = context;
  if (isDefinedAndNonNull(input.intelBank)) {
    const intelBank = input.intelBank!;
    const allowlistCheck = auditAgainstAllowlist(
      intelBank,
      INTEL_MEMORY_BANK_ALLOWLIST,
      "$.intel_bank"
    );
    if (!allowlistCheck.ok) {
      return allowlistCheck;
    }
    if (
      intelBank.bank_kind !== "intel" ||
      intelBank.side_id !== targetSideId ||
      intelBank.major_power_id !== input.majorPowerId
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
  if (isDefinedAndNonNull(input.strategicBank)) {
    const strategicBank = input.strategicBank!;
    const allowlistCheck = auditAgainstAllowlist(
      strategicBank,
      STRATEGIC_MEMORY_BANK_ALLOWLIST,
      "$.strategic_bank"
    );
    if (!allowlistCheck.ok) {
      return allowlistCheck;
    }
    if (
      strategicBank.bank_kind !== "strategic" ||
      strategicBank.side_id !== targetSideId ||
      strategicBank.major_power_id !== input.majorPowerId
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
      strategicBank,
      "CROSS_FACTION_ISOLATION_VIOLATION"
    );
    if (!nestedCheck.ok) {
      return nestedCheck;
    }
  }
  return okResult(undefined);
}

/** Audits optional `priorStage2Delta`, `turnEventLog`, and `combatReportLog` inputs. */
function auditLogsAndDeltaInput(
  context: PromptAuditContext,
  activeView: FowView | TheaterFowSlice,
  viewingPlayableSide: PlayableSide
): PromptMemoryResult<void> {
  const { input, targetSideId } = context;
  if (isDefinedAndNonNull(input.priorStage2Delta)) {
    const deltaAudit = auditStage2aDeltaSummary(
      input.priorStage2Delta!,
      input.majorPowerId,
      activeView.turn
    );
    if (!deltaAudit.ok) {
      return deltaAudit;
    }
  }
  if (isDefinedAndNonNull(input.turnEventLog)) {
    const eventAudit = auditTurnEventLog(
      input.turnEventLog!,
      targetSideId,
      activeView.diplomacy
    );
    if (!eventAudit.ok) {
      return eventAudit;
    }
  }
  if (isDefinedAndNonNull(input.combatReportLog)) {
    const combatAudit = auditCombatReportLog(
      input.combatReportLog!,
      targetSideId,
      viewingPlayableSide
    );
    if (!combatAudit.ok) {
      return combatAudit;
    }
  }
  return okResult(undefined);
}

/** Validates that `errors` on `RetryErrorFeedback` is an array of plain objects with string fields. */
function validateRetryFeedbackErrorItems(errors: unknown): PromptMemoryResult<void> {
  if (!Array.isArray(errors)) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "retryFeedback.errors must be an array.",
      "$.retry_feedback.errors",
      "INVALID_RETRY_ERRORS",
      "Expected an array of RetryErrorItem objects."
    );
  }
  for (let index = 0; index < errors.length; index += 1) {
    const errorItem = errors[index];
    if (
      !isPlainObject(errorItem) ||
      typeof errorItem.code !== "string" ||
      typeof errorItem.path !== "string" ||
      typeof errorItem.summary !== "string"
    ) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "retryFeedback error entry has missing or non-string fields.",
        `$.retry_feedback.errors[${index}]`,
        "INVALID_RETRY_ERROR_ITEM",
        "Each retryFeedback error item must declare string code, path, and summary fields."
      );
    }
  }
  return okResult(undefined);
}

/** Audits optional `retryFeedback` for allowlist compliance, seat/phase/turn parity, and valid error items. */
function auditRetryFeedbackInput(
  retryFeedback: RetryErrorFeedback | null | undefined,
  context: PromptAuditContext,
  activeTurn: number
): PromptMemoryResult<void> {
  if (!isDefinedAndNonNull(retryFeedback)) {
    return okResult(undefined);
  }
  const feedback = retryFeedback!;
  const allowlistCheck = auditAgainstAllowlist(
    feedback,
    RETRY_FEEDBACK_ALLOWLIST,
    "$.retry_feedback"
  );
  if (!allowlistCheck.ok) {
    return allowlistCheck;
  }
  if (
    feedback.side_id !== context.targetSideId ||
    feedback.major_power_id !== context.input.majorPowerId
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
    context.archetype === "theater_branch_commander" ? context.targetCommandNodeId : null;
  if (
    feedback.role_id !== context.input.roleId ||
    feedback.theater_command_id !== expectedTheaterId
  ) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "retryFeedback seat binding does not match target role.",
      "$.retry_feedback",
      "RETRY_SEAT_MISMATCH",
      "retryFeedback role_id or theater_command_id differs from target seat."
    );
  }
  if (feedback.phase !== context.phase) {
    return singleDetailError(
      "INVALID_STAFF_STAGE",
      "retryFeedback phase does not match target staff stage phase.",
      "$.retry_feedback.phase",
      "INVALID_STAFF_STAGE",
      "retryFeedback phase disagrees with active stage phase."
    );
  }
  if (feedback.turn !== activeTurn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "retryFeedback turn does not match active view turn.",
      "$.retry_feedback.turn",
      "TURN_MISMATCH",
      "retryFeedback turn differs from active view turn."
    );
  }
  return validateRetryFeedbackErrorItems(feedback.errors);
}

/** Runs all CINV-2 allowlist, scope, seat, and turn parity audits across prompt inputs with short-circuiting. */
function auditAndValidatePromptInputs(
  context: PromptAuditContext
): PromptMemoryResult<{ readonly viewingPlayableSide: PlayableSide }> {
  const viewCheck = auditViewsAndSideAlignment(context);
  if (!viewCheck.ok) {
    return viewCheck;
  }
  const { activeView, viewingPlayableSide } = viewCheck.value;
  const activeTurn = activeView.turn;

  const stage1Check = auditStage1ReportsInput(context.input.stage1Reports, context, activeTurn);
  if (!stage1Check.ok) {
    return stage1Check;
  }
  const intelligenceCheck = auditIntelligenceOutputInput(
    context.input.intelligenceOutput,
    context,
    activeTurn
  );
  if (!intelligenceCheck.ok) {
    return intelligenceCheck;
  }
  const briefCheck = auditSectorBriefInput(context.input.sectorBrief, context, activeTurn);
  if (!briefCheck.ok) {
    return briefCheck;
  }
  const directivesCheck = auditStandingDirectivesInput(context.input.standingDirectives, context);
  if (!directivesCheck.ok) {
    return directivesCheck;
  }
  const memoryCheck = auditMemoryBanksInput(context);
  if (!memoryCheck.ok) {
    return memoryCheck;
  }
  const logsCheck = auditLogsAndDeltaInput(context, activeView, viewingPlayableSide);
  if (!logsCheck.ok) {
    return logsCheck;
  }
  const retryCheck = auditRetryFeedbackInput(context.input.retryFeedback, context, activeTurn);
  if (!retryCheck.ok) {
    return retryCheck;
  }
  return okResult({ viewingPlayableSide });
}

/** Resolves and validates the target power topology, role binding, stage wave, and optional role constraint. */
function resolvePromptSeatAndStage(
  input: BuildRolePromptInput,
  expectedRoleConstraint?: ExpectedRoleConstraint
): PromptMemoryResult<ResolvedPromptSeatContext> {
  const planResult = resolveStaffCyclePlan(input.roleTopology, input.majorPowerId);
  if (!planResult.ok) {
    return planResult;
  }
  const powerTopology = input.roleTopology.major_powers[input.majorPowerId]!;
  const powerValidation = validatePowerRoleTopology(powerTopology);
  if (!powerValidation.ok) {
    return powerValidation;
  }

  const roleBinding =
    typeof input.roleId === "string"
      ? getOwnProperty(powerTopology.roles, input.roleId)
      : undefined;
  if (roleBinding === undefined) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Requested roleId is absent from the major power's RoleTopology.",
      "$.roleId",
      "UNKNOWN_ROLE_OR_POWER",
      "roleId was not found in powerTopology.roles."
    );
  }

  const stage =
    typeof input.stageId === "string"
      ? planResult.value.stages.find((entry) => entry.stageId === input.stageId)
      : undefined;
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

  return okResult({
    archetype: seat.archetype,
    phase: stage.phase,
    commandNodeId: roleBinding.command_node_id,
    powerTopology,
    activeTheaterIds: powerValidation.value.activeTheaterIds
  });
}

/** Builds local/provider schemas, static prefix, and packed dynamic context for an audited prompt input. */
function assemblePromptWithSchemas(
  input: BuildRolePromptInput,
  resolvedSeat: ResolvedPromptSeatContext,
  budgetConfig: ResolvedPromptBudgetConfig
): PromptMemoryResult<AssembledPrompt> {
  const outputSchemaResult = buildRoleOutputSchema(
    resolvedSeat.archetype,
    resolvedSeat.phase,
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
    resolvedSeat.archetype,
    resolvedSeat.phase,
    budgetConfig.schemaInPrompt,
    outputSchemaResult.value
  );
  const packedResult = packRolePromptContext({
    input,
    archetype: resolvedSeat.archetype,
    phase: resolvedSeat.phase,
    powerTopology: resolvedSeat.powerTopology,
    commandNodeId: resolvedSeat.commandNodeId,
    activeTheaterIds: resolvedSeat.activeTheaterIds,
    staticPrefix,
    budgetConfig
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

/** Shared prompt assembly orchestrator with optional expected `(archetype, phase)` guard for typed wrappers. */
function buildRolePromptInternal(
  input: BuildRolePromptInput,
  expectedRoleConstraint?: ExpectedRoleConstraint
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
  const seatResult = resolvePromptSeatAndStage(input, expectedRoleConstraint);
  if (!seatResult.ok) {
    return seatResult;
  }
  const resolvedSeat = seatResult.value;

  const optionalCheck = validatePhaseOptionalInputs(
    input,
    resolvedSeat.archetype,
    resolvedSeat.phase
  );
  if (!optionalCheck.ok) {
    return optionalCheck;
  }

  const inputAudit = auditAndValidatePromptInputs({
    input,
    archetype: resolvedSeat.archetype,
    phase: resolvedSeat.phase,
    targetSideId: resolvedSeat.powerTopology.side_id,
    targetCommandNodeId: resolvedSeat.commandNodeId,
    powerTopology: resolvedSeat.powerTopology
  });
  if (!inputAudit.ok) {
    return inputAudit;
  }

  return assemblePromptWithSchemas(input, resolvedSeat, budgetConfigResult.value);
}

/**
 * Assembles a deterministic static-prefix-first prompt, authoritative and provider-projected
 * JSON Schemas, and a token budget report for any configured seat in `RoleTopology`.
 *
 * @param input - Role seat selection, Fog-of-War view(s), optional phase handoffs/memory banks/logs,
 * optional Stage 2 action partition override, and optional `PromptBudgetConfig`.
 * @returns `AssembledPrompt` on success; fails closed without throwing on invalid input, returning
 * `INVALID_CONFIGURATION`, `UNKNOWN_ROLE_OR_POWER`, `INVALID_STAFF_STAGE`, `INVALID_ACTION_PARTITION`,
 * `TAINTED_GROUND_TRUTH_FIELD`, `CROSS_FACTION_ISOLATION_VIOLATION`, `SCHEMA_VALIDATION_FAILED`,
 * `SUBTREE_OWNERSHIP_VIOLATION`, or `PROMPT_BUDGET_INSUFFICIENT`.
 */
export function buildRolePrompt(
  input: BuildRolePromptInput
): PromptMemoryResult<AssembledPrompt> {
  return buildRolePromptInternal(input);
}

/**
 * Assembles a Stage 1 `report` prompt for a `theater_branch_commander` seat, projecting
 * target-theater directives, diplomacy summary, frontline contacts, and zero Bucket 4 memory.
 *
 * @param input - Theater report prompt inputs supplying `fowView` and/or `theaterSlice` (with
 * national-only and Stage 3-only fields omitted).
 * @returns `AssembledPrompt` on success; returns `INVALID_STAFF_STAGE` if the resolved stage or seat
 * disagrees with `report` / `theater_branch_commander`, plus all `buildRolePrompt` error codes
 * (`INVALID_CONFIGURATION`, `UNKNOWN_ROLE_OR_POWER`, `TAINTED_GROUND_TRUTH_FIELD`,
 * `CROSS_FACTION_ISOLATION_VIOLATION`, `SCHEMA_VALIDATION_FAILED`, `SUBTREE_OWNERSHIP_VIOLATION`,
 * `PROMPT_BUDGET_INSUFFICIENT`).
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
 * Assembles a Stage 2 `strategic` prompt for a read-only `intelligence_office` seat with national
 * theater aggregates, capped Stage 1 reports, priority sightings, and analytical intelligence memory.
 *
 * @param input - Intelligence prompt inputs requiring `fowView` and permitting Stage 1 reports,
 * `intelBank`, `priorStage2Delta`, logs, and `retryFeedback`.
 * @returns `AssembledPrompt` on success; returns `INVALID_STAFF_STAGE` if the resolved stage or seat
 * disagrees with `strategic` / `intelligence_office`, plus all `buildRolePrompt` error codes
 * (`INVALID_CONFIGURATION`, `UNKNOWN_ROLE_OR_POWER`, `TAINTED_GROUND_TRUTH_FIELD`,
 * `CROSS_FACTION_ISOLATION_VIOLATION`, `SCHEMA_VALIDATION_FAILED`, `SUBTREE_OWNERSHIP_VIOLATION`,
 * `PROMPT_BUDGET_INSUFFICIENT`).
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
 * Assembles a Stage 2 `strategic` prompt for a `civilian_leadership` seat with national aggregates,
 * standing directives, Stage 1 reports, optional `intelligenceOutput`, strategic memory, and
 * write-disjoint Stage 2 output schemas.
 *
 * @param input - Civilian Leadership prompt inputs requiring `fowView` (excluding `theaterSlice`
 * and `sectorBrief`).
 * @returns `AssembledPrompt` on success; returns `INVALID_STAFF_STAGE` if the resolved stage or seat
 * disagrees with `strategic` / `civilian_leadership`, plus all `buildRolePrompt` error codes
 * (`INVALID_CONFIGURATION`, `UNKNOWN_ROLE_OR_POWER`, `INVALID_ACTION_PARTITION`,
 * `TAINTED_GROUND_TRUTH_FIELD`, `CROSS_FACTION_ISOLATION_VIOLATION`, `SCHEMA_VALIDATION_FAILED`,
 * `SUBTREE_OWNERSHIP_VIOLATION`, `PROMPT_BUDGET_INSUFFICIENT`).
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
 * Assembles a Stage 2 `strategic` prompt for a `high_command` seat with national aggregates,
 * standing directives, Stage 1 reports, optional `intelligenceOutput`, strategic memory, and
 * write-disjoint Stage 2 output schemas.
 *
 * @param input - High Command prompt inputs requiring `fowView` (excluding `theaterSlice`
 * and `sectorBrief`).
 * @returns `AssembledPrompt` on success; returns `INVALID_STAFF_STAGE` if the resolved stage or seat
 * disagrees with `strategic` / `high_command`, plus all `buildRolePrompt` error codes
 * (`INVALID_CONFIGURATION`, `UNKNOWN_ROLE_OR_POWER`, `INVALID_ACTION_PARTITION`,
 * `TAINTED_GROUND_TRUTH_FIELD`, `CROSS_FACTION_ISOLATION_VIOLATION`, `SCHEMA_VALIDATION_FAILED`,
 * `SUBTREE_OWNERSHIP_VIOLATION`, `PROMPT_BUDGET_INSUFFICIENT`).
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
 * Assembles a Stage 3 `operational` prompt for a `theater_branch_commander` seat with scoped
 * standing directives, diplomacy summary, explicit-over-bank `sectorBrief`, frontline forces,
 * and zero Bucket 4 memory blocks.
 *
 * @param input - Theater operational prompt inputs supplying `fowView` and/or `theaterSlice`,
 * plus optional directives, `sectorBrief`, `intelBank`, `strategicBank`, logs, and `retryFeedback`.
 * @returns `AssembledPrompt` on success; returns `INVALID_STAFF_STAGE` if the resolved stage or seat
 * disagrees with `operational` / `theater_branch_commander`, plus all `buildRolePrompt` error codes
 * (`INVALID_CONFIGURATION`, `UNKNOWN_ROLE_OR_POWER`, `TAINTED_GROUND_TRUTH_FIELD`,
 * `CROSS_FACTION_ISOLATION_VIOLATION`, `SCHEMA_VALIDATION_FAILED`, `SUBTREE_OWNERSHIP_VIOLATION`,
 * `PROMPT_BUDGET_INSUFFICIENT`).
 */
export function buildOperationalPrompt(
  input: BuildOperationalPromptInput
): PromptMemoryResult<AssembledPrompt> {
  return buildRolePromptInternal(input, {
    archetype: "theater_branch_commander",
    phase: "operational"
  });
}
