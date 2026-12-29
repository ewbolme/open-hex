/**
 * Fail-closed `CliSessionFile` schema validation and iterative deep credential-key
 * scanning enforcing `session_version: "1.0"`, `PROTOCOL_ABI_VERSION`, checkpoint
 * bounds, and strict nested shapes for `sealedMemories`, `staffDispatches`, and
 * `roleTelemetry` (`design.md` §2.2.4, §2.3.5; covers `G-6`, `INV-2`).
 */

import {
  type JsonSchemaObject,
  MEMORY_SCHEMA_VERSION,
  validateAgainstJsonSchema
} from "@open-hex/agent-prompts-and-memory";
import type { MajorPowerId, ScenarioLoadSource } from "@open-hex/protocol-types";
import memoryEnvelopeSchemaRaw from "@open-hex/protocol-types/schemas/MemoryEnvelope.schema.json" with { type: "json" };
import theaterPlanBundleSchemaRaw from "@open-hex/protocol-types/schemas/TheaterPlanBundle.schema.json" with { type: "json" };
import {
  CREDENTIAL_CONFIG_KEYS,
  type CliReplayStreamEntry,
  type CliSessionCheckpoint,
  type CliSessionFile,
  type OrchestratorResult,
  PROTOCOL_ABI_VERSION,
  type PowerTurnMemoryState,
  type RoleDispatchRecord,
  type StaffDispatchEntry
} from "@open-hex/llm-orchestrator";
import { ALL_FALLBACK_CAUSES } from "../../dist/browser/constants.js";
import {
  errorResult,
  findUnknownObjectKey,
  formatUntrustedPrimitiveSafely,
  isPlainObject,
  isSafeIntegerInRange,
  isValidDigestHex,
  isValidMatchSeedHex,
  okResult
} from "../../dist/browser/shared_helpers.js";
import { isValidCorrelationContext } from "./node_utils.js";

/** Canonical Draft 2020-12 schema for `MemoryEnvelope`. */
const MEMORY_ENVELOPE_SCHEMA = memoryEnvelopeSchemaRaw as unknown as JsonSchemaObject;

/** Canonical Draft 2020-12 schema for `TheaterPlanBundle`. */
const THEATER_PLAN_BUNDLE_SCHEMA = theaterPlanBundleSchemaRaw as unknown as JsonSchemaObject;

/** Allowed top-level keys on `CliSessionFile`. */
const SESSION_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "session_version",
  "protocol_abi_version",
  "scenario_bundle_hash",
  "scenarioSource",
  "matchSeed",
  "hasUncommittedHumanActions",
  "replayStream",
  "initialStateHash",
  "checkpoints",
  "sealedMemories",
  "staffDispatches",
  "roleTelemetry"
]);

/** Set of credential/endpoint keys forbidden anywhere inside `CliSessionFile`. */
const FORBIDDEN_CREDENTIAL_KEY_SET: ReadonlySet<string> = new Set(CREDENTIAL_CONFIG_KEYS);

/** Allowed keys on one `PowerTurnMemoryState` entry inside `CliSessionFile.sealedMemories`. */
const POWER_MEMORY_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "intelEnvelope",
  "strategicEnvelope",
  "priorTheaterPlans"
]);

/** Allowed keys on `RoleDispatchRecord`. */
const ROLE_TELEMETRY_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "correlation",
  "archetype",
  "providerId",
  "model",
  "schemaHash",
  "promptStaticHash",
  "status",
  "attempts",
  "transportRetries",
  "fallbackCause",
  "usage",
  "latencyMs",
  "redactedErrorSummary"
]);

/** Allowed keys on `LlmTokenUsage`. */
const TOKEN_USAGE_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "inputTokens",
  "outputTokens",
  "cachedInputTokens"
]);

/** Allowed keys on each `StaffDispatchEntry` variant. */
const STAGE1_DISPATCH_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "kind",
  "correlation",
  "theaterCommandId",
  "status",
  "report",
  "redactedSummary"
]);
const STAGE2_DISPATCH_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "kind",
  "correlation",
  "archetype",
  "status",
  "redactedSummary",
  "committedActionsCount",
  "strategicNotes"
]);
const STAGE3_DISPATCH_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "kind",
  "correlation",
  "theaterCommandId",
  "status",
  "redactedSummary",
  "appliedActionsCount"
]);

/** Allowed keys on `TheaterStaffReportOutput` embedded in `stage1_report` dispatches. */
const STAGE1_REPORT_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "side_id",
  "major_power_id",
  "theater_command_id",
  "role_id",
  "turn",
  "sector_status",
  "frontline_assessment",
  "logistics_and_supply_summary",
  "enemy_activity_summary",
  "recommended_priorities",
  "resource_requests"
]);

/** Allowed keys on `StrategicMemoryNoteInput`. */
const STRATEGIC_NOTE_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "topic",
  "priority",
  "summary"
]);

/** Closed set of valid `RoleArchetype` strings. */
const VALID_ARCHETYPE_SET: ReadonlySet<string> = new Set([
  "theater_branch_commander",
  "intelligence_office",
  "civilian_leadership",
  "high_command"
]);

/** Closed set of valid Stage 2 strategic `RoleArchetype` strings. */
const VALID_STAGE2_ARCHETYPE_SET: ReadonlySet<string> = new Set([
  "intelligence_office",
  "civilian_leadership",
  "high_command"
]);

/** Closed set of valid `SectorStatus` strings. */
const VALID_SECTOR_STATUS_SET: ReadonlySet<string> = new Set([
  "advancing",
  "holding",
  "pressured",
  "critical",
  "inactive"
]);

/** Closed set of valid `FallbackCause` strings. */
const VALID_FALLBACK_CAUSE_SET: ReadonlySet<string> = new Set(ALL_FALLBACK_CAUSES);

/** Iteratively scans a parsed JSON value at arbitrary depth for any forbidden `CREDENTIAL_CONFIG_KEYS` property. */
function findForbiddenCredentialKeyDeep(rootCandidate: unknown): string | null {
  const stack: unknown[] = [rootCandidate];
  const visited = new Set<object>();

  while (stack.length > 0) {
    const current = stack.pop();
    if (typeof current !== "object" || current === null || visited.has(current)) {
      continue;
    }
    visited.add(current);

    if (Array.isArray(current)) {
      for (let i = current.length - 1; i >= 0; i -= 1) {
        stack.push(current[i]);
      }
      continue;
    }

    if (isPlainObject(current)) {
      const entries = Object.entries(current);
      for (let i = entries.length - 1; i >= 0; i -= 1) {
        const [propertyKey, propertyValue] = entries[i]!;
        if (FORBIDDEN_CREDENTIAL_KEY_SET.has(propertyKey)) {
          return propertyKey;
        }
        stack.push(propertyValue);
      }
    }
  }
  return null;
}

/** Validates `CliSessionFile.scenarioSource` against Cut 5 `ScenarioLoadSource` with zero unknown keys. */
function isValidScenarioSource(candidate: unknown): candidate is ScenarioLoadSource {
  if (!isPlainObject(candidate) || Object.keys(candidate).length !== 2) {
    return false;
  }
  if (candidate.kind === "directory_path") {
    return typeof candidate.path === "string" && candidate.path.trim().length > 0;
  }
  if (candidate.kind === "open_hex_archive_base64") {
    return typeof candidate.openhex_base64 === "string" && candidate.openhex_base64.length > 0;
  }
  return false;
}

/** Validates one `MemoryEnvelope` field (`null` or schema-valid and scoped to `powerId` and `expectedKind`). */
function validateScopedMemoryEnvelope(
  candidate: unknown,
  powerId: string,
  expectedKind: "intel" | "strategic"
): OrchestratorResult<string | null> {
  if (candidate === null) {
    return okResult(null);
  }
  const schemaCheck = validateAgainstJsonSchema(MEMORY_ENVELOPE_SCHEMA, candidate);
  if (!schemaCheck.ok || !isPlainObject(candidate)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session sealedMemories.${powerId}.${expectedKind}Envelope failed MemoryEnvelope validation.`,
      false
    );
  }
  if (candidate.memory_schema_version !== MEMORY_SCHEMA_VERSION) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session sealedMemories.${powerId}.${expectedKind}Envelope has unsupported memory_schema_version.`,
      false
    );
  }
  if (candidate.bank_kind !== expectedKind || candidate.major_power_id !== powerId) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session sealedMemories.${powerId}.${expectedKind}Envelope scope does not match owning power or bank kind.`,
      false
    );
  }
  return okResult(candidate.side_id as string);
}

/** Validates one `TheaterPlanBundle` against `THEATER_PLAN_BUNDLE_SCHEMA` and exact `(powerId, theaterId)` scope. */
function validateScopedPriorTheaterPlan(
  candidate: unknown,
  powerId: string,
  theaterId: string
): OrchestratorResult<void> {
  const schemaCheck = validateAgainstJsonSchema(THEATER_PLAN_BUNDLE_SCHEMA, candidate);
  if (!schemaCheck.ok || !isPlainObject(candidate)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session sealedMemories.${powerId}.priorTheaterPlans.${theaterId} failed TheaterPlanBundle validation.`,
      false
    );
  }
  for (const subplanKey of ["operational", "air", "naval"] as const) {
    const subplan = candidate[subplanKey];
    if (subplan === undefined || subplan === null) {
      continue;
    }
    if (
      !isPlainObject(subplan) ||
      subplan.major_power_id !== powerId ||
      subplan.theater_command_id !== theaterId
    ) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        `Session sealedMemories.${powerId}.priorTheaterPlans.${theaterId}.${subplanKey} scope mismatch.`,
        false
      );
    }
  }
  return okResult(undefined);
}

/** Validates one major power's `PowerTurnMemoryState` entry inside `CliSessionFile.sealedMemories`. */
function validatePowerMemoryEntry(
  powerId: string,
  rawPowerMemory: unknown
): OrchestratorResult<void> {
  if (powerId.trim().length === 0 || !isPlainObject(rawPowerMemory)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session sealedMemories entry "${powerId}" must be a plain object.`,
      false
    );
  }
  const unknownMemoryKey = findUnknownObjectKey(rawPowerMemory, POWER_MEMORY_ALLOWED_KEYS);
  if (
    unknownMemoryKey !== null ||
    Object.keys(rawPowerMemory).length !== POWER_MEMORY_ALLOWED_KEYS.size
  ) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session sealedMemories.${powerId} must contain strictly intelEnvelope, strategicEnvelope, and priorTheaterPlans.`,
      false
    );
  }

  const intelCheck = validateScopedMemoryEnvelope(rawPowerMemory.intelEnvelope, powerId, "intel");
  if (!intelCheck.ok) {
    return intelCheck;
  }
  const strategicCheck = validateScopedMemoryEnvelope(
    rawPowerMemory.strategicEnvelope,
    powerId,
    "strategic"
  );
  if (!strategicCheck.ok) {
    return strategicCheck;
  }
  if (
    intelCheck.value !== null &&
    strategicCheck.value !== null &&
    intelCheck.value !== strategicCheck.value
  ) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session sealedMemories.${powerId} envelopes disagree on side_id.`,
      false
    );
  }

  if (!isPlainObject(rawPowerMemory.priorTheaterPlans)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session sealedMemories.${powerId}.priorTheaterPlans must be a plain object.`,
      false
    );
  }
  for (const [theaterId, rawPlanBundle] of Object.entries(rawPowerMemory.priorTheaterPlans)) {
    if (theaterId.trim().length === 0) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        `Session sealedMemories.${powerId}.priorTheaterPlans contains an empty theater key.`,
        false
      );
    }
    const planCheck = validateScopedPriorTheaterPlan(rawPlanBundle, powerId, theaterId);
    if (!planCheck.ok) {
      return planCheck;
    }
  }
  return okResult(undefined);
}

/** Validates every entry in `CliSessionFile.sealedMemories` fail-closed. */
function validateSealedMemories(
  candidate: unknown
): OrchestratorResult<Readonly<Record<MajorPowerId, PowerTurnMemoryState>>> {
  if (!isPlainObject(candidate)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session sealedMemories must be a plain object.",
      false
    );
  }
  for (const [powerId, rawPowerMemory] of Object.entries(candidate)) {
    const entryCheck = validatePowerMemoryEntry(powerId, rawPowerMemory);
    if (!entryCheck.ok) {
      return entryCheck;
    }
  }
  return okResult(candidate as unknown as Readonly<Record<MajorPowerId, PowerTurnMemoryState>>);
}

/** Reports whether `candidate` is a valid array of strings. */
function isStringArray(candidate: unknown): boolean {
  return Array.isArray(candidate) && candidate.every((item) => typeof item === "string");
}

/** Reports whether `candidate` matches the exact persisted shape of `TheaterStaffReportOutput`. */
function isValidStage1ReportObject(candidate: unknown): boolean {
  if (!isPlainObject(candidate) || Object.keys(candidate).length !== STAGE1_REPORT_ALLOWED_KEYS.size) {
    return false;
  }
  if (findUnknownObjectKey(candidate, STAGE1_REPORT_ALLOWED_KEYS) !== null) {
    return false;
  }
  return (
    typeof candidate.side_id === "string" &&
    typeof candidate.major_power_id === "string" &&
    typeof candidate.theater_command_id === "string" &&
    typeof candidate.role_id === "string" &&
    isSafeIntegerInRange(candidate.turn, 0, Number.MAX_SAFE_INTEGER) &&
    typeof candidate.sector_status === "string" &&
    VALID_SECTOR_STATUS_SET.has(candidate.sector_status) &&
    typeof candidate.frontline_assessment === "string" &&
    typeof candidate.logistics_and_supply_summary === "string" &&
    typeof candidate.enemy_activity_summary === "string" &&
    isStringArray(candidate.recommended_priorities) &&
    isStringArray(candidate.resource_requests)
  );
}

/** Reports whether `candidate` is a valid `StrategicMemoryNoteInput` array. */
function isValidStrategicNotesArray(candidate: unknown): boolean {
  if (!Array.isArray(candidate)) {
    return false;
  }
  for (const note of candidate) {
    if (!isPlainObject(note) || Object.keys(note).length !== STRATEGIC_NOTE_ALLOWED_KEYS.size) {
      return false;
    }
    if (findUnknownObjectKey(note, STRATEGIC_NOTE_ALLOWED_KEYS) !== null) {
      return false;
    }
    if (
      typeof note.topic !== "string" ||
      !isSafeIntegerInRange(note.priority, 1, 5) ||
      typeof note.summary !== "string"
    ) {
      return false;
    }
  }
  return true;
}

/** Validates one `StaffDispatchEntry` element against its closed discriminated variant shape. */
function isValidStaffDispatchEntry(entry: unknown): boolean {
  if (!isPlainObject(entry) || !isValidCorrelationContext(entry.correlation)) {
    return false;
  }
  if (entry.status !== "succeeded" && entry.status !== "fallback") {
    return false;
  }
  if (typeof entry.redactedSummary !== "string") {
    return false;
  }

  if (entry.kind === "stage1_report") {
    return (
      Object.keys(entry).length === STAGE1_DISPATCH_ALLOWED_KEYS.size &&
      findUnknownObjectKey(entry, STAGE1_DISPATCH_ALLOWED_KEYS) === null &&
      typeof entry.theaterCommandId === "string" &&
      entry.theaterCommandId.length > 0 &&
      (entry.report === null || isValidStage1ReportObject(entry.report))
    );
  }
  if (entry.kind === "stage2_strategic") {
    return (
      Object.keys(entry).length === STAGE2_DISPATCH_ALLOWED_KEYS.size &&
      findUnknownObjectKey(entry, STAGE2_DISPATCH_ALLOWED_KEYS) === null &&
      typeof entry.archetype === "string" &&
      VALID_STAGE2_ARCHETYPE_SET.has(entry.archetype) &&
      isSafeIntegerInRange(entry.committedActionsCount, 0, Number.MAX_SAFE_INTEGER) &&
      isValidStrategicNotesArray(entry.strategicNotes)
    );
  }
  if (entry.kind === "stage3_operational") {
    return (
      Object.keys(entry).length === STAGE3_DISPATCH_ALLOWED_KEYS.size &&
      findUnknownObjectKey(entry, STAGE3_DISPATCH_ALLOWED_KEYS) === null &&
      typeof entry.theaterCommandId === "string" &&
      entry.theaterCommandId.length > 0 &&
      isSafeIntegerInRange(entry.appliedActionsCount, 0, Number.MAX_SAFE_INTEGER)
    );
  }
  return false;
}

/** Validates `CliSessionFile.staffDispatches` element shapes fail-closed. */
function validateStaffDispatches(
  candidate: unknown
): OrchestratorResult<readonly StaffDispatchEntry[]> {
  if (!Array.isArray(candidate)) {
    return errorResult("SESSION_INTEGRITY_ERROR", "Session staffDispatches must be an array.", false);
  }
  for (let i = 0; i < candidate.length; i += 1) {
    if (!isValidStaffDispatchEntry(candidate[i])) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        `Session staffDispatches[${i}] does not match the StaffDispatchEntry schema.`,
        false
      );
    }
  }
  return okResult(candidate as readonly StaffDispatchEntry[]);
}

/** Validates one `RoleDispatchRecord` element fail-closed. */
function isValidRoleTelemetryEntry(entry: unknown): boolean {
  if (
    !isPlainObject(entry) ||
    Object.keys(entry).length !== ROLE_TELEMETRY_ALLOWED_KEYS.size ||
    findUnknownObjectKey(entry, ROLE_TELEMETRY_ALLOWED_KEYS) !== null
  ) {
    return false;
  }
  if (
    !isValidCorrelationContext(entry.correlation) ||
    typeof entry.archetype !== "string" ||
    !VALID_ARCHETYPE_SET.has(entry.archetype) ||
    typeof entry.providerId !== "string" ||
    typeof entry.model !== "string" ||
    !isValidDigestHex(entry.schemaHash) ||
    !isValidDigestHex(entry.promptStaticHash) ||
    (entry.status !== "succeeded" && entry.status !== "fallback") ||
    !isSafeIntegerInRange(entry.attempts, 0, Number.MAX_SAFE_INTEGER) ||
    !isSafeIntegerInRange(entry.transportRetries, 0, Number.MAX_SAFE_INTEGER) ||
    (entry.fallbackCause !== null &&
      (typeof entry.fallbackCause !== "string" ||
        !VALID_FALLBACK_CAUSE_SET.has(entry.fallbackCause))) ||
    typeof entry.latencyMs !== "number" ||
    !Number.isFinite(entry.latencyMs) ||
    entry.latencyMs < 0 ||
    (entry.redactedErrorSummary !== null && typeof entry.redactedErrorSummary !== "string")
  ) {
    return false;
  }
  const usage = entry.usage;
  return (
    isPlainObject(usage) &&
    Object.keys(usage).length === TOKEN_USAGE_ALLOWED_KEYS.size &&
    findUnknownObjectKey(usage, TOKEN_USAGE_ALLOWED_KEYS) === null &&
    isSafeIntegerInRange(usage.inputTokens, 0, Number.MAX_SAFE_INTEGER) &&
    isSafeIntegerInRange(usage.outputTokens, 0, Number.MAX_SAFE_INTEGER) &&
    isSafeIntegerInRange(usage.cachedInputTokens, 0, Number.MAX_SAFE_INTEGER)
  );
}

/** Validates `CliSessionFile.roleTelemetry` element shapes fail-closed. */
function validateRoleTelemetry(
  candidate: unknown
): OrchestratorResult<readonly RoleDispatchRecord[]> {
  if (!Array.isArray(candidate)) {
    return errorResult("SESSION_INTEGRITY_ERROR", "Session roleTelemetry must be an array.", false);
  }
  for (let i = 0; i < candidate.length; i += 1) {
    if (!isValidRoleTelemetryEntry(candidate[i])) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        `Session roleTelemetry[${i}] does not match the RoleDispatchRecord schema.`,
        false
      );
    }
  }
  return okResult(candidate as readonly RoleDispatchRecord[]);
}

/** Validates `CliSessionFile.replayStream` entries fail-closed. */
function validateReplayStream(
  candidate: unknown
): OrchestratorResult<readonly CliReplayStreamEntry[]> {
  if (!Array.isArray(candidate)) {
    return errorResult("SESSION_INTEGRITY_ERROR", "Session replayStream must be an array.", false);
  }
  for (let i = 0; i < candidate.length; i += 1) {
    const entry = candidate[i];
    if (!isPlainObject(entry)) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        `Session replayStream[${i}] must be an object.`,
        false
      );
    }
    if (entry.kind === "end_turn") {
      if (Object.keys(entry).length !== 1) {
        return errorResult(
          "SESSION_INTEGRITY_ERROR",
          `Session replayStream[${i}] end_turn entry contains unexpected keys.`,
          false
        );
      }
      continue;
    }
    if (entry.kind === "action") {
      if (Object.keys(entry).length !== 2 || !isPlainObject(entry.action)) {
        return errorResult(
          "SESSION_INTEGRITY_ERROR",
          `Session replayStream[${i}] action entry must contain only kind and action object.`,
          false
        );
      }
      continue;
    }
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session replayStream[${i}] has unsupported entry kind.`,
      false
    );
  }
  return okResult(candidate as readonly CliReplayStreamEntry[]);
}

/** Validates strictly increasing `checkpoints` bounds matching `replayStreamLength`. */
function validateSessionCheckpoints(
  candidate: unknown,
  replayStreamLength: number
): OrchestratorResult<readonly CliSessionCheckpoint[]> {
  if (!Array.isArray(candidate)) {
    return errorResult("SESSION_INTEGRITY_ERROR", "Session checkpoints must be an array.", false);
  }
  let previousIndex = -1;
  for (let i = 0; i < candidate.length; i += 1) {
    const checkpoint = candidate[i];
    if (!isPlainObject(checkpoint) || Object.keys(checkpoint).length !== 2) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        `Session checkpoint[${i}] must contain strictly afterStreamIndex and stateHash.`,
        false
      );
    }
    if (
      !isSafeIntegerInRange(checkpoint.afterStreamIndex, 0, Math.max(0, replayStreamLength - 1)) ||
      replayStreamLength === 0
    ) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        `Session checkpoint[${i}].afterStreamIndex is out of replayStream bounds.`,
        false
      );
    }
    if (checkpoint.afterStreamIndex <= previousIndex) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        "Session checkpoints must have strictly increasing afterStreamIndex values.",
        false
      );
    }
    if (!isValidDigestHex(checkpoint.stateHash)) {
      return errorResult(
        "SESSION_INTEGRITY_ERROR",
        `Session checkpoint[${i}].stateHash must be a 64-character lowercase hex digest.`,
        false
      );
    }
    previousIndex = checkpoint.afterStreamIndex;
  }

  if (replayStreamLength > 0 && (candidate.length === 0 || previousIndex !== replayStreamLength - 1)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Non-empty session replayStream must end with a checkpoint at replayStream.length - 1.",
      false
    );
  }
  return okResult(candidate as readonly CliSessionCheckpoint[]);
}

/** Validates top-level version, digest, source, seed, and flag metadata on `CliSessionFile`. */
function validateSessionMetadataFields(
  candidate: Record<string, unknown>,
  sessionLabel: string
): OrchestratorResult<void> {
  if (candidate.session_version !== "1.0") {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Unsupported session_version "${formatUntrustedPrimitiveSafely(candidate.session_version)}" in "${sessionLabel}"; expected "1.0".`,
      false
    );
  }
  if (candidate.protocol_abi_version !== PROTOCOL_ABI_VERSION) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session protocol_abi_version does not match expected "${PROTOCOL_ABI_VERSION}".`,
      false
    );
  }
  if (!isValidDigestHex(candidate.scenario_bundle_hash)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session scenario_bundle_hash must be a 64-character lowercase hex digest.",
      false
    );
  }
  if (!isValidScenarioSource(candidate.scenarioSource)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session scenarioSource must be a valid directory_path or open_hex_archive_base64 source.",
      false
    );
  }
  if (!isValidMatchSeedHex(candidate.matchSeed)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session matchSeed must be a 16-character lowercase hex string.",
      false
    );
  }
  if (typeof candidate.hasUncommittedHumanActions !== "boolean") {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session hasUncommittedHumanActions must be a boolean.",
      false
    );
  }
  if (!isValidDigestHex(candidate.initialStateHash)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session initialStateHash must be a 64-character lowercase hex digest.",
      false
    );
  }
  return okResult(undefined);
}

/**
 * Validates a parsed `CliSessionFile` fail-closed against `session_version: "1.0"`,
 * `PROTOCOL_ABI_VERSION`, deep forbidden credential keys, unknown keys, checkpoint bounds,
 * and strict shapes for `sealedMemories`, `staffDispatches`, and `roleTelemetry`.
 *
 * @param candidate - Parsed untrusted session JSON payload.
 * @param sessionLabel - Session path label used in operator-facing error messages.
 * @returns Validated `CliSessionFile` on success, or `SESSION_INTEGRITY_ERROR`.
 */
export function validateCliSessionFile(
  candidate: unknown,
  sessionLabel: string
): OrchestratorResult<CliSessionFile> {
  if (!isPlainObject(candidate)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session file "${sessionLabel}" must contain a plain JSON object.`,
      false
    );
  }
  const forbiddenCredentialKey = findForbiddenCredentialKeyDeep(candidate);
  if (forbiddenCredentialKey !== null) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Forbidden credential key "${forbiddenCredentialKey}" in ${sessionLabel} — remove provider fields from session files and supply credentials only via runtime --config.`,
      false
    );
  }
  const unknownTopKey = findUnknownObjectKey(candidate, SESSION_ALLOWED_KEYS);
  if (unknownTopKey !== null) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Unknown key "${unknownTopKey}" in session file "${sessionLabel}".`,
      false
    );
  }

  const metadataCheck = validateSessionMetadataFields(candidate, sessionLabel);
  if (!metadataCheck.ok) {
    return metadataCheck;
  }
  const memoriesCheck = validateSealedMemories(candidate.sealedMemories);
  if (!memoriesCheck.ok) {
    return memoriesCheck;
  }
  const dispatchesCheck = validateStaffDispatches(candidate.staffDispatches);
  if (!dispatchesCheck.ok) {
    return dispatchesCheck;
  }
  const telemetryCheck = validateRoleTelemetry(candidate.roleTelemetry);
  if (!telemetryCheck.ok) {
    return telemetryCheck;
  }
  const streamCheck = validateReplayStream(candidate.replayStream);
  if (!streamCheck.ok) {
    return streamCheck;
  }
  const checkpointsCheck = validateSessionCheckpoints(
    candidate.checkpoints,
    streamCheck.value.length
  );
  if (!checkpointsCheck.ok) {
    return checkpointsCheck;
  }

  return okResult(candidate as unknown as CliSessionFile);
}
