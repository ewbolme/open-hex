/**
 * `MemoryCompactionConfig` validation, internal turn-ordering verification,
 * disjoint `IntelMemoryBank` Layer 1/Layer 2 compaction cascades, and
 * update-mode-aware `StrategicMemoryBank` compaction (`design.md` §2.3.5, `INV-4`, `INV-5`).
 */

import {
  DEFAULT_FRONTLINE_DISTANCE_HEXES,
  DEFAULT_MAX_ANALYTICAL_ENTRIES,
  DEFAULT_MAX_DIRECTIVE_HISTORY_ENTRIES,
  DEFAULT_MAX_ENTRY_TEXT_BYTES,
  DEFAULT_MAX_INTEL_ANALYTICAL_BYTES,
  DEFAULT_MAX_INTEL_BANK_BYTES,
  DEFAULT_MAX_INTEL_SIGHTINGS_BYTES,
  DEFAULT_MAX_SIGHTING_ENTRIES,
  DEFAULT_MAX_SIGHTING_STALENESS_TURNS,
  DEFAULT_MAX_STRATEGIC_BANK_BYTES,
  DEFAULT_MAX_STRATEGIC_ENTRIES,
  INTEL_BANK_FRAMING_RESERVE_BYTES,
  MAX_MEMORY_PAYLOAD_BYTES,
  MAX_THEATERS_PER_POWER,
  MIN_INTEL_ANALYTICAL_BYTES,
  MIN_INTEL_SIGHTINGS_BYTES,
  MIN_STRATEGIC_BANK_BYTES
} from "./constants.js";
import {
  cloneJsonValue,
  compareCodePoints,
  isPlainObject,
  isSafeIntegerInRange,
  okResult,
  singleDetailError,
  truncateUtf8ToBytes,
  utf8ByteLength
} from "./results.js";
import type {
  EstimatedWhereaboutsConfidence,
  EstimatedWhereaboutsEntry,
  IntelAnalyticalLayer,
  IntelMemoryBank,
  MemoryCompactionConfig,
  PromptMemoryResult,
  SectorAssessmentEntry,
  SectorSeverityLevel,
  SightingLedgerEntry,
  StandingDirectivesSnapshot,
  StrategicMemoryBank,
  StrategicMemoryNote,
  TheaterDirectiveEntry,
  TheaterSectorBrief
} from "./types.js";

/** Validated and defaulted memory compaction limits. */
export interface ResolvedMemoryCompactionConfig {
  readonly maxIntelBankBytes: number;
  readonly maxIntelSightingsBytes: number;
  readonly maxIntelAnalyticalBytes: number;
  readonly maxStrategicBankBytes: number;
  readonly maxSightingEntries: number;
  readonly maxAnalyticalEntries: number;
  readonly maxStrategicEntries: number;
  readonly maxDirectiveHistoryEntries: number;
  readonly maxEntryTextBytes: number;
  readonly maxSightingStalenessTurns: number;
}

/** Update mode governing `StrategicMemoryBank` compaction preservation order. */
export type StrategicCompactionMode = "notes_only" | "directives_only" | "combined";

/** Mutable internal copy of `IntelAnalyticalLayer` compacted in place before returning. */
interface MutableIntelAnalyticalLayer {
  last_analytical_turn: number;
  strategic_intel_summary: string;
  estimated_enemy_spare_resources: string;
  inferred_enemy_priorities: string[];
  estimated_whereabouts: EstimatedWhereaboutsEntry[];
  sector_assessments: SectorAssessmentEntry[];
  sector_briefs: {
    theater_command_id: string;
    threat_summary: string;
    priority_targets: string[];
    suspected_enemy_intent: string;
  }[];
}

/** Mutable internal copy of `StandingDirectivesSnapshot` used during strategic compaction. */
interface MutableStandingDirectives {
  side_id: string;
  major_power_id: string;
  turn: number;
  source: StandingDirectivesSnapshot["source"];
  fallback_reason: string | null;
  national_intent: string;
  theater_directives: {
    theater_command_id: string;
    posture_guidance: TheaterDirectiveEntry["posture_guidance"];
    priority: number;
    objectives_summary: string;
    constraints: string[];
  }[];
}

/** Mutable internal copy of `StrategicMemoryBank` used during compaction. */
interface MutableStrategicMemoryBank {
  bank_kind: "strategic";
  side_id: string;
  major_power_id: string;
  last_updated_turn: number;
  active_standing_directives: MutableStandingDirectives | null;
  directive_history: MutableStandingDirectives[];
  strategic_notes: StrategicMemoryNote[];
}

/** Numeric rank for `EstimatedWhereaboutsConfidence` (`low < medium < high`). */
const CONFIDENCE_RANK: Readonly<Record<EstimatedWhereaboutsConfidence, number>> = {
  low: 0,
  medium: 1,
  high: 2
};

/** Numeric rank for `SectorSeverityLevel` (`low < moderate < high < critical`). */
const SEVERITY_RANK: Readonly<Record<SectorSeverityLevel, number>> = {
  low: 0,
  moderate: 1,
  high: 2,
  critical: 3
};

/**
 * Validates and resolves `MemoryCompactionConfig` with normative defaults, byte floors,
 * `INTEL_BANK_FRAMING_RESERVE_BYTES` framing reserve, and `MAX_MEMORY_PAYLOAD_BYTES` ceilings.
 *
 * @param config - Optional caller overrides for memory byte and entry caps.
 * @returns `ResolvedMemoryCompactionConfig` on success, or `INVALID_CONFIGURATION` on negative,
 * non-integer, non-finite, below-floor, or inconsistent byte limits.
 */
export function resolveMemoryCompactionConfig(
  config?: MemoryCompactionConfig
): PromptMemoryResult<ResolvedMemoryCompactionConfig> {
  if (config !== undefined && !isPlainObject(config)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "MemoryCompactionConfig must be a plain object.",
      "$.config",
      "INVALID_CONFIGURATION",
      "Expected an object for MemoryCompactionConfig."
    );
  }
  const typedConfig: MemoryCompactionConfig = config ?? {};

  const resolved: ResolvedMemoryCompactionConfig = {
    maxIntelBankBytes: typedConfig.maxIntelBankBytes ?? DEFAULT_MAX_INTEL_BANK_BYTES,
    maxIntelSightingsBytes:
      typedConfig.maxIntelSightingsBytes ?? DEFAULT_MAX_INTEL_SIGHTINGS_BYTES,
    maxIntelAnalyticalBytes:
      typedConfig.maxIntelAnalyticalBytes ?? DEFAULT_MAX_INTEL_ANALYTICAL_BYTES,
    maxStrategicBankBytes:
      typedConfig.maxStrategicBankBytes ?? DEFAULT_MAX_STRATEGIC_BANK_BYTES,
    maxSightingEntries: typedConfig.maxSightingEntries ?? DEFAULT_MAX_SIGHTING_ENTRIES,
    maxAnalyticalEntries: typedConfig.maxAnalyticalEntries ?? DEFAULT_MAX_ANALYTICAL_ENTRIES,
    maxStrategicEntries: typedConfig.maxStrategicEntries ?? DEFAULT_MAX_STRATEGIC_ENTRIES,
    maxDirectiveHistoryEntries:
      typedConfig.maxDirectiveHistoryEntries ?? DEFAULT_MAX_DIRECTIVE_HISTORY_ENTRIES,
    maxEntryTextBytes: typedConfig.maxEntryTextBytes ?? DEFAULT_MAX_ENTRY_TEXT_BYTES,
    maxSightingStalenessTurns:
      typedConfig.maxSightingStalenessTurns ?? DEFAULT_MAX_SIGHTING_STALENESS_TURNS
  };

  // Validate frontlineDistanceHexes for config-contract compliance; §2.3.5 sighting proximity uses a fixed radius-20 formula.
  const validatedFrontlineDistance =
    typedConfig.frontlineDistanceHexes ?? DEFAULT_FRONTLINE_DISTANCE_HEXES;
  const nonNegativeFields = [...Object.values(resolved), validatedFrontlineDistance];
  for (let index = 0; index < nonNegativeFields.length; index += 1) {
    if (!isSafeIntegerInRange(nonNegativeFields[index], 0, Number.MAX_SAFE_INTEGER)) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "MemoryCompactionConfig contains a negative, non-integer, or non-finite value.",
        "$.config",
        "INVALID_CONFIGURATION",
        "All compaction caps must be finite non-negative safe integers."
      );
    }
  }

  if (
    resolved.maxIntelSightingsBytes < MIN_INTEL_SIGHTINGS_BYTES ||
    resolved.maxIntelAnalyticalBytes < MIN_INTEL_ANALYTICAL_BYTES ||
    resolved.maxStrategicBankBytes < MIN_STRATEGIC_BANK_BYTES ||
    resolved.maxIntelBankBytes > MAX_MEMORY_PAYLOAD_BYTES ||
    resolved.maxStrategicBankBytes > MAX_MEMORY_PAYLOAD_BYTES ||
    resolved.maxIntelSightingsBytes +
      resolved.maxIntelAnalyticalBytes +
      INTEL_BANK_FRAMING_RESERVE_BYTES >
      resolved.maxIntelBankBytes
  ) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "MemoryCompactionConfig violates byte floor, framing reserve, or payload ceiling constraints.",
      "$.config",
      "INVALID_CONFIGURATION",
      "Configured memory byte limits fail minimum floors, framing reserve, or MAX_MEMORY_PAYLOAD_BYTES."
    );
  }

  return okResult(resolved);
}

/**
 * Verifies internal turn-ordering invariants on an `IntelMemoryBank`
 * (`last_sightings_sync_turn <= last_updated_turn`, `analytical.last_analytical_turn <= last_updated_turn`,
 * and `first_seen_turn <= last_seen_turn <= last_sightings_sync_turn` for every sighting).
 *
 * @param bank - `IntelMemoryBank` to validate.
 * @returns `ok: true` when consistent, or `SCHEMA_VALIDATION_FAILED` on any turn inversion.
 */
export function validateIntelBankTurnOrdering(
  bank: IntelMemoryBank
): PromptMemoryResult<void> {
  if (bank.last_sightings_sync_turn > bank.last_updated_turn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "IntelMemoryBank last_sightings_sync_turn exceeds last_updated_turn.",
      "$.last_sightings_sync_turn",
      "TURN_ORDER_VIOLATION",
      "last_sightings_sync_turn must be <= last_updated_turn."
    );
  }
  if (bank.analytical.last_analytical_turn > bank.last_updated_turn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "IntelMemoryBank analytical.last_analytical_turn exceeds last_updated_turn.",
      "$.analytical.last_analytical_turn",
      "TURN_ORDER_VIOLATION",
      "analytical.last_analytical_turn must be <= last_updated_turn."
    );
  }
  for (let index = 0; index < bank.sightings.length; index += 1) {
    const entry = bank.sightings[index]!;
    if (
      entry.first_seen_turn > entry.last_seen_turn ||
      entry.last_seen_turn > bank.last_sightings_sync_turn
    ) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "SightingLedgerEntry turn bounds violate first_seen_turn <= last_seen_turn <= last_sightings_sync_turn.",
        `$.sightings[${index}]`,
        "TURN_ORDER_VIOLATION",
        "Sighting turn timestamps are inverted or exceed last_sightings_sync_turn."
      );
    }
  }
  return okResult(undefined);
}

/**
 * Verifies `theater_directives` is an array of plain objects within `MAX_THEATERS_PER_POWER`
 * containing zero duplicate `theater_command_id` entries.
 *
 * @param directives - Candidate array of `TheaterDirectiveEntry` items.
 * @param path - Canonical error path prefix for diagnostics.
 * @returns `ok: true` when valid, or `SCHEMA_VALIDATION_FAILED` on cap or duplicate violations.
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
    if (!isPlainObject(entry) || typeof entry.theater_command_id !== "string") {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "theater_directives contains a malformed entry.",
        `${path}[${index}]`,
        "INVALID_THEATER_DIRECTIVE",
        "Every theater_directives entry must be an object with a string theater_command_id."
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
 * Verifies internal turn-ordering invariants and active directive bounds on a `StrategicMemoryBank`.
 *
 * @param bank - `StrategicMemoryBank` to inspect.
 * @returns `ok: true` when all turn stamps are `<= last_updated_turn` and directives are valid,
 * or `SCHEMA_VALIDATION_FAILED` on any violation.
 */
export function validateStrategicBankTurnOrdering(
  bank: StrategicMemoryBank
): PromptMemoryResult<void> {
  if (bank.active_standing_directives !== null) {
    if (bank.active_standing_directives.turn > bank.last_updated_turn) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "active_standing_directives.turn exceeds bank.last_updated_turn.",
        "$.active_standing_directives.turn",
        "TURN_ORDER_VIOLATION",
        "Active standing directives turn must be <= last_updated_turn."
      );
    }
    const directiveCheck = validateTheaterDirectivesStructure(
      bank.active_standing_directives.theater_directives,
      "$.active_standing_directives.theater_directives"
    );
    if (!directiveCheck.ok) {
      return directiveCheck;
    }
  }
  for (let index = 0; index < bank.directive_history.length; index += 1) {
    const archived = bank.directive_history[index]!;
    if (archived.turn > bank.last_updated_turn) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "directive_history entry turn exceeds bank.last_updated_turn.",
        `$.directive_history[${index}].turn`,
        "TURN_ORDER_VIOLATION",
        "Archived standing directives turn must be <= last_updated_turn."
      );
    }
  }
  for (let index = 0; index < bank.strategic_notes.length; index += 1) {
    const note = bank.strategic_notes[index]!;
    if (note.turn_recorded > bank.last_updated_turn) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "strategic_notes entry turn_recorded exceeds bank.last_updated_turn.",
        `$.strategic_notes[${index}].turn_recorded`,
        "TURN_ORDER_VIOLATION",
        "Strategic memory note turn_recorded must be <= last_updated_turn."
      );
    }
  }
  return okResult(undefined);
}

/**
 * Sorts sightings deterministically by `(priority_score DESC, last_seen_turn DESC, entity_kind ASC, entity_id ASC)`
 * using UTF-16 code-point order, caps count to `maxSightingEntries`, and compacts strictly within `maxSightingsBytes`.
 *
 * @param entries - Candidate `SightingLedgerEntry` records.
 * @param maxSightingEntries - Maximum retained entry count.
 * @param maxSightingsBytes - Maximum serialized UTF-8 byte size for the sightings array.
 * @returns Newly sorted and byte-compacted array of sightings.
 */
export function sortAndCompactSightings(
  entries: readonly SightingLedgerEntry[],
  maxSightingEntries: number,
  maxSightingsBytes: number
): SightingLedgerEntry[] {
  const sorted = [...entries].sort((left, right) => {
    if (left.priority_score !== right.priority_score) {
      return right.priority_score - left.priority_score;
    }
    if (left.last_seen_turn !== right.last_seen_turn) {
      return right.last_seen_turn - left.last_seen_turn;
    }
    const kindCompare = compareCodePoints(left.entity_kind, right.entity_kind);
    if (kindCompare !== 0) {
      return kindCompare;
    }
    return compareCodePoints(left.entity_id, right.entity_id);
  });

  const compacted = sorted.slice(0, maxSightingEntries);
  while (
    compacted.length > 0 &&
    utf8ByteLength(JSON.stringify(compacted)) > maxSightingsBytes
  ) {
    compacted.pop();
  }
  return compacted;
}

/**
 * Sorts strategic memory notes deterministically by `(priority DESC, turn_recorded DESC, id ASC)`
 * using UTF-16 code-point order.
 *
 * @param notes - Array of `StrategicMemoryNote` entries.
 * @returns New sorted array of strategic memory notes.
 */
export function sortStrategicNotesByPriority(
  notes: readonly StrategicMemoryNote[]
): StrategicMemoryNote[] {
  return [...notes].sort((left, right) => {
    if (left.priority !== right.priority) {
      return right.priority - left.priority;
    }
    if (left.turn_recorded !== right.turn_recorded) {
      return right.turn_recorded - left.turn_recorded;
    }
    return compareCodePoints(left.id, right.id);
  });
}

/**
 * Truncates all free-text fields of a `TheaterDirectiveEntry` safely on UTF-8 code-point boundaries.
 *
 * @param entry - Source theater standing directive entry.
 * @param maxEntryTextBytes - Maximum UTF-8 byte length per string field.
 * @returns New `TheaterDirectiveEntry` with clamped narrative and constraint strings.
 */
export function truncateTheaterDirective(
  entry: TheaterDirectiveEntry,
  maxEntryTextBytes: number
): TheaterDirectiveEntry {
  return {
    theater_command_id: entry.theater_command_id,
    posture_guidance: entry.posture_guidance,
    priority: entry.priority,
    objectives_summary: truncateUtf8ToBytes(entry.objectives_summary, maxEntryTextBytes),
    constraints: entry.constraints.map((constraint) =>
      truncateUtf8ToBytes(constraint, maxEntryTextBytes)
    )
  };
}

/** Truncates all free-text fields on a `TheaterSectorBrief` safely on UTF-8 code-point boundaries. */
function truncateSectorBrief(
  brief: TheaterSectorBrief,
  maxEntryTextBytes: number
): MutableIntelAnalyticalLayer["sector_briefs"][number] {
  return {
    theater_command_id: brief.theater_command_id,
    threat_summary: truncateUtf8ToBytes(brief.threat_summary, maxEntryTextBytes),
    priority_targets: brief.priority_targets.map((target) =>
      truncateUtf8ToBytes(target, maxEntryTextBytes)
    ),
    suspected_enemy_intent: truncateUtf8ToBytes(brief.suspected_enemy_intent, maxEntryTextBytes)
  };
}

/** Truncates a string field in place on its container using UTF-8 code-point boundaries to fit `targetBytes`. */
function shrinkStringToFitContainer(
  measureContainerBytes: () => number,
  getCurrentValue: () => string,
  setValue: (nextValue: string) => void,
  targetBytes: number
): void {
  let current = getCurrentValue();
  if (current.length === 0) {
    return;
  }
  const containerBytes = measureContainerBytes();
  if (containerBytes <= targetBytes) {
    return;
  }
  const excessBytes = containerBytes - targetBytes;
  const fieldBytes = utf8ByteLength(current);
  let nextLimit = Math.max(0, fieldBytes - excessBytes);
  current = truncateUtf8ToBytes(current, nextLimit);
  setValue(current);

  // Account for JSON escape expansion (e.g., quotes/backslashes) if needed.
  while (current.length > 0 && measureContainerBytes() > targetBytes) {
    nextLimit = Math.max(
      0,
      utf8ByteLength(current) - Math.max(1, measureContainerBytes() - targetBytes)
    );
    current = truncateUtf8ToBytes(current, nextLimit);
    setValue(current);
  }
}

/** Builds a mutable, entry-capped, text-truncated working copy of `IntelAnalyticalLayer`. */
function initializeTruncatedAnalyticalLayer(
  layer: IntelAnalyticalLayer,
  maxText: number,
  maxEntries: number
): MutableIntelAnalyticalLayer {
  return {
    last_analytical_turn: layer.last_analytical_turn,
    strategic_intel_summary: truncateUtf8ToBytes(layer.strategic_intel_summary, maxText),
    estimated_enemy_spare_resources: truncateUtf8ToBytes(
      layer.estimated_enemy_spare_resources,
      maxText
    ),
    inferred_enemy_priorities: layer.inferred_enemy_priorities
      .slice(0, maxEntries)
      .map((item) => truncateUtf8ToBytes(item, maxText)),
    estimated_whereabouts: layer.estimated_whereabouts
      .slice(0, maxEntries)
      .map(
        (entry): EstimatedWhereaboutsEntry => ({
          entity_label: truncateUtf8ToBytes(entry.entity_label, maxText),
          estimated_region: truncateUtf8ToBytes(entry.estimated_region, maxText),
          estimated_hex: entry.estimated_hex ? { ...entry.estimated_hex } : null,
          confidence: entry.confidence,
          rationale: truncateUtf8ToBytes(entry.rationale, maxText)
        })
      ),
    sector_assessments: layer.sector_assessments
      .slice(0, maxEntries)
      .map(
        (entry): SectorAssessmentEntry => ({
          sector_id: truncateUtf8ToBytes(entry.sector_id, maxText),
          threat_level: entry.threat_level,
          strategic_importance: entry.strategic_importance,
          assessment: truncateUtf8ToBytes(entry.assessment, maxText)
        })
      ),
    sector_briefs: layer.sector_briefs
      .slice(0, maxEntries)
      .map((brief) => truncateSectorBrief(brief, maxText))
  };
}

/** Step 2: Evicts `estimated_whereabouts` sorted by confidence ascending then reverse array order. */
function evictEstimatedWhereabouts(
  mutable: MutableIntelAnalyticalLayer,
  measureBytes: () => number,
  maxBytes: number
): void {
  if (measureBytes() <= maxBytes || mutable.estimated_whereabouts.length === 0) {
    return;
  }
  const baseWhereabouts = [...mutable.estimated_whereabouts];
  const evictionOrder = baseWhereabouts
    .map((entry, originalIndex) => ({ entry, originalIndex }))
    .sort((left, right) => {
      const confidenceDiff =
        CONFIDENCE_RANK[left.entry.confidence] - CONFIDENCE_RANK[right.entry.confidence];
      if (confidenceDiff !== 0) {
        return confidenceDiff;
      }
      return right.originalIndex - left.originalIndex;
    });
  const evictedIndices = new Set<number>();
  for (let index = 0; index < evictionOrder.length && measureBytes() > maxBytes; index += 1) {
    evictedIndices.add(evictionOrder[index]!.originalIndex);
    mutable.estimated_whereabouts = baseWhereabouts.filter(
      (_entry, candidateIndex) => !evictedIndices.has(candidateIndex)
    );
  }
}

/** Step 3: Evicts `sector_assessments` sorted by `(threat_level, strategic_importance)` ASC, then reverse `sector_id`. */
function evictSectorAssessments(
  mutable: MutableIntelAnalyticalLayer,
  measureBytes: () => number,
  maxBytes: number
): void {
  if (measureBytes() <= maxBytes || mutable.sector_assessments.length === 0) {
    return;
  }
  const baseAssessments = [...mutable.sector_assessments];
  const evictionOrder = baseAssessments
    .map((entry, originalIndex) => ({ entry, originalIndex }))
    .sort((left, right) => {
      const threatDiff =
        SEVERITY_RANK[left.entry.threat_level] - SEVERITY_RANK[right.entry.threat_level];
      if (threatDiff !== 0) {
        return threatDiff;
      }
      const importanceDiff =
        SEVERITY_RANK[left.entry.strategic_importance] -
        SEVERITY_RANK[right.entry.strategic_importance];
      if (importanceDiff !== 0) {
        return importanceDiff;
      }
      return compareCodePoints(right.entry.sector_id, left.entry.sector_id);
    });
  const evictedIndices = new Set<number>();
  for (let index = 0; index < evictionOrder.length && measureBytes() > maxBytes; index += 1) {
    evictedIndices.add(evictionOrder[index]!.originalIndex);
    mutable.sector_assessments = baseAssessments.filter(
      (_entry, candidateIndex) => !evictedIndices.has(candidateIndex)
    );
  }
}

/** Step 4: Trims `sector_briefs` targets and text before dropping briefs in reverse `theater_command_id` order. */
function compactSectorBriefs(
  mutable: MutableIntelAnalyticalLayer,
  measureBytes: () => number,
  maxBytes: number
): void {
  if (measureBytes() <= maxBytes || mutable.sector_briefs.length === 0) {
    return;
  }
  const reverseBriefOrder = mutable.sector_briefs
    .map((brief, index) => ({ theaterId: brief.theater_command_id, index }))
    .sort((left, right) => compareCodePoints(right.theaterId, left.theaterId))
    .map((entry) => entry.index);

  for (const briefIndex of reverseBriefOrder) {
    const brief = mutable.sector_briefs[briefIndex]!;
    while (measureBytes() > maxBytes && brief.priority_targets.length > 0) {
      brief.priority_targets.pop();
    }
  }
  for (const briefIndex of reverseBriefOrder) {
    if (measureBytes() <= maxBytes) {
      return;
    }
    const brief = mutable.sector_briefs[briefIndex]!;
    shrinkStringToFitContainer(
      measureBytes,
      () => brief.suspected_enemy_intent,
      (next) => {
        brief.suspected_enemy_intent = next;
      },
      maxBytes
    );
  }
  for (const briefIndex of reverseBriefOrder) {
    if (measureBytes() <= maxBytes) {
      return;
    }
    const brief = mutable.sector_briefs[briefIndex]!;
    shrinkStringToFitContainer(
      measureBytes,
      () => brief.threat_summary,
      (next) => {
        brief.threat_summary = next;
      },
      maxBytes
    );
  }
  while (measureBytes() > maxBytes && mutable.sector_briefs.length > 0) {
    let highestIndex = 0;
    for (let index = 1; index < mutable.sector_briefs.length; index += 1) {
      if (
        compareCodePoints(
          mutable.sector_briefs[index]!.theater_command_id,
          mutable.sector_briefs[highestIndex]!.theater_command_id
        ) > 0
      ) {
        highestIndex = index;
      }
    }
    mutable.sector_briefs.splice(highestIndex, 1);
  }
}

/**
 * Truncates all analytical strings to `maxEntryTextBytes`, caps arrays to `maxAnalyticalEntries`,
 * and compacts `IntelAnalyticalLayer` strictly within `maxIntelAnalyticalBytes` via the locked
 * 5-step eviction cascade (`design.md` §2.3.5).
 *
 * @param layer - Input `IntelAnalyticalLayer` payload.
 * @param config - Validated compaction limits.
 * @returns Newly compacted `IntelAnalyticalLayer` fitting within `config.maxIntelAnalyticalBytes`.
 */
export function compactIntelAnalyticalLayer(
  layer: IntelAnalyticalLayer,
  config: ResolvedMemoryCompactionConfig
): IntelAnalyticalLayer {
  const mutable = initializeTruncatedAnalyticalLayer(
    layer,
    config.maxEntryTextBytes,
    config.maxAnalyticalEntries
  );
  const maxBytes = config.maxIntelAnalyticalBytes;
  const measureBytes = (): number => utf8ByteLength(JSON.stringify(mutable));

  // Step 1: Evict trailing inferred_enemy_priorities.
  while (measureBytes() > maxBytes && mutable.inferred_enemy_priorities.length > 0) {
    mutable.inferred_enemy_priorities.pop();
  }

  // Steps 2–4: Whereabouts, sector assessments, and theater sector briefs.
  evictEstimatedWhereabouts(mutable, measureBytes, maxBytes);
  evictSectorAssessments(mutable, measureBytes, maxBytes);
  compactSectorBriefs(mutable, measureBytes, maxBytes);

  // Step 5: Truncate estimated_enemy_spare_resources, then strategic_intel_summary.
  if (measureBytes() > maxBytes) {
    shrinkStringToFitContainer(
      measureBytes,
      () => mutable.estimated_enemy_spare_resources,
      (next) => {
        mutable.estimated_enemy_spare_resources = next;
      },
      maxBytes
    );
  }
  if (measureBytes() > maxBytes) {
    shrinkStringToFitContainer(
      measureBytes,
      () => mutable.strategic_intel_summary,
      (next) => {
        mutable.strategic_intel_summary = next;
      },
      maxBytes
    );
  }

  return mutable as IntelAnalyticalLayer;
}

/** Truncates all free-text fields on a mutable standing directives snapshot to `maxText` bytes. */
function truncateMutableDirectivesSnapshot(
  snapshot: MutableStandingDirectives,
  maxText: number
): void {
  snapshot.national_intent = truncateUtf8ToBytes(snapshot.national_intent, maxText);
  if (snapshot.fallback_reason !== null) {
    snapshot.fallback_reason = truncateUtf8ToBytes(snapshot.fallback_reason, maxText);
  }
  for (let index = 0; index < snapshot.theater_directives.length; index += 1) {
    const directive = snapshot.theater_directives[index]!;
    directive.objectives_summary = truncateUtf8ToBytes(directive.objectives_summary, maxText);
    directive.constraints = directive.constraints.map((constraint) =>
      truncateUtf8ToBytes(constraint, maxText)
    );
  }
}

/** Truncates note text, sorts by `(priority DESC, turn_recorded DESC, id ASC)`, and caps count. */
function normalizeMutableStrategicNotes(
  notes: readonly StrategicMemoryNote[],
  maxText: number,
  maxStrategicEntries: number
): StrategicMemoryNote[] {
  const truncated = notes.map((note) => ({
    ...note,
    topic: truncateUtf8ToBytes(note.topic, maxText),
    summary: truncateUtf8ToBytes(note.summary, maxText)
  }));
  return sortStrategicNotesByPriority(truncated).slice(0, maxStrategicEntries);
}

/** Trims `constraints` on `active_standing_directives` without touching summaries or headers. */
function trimActiveDirectivesConstraints(
  directives: MutableStandingDirectives | null,
  measureBytes: () => number,
  maxBytes: number
): void {
  if (directives === null) {
    return;
  }
  for (let index = directives.theater_directives.length - 1; index >= 0; index -= 1) {
    const entry = directives.theater_directives[index]!;
    while (measureBytes() > maxBytes && entry.constraints.length > 0) {
      entry.constraints.pop();
    }
  }
}

/** Trims non-header directive text (`objectives_summary`, `national_intent`, `fallback_reason`) preserving headers. */
function trimActiveDirectivesText(
  directives: MutableStandingDirectives | null,
  measureBytes: () => number,
  maxBytes: number
): void {
  if (directives === null) {
    return;
  }
  for (let index = directives.theater_directives.length - 1; index >= 0; index -= 1) {
    if (measureBytes() <= maxBytes) {
      return;
    }
    const entry = directives.theater_directives[index]!;
    shrinkStringToFitContainer(
      measureBytes,
      () => entry.objectives_summary,
      (next) => {
        entry.objectives_summary = next;
      },
      maxBytes
    );
  }
  if (measureBytes() > maxBytes) {
    shrinkStringToFitContainer(
      measureBytes,
      () => directives.national_intent,
      (next) => {
        directives.national_intent = next;
      },
      maxBytes
    );
  }
  if (measureBytes() > maxBytes && directives.fallback_reason !== null) {
    shrinkStringToFitContainer(
      measureBytes,
      () => directives.fallback_reason ?? "",
      (next) => {
        directives.fallback_reason = next;
      },
      maxBytes
    );
  }
}

/**
 * Compacts a `StrategicMemoryBank` strictly within `config.maxStrategicBankBytes` using
 * update-mode-aware preservation rules (`notes_only`, `directives_only`, `combined`).
 * In `combined` mode, enforces `maxEntryTextBytes` text limits, trims `directive_history` to
 * newest `maxDirectiveHistoryEntries`, and sorts/caps `strategic_notes` prior to byte eviction;
 * in all modes, sorts `strategic_notes` by `(priority DESC, turn_recorded DESC, id ASC)` before
 * any note eviction.
 *
 * @param bank - Input `StrategicMemoryBank` snapshot.
 * @param config - Validated compaction limits.
 * @param mode - Preservation mode (`"notes_only"`, `"directives_only"`, or `"combined"`).
 * @returns Newly compacted `StrategicMemoryBank` guaranteed to fit within `maxStrategicBankBytes`.
 */
export function compactStrategicMemoryBank(
  bank: StrategicMemoryBank,
  config: ResolvedMemoryCompactionConfig,
  mode: StrategicCompactionMode
): StrategicMemoryBank {
  const maxBytes = config.maxStrategicBankBytes;
  const maxText = config.maxEntryTextBytes;
  const mutable = cloneJsonValue(bank) as unknown as MutableStrategicMemoryBank;
  const measureBytes = (): number => utf8ByteLength(JSON.stringify(mutable));

  if (mode === "notes_only") {
    mutable.strategic_notes = normalizeMutableStrategicNotes(
      mutable.strategic_notes,
      maxText,
      config.maxStrategicEntries
    );
    while (measureBytes() > maxBytes && mutable.strategic_notes.length > 0) {
      mutable.strategic_notes.pop();
    }
    while (measureBytes() > maxBytes && mutable.directive_history.length > 0) {
      mutable.directive_history.shift();
    }
    if (measureBytes() > maxBytes) {
      trimActiveDirectivesConstraints(mutable.active_standing_directives, measureBytes, maxBytes);
    }
    if (measureBytes() > maxBytes) {
      trimActiveDirectivesText(mutable.active_standing_directives, measureBytes, maxBytes);
    }
  } else if (mode === "directives_only") {
    while (measureBytes() > maxBytes && mutable.directive_history.length > 0) {
      mutable.directive_history.shift();
    }
    if (measureBytes() > maxBytes) {
      trimActiveDirectivesConstraints(mutable.active_standing_directives, measureBytes, maxBytes);
    }
    if (measureBytes() > maxBytes) {
      trimActiveDirectivesText(mutable.active_standing_directives, measureBytes, maxBytes);
    }
    if (measureBytes() > maxBytes && mutable.strategic_notes.length > 0) {
      mutable.strategic_notes = sortStrategicNotesByPriority(mutable.strategic_notes);
      while (measureBytes() > maxBytes && mutable.strategic_notes.length > 0) {
        mutable.strategic_notes.pop();
      }
    }
  } else {
    if (mutable.active_standing_directives !== null) {
      truncateMutableDirectivesSnapshot(mutable.active_standing_directives, maxText);
    }
    if (mutable.directive_history.length > config.maxDirectiveHistoryEntries) {
      mutable.directive_history = mutable.directive_history.slice(
        mutable.directive_history.length - config.maxDirectiveHistoryEntries
      );
    }
    for (let index = 0; index < mutable.directive_history.length; index += 1) {
      truncateMutableDirectivesSnapshot(mutable.directive_history[index]!, maxText);
    }
    mutable.strategic_notes = normalizeMutableStrategicNotes(
      mutable.strategic_notes,
      maxText,
      config.maxStrategicEntries
    );

    while (measureBytes() > maxBytes && mutable.directive_history.length > 0) {
      mutable.directive_history.shift();
    }
    while (measureBytes() > maxBytes && mutable.strategic_notes.length > 0) {
      mutable.strategic_notes.pop();
    }
    if (measureBytes() > maxBytes) {
      trimActiveDirectivesConstraints(mutable.active_standing_directives, measureBytes, maxBytes);
    }
    if (measureBytes() > maxBytes) {
      trimActiveDirectivesText(mutable.active_standing_directives, measureBytes, maxBytes);
    }
  }

  return mutable as unknown as StrategicMemoryBank;
}
