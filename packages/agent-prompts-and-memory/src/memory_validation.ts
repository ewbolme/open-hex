/**
 * Pre-compaction structural, primitive-type, array, and closed-enum validators for
 * `IntelMemoryBank` and `StrategicMemoryBank` runtime inputs (`design.md` §2.3.5, `INV-5`).
 * Validates runtime types without prematurely enforcing `maxLength` or `maxItems` ceilings
 * that are handled deterministically during UTF-8 compaction.
 */

import { MAX_THEATERS_PER_POWER } from "./constants.js";
import {
  isPlainObject,
  isSafeIntegerInRange,
  isSafeUint32,
  okResult,
  singleDetailError
} from "./results.js";
import type {
  IntelligenceOfficeOutput,
  PromptMemoryResult,
  SightingLedgerEntry,
  StandingDirectivesSnapshot,
  StrategicMemoryNote,
  TheaterDirectiveEntry
} from "./types.js";

/** Closed set of valid `SightingEntityKind` literals. */
const VALID_SIGHTING_ENTITY_KINDS = new Set<string>([
  "ground_unit",
  "task_force",
  "air_wing",
  "port_ship",
  "field_hq"
]);

/** Closed set of valid `EstimatedWhereaboutsConfidence` literals. */
const VALID_CONFIDENCE_LEVELS = new Set<string>(["low", "medium", "high"]);

/** Closed set of valid `SectorSeverityLevel` literals. */
const VALID_SEVERITY_LEVELS = new Set<string>(["low", "moderate", "high", "critical"]);

/** Closed set of valid `OperationalPosture` literals from `@open-hex/protocol-types`. */
const VALID_OPERATIONAL_POSTURES = new Set<string>([
  "offensive",
  "balanced",
  "defensive",
  "hold"
]);

/** Closed set of valid `StandingDirectivesSource` literals. */
const VALID_DIRECTIVE_SOURCES = new Set<string>([
  "high_command",
  "carried_forward",
  "fallback_synthesized"
]);

/** Closed set of valid `StrategicNoteAuthorArchetype` literals. */
const VALID_NOTE_AUTHORS = new Set<string>(["civilian_leadership", "high_command"]);

/** Reports whether `candidate` is an array whose every element is a string primitive. */
function isStringArray(candidate: unknown): candidate is readonly string[] {
  if (!Array.isArray(candidate)) {
    return false;
  }
  for (let index = 0; index < candidate.length; index += 1) {
    if (typeof candidate[index] !== "string") {
      return false;
    }
  }
  return true;
}

/** Reports whether `candidate` is a plain `HexCoord` object with `uint16` coordinates. */
function isValidHexCoord(candidate: unknown): boolean {
  return (
    isPlainObject(candidate) &&
    isSafeIntegerInRange(candidate.x, 0, 65_535) &&
    isSafeIntegerInRange(candidate.y, 0, 65_535)
  );
}

/** Reports whether `candidate` is a structurally valid `NationId` tagged union object. */
function isValidNationId(candidate: unknown): boolean {
  return (
    isPlainObject(candidate) &&
    (candidate.kind === "major" || candidate.kind === "minor") &&
    typeof candidate.id === "string"
  );
}

/** Validates `estimated_whereabouts` entries for string fields, valid confidence, and optional hex. */
function validateWhereaboutsEntries(entries: unknown, path: string): PromptMemoryResult<void> {
  if (!Array.isArray(entries)) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "estimated_whereabouts must be an array.",
      path,
      "INVALID_ANALYTICAL_FIELD",
      "Expected an array for estimated_whereabouts."
    );
  }
  for (let index = 0; index < entries.length; index += 1) {
    const entry = entries[index];
    if (
      !isPlainObject(entry) ||
      typeof entry.entity_label !== "string" ||
      typeof entry.estimated_region !== "string" ||
      typeof entry.rationale !== "string" ||
      typeof entry.confidence !== "string" ||
      !VALID_CONFIDENCE_LEVELS.has(entry.confidence) ||
      (entry.estimated_hex !== null && !isValidHexCoord(entry.estimated_hex))
    ) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "estimated_whereabouts entry has malformed fields.",
        `${path}[${index}]`,
        "INVALID_ANALYTICAL_FIELD",
        "Each estimated_whereabouts entry requires string text fields, valid confidence, and null or valid HexCoord."
      );
    }
  }
  return okResult(undefined);
}

/** Validates `sector_assessments` entries for string fields and valid severity enums. */
function validateSectorAssessmentEntries(
  entries: unknown,
  path: string
): PromptMemoryResult<void> {
  if (!Array.isArray(entries)) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "sector_assessments must be an array.",
      path,
      "INVALID_ANALYTICAL_FIELD",
      "Expected an array for sector_assessments."
    );
  }
  for (let index = 0; index < entries.length; index += 1) {
    const entry = entries[index];
    if (
      !isPlainObject(entry) ||
      typeof entry.sector_id !== "string" ||
      typeof entry.assessment !== "string" ||
      typeof entry.threat_level !== "string" ||
      !VALID_SEVERITY_LEVELS.has(entry.threat_level) ||
      typeof entry.strategic_importance !== "string" ||
      !VALID_SEVERITY_LEVELS.has(entry.strategic_importance)
    ) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "sector_assessments entry has malformed fields.",
        `${path}[${index}]`,
        "INVALID_ANALYTICAL_FIELD",
        "Each sector_assessments entry requires string identifiers/assessment and valid severity levels."
      );
    }
  }
  return okResult(undefined);
}

/** Validates `sector_briefs` entries for string summaries, theater IDs, and string `priority_targets`. */
function validateSectorBriefEntries(entries: unknown, path: string): PromptMemoryResult<void> {
  if (!Array.isArray(entries)) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "sector_briefs must be an array.",
      path,
      "INVALID_ANALYTICAL_FIELD",
      "Expected an array for sector_briefs."
    );
  }
  for (let index = 0; index < entries.length; index += 1) {
    const entry = entries[index];
    if (
      !isPlainObject(entry) ||
      typeof entry.theater_command_id !== "string" ||
      typeof entry.threat_summary !== "string" ||
      typeof entry.suspected_enemy_intent !== "string" ||
      !isStringArray(entry.priority_targets)
    ) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "sector_briefs entry has malformed fields.",
        `${path}[${index}]`,
        "INVALID_ANALYTICAL_FIELD",
        "Each sector_briefs entry requires string theater_command_id, summaries, and string priority_targets."
      );
    }
  }
  return okResult(undefined);
}

/**
 * Validates pre-existing `IntelMemoryBank.sightings` entries for valid `entity_kind` enum,
 * string IDs, coordinates, nullable numeric bounds, and `first_seen_turn <= last_seen_turn <= currentTurn`.
 *
 * @param sightings - Pre-existing sightings ledger entries from `IntelMemoryBank`.
 * @param currentTurn - Current campaign turn stamp (`uint32`).
 * @returns `ok: true` when valid, or `SCHEMA_VALIDATION_FAILED` on malformed entries or turn inversions.
 */
export function validateSightingsEntriesStructure(
  sightings: readonly SightingLedgerEntry[],
  currentTurn: number
): PromptMemoryResult<void> {
  if (!Array.isArray(sightings)) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "IntelMemoryBank sightings must be an array.",
      "$.sightings",
      "INVALID_SIGHTING_ENTRY",
      "Expected an array of SightingLedgerEntry objects."
    );
  }

  for (let index = 0; index < sightings.length; index += 1) {
    const entry = sightings[index];
    if (
      !isPlainObject(entry) ||
      typeof entry.entity_kind !== "string" ||
      !VALID_SIGHTING_ENTITY_KINDS.has(entry.entity_kind) ||
      typeof entry.entity_id !== "string" ||
      !isValidNationId(entry.owner_nation) ||
      (entry.unit_type_id !== null && typeof entry.unit_type_id !== "string") ||
      (entry.ship_count !== null && !isSafeIntegerInRange(entry.ship_count, 0, 65_535)) ||
      !isValidHexCoord(entry.last_seen_hex) ||
      (entry.strength_bps !== null && !isSafeIntegerInRange(entry.strength_bps, 0, 10_000)) ||
      (entry.entrenchment !== null && !isSafeIntegerInRange(entry.entrenchment, 0, 255)) ||
      !isSafeUint32(entry.priority_score)
    ) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "Existing sighting entry contains malformed fields or unrecognized entity_kind.",
        `$.sightings[${index}]`,
        "INVALID_SIGHTING_ENTRY",
        "Each sighting entry must declare a valid entity_kind, string IDs, coordinates, and bounded numeric fields."
      );
    }
    if (
      !isSafeUint32(entry.first_seen_turn) ||
      !isSafeUint32(entry.last_seen_turn) ||
      entry.first_seen_turn > entry.last_seen_turn ||
      entry.last_seen_turn > currentTurn
    ) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "Existing sighting entry violates turn range invariants.",
        `$.sightings[${index}]`,
        "TURN_ORDER_VIOLATION",
        "Sighting must satisfy first_seen_turn <= last_seen_turn <= fowView.turn."
      );
    }
  }
  return okResult(undefined);
}

/**
 * Validates `IntelligenceOfficeOutput` narrative strings, arrays, and nested enum fields
 * prior to UTF-8 truncation and compaction (without prematurely enforcing `maxLength`).
 *
 * @param output - Candidate `IntelligenceOfficeOutput` being applied to Layer 2 analytical memory.
 * @param basePath - Canonical root path prefix for non-reflecting diagnostics.
 * @returns `ok: true` when structurally sound, or `SCHEMA_VALIDATION_FAILED` on type/enum errors.
 */
export function validateAnalyticalPayloadStructure(
  output: IntelligenceOfficeOutput,
  basePath: string
): PromptMemoryResult<void> {
  if (
    !isPlainObject(output) ||
    typeof output.strategic_intel_summary !== "string" ||
    typeof output.estimated_enemy_spare_resources !== "string" ||
    !isStringArray(output.inferred_enemy_priorities)
  ) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "IntelligenceOfficeOutput contains non-string summary or priority entries.",
      basePath,
      "INVALID_ANALYTICAL_FIELD",
      "Summary fields must be strings and inferred_enemy_priorities must be a string array."
    );
  }

  const whereaboutsCheck = validateWhereaboutsEntries(
    output.estimated_whereabouts,
    `${basePath}.estimated_whereabouts`
  );
  if (!whereaboutsCheck.ok) {
    return whereaboutsCheck;
  }

  const assessmentsCheck = validateSectorAssessmentEntries(
    output.sector_assessments,
    `${basePath}.sector_assessments`
  );
  if (!assessmentsCheck.ok) {
    return assessmentsCheck;
  }

  return validateSectorBriefEntries(output.sector_briefs, `${basePath}.sector_briefs`);
}

/**
 * Verifies `theater_directives` is an array of well-typed `TheaterDirectiveEntry` objects
 * within `MAX_THEATERS_PER_POWER` containing zero duplicate `theater_command_id` entries.
 *
 * @param directives - Candidate array of `TheaterDirectiveEntry` items.
 * @param path - Canonical error path prefix for diagnostics.
 * @returns `ok: true` when valid, or `SCHEMA_VALIDATION_FAILED` on cap, duplicate, or field errors.
 */
export function validateTheaterDirectivesStructure(
  directives: readonly TheaterDirectiveEntry[],
  path: string
): PromptMemoryResult<void> {
  if (!Array.isArray(directives)) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "theater_directives must be an array.",
      path,
      "INVALID_THEATER_DIRECTIVES",
      "Expected an array of TheaterDirectiveEntry objects."
    );
  }
  if (directives.length > MAX_THEATERS_PER_POWER) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "theater_directives exceeds MAX_THEATERS_PER_POWER.",
      path,
      "MAX_THEATERS_EXCEEDED",
      "Standing directives exceed the maximum allowed number of theaters per power."
    );
  }
  const seenTheaters = new Set<string>();
  for (let index = 0; index < directives.length; index += 1) {
    const entry = directives[index];
    if (
      !isPlainObject(entry) ||
      typeof entry.theater_command_id !== "string" ||
      typeof entry.posture_guidance !== "string" ||
      !VALID_OPERATIONAL_POSTURES.has(entry.posture_guidance) ||
      !isSafeIntegerInRange(entry.priority, 1, 5) ||
      typeof entry.objectives_summary !== "string" ||
      !isStringArray(entry.constraints)
    ) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "theater_directives contains a malformed entry.",
        `${path}[${index}]`,
        "INVALID_THEATER_DIRECTIVE",
        "Every theater_directives entry requires valid theater_command_id, posture_guidance, priority 1..=5, string summary, and string constraints."
      );
    }
    if (seenTheaters.has(entry.theater_command_id)) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "theater_directives contains duplicate theater_command_id entries.",
        `${path}[${index}].theater_command_id`,
        "DUPLICATE_THEATER_DIRECTIVE",
        "Duplicate theater_command_id inside standing directives."
      );
    }
    seenTheaters.add(entry.theater_command_id);
  }
  return okResult(undefined);
}

/**
 * Validates a `StandingDirectivesSnapshot` object's scalar strings, `source` enum, nullable
 * `fallback_reason`, `uint32` turn, and nested `theater_directives` prior to compaction.
 *
 * @param snapshot - Candidate `StandingDirectivesSnapshot` object.
 * @param path - Canonical error path prefix for diagnostics.
 * @returns `ok: true` when valid, or `SCHEMA_VALIDATION_FAILED` on malformed fields.
 */
export function validateStandingDirectivesSnapshotStructure(
  snapshot: StandingDirectivesSnapshot,
  path: string
): PromptMemoryResult<void> {
  if (
    !isPlainObject(snapshot) ||
    typeof snapshot.side_id !== "string" ||
    typeof snapshot.major_power_id !== "string" ||
    !isSafeUint32(snapshot.turn) ||
    typeof snapshot.source !== "string" ||
    !VALID_DIRECTIVE_SOURCES.has(snapshot.source) ||
    (snapshot.fallback_reason !== null && typeof snapshot.fallback_reason !== "string") ||
    typeof snapshot.national_intent !== "string"
  ) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "StandingDirectivesSnapshot contains malformed header or narrative fields.",
      path,
      "INVALID_STANDING_DIRECTIVES",
      "Standing directives snapshot requires valid IDs, uint32 turn, source enum, string national_intent, and string-or-null fallback_reason."
    );
  }
  return validateTheaterDirectivesStructure(
    snapshot.theater_directives,
    `${path}.theater_directives`
  );
}

/**
 * Validates pre-existing `StrategicMemoryBank.strategic_notes` entries for required string IDs,
 * `uint32` timestamps, author archetype enum, integer priority `1..=5`, and string text fields.
 *
 * @param notes - Pre-existing strategic memory note array.
 * @param path - Canonical error path prefix for diagnostics.
 * @returns `ok: true` when valid, or `SCHEMA_VALIDATION_FAILED` on malformed note entries.
 */
export function validateStrategicNotesStructure(
  notes: readonly StrategicMemoryNote[],
  path: string
): PromptMemoryResult<void> {
  if (!Array.isArray(notes)) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "strategic_notes must be an array.",
      path,
      "INVALID_STRATEGIC_NOTES",
      "Expected an array of StrategicMemoryNote objects."
    );
  }
  for (let index = 0; index < notes.length; index += 1) {
    const entry = notes[index];
    if (
      !isPlainObject(entry) ||
      typeof entry.id !== "string" ||
      !isSafeUint32(entry.turn_recorded) ||
      typeof entry.author_archetype !== "string" ||
      !VALID_NOTE_AUTHORS.has(entry.author_archetype) ||
      typeof entry.topic !== "string" ||
      typeof entry.summary !== "string" ||
      !isSafeIntegerInRange(entry.priority, 1, 5)
    ) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "Pre-existing strategic_notes entry is malformed.",
        `${path}[${index}]`,
        "INVALID_STRATEGIC_NOTE",
        "Each strategic note requires string id/topic/summary, uint32 turn_recorded, strategic author_archetype, and priority 1..=5."
      );
    }
  }
  return okResult(undefined);
}
