/**
 * Dual-layer `IntelMemoryBank`, `StrategicMemoryBank`, fallback standing directive
 * synthesis, synchronous pure-TypeScript SHA-256, and `MemoryEnvelope` sealing/unsealing
 * (`design.md` §2.3.5, `G-5`, `INV-1`, `INV-4`, `INV-5`).
 */

import type {
  CommandNodeId,
  FowView,
  HexCoord,
  MajorPowerId,
  MemoryBankKind,
  MemoryEnvelope,
  NationId,
  RoleTopology,
  SideId
} from "@open-hex/protocol-types";
import {
  INTELLIGENCE_OUTPUT_ALLOWLIST,
  INTEL_MEMORY_BANK_ALLOWLIST,
  STRATEGIC_MEMORY_BANK_ALLOWLIST,
  STRATEGIC_MEMORY_UPDATE_ALLOWLIST
} from "./allowlist_tables.js";
import {
  auditAgainstAllowlist,
  auditFowView,
  auditStrategicBankNestedScopes
} from "./audit.js";
import {
  MAX_JSON_DEPTH,
  MAX_MEMORY_PAYLOAD_BYTES,
  MEMORY_SCHEMA_VERSION
} from "./constants.js";
import {
  MAX_SIGHTING_PROXIMITY_RADIUS,
  buildHexCoordSet,
  findNearestHexDistanceInSet
} from "./hex_grid.js";
import { validateAgainstJsonSchema } from "./json_schema_validator.js";
import {
  type ResolvedMemoryCompactionConfig,
  type StrategicCompactionMode,
  compactIntelAnalyticalLayer,
  compactStrategicMemoryBank,
  resolveMemoryCompactionConfig,
  sortAndCompactSightings,
  sortStrategicNotesByPriority,
  truncateTheaterDirective,
  validateIntelBankTurnOrdering,
  validateStrategicBankTurnOrdering,
  validateTheaterDirectivesStructure
} from "./memory_compaction.js";
import {
  validateAnalyticalPayloadStructure,
  validateSightingsEntriesStructure,
  validateStandingDirectivesSnapshotStructure,
  validateStrategicNotesStructure
} from "./memory_validation.js";
import {
  canonicalJsonStringify,
  cloneJsonValue,
  compareCodePoints,
  exceedsJsonDepth,
  getOwnProperty,
  hasWellFormedStringsDeep,
  isPlainObject,
  isSafeUint32,
  isValidIdentifier,
  okResult,
  singleDetailError,
  truncateUtf8ToBytes,
  utf8ByteLength
} from "./results.js";
import {
  INTEL_MEMORY_BANK_SCHEMA,
  MEMORY_ENVELOPE_SCHEMA,
  STRATEGIC_MEMORY_BANK_SCHEMA
} from "./role_schemas.js";
import { computeSha256Hex, sha256HexFromWellFormedString } from "./sha256.js";
import { isNationOnSide } from "./subtree.js";
import { resolveStaffCyclePlan, validatePowerRoleTopology } from "./topology.js";
import type {
  IntelMemoryBank,
  IntelligenceOfficeOutput,
  MemoryCompactionConfig,
  MemoryEnvelopeScope,
  PromptMemoryResult,
  SightingEntityKind,
  SightingLedgerEntry,
  StandingDirectivesSnapshot,
  StrategicMemoryBank,
  StrategicMemoryNote,
  StrategicMemoryUpdateInput,
  TheaterDirectiveEntry
} from "./types.js";

export { computeSha256Hex };

/** Deterministic fallback national intent when no prior standing directives exist (`design.md` §2.3.5). */
const FALLBACK_NATIONAL_INTENT =
  "Maintain defensive posture and preserve force integrity under fallback policy.";

/** Deterministic fallback theater directive objective summary (`design.md` §2.3.5). */
const FALLBACK_THEATER_OBJECTIVES_SUMMARY =
  "Hold current positions and defend assigned theater sector.";

/** Normalized spotted contact descriptor upserted into Layer 1 sightings. */
interface SpottedContactRecord {
  readonly entityKind: SightingEntityKind;
  readonly entityId: string;
  readonly ownerNation: NationId;
  readonly unitTypeId: string | null;
  readonly shipCount: number | null;
  readonly lastSeenHex: HexCoord;
  readonly strengthBps: number | null;
  readonly entrenchment: number | null;
}

/** Builds a default defensive `TheaterDirectiveEntry` for one active theater command node. */
function buildDefaultDefensiveDirective(theaterCommandId: string): TheaterDirectiveEntry {
  return {
    theater_command_id: theaterCommandId,
    posture_guidance: "defensive",
    priority: 3,
    objectives_summary: FALLBACK_THEATER_OBJECTIVES_SUMMARY,
    constraints: []
  };
}

/**
 * Initializes an empty `IntelMemoryBank` scoped to `(sideId, majorPowerId)` at `turn`.
 *
 * @param sideId - Lowercase protocol side identifier.
 * @param majorPowerId - Lowercase protocol major power identifier.
 * @param turn - Initial campaign turn stamp (safe `uint32`).
 * @returns Newly initialized zero-entry `IntelMemoryBank`, or `INVALID_CONFIGURATION` on
 * malformed identifiers or non-`uint32` `turn`.
 */
export function createEmptyIntelMemoryBank(
  sideId: SideId,
  majorPowerId: MajorPowerId,
  turn: number
): PromptMemoryResult<IntelMemoryBank> {
  if (!isValidIdentifier(sideId) || !isValidIdentifier(majorPowerId) || !isSafeUint32(turn)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Invalid sideId, majorPowerId, or turn supplied to createEmptyIntelMemoryBank.",
      "$",
      "INVALID_CONFIGURATION",
      "sideId and majorPowerId must match identifier patterns and turn must be a safe uint32."
    );
  }
  return okResult({
    bank_kind: "intel",
    side_id: sideId,
    major_power_id: majorPowerId,
    last_updated_turn: turn,
    last_sightings_sync_turn: turn,
    sightings: [],
    analytical: {
      last_analytical_turn: turn,
      strategic_intel_summary: "",
      estimated_enemy_spare_resources: "",
      inferred_enemy_priorities: [],
      estimated_whereabouts: [],
      sector_assessments: [],
      sector_briefs: []
    }
  });
}

/**
 * Initializes an empty `StrategicMemoryBank` scoped to `(sideId, majorPowerId)` at `turn`.
 *
 * @param sideId - Lowercase protocol side identifier.
 * @param majorPowerId - Lowercase protocol major power identifier.
 * @param turn - Initial campaign turn stamp (safe `uint32`).
 * @returns Newly initialized zero-entry `StrategicMemoryBank`, or `INVALID_CONFIGURATION` on
 * malformed identifiers or non-`uint32` `turn`.
 */
export function createEmptyStrategicMemoryBank(
  sideId: SideId,
  majorPowerId: MajorPowerId,
  turn: number
): PromptMemoryResult<StrategicMemoryBank> {
  if (!isValidIdentifier(sideId) || !isValidIdentifier(majorPowerId) || !isSafeUint32(turn)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Invalid sideId, majorPowerId, or turn supplied to createEmptyStrategicMemoryBank.",
      "$",
      "INVALID_CONFIGURATION",
      "sideId and majorPowerId must match identifier patterns and turn must be a safe uint32."
    );
  }
  return okResult({
    bank_kind: "strategic",
    side_id: sideId,
    major_power_id: majorPowerId,
    last_updated_turn: turn,
    active_standing_directives: null,
    directive_history: [],
    strategic_notes: []
  });
}

/** Computes the deterministic integer priority score for one sighting entry (`design.md` §2.3.5). */
function computeSightingPriorityScore(
  entityKind: SightingEntityKind,
  strengthBps: number | null,
  lastSeenHex: HexCoord,
  lastSeenTurn: number,
  currentTurn: number,
  friendlyHexSet: ReadonlySet<number>
): number {
  let tierWeight: number;
  switch (entityKind) {
    case "task_force":
      tierWeight = 500;
      break;
    case "field_hq":
      tierWeight = 450;
      break;
    case "ground_unit":
      tierWeight = 400 + Math.floor((strengthBps ?? 0) / 100);
      break;
    case "air_wing":
      tierWeight = 350 + Math.floor((strengthBps ?? 0) / 200);
      break;
    case "port_ship":
      tierWeight = 250 + Math.floor((strengthBps ?? 0) / 200);
      break;
  }

  const nearestDistance = findNearestHexDistanceInSet(
    lastSeenHex,
    friendlyHexSet,
    MAX_SIGHTING_PROXIMITY_RADIUS
  );
  const proximityWeight = (MAX_SIGHTING_PROXIMITY_RADIUS - Math.min(20, nearestDistance)) * 20;
  const stalenessPenalty = Math.max(0, currentTurn - lastSeenTurn) * 35;
  return Math.max(0, tierWeight + proximityWeight - stalenessPenalty);
}

/** Collects all friendly anchor hex coordinates from `fowView` for proximity ring lookups. */
function collectFriendlyAnchorHexSet(fowView: FowView): ReadonlySet<number> {
  const coords: HexCoord[] = [];
  for (const unit of Object.values(fowView.friendly_ground_units)) {
    if (unit.location.kind === "land_hex") {
      coords.push(unit.location.coord);
    }
  }
  for (const node of Object.values(fowView.friendly_command_nodes)) {
    if (node.kind.kind === "field_hq") {
      coords.push(node.kind.hex);
    }
  }
  for (const taskForce of Object.values(fowView.friendly_task_forces)) {
    coords.push(taskForce.sea_hex);
  }
  for (const airWing of Object.values(fowView.friendly_air_wings)) {
    coords.push(airWing.airfield_hex);
  }
  for (let index = 0; index < fowView.hexes.length; index += 1) {
    const hex = fowView.hexes[index]!;
    if (
      hex.owner !== null &&
      hex.owner !== undefined &&
      isNationOnSide(hex.owner, fowView.viewing_side, fowView.diplomacy)
    ) {
      coords.push(hex.coord);
    }
  }
  return buildHexCoordSet(coords);
}

/** Validates turn monotonicity and per-entry sighting structure and turn ranges for sightings synchronization. */
function validateIntelSightingsTurns(
  bank: IntelMemoryBank,
  currentTurn: number
): PromptMemoryResult<void> {
  if (
    !isSafeUint32(currentTurn) ||
    !isSafeUint32(bank.last_sightings_sync_turn) ||
    !isSafeUint32(bank.last_updated_turn) ||
    currentTurn < bank.last_sightings_sync_turn ||
    currentTurn < bank.last_updated_turn
  ) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "FowView turn regresses behind IntelMemoryBank turn watermarks.",
      "$.turn",
      "TURN_REGRESSION",
      "fowView.turn must be a safe uint32 >= last_sightings_sync_turn and >= last_updated_turn."
    );
  }

  return validateSightingsEntriesStructure(bank.sightings, currentTurn);
}

/** Audits bank, `bank_kind`, `fowView`, cross-faction alignment, and turn monotonicity for sightings sync. */
function validateIntelSightingsSyncInputs(
  bank: IntelMemoryBank,
  fowView: FowView
): PromptMemoryResult<void> {
  const bankAudit = auditAgainstAllowlist(bank, INTEL_MEMORY_BANK_ALLOWLIST, "$.intel_bank");
  if (!bankAudit.ok) {
    return bankAudit;
  }
  if (bank.bank_kind !== "intel") {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Expected an intel memory bank for sightings synchronization.",
      "$.intel_bank.bank_kind",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Memory bank bank_kind must equal intel."
    );
  }
  if (!hasWellFormedStringsDeep(bank)) {
    return singleDetailError(
      "INVALID_JSON",
      "IntelMemoryBank contains ill-formed UTF-16 strings.",
      "$",
      "ILL_FORMED_UTF16",
      "Strings in IntelMemoryBank must be well-formed UTF-16."
    );
  }

  const fowAudit = auditFowView(fowView);
  if (!fowAudit.ok) {
    return fowAudit;
  }

  const bankPowerInView = getOwnProperty(fowView.diplomacy.major_powers, bank.major_power_id);
  if (
    bank.side_id !== fowView.viewing_side ||
    bankPowerInView === undefined ||
    bankPowerInView.side_id !== fowView.viewing_side
  ) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "FowView does not match IntelMemoryBank faction scope.",
      "$.fow_view.viewing_side",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "FowView viewing_side or major power side differs from IntelMemoryBank."
    );
  }

  return validateIntelSightingsTurns(bank, fowView.turn);
}

/** Upserts one currently spotted enemy contact into `sightingsByKey`, preserving prior `first_seen_turn`. */
function upsertSpottedContact(
  sightingsByKey: Map<string, SightingLedgerEntry>,
  record: SpottedContactRecord,
  currentTurn: number
): void {
  const compositeKey = `${record.entityKind}:${record.entityId}`;
  const existing = sightingsByKey.get(compositeKey);
  const firstSeenTurn = existing !== undefined ? existing.first_seen_turn : currentTurn;
  sightingsByKey.set(compositeKey, {
    entity_kind: record.entityKind,
    entity_id: record.entityId,
    owner_nation: cloneJsonValue(record.ownerNation),
    unit_type_id: record.unitTypeId,
    ship_count: record.shipCount,
    last_seen_hex: { x: record.lastSeenHex.x, y: record.lastSeenHex.y },
    first_seen_turn: firstSeenTurn,
    last_seen_turn: currentTurn,
    strength_bps: record.strengthBps,
    entrenchment: record.entrenchment,
    priority_score: 0
  });
}

/** Upserts spotted ground units, air wings, and Field HQs from `fowView` into `sightingsByKey`. */
function upsertSpottedLandAndAirContacts(
  sightingsByKey: Map<string, SightingLedgerEntry>,
  fowView: FowView
): void {
  for (const unit of Object.values(fowView.spotted_ground_units)) {
    upsertSpottedContact(
      sightingsByKey,
      {
        entityKind: "ground_unit",
        entityId: unit.unit_id,
        ownerNation: unit.owner_nation,
        unitTypeId: unit.unit_type_id,
        shipCount: null,
        lastSeenHex: unit.hex,
        strengthBps: unit.strength_bps,
        entrenchment: unit.entrenchment
      },
      fowView.turn
    );
  }
  for (const airWing of Object.values(fowView.spotted_air_wings)) {
    upsertSpottedContact(
      sightingsByKey,
      {
        entityKind: "air_wing",
        entityId: airWing.air_wing_id,
        ownerNation: airWing.owner_nation,
        unitTypeId: airWing.unit_type_id,
        shipCount: null,
        lastSeenHex: airWing.airfield_hex,
        strengthBps: airWing.strength_bps,
        entrenchment: null
      },
      fowView.turn
    );
  }
  for (const fieldHq of Object.values(fowView.spotted_field_hqs)) {
    upsertSpottedContact(
      sightingsByKey,
      {
        entityKind: "field_hq",
        entityId: fieldHq.command_node_id,
        ownerNation: { kind: "major", id: fieldHq.major_power_id },
        unitTypeId: null,
        shipCount: null,
        lastSeenHex: fieldHq.hex,
        strengthBps: null,
        entrenchment: null
      },
      fowView.turn
    );
  }
}

/** Upserts spotted naval task forces and docked port ships from `fowView` into `sightingsByKey`. */
function upsertSpottedNavalContacts(
  sightingsByKey: Map<string, SightingLedgerEntry>,
  fowView: FowView
): void {
  for (const taskForce of Object.values(fowView.spotted_task_forces)) {
    upsertSpottedContact(
      sightingsByKey,
      {
        entityKind: "task_force",
        entityId: taskForce.task_force_id,
        ownerNation: taskForce.owner_nation,
        unitTypeId: null,
        shipCount: taskForce.ship_count,
        lastSeenHex: taskForce.sea_hex,
        strengthBps: null,
        entrenchment: null
      },
      fowView.turn
    );
  }
  for (const portShip of Object.values(fowView.spotted_port_ships)) {
    upsertSpottedContact(
      sightingsByKey,
      {
        entityKind: "port_ship",
        entityId: portShip.ship_id,
        ownerNation: portShip.owner_nation,
        unitTypeId: portShip.unit_type_id,
        shipCount: null,
        lastSeenHex: portShip.port_hex,
        strengthBps: portShip.hp_bps,
        entrenchment: null
      },
      fowView.turn
    );
  }
}

/** Upserts all five spotted enemy entity collections from `fowView` into `sightingsByKey`. */
function upsertAllSpottedContactsFromFowView(
  sightingsByKey: Map<string, SightingLedgerEntry>,
  fowView: FowView
): void {
  upsertSpottedLandAndAirContacts(sightingsByKey, fowView);
  upsertSpottedNavalContacts(sightingsByKey, fowView);
}

/**
 * Synchronizes Layer 1 (`sightings`) of an `IntelMemoryBank` deterministically from a committed
 * `FowView`, pruning stale sightings, computing composite priority scores, and compacting
 * strictly within `maxIntelSightingsBytes` without mutating Layer 2 (`analytical`).
 *
 * @param bank - Existing `IntelMemoryBank` for the active major power.
 * @param fowView - Audited committed `FowView` for the current turn.
 * @param config - Optional `MemoryCompactionConfig` limits.
 * @returns Updated immutable `IntelMemoryBank` on success, or `INVALID_CONFIGURATION`,
 * `TAINTED_GROUND_TRUTH_FIELD`, `INVALID_JSON`, `CROSS_FACTION_ISOLATION_VIOLATION`, or
 * `SCHEMA_VALIDATION_FAILED` on failure.
 */
export function syncIntelSightingsFromFowView(
  bank: IntelMemoryBank,
  fowView: FowView,
  config?: MemoryCompactionConfig
): PromptMemoryResult<IntelMemoryBank> {
  const configResult = resolveMemoryCompactionConfig(config);
  if (!configResult.ok) {
    return configResult;
  }

  const inputCheck = validateIntelSightingsSyncInputs(bank, fowView);
  if (!inputCheck.ok) {
    return inputCheck;
  }

  const friendlyHexSet = collectFriendlyAnchorHexSet(fowView);
  const sightingsByKey = new Map<string, SightingLedgerEntry>();
  for (let index = 0; index < bank.sightings.length; index += 1) {
    const entry = bank.sightings[index]!;
    sightingsByKey.set(`${entry.entity_kind}:${entry.entity_id}`, entry);
  }

  upsertAllSpottedContactsFromFowView(sightingsByKey, fowView);

  const survivingEntries: SightingLedgerEntry[] = [];
  for (const entry of sightingsByKey.values()) {
    if (fowView.turn - entry.last_seen_turn > configResult.value.maxSightingStalenessTurns) {
      continue;
    }
    const priorityScore = computeSightingPriorityScore(
      entry.entity_kind,
      entry.strength_bps,
      entry.last_seen_hex,
      entry.last_seen_turn,
      fowView.turn,
      friendlyHexSet
    );
    survivingEntries.push({
      ...entry,
      priority_score: priorityScore
    });
  }

  const compactedSightings = sortAndCompactSightings(
    survivingEntries,
    configResult.value.maxSightingEntries,
    configResult.value.maxIntelSightingsBytes
  );

  return okResult({
    bank_kind: "intel",
    side_id: bank.side_id,
    major_power_id: bank.major_power_id,
    last_updated_turn: Math.max(bank.last_updated_turn, fowView.turn),
    last_sightings_sync_turn: fowView.turn,
    sightings: compactedSightings,
    analytical: cloneJsonValue(bank.analytical)
  });
}

/** Audits `IntelMemoryBank`, `IntelligenceOfficeOutput`, scope parity, and turn monotonicity. */
function validateAnalyticalUpdateInputs(
  bank: IntelMemoryBank,
  output: IntelligenceOfficeOutput
): PromptMemoryResult<void> {
  const bankAudit = auditAgainstAllowlist(bank, INTEL_MEMORY_BANK_ALLOWLIST, "$.intel_bank");
  if (!bankAudit.ok) {
    return bankAudit;
  }
  if (bank.bank_kind !== "intel") {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Expected an intel memory bank for analytical update.",
      "$.intel_bank.bank_kind",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Memory bank bank_kind must equal intel."
    );
  }
  const outputAudit = auditAgainstAllowlist(
    output,
    INTELLIGENCE_OUTPUT_ALLOWLIST,
    "$.intelligence_output"
  );
  if (!outputAudit.ok) {
    return outputAudit;
  }

  if (!hasWellFormedStringsDeep(bank) || !hasWellFormedStringsDeep(output)) {
    return singleDetailError(
      "INVALID_JSON",
      "Analytical memory update contains ill-formed UTF-16 strings.",
      "$",
      "ILL_FORMED_UTF16",
      "Strings in IntelMemoryBank and IntelligenceOfficeOutput must be well-formed UTF-16."
    );
  }

  if (output.side_id !== bank.side_id || output.major_power_id !== bank.major_power_id) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "IntelligenceOfficeOutput scope does not match IntelMemoryBank.",
      "$.intelligence_output",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Output side_id or major_power_id differs from IntelMemoryBank."
    );
  }

  if (
    !isSafeUint32(output.turn) ||
    !isSafeUint32(bank.last_updated_turn) ||
    !isSafeUint32(bank.analytical.last_analytical_turn) ||
    output.turn < bank.last_updated_turn ||
    output.turn < bank.analytical.last_analytical_turn
  ) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "IntelligenceOfficeOutput turn regresses behind IntelMemoryBank watermarks.",
      "$.intelligence_output.turn",
      "TURN_REGRESSION",
      "output.turn must be a safe uint32 >= bank.last_updated_turn and >= analytical.last_analytical_turn."
    );
  }

  return validateAnalyticalPayloadStructure(output, "$.intelligence_output");
}

/**
 * Applies a validated `IntelligenceOfficeOutput` to Layer 2 (`analytical`) of an `IntelMemoryBank`
 * without mutating or evicting Layer 1 (`sightings`), compacting strictly within
 * `maxIntelAnalyticalBytes` via the locked 5-step eviction cascade.
 *
 * @param bank - Existing `IntelMemoryBank` for the target major power.
 * @param output - Parsed `IntelligenceOfficeOutput` for the current turn.
 * @param config - Optional `MemoryCompactionConfig` limits.
 * @returns Updated immutable `IntelMemoryBank` on success, or `INVALID_CONFIGURATION`,
 * `TAINTED_GROUND_TRUTH_FIELD`, `INVALID_JSON`, `CROSS_FACTION_ISOLATION_VIOLATION`, or
 * `SCHEMA_VALIDATION_FAILED` on failure.
 */
export function applyIntelligenceAnalyticalUpdate(
  bank: IntelMemoryBank,
  output: IntelligenceOfficeOutput,
  config?: MemoryCompactionConfig
): PromptMemoryResult<IntelMemoryBank> {
  const configResult = resolveMemoryCompactionConfig(config);
  if (!configResult.ok) {
    return configResult;
  }

  const inputCheck = validateAnalyticalUpdateInputs(bank, output);
  if (!inputCheck.ok) {
    return inputCheck;
  }

  const compactedAnalytical = compactIntelAnalyticalLayer(
    {
      last_analytical_turn: output.turn,
      strategic_intel_summary: output.strategic_intel_summary,
      estimated_enemy_spare_resources: output.estimated_enemy_spare_resources,
      inferred_enemy_priorities: output.inferred_enemy_priorities,
      estimated_whereabouts: output.estimated_whereabouts,
      sector_assessments: output.sector_assessments,
      sector_briefs: output.sector_briefs
    },
    configResult.value
  );

  return okResult({
    bank_kind: "intel",
    side_id: bank.side_id,
    major_power_id: bank.major_power_id,
    last_updated_turn: Math.max(bank.last_updated_turn, output.turn),
    last_sightings_sync_turn: bank.last_sightings_sync_turn,
    sightings: cloneJsonValue(bank.sightings),
    analytical: compactedAnalytical
  });
}

/** Validates directive exclusivity and optional `roleTopology` active theaters for a strategic update. */
function validateStrategicUpdateRoleTopology(
  bank: StrategicMemoryBank,
  update: StrategicMemoryUpdateInput
): PromptMemoryResult<{ readonly activeTheaterIds: readonly CommandNodeId[] | null }> {
  if (
    update.standingDirectives !== undefined &&
    update.highCommandDirectives !== undefined
  ) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "standingDirectives and highCommandDirectives are mutually exclusive.",
      "$.update",
      "MUTUALLY_EXCLUSIVE_DIRECTIVES",
      "Supply at most one of standingDirectives or highCommandDirectives."
    );
  }
  if (update.highCommandDirectives !== undefined && update.roleTopology === undefined) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "highCommandDirectives requires roleTopology for active theater reconciliation.",
      "$.update.roleTopology",
      "MISSING_ROLE_TOPOLOGY",
      "Supply roleTopology when reconciling highCommandDirectives."
    );
  }

  if (update.roleTopology === undefined) {
    return okResult({ activeTheaterIds: null });
  }

  const planResult = resolveStaffCyclePlan(update.roleTopology, bank.major_power_id);
  if (!planResult.ok) {
    return planResult;
  }
  const powerTopology = update.roleTopology.major_powers[bank.major_power_id]!;
  if (powerTopology.side_id !== bank.side_id) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Supplied roleTopology power side_id disagrees with StrategicMemoryBank.",
      "$.update.roleTopology",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "roleTopology side_id does not match StrategicMemoryBank.side_id."
    );
  }
  const powerCheck = validatePowerRoleTopology(powerTopology);
  if (!powerCheck.ok) {
    return powerCheck;
  }
  return okResult({ activeTheaterIds: powerCheck.value.activeTheaterIds });
}

/** Audits `StrategicMemoryBank` allowlist conformance, `bank_kind === "strategic"`, and UTF-16 strings. */
function auditStrategicMemoryBankBase(bank: StrategicMemoryBank): PromptMemoryResult<void> {
  const bankAudit = auditAgainstAllowlist(
    bank,
    STRATEGIC_MEMORY_BANK_ALLOWLIST,
    "$.strategic_bank"
  );
  if (!bankAudit.ok) {
    return bankAudit;
  }
  if (bank.bank_kind !== "strategic") {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Expected a strategic memory bank.",
      "$.strategic_bank.bank_kind",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Memory bank bank_kind must equal strategic."
    );
  }
  if (!hasWellFormedStringsDeep(bank)) {
    return singleDetailError(
      "INVALID_JSON",
      "StrategicMemoryBank contains ill-formed UTF-16 strings.",
      "$.strategic_bank",
      "ILL_FORMED_UTF16",
      "Strings in StrategicMemoryBank must be well-formed UTF-16."
    );
  }
  return okResult(undefined);
}

/** Validates pre-existing active directives, history snapshots, and notes on a `StrategicMemoryBank`. */
function validateExistingStrategicBankEntries(
  bank: StrategicMemoryBank
): PromptMemoryResult<void> {
  if (bank.active_standing_directives !== null) {
    const preExistingCheck = validateStandingDirectivesSnapshotStructure(
      bank.active_standing_directives,
      "$.strategic_bank.active_standing_directives"
    );
    if (!preExistingCheck.ok) {
      return preExistingCheck;
    }
  }

  for (let index = 0; index < bank.directive_history.length; index += 1) {
    const archivedCheck = validateStandingDirectivesSnapshotStructure(
      bank.directive_history[index]!,
      `$.strategic_bank.directive_history[${index}]`
    );
    if (!archivedCheck.ok) {
      return archivedCheck;
    }
  }

  return validateStrategicNotesStructure(
    bank.strategic_notes,
    "$.strategic_bank.strategic_notes"
  );
}

/** Audits bank, update payload, nested scopes, turn monotonicity, and optional `roleTopology`. */
function validateStrategicUpdatePreconditions(
  bank: StrategicMemoryBank,
  update: StrategicMemoryUpdateInput
): PromptMemoryResult<{ readonly activeTheaterIds: readonly CommandNodeId[] | null }> {
  const bankBaseCheck = auditStrategicMemoryBankBase(bank);
  if (!bankBaseCheck.ok) {
    return bankBaseCheck;
  }
  const updateAudit = auditAgainstAllowlist(
    update,
    STRATEGIC_MEMORY_UPDATE_ALLOWLIST,
    "$.update"
  );
  if (!updateAudit.ok) {
    return updateAudit;
  }
  if (!hasWellFormedStringsDeep(update)) {
    return singleDetailError(
      "INVALID_JSON",
      "Strategic memory update contains ill-formed UTF-16 strings.",
      "$",
      "ILL_FORMED_UTF16",
      "All strings in StrategicMemoryUpdateInput must be well-formed UTF-16."
    );
  }

  if (update.side_id !== bank.side_id || update.major_power_id !== bank.major_power_id) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "StrategicMemoryUpdateInput scope does not match StrategicMemoryBank.",
      "$.update",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Update side_id or major_power_id differs from StrategicMemoryBank."
    );
  }

  const nestedScopeCheck = auditStrategicBankNestedScopes(
    bank,
    "CROSS_FACTION_ISOLATION_VIOLATION"
  );
  if (!nestedScopeCheck.ok) {
    return nestedScopeCheck;
  }

  const existingEntriesCheck = validateExistingStrategicBankEntries(bank);
  if (!existingEntriesCheck.ok) {
    return existingEntriesCheck;
  }

  if (
    !isSafeUint32(update.turn) ||
    !isSafeUint32(bank.last_updated_turn) ||
    update.turn < bank.last_updated_turn
  ) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "Strategic memory update turn regresses behind bank.last_updated_turn.",
      "$.update.turn",
      "TURN_REGRESSION",
      "update.turn must be a safe uint32 >= bank.last_updated_turn."
    );
  }

  return validateStrategicUpdateRoleTopology(bank, update);
}

/** Validates, truncates, and sorts a direct `StandingDirectivesSnapshot` update. */
function buildFromStandingDirectivesSnapshot(
  bank: StrategicMemoryBank,
  incoming: StandingDirectivesSnapshot,
  turn: number,
  maxText: number
): PromptMemoryResult<StandingDirectivesSnapshot> {
  if (incoming.side_id !== bank.side_id || incoming.major_power_id !== bank.major_power_id) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Incoming standingDirectives scope does not match StrategicMemoryBank.",
      "$.update.standingDirectives",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "standingDirectives side_id or major_power_id disagrees with bank."
    );
  }
  if (incoming.turn !== turn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "Incoming standingDirectives turn does not match update.turn.",
      "$.update.standingDirectives.turn",
      "TURN_MISMATCH",
      "standingDirectives.turn must equal update.turn."
    );
  }
  const structureCheck = validateStandingDirectivesSnapshotStructure(
    incoming,
    "$.update.standingDirectives"
  );
  if (!structureCheck.ok) {
    return structureCheck;
  }
  const sortedDirectives = [...incoming.theater_directives]
    .map((entry) => truncateTheaterDirective(entry, maxText))
    .sort((left, right) =>
      compareCodePoints(left.theater_command_id, right.theater_command_id)
    );
  return okResult({
    side_id: incoming.side_id,
    major_power_id: incoming.major_power_id,
    turn: incoming.turn,
    source: incoming.source,
    fallback_reason:
      incoming.fallback_reason === null
        ? null
        : truncateUtf8ToBytes(incoming.fallback_reason, maxText),
    national_intent: truncateUtf8ToBytes(incoming.national_intent, maxText),
    theater_directives: sortedDirectives
  });
}

/** Reconciles incoming `highCommandDirectives` against active scenario theaters with truncated defaults. */
function reconcileHighCommandDirectives(
  bank: StrategicMemoryBank,
  incoming: NonNullable<StrategicMemoryUpdateInput["highCommandDirectives"]>,
  turn: number,
  activeTheaterIds: readonly CommandNodeId[],
  maxText: number
): PromptMemoryResult<StandingDirectivesSnapshot> {
  if (typeof incoming.national_intent !== "string") {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "highCommandDirectives national_intent must be a string.",
      "$.update.highCommandDirectives.national_intent",
      "INVALID_NATIONAL_INTENT",
      "Expected a string for highCommandDirectives.national_intent."
    );
  }
  const structureCheck = validateTheaterDirectivesStructure(
    incoming.theater_directives,
    "$.update.highCommandDirectives.theater_directives"
  );
  if (!structureCheck.ok) {
    return structureCheck;
  }

  const activeTheaterSet = new Set<string>(activeTheaterIds);
  const incomingByTheater = new Map<string, TheaterDirectiveEntry>();
  for (let index = 0; index < incoming.theater_directives.length; index += 1) {
    const entry = incoming.theater_directives[index]!;
    if (!activeTheaterSet.has(entry.theater_command_id)) {
      return singleDetailError(
        "UNKNOWN_ROLE_OR_POWER",
        "highCommandDirectives references an unknown or foreign theater command node.",
        `$.update.highCommandDirectives.theater_directives[${index}].theater_command_id`,
        "UNKNOWN_ROLE_OR_POWER",
        "Theater directive must target an active TheaterBranchCommand in roleTopology."
      );
    }
    incomingByTheater.set(entry.theater_command_id, truncateTheaterDirective(entry, maxText));
  }

  const priorByTheater = new Map<string, TheaterDirectiveEntry>();
  if (bank.active_standing_directives !== null) {
    for (const priorEntry of bank.active_standing_directives.theater_directives) {
      priorByTheater.set(priorEntry.theater_command_id, priorEntry);
    }
  }

  const reconciledDirectives = activeTheaterIds.map((theaterId) => {
    const incomingDirective = incomingByTheater.get(theaterId);
    if (incomingDirective !== undefined) {
      return incomingDirective;
    }
    const priorDirective = priorByTheater.get(theaterId);
    return priorDirective !== undefined
      ? truncateTheaterDirective(priorDirective, maxText)
      : truncateTheaterDirective(buildDefaultDefensiveDirective(theaterId), maxText);
  });

  return okResult({
    side_id: bank.side_id,
    major_power_id: bank.major_power_id,
    turn,
    source: "high_command",
    fallback_reason: null,
    national_intent: truncateUtf8ToBytes(incoming.national_intent, maxText),
    theater_directives: reconciledDirectives
  });
}

/** Reconciles an incoming `standingDirectives` snapshot or `highCommandDirectives` against active theaters. */
function buildUpdatedActiveDirectives(
  bank: StrategicMemoryBank,
  update: StrategicMemoryUpdateInput,
  activeTheaterIds: readonly CommandNodeId[] | null,
  maxText: number
): PromptMemoryResult<StandingDirectivesSnapshot> {
  if (update.standingDirectives !== undefined) {
    return buildFromStandingDirectivesSnapshot(bank, update.standingDirectives, update.turn, maxText);
  }
  return reconcileHighCommandDirectives(
    bank,
    update.highCommandDirectives!,
    update.turn,
    activeTheaterIds!,
    maxText
  );
}

/** Truncates, derives post-truncation SHA-256 note IDs, deduplicates, and sorts strategic notes. */
function mergeUpdatedStrategicNotes(
  existingNotes: readonly StrategicMemoryNote[],
  incomingNotes: NonNullable<StrategicMemoryUpdateInput["strategicNotes"]>,
  turn: number,
  config: ResolvedMemoryCompactionConfig
): PromptMemoryResult<StrategicMemoryNote[]> {
  const maxText = config.maxEntryTextBytes;
  const notesById = new Map<string, StrategicMemoryNote>();
  for (let index = 0; index < existingNotes.length; index += 1) {
    const existing = cloneJsonValue(existingNotes[index]!);
    notesById.set(existing.id, existing);
  }

  for (let index = 0; index < incomingNotes.length; index += 1) {
    const item = incomingNotes[index]!;
    if (
      (item.author_archetype !== "civilian_leadership" &&
        item.author_archetype !== "high_command") ||
      !isPlainObject(item.note) ||
      typeof item.note.topic !== "string" ||
      typeof item.note.summary !== "string" ||
      !Number.isInteger(item.note.priority) ||
      item.note.priority < 1 ||
      item.note.priority > 5
    ) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "Strategic memory note entry is malformed or has priority outside 1..=5.",
        `$.update.strategicNotes[${index}]`,
        "INVALID_STRATEGIC_NOTE",
        "Note must have a strategic author_archetype, string topic/summary, and integer priority 1..=5."
      );
    }
    const truncatedTopic = truncateUtf8ToBytes(item.note.topic, maxText);
    const truncatedSummary = truncateUtf8ToBytes(item.note.summary, maxText);
    const digestPrefix = sha256HexFromWellFormedString(
      `${truncatedTopic}\0${truncatedSummary}`
    ).slice(0, 12);
    const derivedId = `t${turn}_${item.author_archetype}_${digestPrefix}`;
    const candidateNote: StrategicMemoryNote = {
      id: derivedId,
      turn_recorded: turn,
      author_archetype: item.author_archetype,
      topic: truncatedTopic,
      priority: item.note.priority,
      summary: truncatedSummary
    };

    const existing = notesById.get(derivedId);
    if (
      existing === undefined ||
      candidateNote.priority > existing.priority ||
      (candidateNote.priority === existing.priority &&
        candidateNote.turn_recorded > existing.turn_recorded)
    ) {
      notesById.set(derivedId, candidateNote);
    }
  }

  return okResult(
    sortStrategicNotesByPriority([...notesById.values()]).slice(0, config.maxStrategicEntries)
  );
}

/** Clones directive history, archiving prior active directives and trimming to newest `maxHistory`. */
function advanceDirectiveHistory(
  bank: StrategicMemoryBank,
  hasDirectivesUpdate: boolean,
  maxHistory: number
): StandingDirectivesSnapshot[] {
  const history = bank.directive_history.map((entry) => cloneJsonValue(entry));
  if (!hasDirectivesUpdate) {
    return history;
  }
  if (bank.active_standing_directives !== null) {
    history.push(cloneJsonValue(bank.active_standing_directives));
  }
  return history.length > maxHistory ? history.slice(history.length - maxHistory) : history;
}

/** Resolves the strategic compaction mode from whether directives and/or notes were updated. */
function resolveStrategicCompactionMode(
  hasDirectivesUpdate: boolean,
  hasNotesUpdate: boolean
): StrategicCompactionMode {
  if (hasDirectivesUpdate && hasNotesUpdate) {
    return "combined";
  }
  if (hasDirectivesUpdate) {
    return "directives_only";
  }
  return "notes_only";
}

/**
 * Applies standing directives and/or strategic memory notes to a `StrategicMemoryBank` using
 * update-mode-aware, guaranteed-terminating UTF-8 byte compaction and deterministic post-truncation
 * SHA-256 note IDs.
 *
 * @param bank - Existing `StrategicMemoryBank` for the target major power.
 * @param update - Standing directives and/or strategic note additions for the current turn.
 * @param config - Optional `MemoryCompactionConfig` limits.
 * @returns Compacted immutable `StrategicMemoryBank` on success, or `INVALID_CONFIGURATION`,
 * `TAINTED_GROUND_TRUTH_FIELD`, `INVALID_JSON`, `CROSS_FACTION_ISOLATION_VIOLATION`,
 * `UNKNOWN_ROLE_OR_POWER`, `INVALID_STAFF_STAGE`, or `SCHEMA_VALIDATION_FAILED` on failure.
 */
export function applyStrategicMemoryUpdate(
  bank: StrategicMemoryBank,
  update: StrategicMemoryUpdateInput,
  config?: MemoryCompactionConfig
): PromptMemoryResult<StrategicMemoryBank> {
  const configResult = resolveMemoryCompactionConfig(config);
  if (!configResult.ok) {
    return configResult;
  }
  const preconditionResult = validateStrategicUpdatePreconditions(bank, update);
  if (!preconditionResult.ok) {
    return preconditionResult;
  }

  const hasDirectivesUpdate =
    update.standingDirectives !== undefined || update.highCommandDirectives !== undefined;
  const hasNotesUpdate =
    update.strategicNotes !== undefined && update.strategicNotes.length > 0;

  let nextActiveDirectives: StandingDirectivesSnapshot | null = bank.active_standing_directives
    ? cloneJsonValue(bank.active_standing_directives)
    : null;
  if (hasDirectivesUpdate) {
    const updatedDirectives = buildUpdatedActiveDirectives(
      bank,
      update,
      preconditionResult.value.activeTheaterIds,
      configResult.value.maxEntryTextBytes
    );
    if (!updatedDirectives.ok) {
      return updatedDirectives;
    }
    nextActiveDirectives = updatedDirectives.value;
  }

  let nextStrategicNotes: StrategicMemoryNote[] = bank.strategic_notes.map((note) =>
    cloneJsonValue(note)
  );
  if (hasNotesUpdate) {
    const mergedNotes = mergeUpdatedStrategicNotes(
      bank.strategic_notes,
      update.strategicNotes!,
      update.turn,
      configResult.value
    );
    if (!mergedNotes.ok) {
      return mergedNotes;
    }
    nextStrategicNotes = mergedNotes.value;
  }

  return okResult(
    compactStrategicMemoryBank(
      {
        bank_kind: "strategic",
        side_id: bank.side_id,
        major_power_id: bank.major_power_id,
        last_updated_turn: Math.max(bank.last_updated_turn, update.turn),
        active_standing_directives: nextActiveDirectives,
        directive_history: advanceDirectiveHistory(
          bank,
          hasDirectivesUpdate,
          configResult.value.maxDirectiveHistoryEntries
        ),
        strategic_notes: nextStrategicNotes
      },
      configResult.value,
      resolveStrategicCompactionMode(hasDirectivesUpdate, hasNotesUpdate)
    )
  );
}

/** Validates all inputs and resolves active scenario theaters for fallback standing directive synthesis. */
function validateFallbackSynthesisInputs(
  strategicBank: StrategicMemoryBank,
  fowView: FowView,
  roleTopology: RoleTopology,
  majorPowerId: MajorPowerId,
  fallbackReason: string
): PromptMemoryResult<{ readonly activeTheaterIds: readonly CommandNodeId[] }> {
  if (typeof fallbackReason !== "string" || !fallbackReason.isWellFormed()) {
    return singleDetailError(
      "INVALID_JSON",
      "fallbackReason is not a well-formed UTF-16 string.",
      "$.fallbackReason",
      "ILL_FORMED_UTF16",
      "fallbackReason must be a well-formed UTF-16 string."
    );
  }

  const bankBaseCheck = auditStrategicMemoryBankBase(strategicBank);
  if (!bankBaseCheck.ok) {
    return bankBaseCheck;
  }
  const fowAudit = auditFowView(fowView);
  if (!fowAudit.ok) {
    return fowAudit;
  }

  const planResult = resolveStaffCyclePlan(roleTopology, majorPowerId);
  if (!planResult.ok) {
    return planResult;
  }
  const powerTopology = roleTopology.major_powers[majorPowerId]!;
  const powerCheck = validatePowerRoleTopology(powerTopology);
  if (!powerCheck.ok) {
    return powerCheck;
  }

  const viewPowerEntry = getOwnProperty(fowView.diplomacy.major_powers, majorPowerId);
  if (
    powerTopology.side_id !== strategicBank.side_id ||
    strategicBank.major_power_id !== majorPowerId ||
    fowView.viewing_side !== strategicBank.side_id ||
    viewPowerEntry === undefined ||
    viewPowerEntry.side_id !== fowView.viewing_side
  ) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Fallback directive inputs disagree on faction side or major power scope.",
      "$",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "strategicBank, fowView diplomacy, and roleTopology must share the same side_id and majorPowerId."
    );
  }

  const nestedScopeCheck = auditStrategicBankNestedScopes(
    strategicBank,
    "CROSS_FACTION_ISOLATION_VIOLATION"
  );
  if (!nestedScopeCheck.ok) {
    return nestedScopeCheck;
  }

  return okResult({ activeTheaterIds: powerCheck.value.activeTheaterIds });
}

/** Validates prior active directives and reconciles them against current `activeTheaterIds`. */
function buildCarriedForwardDirectives(
  priorActive: StandingDirectivesSnapshot,
  activeTheaterIds: readonly CommandNodeId[],
  sideId: SideId,
  majorPowerId: MajorPowerId,
  turn: number,
  fallbackReason: string
): PromptMemoryResult<StandingDirectivesSnapshot> {
  const priorStructureCheck = validateStandingDirectivesSnapshotStructure(
    priorActive,
    "$.strategic_bank.active_standing_directives"
  );
  if (!priorStructureCheck.ok) {
    return priorStructureCheck;
  }

  const priorByTheater = new Map<string, TheaterDirectiveEntry>();
  for (const entry of priorActive.theater_directives) {
    priorByTheater.set(entry.theater_command_id, entry);
  }
  const carriedDirectives = activeTheaterIds.map((theaterId) => {
    const priorEntry = priorByTheater.get(theaterId);
    return priorEntry !== undefined
      ? cloneJsonValue(priorEntry)
      : buildDefaultDefensiveDirective(theaterId);
  });
  return okResult({
    side_id: sideId,
    major_power_id: majorPowerId,
    turn,
    source: "carried_forward",
    fallback_reason: fallbackReason,
    national_intent: priorActive.national_intent,
    theater_directives: carriedDirectives
  });
}

/**
 * Carries forward active standing directives (reconciled against current `roleTopology` theaters)
 * or synthesizes deterministic defensive fallback directives when no prior directives exist.
 *
 * @param strategicBank - Existing `StrategicMemoryBank` scoped to `majorPowerId`.
 * @param fowView - Audited current-turn `FowView` for the viewing side.
 * @param roleTopology - Active scenario `RoleTopology` defining current theaters.
 * @param majorPowerId - Target major power identifier.
 * @param fallbackReason - Well-formed UTF-16 explanation string attached to the synthesized snapshot.
 * @returns `StandingDirectivesSnapshot` on success, or `INVALID_JSON`, `TAINTED_GROUND_TRUTH_FIELD`,
 * `CROSS_FACTION_ISOLATION_VIOLATION`, `UNKNOWN_ROLE_OR_POWER`, `INVALID_STAFF_STAGE`, or
 * `SCHEMA_VALIDATION_FAILED` on failure.
 */
export function synthesizeFallbackStandingDirectives(
  strategicBank: StrategicMemoryBank,
  fowView: FowView,
  roleTopology: RoleTopology,
  majorPowerId: MajorPowerId,
  fallbackReason: string
): PromptMemoryResult<StandingDirectivesSnapshot> {
  const inputCheck = validateFallbackSynthesisInputs(
    strategicBank,
    fowView,
    roleTopology,
    majorPowerId,
    fallbackReason
  );
  if (!inputCheck.ok) {
    return inputCheck;
  }

  const activeTheaterIds = inputCheck.value.activeTheaterIds;
  const priorActive = strategicBank.active_standing_directives;
  if (priorActive !== null) {
    return buildCarriedForwardDirectives(
      priorActive,
      activeTheaterIds,
      strategicBank.side_id,
      majorPowerId,
      fowView.turn,
      fallbackReason
    );
  }

  return okResult({
    side_id: strategicBank.side_id,
    major_power_id: majorPowerId,
    turn: fowView.turn,
    source: "fallback_synthesized",
    fallback_reason: fallbackReason,
    national_intent: FALLBACK_NATIONAL_INTENT,
    theater_directives: activeTheaterIds.map((theaterId) =>
      buildDefaultDefensiveDirective(theaterId)
    )
  });
}

/** Validates a memory bank's allowlist, UTF-16 strings, schema, turn order, and nested scopes pre-seal. */
function validateBankForSealing(
  bank: IntelMemoryBank | StrategicMemoryBank,
  turnUpdated: number
): PromptMemoryResult<void> {
  if (!isPlainObject(bank) || (bank.bank_kind !== "intel" && bank.bank_kind !== "strategic")) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "Memory bank must declare bank_kind intel or strategic.",
      "$",
      "INVALID_BANK_KIND",
      "Expected a valid IntelMemoryBank or StrategicMemoryBank object."
    );
  }

  const allowlistNode =
    bank.bank_kind === "intel"
      ? INTEL_MEMORY_BANK_ALLOWLIST
      : STRATEGIC_MEMORY_BANK_ALLOWLIST;
  const allowlistAudit = auditAgainstAllowlist(bank, allowlistNode, "$.bank");
  if (!allowlistAudit.ok) {
    return allowlistAudit;
  }

  if (!hasWellFormedStringsDeep(bank)) {
    return singleDetailError(
      "INVALID_JSON",
      "Memory bank contains ill-formed UTF-16 strings.",
      "$",
      "ILL_FORMED_UTF16",
      "All strings inside the memory bank must be well-formed UTF-16."
    );
  }

  const bankSchema =
    bank.bank_kind === "intel" ? INTEL_MEMORY_BANK_SCHEMA : STRATEGIC_MEMORY_BANK_SCHEMA;
  const schemaCheck = validateAgainstJsonSchema(bankSchema, bank);
  if (!schemaCheck.ok) {
    return schemaCheck;
  }

  if (bank.bank_kind === "intel") {
    const orderCheck = validateIntelBankTurnOrdering(bank);
    if (!orderCheck.ok) {
      return orderCheck;
    }
  } else {
    const orderCheck = validateStrategicBankTurnOrdering(bank);
    if (!orderCheck.ok) {
      return orderCheck;
    }
    const nestedScopeCheck = auditStrategicBankNestedScopes(bank, "MEMORY_SCOPE_MISMATCH");
    if (!nestedScopeCheck.ok) {
      return nestedScopeCheck;
    }
  }

  if (turnUpdated < bank.last_updated_turn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "turnUpdated regresses behind bank.last_updated_turn.",
      "$.turnUpdated",
      "TURN_REGRESSION",
      "turnUpdated must be >= bank.last_updated_turn."
    );
  }

  return okResult(undefined);
}

/** Compacts an intel or strategic memory bank at `turnUpdated` and returns its configured byte cap. */
function compactBankForSealing(
  bank: IntelMemoryBank | StrategicMemoryBank,
  turnUpdated: number,
  config: ResolvedMemoryCompactionConfig
): {
  readonly compactedBank: IntelMemoryBank | StrategicMemoryBank;
  readonly configuredBankCap: number;
} {
  if (bank.bank_kind === "intel") {
    return {
      configuredBankCap: config.maxIntelBankBytes,
      compactedBank: {
        bank_kind: "intel",
        side_id: bank.side_id,
        major_power_id: bank.major_power_id,
        last_updated_turn: turnUpdated,
        last_sightings_sync_turn: bank.last_sightings_sync_turn,
        sightings: sortAndCompactSightings(
          bank.sightings,
          config.maxSightingEntries,
          config.maxIntelSightingsBytes
        ),
        analytical: compactIntelAnalyticalLayer(bank.analytical, config)
      }
    };
  }
  return {
    configuredBankCap: config.maxStrategicBankBytes,
    compactedBank: compactStrategicMemoryBank(
      { ...bank, last_updated_turn: turnUpdated },
      config,
      "combined"
    )
  };
}

/**
 * Validates, compacts (disjointly for intel layers, combined-mode for strategic), canonicalizes,
 * and seals an `IntelMemoryBank` or `StrategicMemoryBank` into a schema-valid `MemoryEnvelope`
 * whose raw-byte SHA-256 `payload_digest` matches `sim_core::MemoryEnvelope` identically.
 *
 * @param bank - `IntelMemoryBank` or `StrategicMemoryBank` to seal.
 * @param turnUpdated - Safe `uint32` campaign turn `>= bank.last_updated_turn`.
 * @param config - Optional `MemoryCompactionConfig` byte and entry caps.
 * @returns Schema-valid `MemoryEnvelope` on success, or `INVALID_CONFIGURATION`,
 * `TAINTED_GROUND_TRUTH_FIELD`, `INVALID_JSON`, `SCHEMA_VALIDATION_FAILED`,
 * `MEMORY_SCOPE_MISMATCH`, or `MEMORY_PAYLOAD_TOO_LARGE` on failure.
 */
export function sealMemoryEnvelope(
  bank: IntelMemoryBank | StrategicMemoryBank,
  turnUpdated: number,
  config?: MemoryCompactionConfig
): PromptMemoryResult<MemoryEnvelope> {
  const configResult = resolveMemoryCompactionConfig(config);
  if (!configResult.ok) {
    return configResult;
  }
  if (!isSafeUint32(turnUpdated)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "turnUpdated must be a safe uint32.",
      "$.turnUpdated",
      "INVALID_CONFIGURATION",
      "Expected a safe non-negative 32-bit integer for turnUpdated."
    );
  }

  const bankCheck = validateBankForSealing(bank, turnUpdated);
  if (!bankCheck.ok) {
    return bankCheck;
  }

  const { compactedBank, configuredBankCap } = compactBankForSealing(
    bank,
    turnUpdated,
    configResult.value
  );

  const payloadUtf8 = canonicalJsonStringify(compactedBank, MAX_JSON_DEPTH);
  if (!payloadUtf8.isWellFormed()) {
    return singleDetailError(
      "INVALID_JSON",
      "Serialized memory payload is not well-formed UTF-16.",
      "$.payload_utf8",
      "ILL_FORMED_UTF16",
      "Canonical memory payload contains unpaired surrogates."
    );
  }

  const hardPayloadCap = Math.min(configuredBankCap, MAX_MEMORY_PAYLOAD_BYTES);
  if (utf8ByteLength(payloadUtf8) > hardPayloadCap) {
    return singleDetailError(
      "MEMORY_PAYLOAD_TOO_LARGE",
      "Compacted memory bank exceeds configured payload UTF-8 byte ceiling.",
      "$.payload_utf8",
      "MEMORY_PAYLOAD_TOO_LARGE",
      "Serialized payload_utf8 exceeds configured bank cap or MAX_MEMORY_PAYLOAD_BYTES."
    );
  }

  return okResult({
    memory_schema_version: MEMORY_SCHEMA_VERSION,
    side_id: bank.side_id,
    major_power_id: bank.major_power_id,
    turn_updated: turnUpdated,
    bank_kind: bank.bank_kind,
    payload_utf8: payloadUtf8,
    payload_digest: sha256HexFromWellFormedString(payloadUtf8)
  });
}

/** Validates caller `expectedScope` configuration and verifies envelope scope and `maxTurn` parity. */
function verifyEnvelopeScopeAndTurn<Kind extends MemoryBankKind>(
  typedEnvelope: MemoryEnvelope,
  expectedScope: MemoryEnvelopeScope<Kind>
): PromptMemoryResult<void> {
  if (!isPlainObject(expectedScope)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "expectedScope must be a plain object.",
      "$.expectedScope",
      "INVALID_CONFIGURATION",
      "Expected a plain MemoryEnvelopeScope object."
    );
  }
  if (expectedScope.maxTurn !== undefined && !isSafeUint32(expectedScope.maxTurn)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "expectedScope.maxTurn must be a safe uint32.",
      "$.expectedScope.maxTurn",
      "INVALID_CONFIGURATION",
      "Expected a safe non-negative 32-bit integer for maxTurn."
    );
  }
  if (
    typedEnvelope.side_id !== expectedScope.side_id ||
    typedEnvelope.major_power_id !== expectedScope.major_power_id ||
    typedEnvelope.bank_kind !== expectedScope.bank_kind ||
    (expectedScope.maxTurn !== undefined && typedEnvelope.turn_updated > expectedScope.maxTurn)
  ) {
    return singleDetailError(
      "MEMORY_SCOPE_MISMATCH",
      "MemoryEnvelope scope or turn_updated does not match expectedScope.",
      "$",
      "MEMORY_SCOPE_MISMATCH",
      "Envelope side_id, major_power_id, bank_kind, or turn_updated violated expectedScope."
    );
  }
  return okResult(undefined);
}

/** Executes Steps 1–5 of `unsealMemoryEnvelope` strictly before calling `JSON.parse` on `payload_utf8`. */
function verifyMemoryEnvelopePreParse<Kind extends MemoryBankKind>(
  envelope: unknown,
  expectedScope: MemoryEnvelopeScope<Kind>
): PromptMemoryResult<MemoryEnvelope> {
  if (
    !isPlainObject(envelope) ||
    !Object.hasOwn(envelope, "memory_schema_version") ||
    typeof envelope.memory_schema_version !== "string"
  ) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "MemoryEnvelope must be a plain object with a string memory_schema_version.",
      "$.memory_schema_version",
      "INVALID_ENVELOPE",
      "Envelope is not a valid object or lacks a string memory_schema_version."
    );
  }
  if (envelope.memory_schema_version !== MEMORY_SCHEMA_VERSION) {
    return singleDetailError(
      "INCOMPATIBLE_MEMORY_SCHEMA_VERSION",
      "MemoryEnvelope memory_schema_version is not supported.",
      "$.memory_schema_version",
      "INCOMPATIBLE_MEMORY_SCHEMA_VERSION",
      "Unsupported MemoryEnvelope schema version."
    );
  }

  const envelopeSchemaCheck = validateAgainstJsonSchema(MEMORY_ENVELOPE_SCHEMA, envelope);
  if (!envelopeSchemaCheck.ok) {
    return envelopeSchemaCheck;
  }
  const typedEnvelope = envelope as unknown as MemoryEnvelope;

  const scopeCheck = verifyEnvelopeScopeAndTurn(typedEnvelope, expectedScope);
  if (!scopeCheck.ok) {
    return scopeCheck;
  }

  if (!typedEnvelope.payload_utf8.isWellFormed()) {
    return singleDetailError(
      "INVALID_JSON",
      "MemoryEnvelope payload_utf8 is not well-formed UTF-16.",
      "$.payload_utf8",
      "ILL_FORMED_UTF16",
      "Envelope payload_utf8 contains unpaired UTF-16 surrogates."
    );
  }
  if (utf8ByteLength(typedEnvelope.payload_utf8) > MAX_MEMORY_PAYLOAD_BYTES) {
    return singleDetailError(
      "MEMORY_PAYLOAD_TOO_LARGE",
      "MemoryEnvelope payload_utf8 exceeds MAX_MEMORY_PAYLOAD_BYTES.",
      "$.payload_utf8",
      "MEMORY_PAYLOAD_TOO_LARGE",
      "Envelope payload_utf8 exceeds hard 4 MiB ceiling."
    );
  }

  const actualDigest = sha256HexFromWellFormedString(typedEnvelope.payload_utf8);
  if (actualDigest !== typedEnvelope.payload_digest) {
    return singleDetailError(
      "MEMORY_DIGEST_MISMATCH",
      "MemoryEnvelope payload_digest does not match raw UTF-8 SHA-256 digest.",
      "$.payload_digest",
      "MEMORY_DIGEST_MISMATCH",
      "Integrity check failed on MemoryEnvelope payload_utf8."
    );
  }

  return okResult(typedEnvelope);
}

/** Parses `payload_utf8` and checks top-level plain object, `MAX_JSON_DEPTH`, and decoded UTF-16 well-formedness. */
function parseAndCheckEnvelopeInnerJson(
  payloadUtf8: string
): PromptMemoryResult<Record<string, unknown>> {
  let parsedInner: unknown;
  try {
    parsedInner = JSON.parse(payloadUtf8);
  } catch (caughtError) {
    if (caughtError instanceof RangeError) {
      return singleDetailError(
        "SCHEMA_VALIDATION_FAILED",
        "MemoryEnvelope payload exceeded safe JSON parsing recursion depth.",
        "$.payload_utf8",
        "MAX_DEPTH_EXCEEDED",
        "Inner memory payload exceeds maximum JSON nesting depth."
      );
    }
    return singleDetailError(
      "INVALID_JSON",
      "MemoryEnvelope payload_utf8 is not valid JSON.",
      "$.payload_utf8",
      "INVALID_JSON",
      "JSON syntax error inside verified MemoryEnvelope payload_utf8."
    );
  }

  if (!isPlainObject(parsedInner)) {
    return singleDetailError(
      "INVALID_JSON",
      "MemoryEnvelope payload must be a JSON object.",
      "$.payload_utf8",
      "INVALID_JSON",
      "Expected a top-level JSON object inside MemoryEnvelope payload_utf8."
    );
  }
  if (exceedsJsonDepth(parsedInner, MAX_JSON_DEPTH)) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "MemoryEnvelope inner payload exceeds MAX_JSON_DEPTH.",
      "$.payload_utf8",
      "MAX_DEPTH_EXCEEDED",
      "Inner memory bank exceeds maximum permitted JSON nesting depth."
    );
  }
  if (!hasWellFormedStringsDeep(parsedInner, MAX_JSON_DEPTH)) {
    return singleDetailError(
      "INVALID_JSON",
      "MemoryEnvelope inner payload contains ill-formed UTF-16 strings.",
      "$.payload_utf8",
      "ILL_FORMED_UTF16",
      "Decoded memory bank strings must not contain unpaired UTF-16 surrogates."
    );
  }

  return okResult(parsedInner);
}

/**
 * Verifies a `MemoryEnvelope` strictly in 6 fail-closed steps: (1) plain object & version,
 * (2) `MemoryEnvelope` schema, (3) `expectedScope` & `maxTurn` parity, (4) UTF-16 well-formedness
 * & `MAX_MEMORY_PAYLOAD_BYTES` cap, (5) raw-byte SHA-256 verification before `JSON.parse`, and
 * (6) depth-bounded JSON parsing, post-parse surrogate well-formedness, inner bank schema,
 * internal turn ordering, and inner/outer scope parity.
 *
 * @param envelope - Candidate untrusted `MemoryEnvelope` object.
 * @param expectedScope - Expected `(side_id, major_power_id, bank_kind, maxTurn?)` scope.
 * @returns Verified `IntelMemoryBank` or `StrategicMemoryBank` matching `expectedScope.bank_kind`,
 * or `SCHEMA_VALIDATION_FAILED`, `INCOMPATIBLE_MEMORY_SCHEMA_VERSION`, `INVALID_CONFIGURATION`,
 * `MEMORY_SCOPE_MISMATCH`, `INVALID_JSON`, `MEMORY_PAYLOAD_TOO_LARGE`, or `MEMORY_DIGEST_MISMATCH`.
 */
export function unsealMemoryEnvelope<Kind extends MemoryBankKind>(
  envelope: unknown,
  expectedScope: MemoryEnvelopeScope<Kind>
): PromptMemoryResult<Kind extends "intel" ? IntelMemoryBank : StrategicMemoryBank> {
  const preParseResult = verifyMemoryEnvelopePreParse(envelope, expectedScope);
  if (!preParseResult.ok) {
    return preParseResult;
  }
  const typedEnvelope = preParseResult.value;

  const parsedResult = parseAndCheckEnvelopeInnerJson(typedEnvelope.payload_utf8);
  if (!parsedResult.ok) {
    return parsedResult;
  }

  const innerSchema =
    expectedScope.bank_kind === "intel"
      ? INTEL_MEMORY_BANK_SCHEMA
      : STRATEGIC_MEMORY_BANK_SCHEMA;
  const innerValidation = validateAgainstJsonSchema(innerSchema, parsedResult.value);
  if (!innerValidation.ok) {
    return innerValidation;
  }

  const innerBank = parsedResult.value as unknown as IntelMemoryBank | StrategicMemoryBank;
  const orderCheck =
    innerBank.bank_kind === "intel"
      ? validateIntelBankTurnOrdering(innerBank)
      : validateStrategicBankTurnOrdering(innerBank);
  if (!orderCheck.ok) {
    return orderCheck;
  }

  if (
    innerBank.side_id !== typedEnvelope.side_id ||
    innerBank.major_power_id !== typedEnvelope.major_power_id ||
    innerBank.bank_kind !== typedEnvelope.bank_kind ||
    innerBank.last_updated_turn !== typedEnvelope.turn_updated
  ) {
    return singleDetailError(
      "MEMORY_SCOPE_MISMATCH",
      "Inner memory bank metadata disagrees with outer MemoryEnvelope headers.",
      "$",
      "MEMORY_SCOPE_MISMATCH",
      "Inner bank side_id, major_power_id, bank_kind, or last_updated_turn mismatches envelope."
    );
  }

  if (innerBank.bank_kind === "strategic") {
    const nestedScopeCheck = auditStrategicBankNestedScopes(innerBank, "MEMORY_SCOPE_MISMATCH");
    if (!nestedScopeCheck.ok) {
      return nestedScopeCheck;
    }
  }

  return okResult(
    innerBank as Kind extends "intel" ? IntelMemoryBank : StrategicMemoryBank
  );
}
