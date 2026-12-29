/**
 * Priority-bucketed prompt data projection for national and theater staff roles,
 * shared major-power diplomacy summaries, generic subtree-controlled entity filtering,
 * spotted enemy contact collection, and per-theater national force/supply aggregates
 * (`design.md` §2.3.3, `G-2`, `INV-6`).
 */

import type {
  CommandNodeId,
  CommandNodeState,
  DetailedAirWingView,
  DetailedGroundUnitView,
  DetailedPortShipView,
  DetailedTaskForceView,
  FowDiplomacyView,
  FowHexView,
  FowView,
  HexCoord,
  MajorPowerId,
  NationId,
  PowerRoleTopology,
  RoleArchetype,
  SideId,
  StaffStagePhase,
  TheaterFowSlice
} from "@open-hex/protocol-types";
import { findMinimumHexDistance } from "./hex_grid.js";
import { compareCodePoints, getOwnProperty, okResult } from "./results.js";
import {
  isNationControlledByMajorPower,
  isNationOnSide,
  resolveCommandSubtree
} from "./subtree.js";
import type {
  BuildRolePromptInput,
  PromptMemoryResult,
  ScopedTheaterSectorBrief,
  TheaterStaffReportOutput
} from "./types.js";

/** Minimum `supply_level` on the `0..=100` simulation scale classified as good supply. */
const SUPPLY_LEVEL_GOOD_THRESHOLD = 70;

/** Minimum `supply_level` on the `0..=100` simulation scale classified as moderate supply. */
const SUPPLY_LEVEL_MODERATE_THRESHOLD = 30;

/** Maximum count of highest-priority sightings promoted into national Bucket 2. */
const PRIORITY_SIGHTINGS_LIMIT = 16;

/** Mutable section inside a packable prompt bucket. */
export type BucketSection =
  | { readonly key: string; readonly kind: "list"; items: unknown[] }
  | { readonly key: string; readonly kind: "value"; value: unknown };

/** Mutable packable bucket supporting deterministic lowest-priority item eviction. */
export interface PackableBucket {
  readonly label: string;
  readonly sections: BucketSection[];
  omittedCount: number;
}

/** Structured Bucket 1–4 payloads ready for priority-ordered token packing. */
export interface BuiltRoleBuckets {
  readonly bucket1: Record<string, unknown>;
  readonly bucket2: PackableBucket;
  readonly bucket3: PackableBucket;
  readonly bucket4: PackableBucket;
}

/** Input contract for building national role Buckets 1–4. */
export interface NationalBucketsRequest {
  readonly input: BuildRolePromptInput;
  readonly archetype: RoleArchetype;
  readonly phase: StaffStagePhase;
  readonly powerTopology: PowerRoleTopology;
  readonly activeTheaterIds: readonly CommandNodeId[];
  readonly frontlineDistanceHexes: number;
  readonly cappedStage1Reports: readonly TheaterStaffReportOutput[];
}

/** Input contract for building theater role Buckets 1–4. */
export interface TheaterBucketsRequest {
  readonly input: BuildRolePromptInput;
  readonly phase: StaffStagePhase;
  readonly powerTopology: PowerRoleTopology;
  readonly theaterCommandId: CommandNodeId;
  readonly frontlineDistanceHexes: number;
}

/** Structural constraint shared by command-subtree-attached friendly entities. */
interface SubtreeControlledEntity {
  readonly command_node_id: CommandNodeId;
  readonly owner_nation: NationId;
}

/** Minimal spotted-enemy collection view shared by `FowView` and `TheaterFowSlice`. */
type SpottedEnemyCollections = Pick<
  FowView,
  | "spotted_ground_units"
  | "spotted_task_forces"
  | "spotted_air_wings"
  | "spotted_port_ships"
  | "spotted_field_hqs"
>;

/** Normalized spotted enemy contact carrying distance, entity kind, identifier, and payload. */
interface ProjectedSpottedContact {
  readonly distance: number;
  readonly kind: string;
  readonly entityId: string;
  readonly entry: Record<string, unknown>;
}

/** Aggregate statistics for friendly ground units assigned to one theater subtree. */
interface TheaterGroundUnitSummary {
  readonly groundUnitCount: number;
  readonly totalStrengthBps: number;
  readonly frontlineUnitCount: number;
  readonly anchorCoordinates: HexCoord[];
}

/** Partition of theater ground units into engaged frontline and undamaged rear reserves. */
interface PartitionedTheaterGroundUnits {
  readonly frontlineUnits: DetailedGroundUnitView[];
  readonly rearUnits: DetailedGroundUnitView[];
  readonly anchorCoordinates: HexCoord[];
}

/** Returns entities in `entityMap` sorted by code-point ID that belong to `subtreeIds` and `majorPowerId`. */
function filterSubtreeControlledEntities<Entity extends SubtreeControlledEntity>(
  entityMap: Readonly<Record<string, Entity>>,
  subtreeIds: ReadonlySet<CommandNodeId>,
  majorPowerId: MajorPowerId,
  diplomacy: FowDiplomacyView
): Entity[] {
  const sortedIds = Object.keys(entityMap).sort(compareCodePoints);
  const controlledEntities: Entity[] = [];
  for (let index = 0; index < sortedIds.length; index += 1) {
    const entity = entityMap[sortedIds[index]!]!;
    if (
      subtreeIds.has(entity.command_node_id) &&
      isNationControlledByMajorPower(entity.owner_nation, majorPowerId, diplomacy)
    ) {
      controlledEntities.push(entity);
    }
  }
  return controlledEntities;
}

/** Filters `diplomacy.pending_decisions` strictly to decisions owned by `majorPowerId` in sorted order. */
function collectOwnPendingDecisions(
  diplomacy: FowDiplomacyView,
  majorPowerId: MajorPowerId
): string[] {
  return Object.keys(diplomacy.pending_decisions)
    .filter((decisionId) => diplomacy.pending_decisions[decisionId] === majorPowerId)
    .sort(compareCodePoints);
}

/** Builds the deterministic major-power diplomacy summary map exposing morale/mobilization solely for `majorPowerId`. */
function buildMajorPowerDiplomacySummary(
  diplomacy: FowDiplomacyView,
  majorPowerId: MajorPowerId
): Record<string, unknown> {
  const majorPowerSummary: Record<string, unknown> = {};
  const sortedPowers = Object.keys(diplomacy.major_powers).sort(compareCodePoints);
  for (let index = 0; index < sortedPowers.length; index += 1) {
    const powerId = sortedPowers[index]!;
    const powerView = diplomacy.major_powers[powerId]!;
    majorPowerSummary[powerId] = {
      side_id: powerView.side_id,
      belligerent: powerView.belligerent,
      capitulated: powerView.capitulated,
      morale_bps: powerId === majorPowerId ? powerView.morale_bps : undefined,
      mobilization_bps: powerId === majorPowerId ? powerView.mobilization_bps : undefined
    };
  }
  return majorPowerSummary;
}

/** Appends coordinates extracted from one spotted entity map into `coordinates`. */
function appendEntityCoordinates<Entity extends object>(
  entityMap: Readonly<Record<string, Entity>>,
  extractCoordinate: (entity: Entity) => HexCoord,
  coordinates: HexCoord[]
): void {
  const entities = Object.values(entityMap);
  for (let index = 0; index < entities.length; index += 1) {
    coordinates.push(extractCoordinate(entities[index]!));
  }
}

/** Collects all spotted enemy coordinates across the five spotted-entity collections. */
function collectSpottedEnemyCoordinates(view: SpottedEnemyCollections): HexCoord[] {
  const coordinates: HexCoord[] = [];
  appendEntityCoordinates(view.spotted_ground_units, (unit) => unit.hex, coordinates);
  appendEntityCoordinates(view.spotted_task_forces, (taskForce) => taskForce.sea_hex, coordinates);
  appendEntityCoordinates(view.spotted_air_wings, (airWing) => airWing.airfield_hex, coordinates);
  appendEntityCoordinates(view.spotted_port_ships, (portShip) => portShip.port_hex, coordinates);
  appendEntityCoordinates(view.spotted_field_hqs, (fieldHq) => fieldHq.hex, coordinates);
  return coordinates;
}

/** Orders spotted enemy contacts by minimum hex distance ASC, entity kind ASC, then entity ID ASC. */
function compareSpottedContacts(
  left: ProjectedSpottedContact,
  right: ProjectedSpottedContact
): number {
  if (left.distance !== right.distance) {
    return left.distance - right.distance;
  }
  const kindComparison = compareCodePoints(left.kind, right.kind);
  return kindComparison !== 0 ? kindComparison : compareCodePoints(left.entityId, right.entityId);
}

/** Projects one spotted enemy collection into normalized distance-annotated contact records. */
function appendSpottedContacts<Entity extends object>(
  entityMap: Readonly<Record<string, Entity>>,
  entityKind: string,
  extractCoordinate: (entity: Entity) => HexCoord,
  extractEntityId: (entity: Entity) => string,
  friendlyAnchorCoordinates: readonly HexCoord[],
  targetContacts: ProjectedSpottedContact[]
): void {
  const entities = Object.values(entityMap);
  for (let index = 0; index < entities.length; index += 1) {
    const entity = entities[index]!;
    targetContacts.push({
      distance: findMinimumHexDistance(extractCoordinate(entity), friendlyAnchorCoordinates),
      kind: entityKind,
      entityId: extractEntityId(entity),
      entry: { entity_kind: entityKind, ...entity }
    });
  }
}

/** Collects and deterministically sorts all five spotted enemy collections for theater Bucket 2. */
function collectSortedSpottedContacts(
  view: SpottedEnemyCollections,
  friendlyAnchorCoordinates: readonly HexCoord[]
): Record<string, unknown>[] {
  const contacts: ProjectedSpottedContact[] = [];
  appendSpottedContacts(
    view.spotted_ground_units,
    "ground_unit",
    (unit) => unit.hex,
    (unit) => unit.unit_id,
    friendlyAnchorCoordinates,
    contacts
  );
  appendSpottedContacts(
    view.spotted_field_hqs,
    "field_hq",
    (fieldHq) => fieldHq.hex,
    (fieldHq) => fieldHq.command_node_id,
    friendlyAnchorCoordinates,
    contacts
  );
  appendSpottedContacts(
    view.spotted_task_forces,
    "task_force",
    (taskForce) => taskForce.sea_hex,
    (taskForce) => taskForce.task_force_id,
    friendlyAnchorCoordinates,
    contacts
  );
  appendSpottedContacts(
    view.spotted_air_wings,
    "air_wing",
    (airWing) => airWing.airfield_hex,
    (airWing) => airWing.air_wing_id,
    friendlyAnchorCoordinates,
    contacts
  );
  appendSpottedContacts(
    view.spotted_port_ships,
    "port_ship",
    (portShip) => portShip.port_hex,
    (portShip) => portShip.ship_id,
    friendlyAnchorCoordinates,
    contacts
  );
  contacts.sort(compareSpottedContacts);
  return contacts.map((contact) => contact.entry);
}

/** Reports whether a friendly ground unit qualifies as frontline/engaged for Bucket 2 priority. */
function isFrontlineGroundUnit(
  unit: DetailedGroundUnitView,
  spottedCoordinates: readonly HexCoord[],
  frontlineDistanceHexes: number
): boolean {
  if (unit.strength_bps < 10_000) {
    return true;
  }
  if (unit.location.kind !== "land_hex") {
    return false;
  }
  return findMinimumHexDistance(unit.location.coord, spottedCoordinates) <= frontlineDistanceHexes;
}

/** Aggregates friendly ground unit counts, strength, frontline count, and land anchors for one theater. */
function summarizeTheaterGroundUnits(
  groundUnits: Readonly<Record<string, DetailedGroundUnitView>>,
  subtreeIds: ReadonlySet<CommandNodeId>,
  majorPowerId: MajorPowerId,
  diplomacy: FowDiplomacyView,
  spottedCoordinates: readonly HexCoord[],
  frontlineDistanceHexes: number
): TheaterGroundUnitSummary {
  const controlledUnits = filterSubtreeControlledEntities(
    groundUnits,
    subtreeIds,
    majorPowerId,
    diplomacy
  );
  const anchorCoordinates: HexCoord[] = [];
  let totalStrengthBps = 0;
  let frontlineUnitCount = 0;

  for (let index = 0; index < controlledUnits.length; index += 1) {
    const unit = controlledUnits[index]!;
    totalStrengthBps += unit.strength_bps;
    if (unit.location.kind === "land_hex") {
      anchorCoordinates.push(unit.location.coord);
    }
    if (isFrontlineGroundUnit(unit, spottedCoordinates, frontlineDistanceHexes)) {
      frontlineUnitCount += 1;
    }
  }

  return {
    groundUnitCount: controlledUnits.length,
    totalStrengthBps,
    frontlineUnitCount,
    anchorCoordinates
  };
}

/** Collects active descendant `FieldHq` summary records and hex anchors for a resolved command subtree. */
function collectSubtreeFieldHqSummaries(
  commandNodes: Readonly<Record<string, CommandNodeState>>,
  fieldHqNodeIds: readonly CommandNodeId[],
  includeParent: boolean
): { readonly fieldHqs: Record<string, unknown>[]; readonly anchorCoordinates: HexCoord[] } {
  const fieldHqs: Record<string, unknown>[] = [];
  const anchorCoordinates: HexCoord[] = [];

  for (let index = 0; index < fieldHqNodeIds.length; index += 1) {
    const fieldHqId = fieldHqNodeIds[index]!;
    const fieldHqNode = commandNodes[fieldHqId]!;
    if (fieldHqNode.kind.kind === "field_hq") {
      anchorCoordinates.push(fieldHqNode.kind.hex);
      fieldHqs.push(
        includeParent
          ? { command_node_id: fieldHqId, hex: fieldHqNode.kind.hex, parent: fieldHqNode.parent }
          : { command_node_id: fieldHqId, hex: fieldHqNode.kind.hex }
      );
    }
  }

  return { fieldHqs, anchorCoordinates };
}

/** Counts friendly hexes near `anchorCoordinates` into good (`>= 70`), moderate (`>= 30`), and low (`< 30`) supply tiers. */
function countNationalSupplyDistribution(
  hexes: readonly FowHexView[],
  majorPowerId: MajorPowerId,
  diplomacy: FowDiplomacyView,
  anchorCoordinates: readonly HexCoord[],
  nearbyRadius: number
): { readonly good: number; readonly moderate: number; readonly low: number } {
  let supplyGood = 0;
  let supplyModerate = 0;
  let supplyLow = 0;

  for (let hexIndex = 0; hexIndex < hexes.length; hexIndex += 1) {
    const hex = hexes[hexIndex]!;
    if (
      typeof hex.supply_level === "number" &&
      hex.owner !== null &&
      hex.owner !== undefined &&
      isNationControlledByMajorPower(hex.owner, majorPowerId, diplomacy) &&
      (anchorCoordinates.length === 0 ||
        findMinimumHexDistance(hex.coord, anchorCoordinates) <= nearbyRadius)
    ) {
      if (hex.supply_level >= SUPPLY_LEVEL_GOOD_THRESHOLD) {
        supplyGood += 1;
      } else if (hex.supply_level >= SUPPLY_LEVEL_MODERATE_THRESHOLD) {
        supplyModerate += 1;
      } else {
        supplyLow += 1;
      }
    }
  }

  return { good: supplyGood, moderate: supplyModerate, low: supplyLow };
}

/** Counts spotted enemy coordinates within `nearbyRadius` hexes of any theater anchor coordinate. */
function countNearbySpottedEnemies(
  spottedCoordinates: readonly HexCoord[],
  anchorCoordinates: readonly HexCoord[],
  nearbyRadius: number
): number {
  let nearbyCount = 0;
  for (let enemyIndex = 0; enemyIndex < spottedCoordinates.length; enemyIndex += 1) {
    if (findMinimumHexDistance(spottedCoordinates[enemyIndex]!, anchorCoordinates) <= nearbyRadius) {
      nearbyCount += 1;
    }
  }
  return nearbyCount;
}

/** Counts air wings, task forces, and port ships belonging to one theater subtree and collects their hex anchors. */
function summarizeTheaterAirAndNavalForces(
  fowView: FowView,
  subtreeIds: ReadonlySet<CommandNodeId>,
  majorPowerId: MajorPowerId
): {
  readonly airWingCount: number;
  readonly taskForceCount: number;
  readonly portShipCount: number;
  readonly anchorCoordinates: HexCoord[];
} {
  const airWings = filterSubtreeControlledEntities(
    fowView.friendly_air_wings,
    subtreeIds,
    majorPowerId,
    fowView.diplomacy
  );
  const taskForces = filterSubtreeControlledEntities(
    fowView.friendly_task_forces,
    subtreeIds,
    majorPowerId,
    fowView.diplomacy
  );
  const portShips = filterSubtreeControlledEntities(
    fowView.friendly_port_ships,
    subtreeIds,
    majorPowerId,
    fowView.diplomacy
  );
  return {
    airWingCount: airWings.length,
    taskForceCount: taskForces.length,
    portShipCount: portShips.length,
    anchorCoordinates: [
      ...airWings.map((airWing) => airWing.airfield_hex),
      ...taskForces.map((taskForce) => taskForce.sea_hex),
      ...portShips.map((portShip) => portShip.port_hex)
    ]
  };
}

/** Computes one compact national per-theater force, threat, and supply aggregate record. */
function buildSingleTheaterAggregate(
  fowView: FowView,
  powerTopology: PowerRoleTopology,
  majorPowerId: MajorPowerId,
  theaterId: CommandNodeId,
  spottedCoordinates: readonly HexCoord[],
  frontlineDistanceHexes: number
): PromptMemoryResult<Record<string, unknown>> {
  const subtreeResult = resolveCommandSubtree(
    fowView.friendly_command_nodes,
    theaterId,
    majorPowerId,
    powerTopology.national_high_command
  );
  if (!subtreeResult.ok) {
    return subtreeResult;
  }

  const subtreeIds = subtreeResult.value.subtreeNodeIds;
  const groundSummary = summarizeTheaterGroundUnits(
    fowView.friendly_ground_units,
    subtreeIds,
    majorPowerId,
    fowView.diplomacy,
    spottedCoordinates,
    frontlineDistanceHexes
  );
  const fieldHqSummary = collectSubtreeFieldHqSummaries(
    fowView.friendly_command_nodes,
    subtreeResult.value.fieldHqNodeIds,
    false
  );
  const airAndNavalSummary = summarizeTheaterAirAndNavalForces(fowView, subtreeIds, majorPowerId);
  const anchorCoordinates: HexCoord[] = [
    ...groundSummary.anchorCoordinates,
    ...fieldHqSummary.anchorCoordinates,
    ...airAndNavalSummary.anchorCoordinates
  ];
  const nearbyRadius = frontlineDistanceHexes * 2;

  return okResult({
    theater_command_id: theaterId,
    ground_unit_count: groundSummary.groundUnitCount,
    total_strength_bps: groundSummary.totalStrengthBps,
    average_strength_bps:
      groundSummary.groundUnitCount === 0
        ? 0
        : Math.floor(groundSummary.totalStrengthBps / groundSummary.groundUnitCount),
    frontline_unit_count: groundSummary.frontlineUnitCount,
    field_hq_count: fieldHqSummary.fieldHqs.length,
    field_hqs: fieldHqSummary.fieldHqs,
    air_wing_count: airAndNavalSummary.airWingCount,
    task_force_count: airAndNavalSummary.taskForceCount,
    port_ship_count: airAndNavalSummary.portShipCount,
    nearby_spotted_enemies: countNearbySpottedEnemies(
      spottedCoordinates,
      anchorCoordinates,
      nearbyRadius
    ),
    supply_distribution: countNationalSupplyDistribution(
      fowView.hexes,
      majorPowerId,
      fowView.diplomacy,
      anchorCoordinates,
      nearbyRadius
    )
  });
}

/** Computes compact per-theater national force aggregates across every active theater in `powerTopology`. */
function buildNationalTheaterAggregates(
  fowView: FowView,
  powerTopology: PowerRoleTopology,
  majorPowerId: MajorPowerId,
  activeTheaterIds: readonly CommandNodeId[],
  frontlineDistanceHexes: number
): PromptMemoryResult<readonly Record<string, unknown>[]> {
  const spottedCoordinates = collectSpottedEnemyCoordinates(fowView);
  const aggregates: Record<string, unknown>[] = [];

  for (let index = 0; index < activeTheaterIds.length; index += 1) {
    const aggregateResult = buildSingleTheaterAggregate(
      fowView,
      powerTopology,
      majorPowerId,
      activeTheaterIds[index]!,
      spottedCoordinates,
      frontlineDistanceHexes
    );
    if (!aggregateResult.ok) {
      return aggregateResult;
    }
    aggregates.push(aggregateResult.value);
  }

  return okResult(aggregates);
}

/** Builds read-only status and economy summaries for same-side allied major powers. */
function buildAlliedPowersReadOnlySummary(
  fowView: FowView,
  majorPowerId: MajorPowerId,
  sideId: SideId
): Record<string, unknown>[] {
  const alliedPowers: Record<string, unknown>[] = [];
  const sortedPowers = Object.keys(fowView.diplomacy.major_powers).sort(compareCodePoints);

  for (let index = 0; index < sortedPowers.length; index += 1) {
    const powerId = sortedPowers[index]!;
    if (powerId === majorPowerId) {
      continue;
    }
    const powerView = fowView.diplomacy.major_powers[powerId]!;
    if (powerView.side_id !== sideId) {
      continue;
    }
    const alliedEconomy = getOwnProperty(fowView.economy.stockpiles, powerId);
    alliedPowers.push({
      major_power_id: powerId,
      belligerent: powerView.belligerent,
      capitulated: powerView.capitulated,
      morale_bps: powerView.morale_bps ?? null,
      mobilization_bps: powerView.mobilization_bps ?? null,
      available_ic: alliedEconomy?.available_ic ?? null,
      fuel: alliedEconomy?.fuel ?? null,
      manpower: alliedEconomy?.manpower ?? null
    });
  }

  return alliedPowers;
}

/** Builds mandatory Bucket 1 payload for national staff roles. */
function buildNationalBucketOne(
  input: BuildRolePromptInput,
  archetype: RoleArchetype,
  phase: StaffStagePhase,
  powerTopology: PowerRoleTopology
): Record<string, unknown> {
  const fowView = input.fowView!;
  const effectiveDirectives =
    archetype === "civilian_leadership" || archetype === "high_command"
      ? (input.standingDirectives ?? input.strategicBank?.active_standing_directives ?? null)
      : null;

  const bucketOne: Record<string, unknown> = {
    header: {
      side_id: powerTopology.side_id,
      major_power_id: input.majorPowerId,
      role_id: input.roleId,
      stage_id: input.stageId,
      phase,
      archetype,
      turn: fowView.turn,
      active_side: fowView.active_side,
      active_power: fowView.active_power,
      victor: fowView.victor,
      state_revision: fowView.state_revision
    },
    own_pending_decisions: collectOwnPendingDecisions(fowView.diplomacy, input.majorPowerId),
    own_diplomacy_summary: buildMajorPowerDiplomacySummary(fowView.diplomacy, input.majorPowerId)
  };
  if (effectiveDirectives !== null) {
    bucketOne.standing_directives = effectiveDirectives;
  }
  if (input.priorStage2Delta !== undefined && input.priorStage2Delta !== null) {
    bucketOne.prior_stage2_delta = input.priorStage2Delta;
  }
  return bucketOne;
}

/** Builds Bucket 3 economy, convoy, allied, minor-nation, and weather sections for national roles. */
function buildNationalBucketThreeSections(
  fowView: FowView,
  majorPowerId: MajorPowerId,
  sideId: SideId
): BucketSection[] {
  return [
    {
      key: "own_power",
      kind: "value",
      value: {
        major_power_id: majorPowerId,
        economy: {
          stockpiles: getOwnProperty(fowView.economy.stockpiles, majorPowerId) ?? null,
          unlocked_tech_tier:
            getOwnProperty(fowView.economy.unlocked_tech_tier, majorPowerId) ?? {},
          tech_progress_ic: getOwnProperty(fowView.economy.tech_progress_ic, majorPowerId) ?? {},
          production_queue: getOwnProperty(fowView.economy.production_queue, majorPowerId) ?? []
        }
      }
    },
    {
      key: "side_convoy_interdiction_bps",
      kind: "value",
      value: fowView.economy.convoy_interdiction_bps
    },
    {
      key: "allied_powers_read_only",
      kind: "list",
      items: buildAlliedPowersReadOnlySummary(fowView, majorPowerId, sideId)
    },
    { key: "minor_nations", kind: "value", value: fowView.diplomacy.minor_nations },
    { key: "weather_zones", kind: "value", value: fowView.weather_zones }
  ];
}

/** Builds Bucket 4 archetype-partitioned memory, secondary sightings, and log sections for national roles. */
function buildNationalBucketFourSections(
  input: BuildRolePromptInput,
  archetype: RoleArchetype,
  secondarySightings: readonly unknown[]
): BucketSection[] {
  const sections: BucketSection[] = [];
  if (
    archetype === "intelligence_office" &&
    input.intelBank !== undefined &&
    input.intelBank !== null
  ) {
    sections.push({
      key: "intel_analytical",
      kind: "value",
      value: input.intelBank.analytical
    });
  } else if (
    (archetype === "civilian_leadership" || archetype === "high_command") &&
    input.strategicBank !== undefined &&
    input.strategicBank !== null
  ) {
    if (input.strategicBank.strategic_notes.length > 0) {
      sections.push({
        key: "strategic_notes",
        kind: "list",
        items: [...input.strategicBank.strategic_notes]
      });
    }
    if (input.strategicBank.directive_history.length > 0) {
      sections.push({
        key: "directive_history",
        kind: "list",
        items: [...input.strategicBank.directive_history]
      });
    }
  }
  if (secondarySightings.length > 0) {
    sections.push({
      key: "secondary_sightings",
      kind: "list",
      items: [...secondarySightings]
    });
  }
  if (input.turnEventLog !== undefined && input.turnEventLog !== null) {
    sections.push({
      key: "turn_events",
      kind: "list",
      items: [...input.turnEventLog.entries]
    });
  }
  if (input.combatReportLog !== undefined && input.combatReportLog !== null) {
    sections.push({
      key: "combat_reports",
      kind: "list",
      items: [...input.combatReportLog.reports]
    });
  }
  return sections;
}

/**
 * Projects audited national-role inputs into prioritized Buckets 1–4 payloads.
 * Requires `request.input.fowView` to have passed `auditFowView`.
 *
 * @param request - National prompt context, topology, active theater IDs, and capped Stage 1 reports.
 * @returns Structured `BuiltRoleBuckets` on success, or `SUBTREE_OWNERSHIP_VIOLATION` if any
 * active theater command subtree fails root validation or contains a `FieldHq` parent cycle.
 */
export function buildNationalBuckets(
  request: NationalBucketsRequest
): PromptMemoryResult<BuiltRoleBuckets> {
  const {
    input,
    archetype,
    phase,
    powerTopology,
    activeTheaterIds,
    frontlineDistanceHexes,
    cappedStage1Reports
  } = request;
  const fowView = input.fowView!;

  const aggregatesResult = buildNationalTheaterAggregates(
    fowView,
    powerTopology,
    input.majorPowerId,
    activeTheaterIds,
    frontlineDistanceHexes
  );
  if (!aggregatesResult.ok) {
    return aggregatesResult;
  }

  const allSightings = input.intelBank?.sightings ?? [];
  const topSightings = allSightings.slice(0, PRIORITY_SIGHTINGS_LIMIT);
  const secondarySightings = allSightings.slice(PRIORITY_SIGHTINGS_LIMIT);

  const bucketTwoSections: BucketSection[] = [
    { key: "theater_aggregates", kind: "list", items: [...aggregatesResult.value] },
    { key: "stage1_reports", kind: "list", items: [...cappedStage1Reports] }
  ];
  if (
    (archetype === "civilian_leadership" || archetype === "high_command") &&
    input.intelligenceOutput !== undefined &&
    input.intelligenceOutput !== null
  ) {
    bucketTwoSections.push({
      key: "intelligence_output",
      kind: "value",
      value: input.intelligenceOutput
    });
  }
  if (topSightings.length > 0) {
    bucketTwoSections.push({ key: "priority_sightings", kind: "list", items: [...topSightings] });
  }

  return okResult({
    bucket1: buildNationalBucketOne(input, archetype, phase, powerTopology),
    bucket2: { label: "BUCKET_2:", sections: bucketTwoSections, omittedCount: 0 },
    bucket3: {
      label: "BUCKET_3:",
      sections: buildNationalBucketThreeSections(fowView, input.majorPowerId, powerTopology.side_id),
      omittedCount: 0
    },
    bucket4: {
      label: "BUCKET_4:",
      sections: buildNationalBucketFourSections(input, archetype, secondarySightings),
      omittedCount: 0
    }
  });
}

/** Projects standing directives scoped strictly to `theaterCommandId` via explicit-over-bank precedence. */
function resolveTheaterScopedDirectives(
  input: BuildRolePromptInput,
  theaterCommandId: CommandNodeId
): Record<string, unknown> | null {
  const resolvedDirectives =
    input.standingDirectives ?? input.strategicBank?.active_standing_directives ?? null;
  if (resolvedDirectives === null) {
    return null;
  }
  const targetTheaterDirective =
    resolvedDirectives.theater_directives.find(
      (entry) => entry.theater_command_id === theaterCommandId
    ) ?? null;

  return {
    national_intent: resolvedDirectives.national_intent,
    source: resolvedDirectives.source,
    turn: resolvedDirectives.turn,
    theater_directive: targetTheaterDirective
  };
}

/** Resolves a Stage 3 theater's scoped sector brief via explicit-over-bank precedence. */
function resolveTheaterScopedBrief(
  input: BuildRolePromptInput,
  phase: StaffStagePhase,
  theaterCommandId: CommandNodeId
): ScopedTheaterSectorBrief | null {
  if (phase !== "operational") {
    return null;
  }
  if (input.sectorBrief !== undefined && input.sectorBrief !== null) {
    return input.sectorBrief;
  }
  if (input.intelBank === undefined || input.intelBank === null) {
    return null;
  }
  const bankBrief = input.intelBank.analytical.sector_briefs.find(
    (entry) => entry.theater_command_id === theaterCommandId
  );
  if (bankBrief === undefined) {
    return null;
  }
  return {
    side_id: input.intelBank.side_id,
    major_power_id: input.intelBank.major_power_id,
    turn: input.intelBank.analytical.last_analytical_turn,
    brief: bankBrief
  };
}

/** Builds mandatory Bucket 1 payload for Stage 1 and Stage 3 theater roles. */
function buildTheaterBucketOne(
  input: BuildRolePromptInput,
  phase: StaffStagePhase,
  powerTopology: PowerRoleTopology,
  theaterCommandId: CommandNodeId,
  activeView: FowView | TheaterFowSlice
): Record<string, unknown> {
  const bucketOne: Record<string, unknown> = {
    header: {
      side_id: powerTopology.side_id,
      major_power_id: input.majorPowerId,
      theater_command_id: theaterCommandId,
      role_id: input.roleId,
      stage_id: input.stageId,
      phase,
      archetype: "theater_branch_commander",
      turn: activeView.turn,
      active_side: activeView.active_side,
      active_power: activeView.active_power,
      victor: activeView.victor,
      state_revision: activeView.state_revision
    },
    own_pending_decisions: collectOwnPendingDecisions(activeView.diplomacy, input.majorPowerId),
    own_diplomacy_summary: buildMajorPowerDiplomacySummary(
      activeView.diplomacy,
      input.majorPowerId
    )
  };
  const scopedDirectives = resolveTheaterScopedDirectives(input, theaterCommandId);
  if (scopedDirectives !== null) {
    bucketOne.standing_directives = scopedDirectives;
  }
  const scopedBrief = resolveTheaterScopedBrief(input, phase, theaterCommandId);
  if (scopedBrief !== null) {
    bucketOne.sector_brief = scopedBrief;
  }
  return bucketOne;
}

/** Partitions subtree ground units into Bucket 2 frontline/engaged units and Bucket 4 rear reserves. */
function partitionTheaterGroundUnits(
  rawGroundUnits: Readonly<Record<string, DetailedGroundUnitView>>,
  subtreeIds: ReadonlySet<CommandNodeId>,
  majorPowerId: MajorPowerId,
  diplomacy: FowDiplomacyView,
  spottedCoordinates: readonly HexCoord[],
  frontlineDistanceHexes: number
): PartitionedTheaterGroundUnits {
  const controlledUnits = filterSubtreeControlledEntities(
    rawGroundUnits,
    subtreeIds,
    majorPowerId,
    diplomacy
  );
  const frontlineUnits: DetailedGroundUnitView[] = [];
  const rearUnits: DetailedGroundUnitView[] = [];
  const anchorCoordinates: HexCoord[] = [];

  for (let index = 0; index < controlledUnits.length; index += 1) {
    const unit = controlledUnits[index]!;
    if (unit.location.kind === "land_hex") {
      anchorCoordinates.push(unit.location.coord);
    }
    if (isFrontlineGroundUnit(unit, spottedCoordinates, frontlineDistanceHexes)) {
      frontlineUnits.push(unit);
    } else {
      rearUnits.push(unit);
    }
  }

  return { frontlineUnits, rearUnits, anchorCoordinates };
}

/** Summarizes friendly hex supply counts and integer mean supply level across a theater view. */
function summarizeTheaterSupply(
  hexes: readonly FowHexView[],
  sideId: SideId,
  diplomacy: FowDiplomacyView
): { readonly friendly_supply_hexes: number; readonly average_supply_level: number } {
  let friendlySupplyHexCount = 0;
  let friendlySupplyTotal = 0;

  for (let index = 0; index < hexes.length; index += 1) {
    const hex = hexes[index]!;
    if (
      typeof hex.supply_level === "number" &&
      hex.owner !== null &&
      hex.owner !== undefined &&
      isNationOnSide(hex.owner, sideId, diplomacy)
    ) {
      friendlySupplyHexCount += 1;
      friendlySupplyTotal += hex.supply_level;
    }
  }

  return {
    friendly_supply_hexes: friendlySupplyHexCount,
    average_supply_level:
      friendlySupplyHexCount === 0 ? 0 : Math.floor(friendlySupplyTotal / friendlySupplyHexCount)
  };
}

/** Projects read-only allied-in-AO ground unit summaries from an optional `TheaterFowSlice`. */
function buildAlliedInAoSummary(theaterSlice: TheaterFowSlice | undefined): Record<string, unknown>[] {
  if (theaterSlice === undefined) {
    return [];
  }
  const sortedUnitIds = Object.keys(theaterSlice.allied_in_ao_ground_units).sort(compareCodePoints);
  const summaryEntries: Record<string, unknown>[] = [];
  for (let index = 0; index < sortedUnitIds.length; index += 1) {
    const unit = theaterSlice.allied_in_ao_ground_units[sortedUnitIds[index]!]!;
    summaryEntries.push({
      unit_id: unit.unit_id,
      owner_nation: unit.owner_nation,
      location: unit.location,
      strength_bps: unit.strength_bps
    });
  }
  return summaryEntries;
}

/** Filtered subtree air wings, task forces, port ships, and their anchor hex coordinates. */
interface SubtreeAirAndNavalAssets {
  readonly airWings: DetailedAirWingView[];
  readonly taskForces: DetailedTaskForceView[];
  readonly portShips: DetailedPortShipView[];
  readonly anchorCoordinates: HexCoord[];
}

/** Filters subtree-controlled air wings, task forces, and port ships once and collects their hex anchors. */
function collectSubtreeAirAndNavalAssets(
  input: BuildRolePromptInput,
  activeView: FowView | TheaterFowSlice,
  subtreeIds: ReadonlySet<CommandNodeId>,
  majorPowerId: MajorPowerId
): SubtreeAirAndNavalAssets {
  const theaterSlice = input.theaterSlice;
  const rawAirWings = theaterSlice ? theaterSlice.subtree_air_wings : input.fowView!.friendly_air_wings;
  const rawTaskForces = theaterSlice
    ? theaterSlice.subtree_task_forces
    : input.fowView!.friendly_task_forces;
  const rawPortShips = theaterSlice
    ? theaterSlice.subtree_port_ships
    : input.fowView!.friendly_port_ships;

  const airWings = filterSubtreeControlledEntities(
    rawAirWings,
    subtreeIds,
    majorPowerId,
    activeView.diplomacy
  );
  const taskForces = filterSubtreeControlledEntities(
    rawTaskForces,
    subtreeIds,
    majorPowerId,
    activeView.diplomacy
  );
  const portShips = filterSubtreeControlledEntities(
    rawPortShips,
    subtreeIds,
    majorPowerId,
    activeView.diplomacy
  );
  return {
    airWings,
    taskForces,
    portShips,
    anchorCoordinates: [
      ...airWings.map((airWing) => airWing.airfield_hex),
      ...taskForces.map((taskForce) => taskForce.sea_hex),
      ...portShips.map((portShip) => portShip.port_hex)
    ]
  };
}

/** Builds Bucket 3 air, naval, allied-in-AO, supply, and weather sections for theater roles. */
function buildTheaterBucketThreeSections(
  theaterSlice: TheaterFowSlice | undefined,
  activeView: FowView | TheaterFowSlice,
  airAndNavalAssets: SubtreeAirAndNavalAssets,
  sideId: SideId
): BucketSection[] {
  return [
    { key: "subtree_air_wings", kind: "list", items: airAndNavalAssets.airWings },
    { key: "subtree_task_forces", kind: "list", items: airAndNavalAssets.taskForces },
    { key: "subtree_port_ships", kind: "list", items: airAndNavalAssets.portShips },
    {
      key: "allied_in_ao_summary",
      kind: "list",
      items: buildAlliedInAoSummary(theaterSlice)
    },
    {
      key: "supply_summary",
      kind: "value",
      value: summarizeTheaterSupply(activeView.hexes, sideId, activeView.diplomacy)
    },
    { key: "weather_zones", kind: "value", value: activeView.weather_zones }
  ];
}

/** Builds Bucket 4 rear reserves, hexes, and optional logs with strictly zero memory blocks (`RSK-020`). */
function buildTheaterBucketFourSections(
  input: BuildRolePromptInput,
  activeView: FowView | TheaterFowSlice,
  rearUnits: readonly DetailedGroundUnitView[]
): BucketSection[] {
  const sections: BucketSection[] = [
    { key: "rear_ground_units", kind: "list", items: [...rearUnits] },
    { key: "hexes", kind: "list", items: [...activeView.hexes] }
  ];
  if (input.turnEventLog !== undefined && input.turnEventLog !== null) {
    sections.push({
      key: "turn_events",
      kind: "list",
      items: [...input.turnEventLog.entries]
    });
  }
  if (input.combatReportLog !== undefined && input.combatReportLog !== null) {
    sections.push({
      key: "combat_reports",
      kind: "list",
      items: [...input.combatReportLog.reports]
    });
  }
  return sections;
}

/**
 * Projects audited theater-role inputs (`TheaterFowSlice` preferred over `FowView`) into
 * prioritized Buckets 1–4 payloads with strictly zero Bucket 4 memory blocks.
 *
 * @param request - Theater prompt context, phase, topology, target theater ID, and frontline threshold.
 * @returns Structured `BuiltRoleBuckets` on success, or `SUBTREE_OWNERSHIP_VIOLATION` if the
 * target theater command subtree fails root validation or contains a `FieldHq` parent cycle.
 */
export function buildTheaterBuckets(
  request: TheaterBucketsRequest
): PromptMemoryResult<BuiltRoleBuckets> {
  const { input, phase, powerTopology, theaterCommandId, frontlineDistanceHexes } = request;
  const theaterSlice = input.theaterSlice;
  const activeView = theaterSlice ?? input.fowView!;
  const commandNodesMap = theaterSlice
    ? theaterSlice.subtree_command_nodes
    : input.fowView!.friendly_command_nodes;

  const subtreeResult = resolveCommandSubtree(
    commandNodesMap,
    theaterCommandId,
    input.majorPowerId,
    powerTopology.national_high_command
  );
  if (!subtreeResult.ok) {
    return subtreeResult;
  }

  const subtreeIds = subtreeResult.value.subtreeNodeIds;
  const rawGroundUnits = theaterSlice
    ? theaterSlice.subtree_ground_units
    : input.fowView!.friendly_ground_units;
  const spottedCoordinates = collectSpottedEnemyCoordinates(activeView);
  const partitionedUnits = partitionTheaterGroundUnits(
    rawGroundUnits,
    subtreeIds,
    input.majorPowerId,
    activeView.diplomacy,
    spottedCoordinates,
    frontlineDistanceHexes
  );
  const fieldHqSummary = collectSubtreeFieldHqSummaries(
    commandNodesMap,
    subtreeResult.value.fieldHqNodeIds,
    true
  );
  const airAndNavalAssets = collectSubtreeAirAndNavalAssets(
    input,
    activeView,
    subtreeIds,
    input.majorPowerId
  );
  const friendlyAnchorCoordinates: HexCoord[] = [
    ...partitionedUnits.anchorCoordinates,
    ...fieldHqSummary.anchorCoordinates,
    ...airAndNavalAssets.anchorCoordinates
  ];

  const bucketTwoSections: BucketSection[] = [
    { key: "frontline_ground_units", kind: "list", items: partitionedUnits.frontlineUnits },
    { key: "subtree_field_hqs", kind: "list", items: fieldHqSummary.fieldHqs },
    {
      key: "spotted_enemies",
      kind: "list",
      items: collectSortedSpottedContacts(activeView, friendlyAnchorCoordinates)
    }
  ];

  return okResult({
    bucket1: buildTheaterBucketOne(input, phase, powerTopology, theaterCommandId, activeView),
    bucket2: { label: "BUCKET_2:", sections: bucketTwoSections, omittedCount: 0 },
    bucket3: {
      label: "BUCKET_3:",
      sections: buildTheaterBucketThreeSections(
        theaterSlice,
        activeView,
        airAndNavalAssets,
        powerTopology.side_id
      ),
      omittedCount: 0
    },
    bucket4: {
      label: "BUCKET_4:",
      sections: buildTheaterBucketFourSections(input, activeView, partitionedUnits.rearUnits),
      omittedCount: 0
    }
  });
}
