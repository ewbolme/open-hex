/**
 * Priority-bucketed prompt data projection, Stage 1 report byte capping, national
 * front/theater aggregate summarization, retry-feedback tail capping, and
 * `estimateTokens` validation (`design.md` §2.3.3, `G-2`, `INV-6`).
 */

import type {
  CommandNodeId,
  FowView,
  HexCoord,
  MajorPowerId,
  PowerRoleTopology,
  RoleArchetype,
  StaffStagePhase,
  TheaterFowSlice
} from "@open-hex/protocol-types";
import {
  DEFAULT_FRONTLINE_DISTANCE_HEXES,
  DEFAULT_MAX_PROMPT_TOKENS,
  DEFAULT_MAX_STAGE1_REPORTS_TOTAL_BYTES,
  DEFAULT_MAX_STAGE1_REPORT_BYTES,
  DEFAULT_RETRY_RESERVE_TOKENS
} from "./constants.js";
import { findMinimumHexDistance } from "./hex_grid.js";
import {
  canonicalJsonStringify,
  cloneJsonValue,
  compareCodePoints,
  getOwnProperty,
  isPlainObject,
  isSafeIntegerInRange,
  okResult,
  singleDetailError,
  truncateUtf8ToBytes,
  utf8ByteLength
} from "./results.js";
import {
  isNationControlledByMajorPower,
  isNationOnSide,
  resolveCommandSubtree
} from "./subtree.js";
import type {
  BuildRolePromptInput,
  PromptBudgetConfig,
  PromptBudgetReport,
  PromptMemoryResult,
  RetryErrorFeedback,
  RetryErrorItem,
  ScopedTheaterSectorBrief,
  SectorStatus,
  StandingDirectivesSnapshot,
  TheaterStaffReportOutput,
  TruncatablePromptBucket
} from "./types.js";

/** Validated and defaulted prompt budget configuration. */
export interface ResolvedPromptBudgetConfig {
  readonly maxPromptTokens: number;
  readonly retryReserveTokens: number;
  readonly schemaInPrompt: "omit" | "compact";
  readonly maxStage1ReportBytes: number;
  readonly maxStage1ReportsTotalBytes: number;
  readonly frontlineDistanceHexes: number;
  readonly estimateTokens: (text: string) => number;
}

/** Severity rank for sorting Stage 1 theater staff reports descending. */
const SECTOR_STATUS_SEVERITY: Readonly<Record<SectorStatus, number>> = {
  critical: 4,
  pressured: 3,
  advancing: 2,
  holding: 1,
  inactive: 0
};

/** Default deterministic offline token estimator (`Math.ceil(utf8Bytes / 4)`). */
function defaultEstimateTokens(text: string): number {
  return Math.ceil(utf8ByteLength(text) / 4);
}

/** Validates and resolves `PromptBudgetConfig` with normative defaults. */
export function resolvePromptBudgetConfig(
  config?: PromptBudgetConfig
): PromptMemoryResult<ResolvedPromptBudgetConfig> {
  if (config !== undefined && !isPlainObject(config)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "PromptBudgetConfig must be an object.",
      "$.budgetConfig",
      "INVALID_CONFIGURATION",
      "Expected a plain object for budgetConfig."
    );
  }
  const typedConfig: PromptBudgetConfig = config ?? {};

  const maxPromptTokens = typedConfig.maxPromptTokens ?? DEFAULT_MAX_PROMPT_TOKENS;
  const retryReserveTokens = typedConfig.retryReserveTokens ?? DEFAULT_RETRY_RESERVE_TOKENS;
  const schemaInPrompt = typedConfig.schemaInPrompt ?? "omit";
  const maxStage1ReportBytes =
    typedConfig.maxStage1ReportBytes ?? DEFAULT_MAX_STAGE1_REPORT_BYTES;
  const maxStage1ReportsTotalBytes =
    typedConfig.maxStage1ReportsTotalBytes ?? DEFAULT_MAX_STAGE1_REPORTS_TOTAL_BYTES;
  const frontlineDistanceHexes =
    typedConfig.frontlineDistanceHexes ?? DEFAULT_FRONTLINE_DISTANCE_HEXES;
  const estimateTokens: (text: string) => number =
    typedConfig.estimateTokens ?? defaultEstimateTokens;

  if (
    !isSafeIntegerInRange(maxPromptTokens, 1, Number.MAX_SAFE_INTEGER) ||
    !isSafeIntegerInRange(retryReserveTokens, 0, Number.MAX_SAFE_INTEGER) ||
    !isSafeIntegerInRange(maxStage1ReportBytes, 1, Number.MAX_SAFE_INTEGER) ||
    !isSafeIntegerInRange(maxStage1ReportsTotalBytes, 1, Number.MAX_SAFE_INTEGER) ||
    !isSafeIntegerInRange(frontlineDistanceHexes, 0, Number.MAX_SAFE_INTEGER) ||
    (schemaInPrompt !== "omit" && schemaInPrompt !== "compact") ||
    typeof estimateTokens !== "function"
  ) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "PromptBudgetConfig contains invalid budget or schema option values.",
      "$.budgetConfig",
      "INVALID_CONFIGURATION",
      "Budget limits must be valid non-negative integers and estimateTokens must be a function."
    );
  }

  return okResult({
    maxPromptTokens,
    retryReserveTokens,
    schemaInPrompt,
    maxStage1ReportBytes,
    maxStage1ReportsTotalBytes,
    frontlineDistanceHexes,
    estimateTokens
  });
}

/** Invokes `estimateTokens` safely and fails closed on thrown errors or non-integer/negative values. */
export function safeEstimateTokens(
  estimator: (text: string) => number,
  text: string
): PromptMemoryResult<number> {
  let rawEstimate: unknown;
  try {
    rawEstimate = estimator(text);
  } catch {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Configured estimateTokens callback threw an exception.",
      "$.budgetConfig.estimateTokens",
      "ESTIMATOR_EXCEPTION",
      "estimateTokens callback must return a finite non-negative integer without throwing."
    );
  }
  if (
    typeof rawEstimate !== "number" ||
    !Number.isFinite(rawEstimate) ||
    !Number.isInteger(rawEstimate) ||
    rawEstimate < 0
  ) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Configured estimateTokens callback returned an invalid token count.",
      "$.budgetConfig.estimateTokens",
      "INVALID_ESTIMATOR_OUTPUT",
      "estimateTokens callback must return a finite non-negative integer."
    );
  }
  return okResult(rawEstimate);
}

/** Mutable copy of a Stage 1 report used during deterministic byte capping. */
interface MutableStage1Report {
  side_id: string;
  major_power_id: string;
  theater_command_id: string;
  role_id: string;
  turn: number;
  sector_status: SectorStatus;
  frontline_assessment: string;
  logistics_and_supply_summary: string;
  enemy_activity_summary: string;
  recommended_priorities: string[];
  resource_requests: string[];
}

/** Shrinks one string field on a mutable Stage 1 report to fit within `targetTotalBytes`. */
function shrinkReportStringField(
  report: MutableStage1Report,
  fieldName: "enemy_activity_summary" | "logistics_and_supply_summary" | "frontline_assessment",
  targetTotalBytes: number
): boolean {
  const currentValue = report[fieldName];
  if (currentValue.length === 0) {
    return false;
  }
  const currentBytes = utf8ByteLength(JSON.stringify(report));
  if (currentBytes <= targetTotalBytes) {
    return false;
  }
  const excessBytes = currentBytes - targetTotalBytes;
  const fieldBytes = utf8ByteLength(currentValue);
  const nextFieldBudget = Math.max(0, fieldBytes - excessBytes);
  report[fieldName] = truncateUtf8ToBytes(currentValue, nextFieldBudget);
  while (
    report[fieldName].length > 0 &&
    utf8ByteLength(JSON.stringify(report)) > targetTotalBytes
  ) {
    const shrunkBudget = Math.max(0, utf8ByteLength(report[fieldName]) - 8);
    report[fieldName] = truncateUtf8ToBytes(report[fieldName], shrunkBudget);
  }
  return true;
}

/** Trims secondary fields of one Stage 1 report until it fits within `byteCap`. */
function capSingleStage1Report(
  report: MutableStage1Report,
  byteCap: number,
  allowFrontlineTruncation: boolean
): void {
  while (utf8ByteLength(JSON.stringify(report)) > byteCap) {
    if (report.resource_requests.length > 0) {
      report.resource_requests.pop();
      continue;
    }
    if (report.recommended_priorities.length > 0) {
      report.recommended_priorities.pop();
      continue;
    }
    if (shrinkReportStringField(report, "enemy_activity_summary", byteCap)) {
      continue;
    }
    if (shrinkReportStringField(report, "logistics_and_supply_summary", byteCap)) {
      continue;
    }
    if (
      allowFrontlineTruncation &&
      shrinkReportStringField(report, "frontline_assessment", byteCap)
    ) {
      continue;
    }
    break;
  }
}

/** Sorts Stage 1 reports by severity DESC then `theater_command_id` ASC and enforces per-report and combined byte caps. */
export function sortAndCapStage1Reports(
  reports: readonly TheaterStaffReportOutput[],
  maxPerReportBytes: number,
  maxTotalBytes: number
): readonly TheaterStaffReportOutput[] {
  const sorted = [...reports]
    .sort((left, right) => {
      const severityDiff =
        SECTOR_STATUS_SEVERITY[right.sector_status] -
        SECTOR_STATUS_SEVERITY[left.sector_status];
      if (severityDiff !== 0) {
        return severityDiff;
      }
      return compareCodePoints(left.theater_command_id, right.theater_command_id);
    })
    .map((report) => cloneJsonValue(report) as unknown as MutableStage1Report);

  for (let index = 0; index < sorted.length; index += 1) {
    capSingleStage1Report(sorted[index]!, maxPerReportBytes, true);
  }

  for (let index = sorted.length - 1; index >= 0; index -= 1) {
    const currentTotal = utf8ByteLength(JSON.stringify(sorted));
    if (currentTotal <= maxTotalBytes) {
      break;
    }
    const excess = currentTotal - maxTotalBytes;
    const itemBytes = utf8ByteLength(JSON.stringify(sorted[index]!));
    const desiredItemBytes = Math.max(0, itemBytes - excess);
    capSingleStage1Report(sorted[index]!, desiredItemBytes, false);
  }

  for (let index = sorted.length - 1; index >= 0; index -= 1) {
    const currentTotal = utf8ByteLength(JSON.stringify(sorted));
    if (currentTotal <= maxTotalBytes) {
      break;
    }
    const excess = currentTotal - maxTotalBytes;
    const itemBytes = utf8ByteLength(JSON.stringify(sorted[index]!));
    const desiredItemBytes = Math.max(0, itemBytes - excess);
    capSingleStage1Report(sorted[index]!, desiredItemBytes, true);
  }

  while (sorted.length > 0 && utf8ByteLength(JSON.stringify(sorted)) > maxTotalBytes) {
    sorted.pop();
  }

  return sorted as unknown as readonly TheaterStaffReportOutput[];
}

/** Collects all spotted enemy coordinates from a `FowView` or `TheaterFowSlice`. */
function collectSpottedEnemyCoords(
  view: Pick<
    FowView,
    | "spotted_ground_units"
    | "spotted_task_forces"
    | "spotted_air_wings"
    | "spotted_port_ships"
    | "spotted_field_hqs"
  >
): HexCoord[] {
  const coords: HexCoord[] = [];
  for (const unit of Object.values(view.spotted_ground_units)) {
    coords.push(unit.hex);
  }
  for (const taskForce of Object.values(view.spotted_task_forces)) {
    coords.push(taskForce.sea_hex);
  }
  for (const airWing of Object.values(view.spotted_air_wings)) {
    coords.push(airWing.airfield_hex);
  }
  for (const portShip of Object.values(view.spotted_port_ships)) {
    coords.push(portShip.port_hex);
  }
  for (const fieldHq of Object.values(view.spotted_field_hqs)) {
    coords.push(fieldHq.hex);
  }
  return coords;
}

/** Computes compact per-theater national force aggregates from `fowView` using the shared cycle-guarded subtree resolver. */
function buildNationalTheaterAggregates(
  fowView: FowView,
  powerTopology: PowerRoleTopology,
  majorPowerId: MajorPowerId,
  activeTheaterIds: readonly CommandNodeId[],
  frontlineDistanceHexes: number
): PromptMemoryResult<readonly Record<string, unknown>[]> {
  const spottedCoords = collectSpottedEnemyCoords(fowView);
  const aggregates: Record<string, unknown>[] = [];

  for (let index = 0; index < activeTheaterIds.length; index += 1) {
    const theaterId = activeTheaterIds[index]!;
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
    const anchorCoords: HexCoord[] = [];
    let groundUnitCount = 0;
    let totalStrengthBps = 0;
    let frontlineUnitCount = 0;

    for (const unit of Object.values(fowView.friendly_ground_units)) {
      if (
        !subtreeIds.has(unit.command_node_id) ||
        !isNationControlledByMajorPower(unit.owner_nation, majorPowerId, fowView.diplomacy)
      ) {
        continue;
      }
      groundUnitCount += 1;
      totalStrengthBps += unit.strength_bps;
      let isFrontline = unit.strength_bps < 10_000;
      if (unit.location.kind === "land_hex") {
        anchorCoords.push(unit.location.coord);
        if (
          !isFrontline &&
          findMinimumHexDistance(unit.location.coord, spottedCoords) <= frontlineDistanceHexes
        ) {
          isFrontline = true;
        }
      }
      if (isFrontline) {
        frontlineUnitCount += 1;
      }
    }

    const fieldHqs: Record<string, unknown>[] = [];
    for (
      let fieldHqIndex = 0;
      fieldHqIndex < subtreeResult.value.fieldHqNodeIds.length;
      fieldHqIndex += 1
    ) {
      const fieldHqId = subtreeResult.value.fieldHqNodeIds[fieldHqIndex]!;
      const fieldHqNode = fowView.friendly_command_nodes[fieldHqId]!;
      if (fieldHqNode.kind.kind === "field_hq") {
        anchorCoords.push(fieldHqNode.kind.hex);
        fieldHqs.push({ command_node_id: fieldHqId, hex: fieldHqNode.kind.hex });
      }
    }

    let airWingCount = 0;
    for (const airWing of Object.values(fowView.friendly_air_wings)) {
      if (
        subtreeIds.has(airWing.command_node_id) &&
        isNationControlledByMajorPower(airWing.owner_nation, majorPowerId, fowView.diplomacy)
      ) {
        airWingCount += 1;
        anchorCoords.push(airWing.airfield_hex);
      }
    }

    let taskForceCount = 0;
    for (const taskForce of Object.values(fowView.friendly_task_forces)) {
      if (
        subtreeIds.has(taskForce.command_node_id) &&
        isNationControlledByMajorPower(taskForce.owner_nation, majorPowerId, fowView.diplomacy)
      ) {
        taskForceCount += 1;
        anchorCoords.push(taskForce.sea_hex);
      }
    }

    let portShipCount = 0;
    for (const portShip of Object.values(fowView.friendly_port_ships)) {
      if (
        subtreeIds.has(portShip.command_node_id) &&
        isNationControlledByMajorPower(portShip.owner_nation, majorPowerId, fowView.diplomacy)
      ) {
        portShipCount += 1;
        anchorCoords.push(portShip.port_hex);
      }
    }

    let nearbySpottedEnemies = 0;
    const nearbyRadius = frontlineDistanceHexes * 2;
    for (let enemyIndex = 0; enemyIndex < spottedCoords.length; enemyIndex += 1) {
      if (findMinimumHexDistance(spottedCoords[enemyIndex]!, anchorCoords) <= nearbyRadius) {
        nearbySpottedEnemies += 1;
      }
    }

    let supplyGood = 0;
    let supplyModerate = 0;
    let supplyLow = 0;
    for (let hexIndex = 0; hexIndex < fowView.hexes.length; hexIndex += 1) {
      const hex = fowView.hexes[hexIndex]!;
      if (
        hex.supply_level !== null &&
        hex.supply_level !== undefined &&
        hex.owner !== null &&
        hex.owner !== undefined &&
        isNationControlledByMajorPower(hex.owner, majorPowerId, fowView.diplomacy) &&
        (anchorCoords.length === 0 ||
          findMinimumHexDistance(hex.coord, anchorCoords) <= nearbyRadius)
      ) {
        if (hex.supply_level >= 7_000) {
          supplyGood += 1;
        } else if (hex.supply_level >= 3_000) {
          supplyModerate += 1;
        } else {
          supplyLow += 1;
        }
      }
    }

    aggregates.push({
      theater_command_id: theaterId,
      ground_unit_count: groundUnitCount,
      total_strength_bps: totalStrengthBps,
      average_strength_bps:
        groundUnitCount === 0 ? 0 : Math.floor(totalStrengthBps / groundUnitCount),
      frontline_unit_count: frontlineUnitCount,
      field_hq_count: fieldHqs.length,
      field_hqs: fieldHqs,
      air_wing_count: airWingCount,
      task_force_count: taskForceCount,
      port_ship_count: portShipCount,
      nearby_spotted_enemies: nearbySpottedEnemies,
      supply_distribution: { good: supplyGood, moderate: supplyModerate, low: supplyLow }
    });
  }

  return okResult(aggregates);
}

/** Mutable section inside a packable prompt bucket. */
type BucketSection =
  | { readonly key: string; readonly kind: "list"; items: unknown[] }
  | { readonly key: string; readonly kind: "value"; value: unknown };

/** Mutable packable bucket supporting deterministic lowest-priority item eviction. */
interface PackableBucket {
  readonly label: string;
  readonly sections: BucketSection[];
  omittedCount: number;
}

/** Renders a packable bucket deterministically, adding an omission marker whenever items were dropped. */
function renderPackableBucket(bucket: PackableBucket): string {
  const payload: Record<string, unknown> = {};
  for (let index = 0; index < bucket.sections.length; index += 1) {
    const section = bucket.sections[index]!;
    if (section.kind === "list") {
      if (section.items.length > 0 || bucket.omittedCount > 0) {
        payload[section.key] = section.items;
      }
    } else if (section.value !== null && section.value !== undefined) {
      payload[section.key] = section.value;
    }
  }
  if (bucket.omittedCount > 0) {
    payload.omitted_count = bucket.omittedCount;
    payload.truncation_reason = "max_prompt_tokens";
  }
  return `${bucket.label}\n${canonicalJsonStringify(payload)}`;
}

/** Drops one lowest-priority item or optional section from `bucket`, returning false if exhausted. */
function dropOneFromBucket(bucket: PackableBucket): boolean {
  for (let index = bucket.sections.length - 1; index >= 0; index -= 1) {
    const section = bucket.sections[index]!;
    if (section.kind === "list") {
      if (section.items.length > 0) {
        section.items.pop();
        bucket.omittedCount += 1;
        return true;
      }
    } else if (section.value !== null && section.value !== undefined) {
      section.value = null;
      bucket.omittedCount += 1;
      return true;
    }
  }
  return false;
}

/** Drops lowest-priority items from `bucket` until its rendered token count fits within `tokenBudget`. */
function packSingleBucket(
  bucket: PackableBucket,
  tokenBudget: number,
  estimator: (text: string) => number
): PromptMemoryResult<{ readonly text: string; readonly tokens: number }> {
  let rendered = renderPackableBucket(bucket);
  let tokensResult = safeEstimateTokens(estimator, rendered);
  if (!tokensResult.ok) {
    return tokensResult;
  }

  while (tokensResult.value > tokenBudget && dropOneFromBucket(bucket)) {
    rendered = renderPackableBucket(bucket);
    tokensResult = safeEstimateTokens(estimator, rendered);
    if (!tokensResult.ok) {
      return tokensResult;
    }
  }

  return okResult({ text: rendered, tokens: tokensResult.value });
}

/** Builds Bucket 1–4 payloads for national roles (`intelligence_office`, `civilian_leadership`, `high_command`). */
function buildNationalBuckets(
  input: BuildRolePromptInput,
  archetype: RoleArchetype,
  phase: StaffStagePhase,
  powerTopology: PowerRoleTopology,
  activeTheaterIds: readonly CommandNodeId[],
  budgetConfig: ResolvedPromptBudgetConfig
): PromptMemoryResult<{
  readonly bucket1: Record<string, unknown>;
  readonly bucket2: PackableBucket;
  readonly bucket3: PackableBucket;
  readonly bucket4: PackableBucket;
}> {
  const fowView = input.fowView!;
  const majorPowerId = input.majorPowerId;
  const sideId = powerTopology.side_id;

  const ownPendingDecisions = Object.keys(fowView.diplomacy.pending_decisions)
    .filter((decisionId) => fowView.diplomacy.pending_decisions[decisionId] === majorPowerId)
    .sort(compareCodePoints);

  const majorPowerSummary: Record<string, unknown> = {};
  const sortedPowers = Object.keys(fowView.diplomacy.major_powers).sort(compareCodePoints);
  for (let index = 0; index < sortedPowers.length; index += 1) {
    const powerId = sortedPowers[index]!;
    const powerView = fowView.diplomacy.major_powers[powerId]!;
    majorPowerSummary[powerId] = {
      side_id: powerView.side_id,
      belligerent: powerView.belligerent,
      capitulated: powerView.capitulated,
      morale_bps: powerId === majorPowerId ? powerView.morale_bps : undefined,
      mobilization_bps: powerId === majorPowerId ? powerView.mobilization_bps : undefined
    };
  }

  const effectiveDirectives: StandingDirectivesSnapshot | null =
    archetype === "civilian_leadership" || archetype === "high_command"
      ? (input.standingDirectives ?? input.strategicBank?.active_standing_directives ?? null)
      : null;

  const bucket1: Record<string, unknown> = {
    header: {
      side_id: sideId,
      major_power_id: majorPowerId,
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
    own_pending_decisions: ownPendingDecisions,
    own_diplomacy_summary: majorPowerSummary
  };
  if (effectiveDirectives !== null) {
    bucket1.standing_directives = effectiveDirectives;
  }
  if (input.priorStage2Delta !== undefined && input.priorStage2Delta !== null) {
    bucket1.prior_stage2_delta = input.priorStage2Delta;
  }

  const aggregatesResult = buildNationalTheaterAggregates(
    fowView,
    powerTopology,
    majorPowerId,
    activeTheaterIds,
    budgetConfig.frontlineDistanceHexes
  );
  if (!aggregatesResult.ok) {
    return aggregatesResult;
  }

  const cappedReports =
    input.stage1Reports !== undefined
      ? sortAndCapStage1Reports(
          input.stage1Reports,
          budgetConfig.maxStage1ReportBytes,
          budgetConfig.maxStage1ReportsTotalBytes
        )
      : [];

  const allSightings = input.intelBank?.sightings ?? [];
  const topSightings = allSightings.slice(0, 16);
  const secondarySightings = allSightings.slice(16);

  const bucket2Sections: BucketSection[] = [
    { key: "theater_aggregates", kind: "list", items: [...aggregatesResult.value] },
    { key: "stage1_reports", kind: "list", items: [...cappedReports] }
  ];
  if (
    (archetype === "civilian_leadership" || archetype === "high_command") &&
    input.intelligenceOutput !== undefined &&
    input.intelligenceOutput !== null
  ) {
    bucket2Sections.push({
      key: "intelligence_output",
      kind: "value",
      value: input.intelligenceOutput
    });
  }
  if (topSightings.length > 0) {
    bucket2Sections.push({ key: "priority_sightings", kind: "list", items: [...topSightings] });
  }

  const alliedPowersReadOnly: Record<string, unknown>[] = [];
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
    alliedPowersReadOnly.push({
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

  const bucket3Sections: BucketSection[] = [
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
    { key: "allied_powers_read_only", kind: "list", items: alliedPowersReadOnly },
    { key: "minor_nations", kind: "value", value: fowView.diplomacy.minor_nations },
    { key: "weather_zones", kind: "value", value: fowView.weather_zones }
  ];

  const bucket4Sections: BucketSection[] = [];
  if (archetype === "intelligence_office" && input.intelBank !== undefined && input.intelBank !== null) {
    bucket4Sections.push({
      key: "intel_analytical",
      kind: "value",
      value: input.intelBank.analytical
    });
    if (secondarySightings.length > 0) {
      bucket4Sections.push({
        key: "secondary_sightings",
        kind: "list",
        items: [...secondarySightings]
      });
    }
  } else if (
    (archetype === "civilian_leadership" || archetype === "high_command") &&
    input.strategicBank !== undefined &&
    input.strategicBank !== null
  ) {
    if (input.strategicBank.strategic_notes.length > 0) {
      bucket4Sections.push({
        key: "strategic_notes",
        kind: "list",
        items: [...input.strategicBank.strategic_notes]
      });
    }
    if (input.strategicBank.directive_history.length > 0) {
      bucket4Sections.push({
        key: "directive_history",
        kind: "list",
        items: [...input.strategicBank.directive_history]
      });
    }
  }
  if (input.turnEventLog !== undefined && input.turnEventLog !== null) {
    bucket4Sections.push({
      key: "turn_events",
      kind: "list",
      items: [...input.turnEventLog.entries]
    });
  }
  if (input.combatReportLog !== undefined && input.combatReportLog !== null) {
    bucket4Sections.push({
      key: "combat_reports",
      kind: "list",
      items: [...input.combatReportLog.reports]
    });
  }

  return okResult({
    bucket1,
    bucket2: { label: "BUCKET_2:", sections: bucket2Sections, omittedCount: 0 },
    bucket3: { label: "BUCKET_3:", sections: bucket3Sections, omittedCount: 0 },
    bucket4: { label: "BUCKET_4:", sections: bucket4Sections, omittedCount: 0 }
  });
}

/** Builds Bucket 1–4 payloads for theater roles (`report` and `operational`). */
function buildTheaterBuckets(
  input: BuildRolePromptInput,
  phase: StaffStagePhase,
  powerTopology: PowerRoleTopology,
  theaterCommandId: CommandNodeId,
  budgetConfig: ResolvedPromptBudgetConfig
): PromptMemoryResult<{
  readonly bucket1: Record<string, unknown>;
  readonly bucket2: PackableBucket;
  readonly bucket3: PackableBucket;
  readonly bucket4: PackableBucket;
}> {
  const majorPowerId = input.majorPowerId;
  const sideId = powerTopology.side_id;
  const theaterSlice: TheaterFowSlice | undefined = input.theaterSlice;
  const activeView = theaterSlice ?? input.fowView!;

  const commandNodesMap = theaterSlice
    ? theaterSlice.subtree_command_nodes
    : input.fowView!.friendly_command_nodes;
  const subtreeResult = resolveCommandSubtree(
    commandNodesMap,
    theaterCommandId,
    majorPowerId,
    powerTopology.national_high_command
  );
  if (!subtreeResult.ok) {
    return subtreeResult;
  }
  const subtreeIds = subtreeResult.value.subtreeNodeIds;

  const ownPendingDecisions = Object.keys(activeView.diplomacy.pending_decisions)
    .filter((decisionId) => activeView.diplomacy.pending_decisions[decisionId] === majorPowerId)
    .sort(compareCodePoints);

  const resolvedDirectives =
    input.standingDirectives ?? input.strategicBank?.active_standing_directives ?? null;
  const targetTheaterDirective =
    resolvedDirectives?.theater_directives.find(
      (entry) => entry.theater_command_id === theaterCommandId
    ) ?? null;

  const scopedDirectives =
    resolvedDirectives !== null
      ? {
          national_intent: resolvedDirectives.national_intent,
          source: resolvedDirectives.source,
          turn: resolvedDirectives.turn,
          theater_directive: targetTheaterDirective
        }
      : null;

  let scopedBrief: ScopedTheaterSectorBrief | null = null;
  if (phase === "operational") {
    if (input.sectorBrief !== undefined && input.sectorBrief !== null) {
      scopedBrief = input.sectorBrief;
    } else if (input.intelBank !== undefined && input.intelBank !== null) {
      const bankBrief = input.intelBank.analytical.sector_briefs.find(
        (entry) => entry.theater_command_id === theaterCommandId
      );
      if (bankBrief !== undefined) {
        scopedBrief = {
          side_id: input.intelBank.side_id,
          major_power_id: input.intelBank.major_power_id,
          turn: input.intelBank.analytical.last_analytical_turn,
          brief: bankBrief
        };
      }
    }
  }

  const bucket1: Record<string, unknown> = {
    header: {
      side_id: sideId,
      major_power_id: majorPowerId,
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
    own_pending_decisions: ownPendingDecisions
  };
  if (scopedDirectives !== null) {
    bucket1.standing_directives = scopedDirectives;
  }
  if (scopedBrief !== null) {
    bucket1.sector_brief = scopedBrief;
  }

  const rawGroundUnits = theaterSlice
    ? theaterSlice.subtree_ground_units
    : input.fowView!.friendly_ground_units;
  const rawAirWings = theaterSlice
    ? theaterSlice.subtree_air_wings
    : input.fowView!.friendly_air_wings;
  const rawTaskForces = theaterSlice
    ? theaterSlice.subtree_task_forces
    : input.fowView!.friendly_task_forces;
  const rawPortShips = theaterSlice
    ? theaterSlice.subtree_port_ships
    : input.fowView!.friendly_port_ships;

  const spottedCoords = collectSpottedEnemyCoords(activeView);
  const frontlineUnits: unknown[] = [];
  const rearUnits: unknown[] = [];
  const friendlyAnchorCoords: HexCoord[] = [];

  const sortedUnitIds = Object.keys(rawGroundUnits).sort(compareCodePoints);
  for (let index = 0; index < sortedUnitIds.length; index += 1) {
    const unit = rawGroundUnits[sortedUnitIds[index]!]!;
    if (
      !subtreeIds.has(unit.command_node_id) ||
      !isNationControlledByMajorPower(unit.owner_nation, majorPowerId, activeView.diplomacy)
    ) {
      continue;
    }
    let isFrontline = unit.strength_bps < 10_000;
    if (unit.location.kind === "land_hex") {
      friendlyAnchorCoords.push(unit.location.coord);
      if (
        !isFrontline &&
        findMinimumHexDistance(unit.location.coord, spottedCoords) <=
          budgetConfig.frontlineDistanceHexes
      ) {
        isFrontline = true;
      }
    }
    if (isFrontline) {
      frontlineUnits.push(unit);
    } else {
      rearUnits.push(unit);
    }
  }

  const activeFieldHqs: unknown[] = [];
  for (let index = 0; index < subtreeResult.value.fieldHqNodeIds.length; index += 1) {
    const fieldHqId = subtreeResult.value.fieldHqNodeIds[index]!;
    const fieldHqNode = commandNodesMap[fieldHqId]!;
    if (fieldHqNode.kind.kind === "field_hq") {
      friendlyAnchorCoords.push(fieldHqNode.kind.hex);
      activeFieldHqs.push({
        command_node_id: fieldHqId,
        hex: fieldHqNode.kind.hex,
        parent: fieldHqNode.parent
      });
    }
  }

  const spottedContacts: {
    readonly distance: number;
    readonly kind: string;
    readonly id: string;
    readonly entry: unknown;
  }[] = [];
  for (const unit of Object.values(activeView.spotted_ground_units)) {
    spottedContacts.push({
      distance: findMinimumHexDistance(unit.hex, friendlyAnchorCoords),
      kind: "ground_unit",
      id: unit.unit_id,
      entry: { entity_kind: "ground_unit", ...unit }
    });
  }
  for (const fieldHq of Object.values(activeView.spotted_field_hqs)) {
    spottedContacts.push({
      distance: findMinimumHexDistance(fieldHq.hex, friendlyAnchorCoords),
      kind: "field_hq",
      id: fieldHq.command_node_id,
      entry: { entity_kind: "field_hq", ...fieldHq }
    });
  }
  for (const taskForce of Object.values(activeView.spotted_task_forces)) {
    spottedContacts.push({
      distance: findMinimumHexDistance(taskForce.sea_hex, friendlyAnchorCoords),
      kind: "task_force",
      id: taskForce.task_force_id,
      entry: { entity_kind: "task_force", ...taskForce }
    });
  }
  for (const airWing of Object.values(activeView.spotted_air_wings)) {
    spottedContacts.push({
      distance: findMinimumHexDistance(airWing.airfield_hex, friendlyAnchorCoords),
      kind: "air_wing",
      id: airWing.air_wing_id,
      entry: { entity_kind: "air_wing", ...airWing }
    });
  }
  for (const portShip of Object.values(activeView.spotted_port_ships)) {
    spottedContacts.push({
      distance: findMinimumHexDistance(portShip.port_hex, friendlyAnchorCoords),
      kind: "port_ship",
      id: portShip.ship_id,
      entry: { entity_kind: "port_ship", ...portShip }
    });
  }
  spottedContacts.sort((left, right) => {
    if (left.distance !== right.distance) {
      return left.distance - right.distance;
    }
    const kindComparison = compareCodePoints(left.kind, right.kind);
    return kindComparison !== 0 ? kindComparison : compareCodePoints(left.id, right.id);
  });

  const bucket2Sections: BucketSection[] = [
    { key: "frontline_ground_units", kind: "list", items: frontlineUnits },
    { key: "subtree_field_hqs", kind: "list", items: activeFieldHqs },
    {
      key: "spotted_enemies",
      kind: "list",
      items: spottedContacts.map((contact) => contact.entry)
    }
  ];

  const airWingsList = Object.keys(rawAirWings)
    .sort(compareCodePoints)
    .map((id) => rawAirWings[id]!)
    .filter(
      (wing) =>
        subtreeIds.has(wing.command_node_id) &&
        isNationControlledByMajorPower(wing.owner_nation, majorPowerId, activeView.diplomacy)
    );
  const taskForcesList = Object.keys(rawTaskForces)
    .sort(compareCodePoints)
    .map((id) => rawTaskForces[id]!)
    .filter(
      (taskForce) =>
        subtreeIds.has(taskForce.command_node_id) &&
        isNationControlledByMajorPower(taskForce.owner_nation, majorPowerId, activeView.diplomacy)
    );
  const portShipsList = Object.keys(rawPortShips)
    .sort(compareCodePoints)
    .map((id) => rawPortShips[id]!)
    .filter(
      (ship) =>
        subtreeIds.has(ship.command_node_id) &&
        isNationControlledByMajorPower(ship.owner_nation, majorPowerId, activeView.diplomacy)
    );

  const alliedInAoSummary = theaterSlice
    ? Object.keys(theaterSlice.allied_in_ao_ground_units)
        .sort(compareCodePoints)
        .map((id) => {
          const unit = theaterSlice.allied_in_ao_ground_units[id]!;
          return {
            unit_id: unit.unit_id,
            owner_nation: unit.owner_nation,
            location: unit.location,
            strength_bps: unit.strength_bps
          };
        })
    : [];

  let friendlySupplyHexCount = 0;
  let friendlySupplyTotal = 0;
  for (let index = 0; index < activeView.hexes.length; index += 1) {
    const hex = activeView.hexes[index]!;
    if (
      hex.supply_level !== null &&
      hex.supply_level !== undefined &&
      hex.owner !== null &&
      hex.owner !== undefined &&
      isNationOnSide(hex.owner, sideId, activeView.diplomacy)
    ) {
      friendlySupplyHexCount += 1;
      friendlySupplyTotal += hex.supply_level;
    }
  }

  const bucket3Sections: BucketSection[] = [
    { key: "subtree_air_wings", kind: "list", items: airWingsList },
    { key: "subtree_task_forces", kind: "list", items: taskForcesList },
    { key: "subtree_port_ships", kind: "list", items: portShipsList },
    { key: "allied_in_ao_summary", kind: "list", items: alliedInAoSummary },
    {
      key: "supply_summary",
      kind: "value",
      value: {
        friendly_supply_hexes: friendlySupplyHexCount,
        average_supply_level:
          friendlySupplyHexCount === 0
            ? 0
            : Math.floor(friendlySupplyTotal / friendlySupplyHexCount)
      }
    },
    { key: "weather_zones", kind: "value", value: activeView.weather_zones }
  ];

  // Strictly zero Bucket 4 memory blocks on theater commanders (RSK-020).
  const bucket4Sections: BucketSection[] = [
    { key: "rear_ground_units", kind: "list", items: rearUnits },
    { key: "hexes", kind: "list", items: [...activeView.hexes] }
  ];
  if (input.turnEventLog !== undefined && input.turnEventLog !== null) {
    bucket4Sections.push({
      key: "turn_events",
      kind: "list",
      items: [...input.turnEventLog.entries]
    });
  }
  if (input.combatReportLog !== undefined && input.combatReportLog !== null) {
    bucket4Sections.push({
      key: "combat_reports",
      kind: "list",
      items: [...input.combatReportLog.reports]
    });
  }

  return okResult({
    bucket1,
    bucket2: { label: "BUCKET_2:", sections: bucket2Sections, omittedCount: 0 },
    bucket3: { label: "BUCKET_3:", sections: bucket3Sections, omittedCount: 0 },
    bucket4: { label: "BUCKET_4:", sections: bucket4Sections, omittedCount: 0 }
  });
}

/** Formats and caps `retryFeedback` strictly within `retryReserveTokens` on UTF-8 code-point boundaries. */
function serializeCappedRetryFeedback(
  retryFeedback: RetryErrorFeedback,
  retryReserveTokens: number,
  estimator: (text: string) => number
): PromptMemoryResult<{
  readonly text: string;
  readonly tokens: number;
  readonly truncated: boolean;
}> {
  const minimalFraming = `RETRY_FEEDBACK:\n${canonicalJsonStringify({ errors: [] })}`;
  const floorTokens = safeEstimateTokens(estimator, minimalFraming);
  if (!floorTokens.ok) {
    return floorTokens;
  }
  if (floorTokens.value > retryReserveTokens) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "retryReserveTokens is too small to fit the minimal retry feedback framing floor.",
      "$.budgetConfig.retryReserveTokens",
      "RETRY_RESERVE_TOO_SMALL",
      "Increase retryReserveTokens when supplying retryFeedback."
    );
  }

  const fullText = `RETRY_FEEDBACK:\n${canonicalJsonStringify({
    errors: retryFeedback.errors,
    phase: retryFeedback.phase,
    role_id: retryFeedback.role_id,
    theater_command_id: retryFeedback.theater_command_id,
    turn: retryFeedback.turn
  })}`;
  const fullTokens = safeEstimateTokens(estimator, fullText);
  if (!fullTokens.ok) {
    return fullTokens;
  }
  if (fullTokens.value <= retryReserveTokens) {
    return okResult({ text: fullText, tokens: fullTokens.value, truncated: false });
  }

  const keptErrors: RetryErrorItem[] = [];
  for (let index = 0; index < retryFeedback.errors.length; index += 1) {
    const candidateErrors = [...keptErrors, retryFeedback.errors[index]!];
    const omittedCount = retryFeedback.errors.length - candidateErrors.length;
    const candidateText = `RETRY_FEEDBACK:\n${canonicalJsonStringify({
      errors: candidateErrors,
      omitted_count: omittedCount,
      truncation_reason: "max_prompt_tokens"
    })}`;
    const candidateTokens = safeEstimateTokens(estimator, candidateText);
    if (!candidateTokens.ok) {
      return candidateTokens;
    }
    if (candidateTokens.value <= retryReserveTokens) {
      keptErrors.push(retryFeedback.errors[index]!);
    } else {
      break;
    }
  }

  if (keptErrors.length === 0 && retryFeedback.errors.length > 0) {
    const firstItem = retryFeedback.errors[0]!;
    let summaryLimit = utf8ByteLength(firstItem.summary);
    while (summaryLimit > 0) {
      summaryLimit = Math.floor(summaryLimit / 2);
      const clampedItem: RetryErrorItem = {
        code: firstItem.code,
        path: truncateUtf8ToBytes(firstItem.path, 64),
        summary: truncateUtf8ToBytes(firstItem.summary, summaryLimit)
      };
      const candidateText = `RETRY_FEEDBACK:\n${canonicalJsonStringify({
        errors: [clampedItem],
        omitted_count: retryFeedback.errors.length - 1,
        truncation_reason: "max_prompt_tokens"
      })}`;
      const candidateTokens = safeEstimateTokens(estimator, candidateText);
      if (!candidateTokens.ok) {
        return candidateTokens;
      }
      if (candidateTokens.value <= retryReserveTokens) {
        return okResult({ text: candidateText, tokens: candidateTokens.value, truncated: true });
      }
    }
  }

  const finalText = `RETRY_FEEDBACK:\n${canonicalJsonStringify({
    errors: keptErrors,
    omitted_count: retryFeedback.errors.length - keptErrors.length,
    truncation_reason: "max_prompt_tokens"
  })}`;
  const finalTokens = safeEstimateTokens(estimator, finalText);
  if (!finalTokens.ok) {
    return finalTokens;
  }
  if (finalTokens.value > retryReserveTokens) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "retryReserveTokens cannot accommodate the truncated retry feedback envelope.",
      "$.budgetConfig.retryReserveTokens",
      "RETRY_RESERVE_TOO_SMALL",
      "Increase retryReserveTokens when supplying retryFeedback."
    );
  }
  return okResult({ text: finalText, tokens: finalTokens.value, truncated: true });
}

/**
 * Packs Buckets 1–4 and optional tail `retryFeedback` within `budgetConfig.maxPromptTokens`,
 * reserving `retryReserveTokens` upfront and enforcing final post-serialization token bounds.
 */
export function packRolePromptContext(params: {
  readonly input: BuildRolePromptInput;
  readonly archetype: RoleArchetype;
  readonly phase: StaffStagePhase;
  readonly powerTopology: PowerRoleTopology;
  readonly commandNodeId: CommandNodeId;
  readonly activeTheaterIds: readonly CommandNodeId[];
  readonly staticPrefix: string;
  readonly budgetConfig: ResolvedPromptBudgetConfig;
}): PromptMemoryResult<{
  readonly dynamicContext: string;
  readonly budgetReport: PromptBudgetReport;
}> {
  const { input, archetype, phase, powerTopology, commandNodeId, activeTheaterIds, staticPrefix, budgetConfig } =
    params;

  const builtBuckets =
    archetype === "theater_branch_commander"
      ? buildTheaterBuckets(input, phase, powerTopology, commandNodeId, budgetConfig)
      : buildNationalBuckets(input, archetype, phase, powerTopology, activeTheaterIds, budgetConfig);
  if (!builtBuckets.ok) {
    return builtBuckets;
  }

  const { bucket1, bucket2, bucket3, bucket4 } = builtBuckets.value;
  const staticTokensResult = safeEstimateTokens(budgetConfig.estimateTokens, staticPrefix);
  if (!staticTokensResult.ok) {
    return staticTokensResult;
  }
  const bucket1Text = `BUCKET_1:\n${canonicalJsonStringify(bucket1)}`;
  const bucket1TokensResult = safeEstimateTokens(budgetConfig.estimateTokens, bucket1Text);
  if (!bucket1TokensResult.ok) {
    return bucket1TokensResult;
  }

  const mandatoryCombinedResult = safeEstimateTokens(
    budgetConfig.estimateTokens,
    `${staticPrefix}\n${bucket1Text}`
  );
  if (!mandatoryCombinedResult.ok) {
    return mandatoryCombinedResult;
  }

  const staticTokens = staticTokensResult.value;
  const bucket1Tokens = bucket1TokensResult.value;
  const bucketsMaxCeiling = budgetConfig.maxPromptTokens - budgetConfig.retryReserveTokens;

  if (
    staticTokens + bucket1Tokens > bucketsMaxCeiling ||
    mandatoryCombinedResult.value > bucketsMaxCeiling
  ) {
    return singleDetailError(
      "PROMPT_BUDGET_INSUFFICIENT",
      "Configured maxPromptTokens cannot fit staticPrefix, mandatory Bucket 1, and retryReserveTokens.",
      "$.budgetConfig.maxPromptTokens",
      "PROMPT_BUDGET_INSUFFICIENT",
      "Increase maxPromptTokens or reduce retryReserveTokens."
    );
  }

  let remainingTokens = bucketsMaxCeiling - staticTokens - bucket1Tokens;
  const packedBucket2 = packSingleBucket(bucket2, remainingTokens, budgetConfig.estimateTokens);
  if (!packedBucket2.ok) {
    return packedBucket2;
  }
  remainingTokens = Math.max(0, remainingTokens - packedBucket2.value.tokens);

  const packedBucket3 = packSingleBucket(bucket3, remainingTokens, budgetConfig.estimateTokens);
  if (!packedBucket3.ok) {
    return packedBucket3;
  }
  remainingTokens = Math.max(0, remainingTokens - packedBucket3.value.tokens);

  const packedBucket4 = packSingleBucket(bucket4, remainingTokens, budgetConfig.estimateTokens);
  if (!packedBucket4.ok) {
    return packedBucket4;
  }

  let bucket2Text = packedBucket2.value.text;
  let bucket3Text = packedBucket3.value.text;
  let bucket4Text = packedBucket4.value.text;
  let bucket2Tokens = packedBucket2.value.tokens;
  let bucket3Tokens = packedBucket3.value.tokens;
  let bucket4Tokens = packedBucket4.value.tokens;

  let bucketsContext = `${bucket1Text}\n${bucket2Text}\n${bucket3Text}\n${bucket4Text}`;
  let combinedBucketsTokensResult = safeEstimateTokens(
    budgetConfig.estimateTokens,
    `${staticPrefix}\n${bucketsContext}`
  );
  if (!combinedBucketsTokensResult.ok) {
    return combinedBucketsTokensResult;
  }

  // Bounded re-packing loop for non-additive custom tokenizers.
  while (combinedBucketsTokensResult.value > bucketsMaxCeiling) {
    const dropped =
      dropOneFromBucket(bucket4) ||
      dropOneFromBucket(bucket3) ||
      dropOneFromBucket(bucket2);
    if (!dropped) {
      return singleDetailError(
        "PROMPT_BUDGET_INSUFFICIENT",
        "Serialized prompt exceeds maxPromptTokens even after exhausting Buckets 4, 3, and 2.",
        "$.budgetConfig.maxPromptTokens",
        "PROMPT_BUDGET_INSUFFICIENT",
        "Non-additive token estimate exceeds configured maxPromptTokens."
      );
    }
    bucket2Text = renderPackableBucket(bucket2);
    bucket3Text = renderPackableBucket(bucket3);
    bucket4Text = renderPackableBucket(bucket4);
    const recomputedBucket2 = safeEstimateTokens(budgetConfig.estimateTokens, bucket2Text);
    const recomputedBucket3 = safeEstimateTokens(budgetConfig.estimateTokens, bucket3Text);
    const recomputedBucket4 = safeEstimateTokens(budgetConfig.estimateTokens, bucket4Text);
    if (!recomputedBucket2.ok) {
      return recomputedBucket2;
    }
    if (!recomputedBucket3.ok) {
      return recomputedBucket3;
    }
    if (!recomputedBucket4.ok) {
      return recomputedBucket4;
    }
    bucket2Tokens = recomputedBucket2.value;
    bucket3Tokens = recomputedBucket3.value;
    bucket4Tokens = recomputedBucket4.value;
    bucketsContext = `${bucket1Text}\n${bucket2Text}\n${bucket3Text}\n${bucket4Text}`;
    combinedBucketsTokensResult = safeEstimateTokens(
      budgetConfig.estimateTokens,
      `${staticPrefix}\n${bucketsContext}`
    );
    if (!combinedBucketsTokensResult.ok) {
      return combinedBucketsTokensResult;
    }
  }

  let dynamicContext = bucketsContext;
  let retryTokens = 0;
  let retryTruncated = false;

  if (input.retryFeedback !== undefined && input.retryFeedback !== null) {
    const retryResult = serializeCappedRetryFeedback(
      input.retryFeedback,
      budgetConfig.retryReserveTokens,
      budgetConfig.estimateTokens
    );
    if (!retryResult.ok) {
      return retryResult;
    }
    dynamicContext = `${bucketsContext}\n${retryResult.value.text}`;
    retryTokens = retryResult.value.tokens;
    retryTruncated = retryResult.value.truncated;
  }

  const finalDynamicTokensResult = safeEstimateTokens(budgetConfig.estimateTokens, dynamicContext);
  if (!finalDynamicTokensResult.ok) {
    return finalDynamicTokensResult;
  }
  const finalTotalTokensResult = safeEstimateTokens(
    budgetConfig.estimateTokens,
    `${staticPrefix}\n${dynamicContext}`
  );
  if (!finalTotalTokensResult.ok) {
    return finalTotalTokensResult;
  }
  if (finalTotalTokensResult.value > budgetConfig.maxPromptTokens) {
    return singleDetailError(
      "PROMPT_BUDGET_INSUFFICIENT",
      "Final assembled prompt exceeds maxPromptTokens after serialization.",
      "$.budgetConfig.maxPromptTokens",
      "PROMPT_BUDGET_INSUFFICIENT",
      "Total prompt token estimate exceeds configured maxPromptTokens."
    );
  }

  const truncatedBuckets: TruncatablePromptBucket[] = [];
  if (bucket2.omittedCount > 0) {
    truncatedBuckets.push("bucket2");
  }
  if (bucket3.omittedCount > 0) {
    truncatedBuckets.push("bucket3");
  }
  if (bucket4.omittedCount > 0) {
    truncatedBuckets.push("bucket4");
  }
  if (retryTruncated) {
    truncatedBuckets.push("retryFeedback");
  }

  const budgetReport: PromptBudgetReport = {
    maxPromptTokens: budgetConfig.maxPromptTokens,
    retryReserveTokens: budgetConfig.retryReserveTokens,
    estimatedStaticPrefixTokens: staticTokens,
    estimatedDynamicTokens: finalDynamicTokensResult.value,
    estimatedTotalTokens: finalTotalTokensResult.value,
    bucketTokens: {
      bucket1: bucket1Tokens,
      bucket2: bucket2Tokens,
      bucket3: bucket3Tokens,
      bucket4: bucket4Tokens,
      retryFeedback: retryTokens
    },
    truncatedBuckets
  };

  return okResult({ dynamicContext, budgetReport });
}
