/**
 * Pre-move Stage 3 `TheaterOperationalOutput` normalization, dual-view parity,
 * `mapBounds` enforcement, root preconditions, cycle-guarded subtree ownership,
 * and ground/air/8-variant-naval plan validation (`design.md` §2.3.4, `G-4`, `INV-3`).
 */

import type {
  AirDirectivePlan,
  AirWingObjective,
  CommandNodeState,
  DetailedAirWingView,
  DetailedGroundUnitView,
  DetailedPortShipView,
  DetailedTaskForceView,
  FowDiplomacyView,
  FowView,
  GroundObjective,
  HexCoord,
  NationId,
  NavalMissionPlan,
  NavalObjective,
  OperationalPlan,
  TheaterFowSlice,
  TheaterPlanBundle
} from "@open-hex/protocol-types";
import {
  auditFowView,
  auditTheaterFowSlice,
  verifyDualViewParity
} from "./audit.js";
import {
  MAX_ASSIGNED_UNITS_PER_OBJECTIVE,
  MAX_PLAN_NOTES_BYTES,
  MAX_PLAN_OBJECTIVES,
  MAX_SHIPS_PER_FLEET,
  MAX_WAYPOINTS_PER_OBJECTIVE
} from "./constants.js";
import { hexCoordsEqual } from "./hex_grid.js";
import {
  getOwnProperty,
  isPlainObject,
  isSafeIntegerInRange,
  okResult,
  singleDetailError,
  utf8ByteLength
} from "./results.js";
import {
  isActiveNationControlledByMajorPower,
  resolveCommandSubtree
} from "./subtree.js";
import { resolveStaffCyclePlan } from "./topology.js";
import type {
  PromptMemoryResult,
  Stage3ValidationContext,
  TheaterOperationalOutput,
  TheaterRoleScope
} from "./types.js";

/** Effective map-edge dimensions when `fowView` or `mapBounds` is supplied. */
interface EffectiveMapBounds {
  readonly mapWidth: number;
  readonly mapHeight: number;
}

/** Validated Stage 3 context metadata forwarded to sub-plan ownership checks. */
export interface ValidatedStage3Context {
  readonly activeView: FowView | TheaterFowSlice;
  readonly effectiveMapBounds: EffectiveMapBounds | null;
  readonly nationalHighCommandId: string;
}

/** Owned entities residing strictly inside the target theater command subtree. */
interface SubtreeOwnedAssets {
  readonly commandNodes: Readonly<Record<string, CommandNodeState>>;
  readonly subtreeNodeIds: ReadonlySet<string>;
  readonly groundUnits: ReadonlyMap<string, DetailedGroundUnitView>;
  readonly airWings: ReadonlyMap<string, DetailedAirWingView>;
  readonly taskForces: ReadonlyMap<string, DetailedTaskForceView>;
  readonly portShips: ReadonlyMap<string, DetailedPortShipView>;
}

/**
 * Normalizes omitted optional nullable fields inside `TheaterOperationalOutput.plan_bundle`
 * (`operational`, `air`, `naval`, `notes`, `rebase_to_airfield`, `commander_summary`) to `null`.
 *
 * @param output - Schema-validated Stage 3 `TheaterOperationalOutput`.
 * @returns New immutable `TheaterOperationalOutput` with explicit `null` for omitted nullables.
 */
export function normalizeTheaterOperationalOutput(
  output: TheaterOperationalOutput
): TheaterOperationalOutput {
  const rawBundle = output.plan_bundle;

  const normalizedOperational: OperationalPlan | null =
    rawBundle.operational === undefined || rawBundle.operational === null
      ? null
      : {
          ...rawBundle.operational,
          notes: rawBundle.operational.notes ?? null
        };

  const normalizedAir: AirDirectivePlan | null =
    rawBundle.air === undefined || rawBundle.air === null
      ? null
      : {
          ...rawBundle.air,
          notes: rawBundle.air.notes ?? null,
          directives: rawBundle.air.directives.map(
            (directive): AirWingObjective => ({
              ...directive,
              rebase_to_airfield: directive.rebase_to_airfield ?? null
            })
          )
        };

  const normalizedNaval: NavalMissionPlan | null =
    rawBundle.naval === undefined || rawBundle.naval === null
      ? null
      : {
          ...rawBundle.naval,
          notes: rawBundle.naval.notes ?? null
        };

  const normalizedBundle: TheaterPlanBundle = {
    operational: normalizedOperational,
    air: normalizedAir,
    naval: normalizedNaval
  };

  return {
    ...output,
    plan_bundle: normalizedBundle,
    commander_summary: output.commander_summary ?? null
  };
}

/** Audits supplied `fowView` and/or `theaterSlice` and checks `fowView` map dimensions. */
function auditStage3ContextViews(context: Stage3ValidationContext): PromptMemoryResult<void> {
  if (context.fowView !== undefined) {
    if (!isPlainObject(context.fowView)) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "fowView must be a plain object.",
        "$.fowView",
        "INVALID_CONFIGURATION",
        "Expected a plain FowView object when fowView is supplied."
      );
    }
    const fowAudit = auditFowView(context.fowView);
    if (!fowAudit.ok) {
      return fowAudit;
    }
    if (
      !isSafeIntegerInRange(context.fowView.map_width, 1, 65_535) ||
      !isSafeIntegerInRange(context.fowView.map_height, 1, 65_535)
    ) {
      return singleDetailError(
        "TAINTED_GROUND_TRUTH_FIELD",
        "fowView map dimensions must be safe integers within 1..=65_535.",
        "$.fowView",
        "INVALID_MAP_DIMENSIONS",
        "fowView.map_width and fowView.map_height must be integers in 1..=65535."
      );
    }
  }

  if (context.theaterSlice !== undefined) {
    if (!isPlainObject(context.theaterSlice)) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "theaterSlice must be a plain object.",
        "$.theaterSlice",
        "INVALID_CONFIGURATION",
        "Expected a plain TheaterFowSlice object when theaterSlice is supplied."
      );
    }
    const sliceAudit = auditTheaterFowSlice(context.theaterSlice);
    if (!sliceAudit.ok) {
      return sliceAudit;
    }
  }

  return okResult(undefined);
}

/** Validates optional `mapBounds` and resolves effective map-edge dimensions from audited views. */
function resolveStage3MapBounds(
  context: Stage3ValidationContext
): PromptMemoryResult<EffectiveMapBounds | null> {
  if (context.mapBounds !== undefined) {
    if (
      !isPlainObject(context.mapBounds) ||
      !isSafeIntegerInRange(context.mapBounds.map_width, 1, 65_535) ||
      !isSafeIntegerInRange(context.mapBounds.map_height, 1, 65_535)
    ) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "mapBounds dimensions must be safe integers within 1..=65_535.",
        "$.mapBounds",
        "INVALID_MAP_BOUNDS",
        "map_width and map_height must be integers between 1 and 65535."
      );
    }
    if (
      context.fowView !== undefined &&
      (context.mapBounds.map_width !== context.fowView.map_width ||
        context.mapBounds.map_height !== context.fowView.map_height)
    ) {
      return singleDetailError(
        "INVALID_CONFIGURATION",
        "Supplied mapBounds disagrees with fowView map dimensions.",
        "$.mapBounds",
        "MAP_BOUNDS_PARITY_MISMATCH",
        "mapBounds must match fowView.map_width and fowView.map_height when both are provided."
      );
    }
    return okResult({
      mapWidth: context.mapBounds.map_width,
      mapHeight: context.mapBounds.map_height
    });
  }

  if (context.fowView !== undefined) {
    return okResult({
      mapWidth: context.fowView.map_width,
      mapHeight: context.fowView.map_height
    });
  }
  return okResult(null);
}

/** Verifies view faction/theater scope alignment, dual-view parity, and active turn parity. */
function verifyStage3ViewScopeParity(
  context: Stage3ValidationContext,
  scope: TheaterRoleScope
): PromptMemoryResult<FowView | TheaterFowSlice> {
  if (context.fowView !== undefined && context.fowView.viewing_side !== scope.side_id) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "fowView viewing_side does not match expectedScope.side_id.",
      "$.fowView.viewing_side",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "fowView belongs to a different faction side."
    );
  }

  if (context.theaterSlice !== undefined) {
    if (context.theaterSlice.viewing_side !== scope.side_id) {
      return singleDetailError(
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "theaterSlice viewing_side does not match expectedScope.side_id.",
        "$.theaterSlice.viewing_side",
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "theaterSlice belongs to a different faction side."
      );
    }
    if (context.theaterSlice.major_power_id !== scope.major_power_id) {
      return singleDetailError(
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "theaterSlice major_power_id does not match expectedScope.major_power_id.",
        "$.theaterSlice.major_power_id",
        "CROSS_FACTION_ISOLATION_VIOLATION",
        "theaterSlice belongs to a different major power."
      );
    }
    if (context.theaterSlice.theater_node_id !== scope.theater_command_id) {
      return singleDetailError(
        "UNKNOWN_ROLE_OR_POWER",
        "theaterSlice theater_node_id does not match expectedScope.theater_command_id.",
        "$.theaterSlice.theater_node_id",
        "UNKNOWN_ROLE_OR_POWER",
        "theaterSlice targets a different theater command node."
      );
    }
  }

  if (context.fowView !== undefined && context.theaterSlice !== undefined) {
    const parityCheck = verifyDualViewParity(context.fowView, context.theaterSlice);
    if (!parityCheck.ok) {
      return parityCheck;
    }
  }

  const activeView = context.theaterSlice ?? context.fowView!;
  if (activeView.turn !== scope.turn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "Active view turn does not match expectedScope.turn.",
      "$.turn",
      "TURN_MISMATCH",
      "View turn disagrees with expected Stage 3 turn."
    );
  }

  return okResult(activeView);
}

/**
 * Validates Stage 3 context presence, audits supplied `FowView`/`TheaterFowSlice` inputs,
 * enforces `mapBounds` and `fowView` dimension validity, checks `RoleTopology` bijection,
 * and enforces dual-view and turn parity.
 *
 * @param context - Caller-supplied Stage 3 validation context.
 * @returns `ValidatedStage3Context` carrying active view, effective map bounds, and root HQ ID;
 * returns `INVALID_CONFIGURATION`, `TAINTED_GROUND_TRUTH_FIELD`, `CROSS_FACTION_ISOLATION_VIOLATION`,
 * `UNKNOWN_ROLE_OR_POWER`, `INVALID_STAFF_STAGE`, or `SCHEMA_VALIDATION_FAILED` on fault.
 */
export function validateStage3Context(
  context: Stage3ValidationContext
): PromptMemoryResult<ValidatedStage3Context> {
  if (!isPlainObject(context) || !isPlainObject(context.expectedScope)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Stage3ValidationContext must be a plain object with expectedScope.",
      "$",
      "INVALID_CONFIGURATION",
      "Expected valid Stage3ValidationContext."
    );
  }

  if (context.fowView === undefined && context.theaterSlice === undefined) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Stage 3 validation requires at least one of fowView or theaterSlice.",
      "$",
      "MISSING_VIEW",
      "Provide fowView, theaterSlice, or both."
    );
  }

  const viewAudit = auditStage3ContextViews(context);
  if (!viewAudit.ok) {
    return viewAudit;
  }

  const boundsResult = resolveStage3MapBounds(context);
  if (!boundsResult.ok) {
    return boundsResult;
  }

  const scope = context.expectedScope;
  const planResult = resolveStaffCyclePlan(context.roleTopology, scope.major_power_id);
  if (!planResult.ok) {
    return planResult;
  }

  const powerTopology = context.roleTopology.major_powers[scope.major_power_id]!;
  if (powerTopology.side_id !== scope.side_id) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Expected scope side_id disagrees with RoleTopology.",
      "$.expectedScope.side_id",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Target side_id does not match powerTopology.side_id."
    );
  }

  const roleBinding = getOwnProperty(powerTopology.roles, scope.role_id);
  if (
    roleBinding === undefined ||
    roleBinding.archetype !== "theater_branch_commander" ||
    roleBinding.command_node_id !== scope.theater_command_id
  ) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Expected Stage 3 theater role binding does not match RoleTopology.",
      "$.expectedScope.role_id",
      "UNKNOWN_ROLE_OR_POWER",
      "role_id must bind 1:1 to expected theater_command_id as theater_branch_commander."
    );
  }

  const activeViewResult = verifyStage3ViewScopeParity(context, scope);
  if (!activeViewResult.ok) {
    return activeViewResult;
  }

  return okResult({
    activeView: activeViewResult.value,
    effectiveMapBounds: boundsResult.value,
    nationalHighCommandId: powerTopology.national_high_command
  });
}

/** Verifies one non-null inner sub-plan's major power, seat, and turn headers match `expectedScope`. */
function verifySingleSubPlanHeaders(
  subPath: string,
  plan: OperationalPlan | AirDirectivePlan | NavalMissionPlan,
  expectedScope: TheaterRoleScope
): PromptMemoryResult<void> {
  if (plan.major_power_id !== expectedScope.major_power_id) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Inner sub-plan major_power_id does not match expectedScope.",
      `${subPath}.major_power_id`,
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Sub-plan belongs to a different major power."
    );
  }
  if (
    plan.theater_command_id !== expectedScope.theater_command_id ||
    plan.role_id !== expectedScope.role_id
  ) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Inner sub-plan seat headers do not match expectedScope.",
      subPath,
      "UNKNOWN_ROLE_OR_POWER",
      "Sub-plan theater_command_id or role_id disagrees with expectedScope."
    );
  }
  if (plan.turn !== expectedScope.turn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "Inner sub-plan turn does not match expectedScope.",
      `${subPath}.turn`,
      "TURN_MISMATCH",
      "Sub-plan turn disagrees with expectedScope.turn."
    );
  }
  return okResult(undefined);
}

/** Verifies outer wrapper and non-null inner sub-plan headers match `expectedScope`. */
function verifyStage3Headers(
  output: TheaterOperationalOutput,
  expectedScope: TheaterRoleScope
): PromptMemoryResult<void> {
  if (
    output.side_id !== expectedScope.side_id ||
    output.major_power_id !== expectedScope.major_power_id
  ) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "TheaterOperationalOutput faction scope does not match expectedScope.",
      "$",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Output side_id or major_power_id disagrees with expectedScope."
    );
  }
  if (
    output.theater_command_id !== expectedScope.theater_command_id ||
    output.role_id !== expectedScope.role_id
  ) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "TheaterOperationalOutput seat binding does not match expectedScope.",
      "$",
      "UNKNOWN_ROLE_OR_POWER",
      "Output theater_command_id or role_id disagrees with expectedScope."
    );
  }
  if (output.turn !== expectedScope.turn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "TheaterOperationalOutput turn does not match expectedScope.",
      "$.turn",
      "TURN_MISMATCH",
      "Output turn disagrees with expectedScope.turn."
    );
  }

  const subPlans: readonly (readonly [
    string,
    OperationalPlan | AirDirectivePlan | NavalMissionPlan | null | undefined
  ])[] = [
    ["plan_bundle.operational", output.plan_bundle.operational],
    ["plan_bundle.air", output.plan_bundle.air],
    ["plan_bundle.naval", output.plan_bundle.naval]
  ];

  for (let index = 0; index < subPlans.length; index += 1) {
    const [subPath, plan] = subPlans[index]!;
    if (plan === null || plan === undefined) {
      continue;
    }
    const subPlanCheck = verifySingleSubPlanHeaders(subPath, plan, expectedScope);
    if (!subPlanCheck.ok) {
      return subPlanCheck;
    }
  }

  return okResult(undefined);
}

/** Filters an entity map to active, power-controlled entities assigned inside `subtreeNodeIds`. */
function collectOwnedSubtreeMap<
  Entity extends { readonly command_node_id: string; readonly owner_nation: NationId }
>(
  rawEntities: Readonly<Record<string, Entity>>,
  getEntityId: (entity: Entity) => string,
  subtreeNodeIds: ReadonlySet<string>,
  majorPowerId: string,
  diplomacy: FowDiplomacyView
): Map<string, Entity> {
  const ownedMap = new Map<string, Entity>();
  for (const entity of Object.values(rawEntities)) {
    if (
      subtreeNodeIds.has(entity.command_node_id) &&
      isActiveNationControlledByMajorPower(entity.owner_nation, majorPowerId, diplomacy)
    ) {
      ownedMap.set(getEntityId(entity), entity);
    }
  }
  return ownedMap;
}

/** Collects strictly active, power-controlled, in-subtree ground, air, task force, and port ship assets. */
function buildSubtreeAssets(
  activeView: FowView | TheaterFowSlice,
  theaterCommandId: string,
  majorPowerId: string,
  nationalHighCommandId: string
): PromptMemoryResult<SubtreeOwnedAssets> {
  const isSlice = Object.hasOwn(activeView, "subtree_command_nodes");
  const commandNodes = isSlice
    ? (activeView as TheaterFowSlice).subtree_command_nodes
    : (activeView as FowView).friendly_command_nodes;

  const subtreeResult = resolveCommandSubtree(
    commandNodes,
    theaterCommandId,
    majorPowerId,
    nationalHighCommandId
  );
  if (!subtreeResult.ok) {
    return subtreeResult;
  }
  const subtreeNodeIds = subtreeResult.value.subtreeNodeIds;

  const rawGroundUnits = isSlice
    ? (activeView as TheaterFowSlice).subtree_ground_units
    : (activeView as FowView).friendly_ground_units;
  const rawAirWings = isSlice
    ? (activeView as TheaterFowSlice).subtree_air_wings
    : (activeView as FowView).friendly_air_wings;
  const rawTaskForces = isSlice
    ? (activeView as TheaterFowSlice).subtree_task_forces
    : (activeView as FowView).friendly_task_forces;
  const rawPortShips = isSlice
    ? (activeView as TheaterFowSlice).subtree_port_ships
    : (activeView as FowView).friendly_port_ships;

  return okResult({
    commandNodes,
    subtreeNodeIds,
    groundUnits: collectOwnedSubtreeMap(
      rawGroundUnits,
      (unit) => unit.unit_id,
      subtreeNodeIds,
      majorPowerId,
      activeView.diplomacy
    ),
    airWings: collectOwnedSubtreeMap(
      rawAirWings,
      (wing) => wing.air_wing_id,
      subtreeNodeIds,
      majorPowerId,
      activeView.diplomacy
    ),
    taskForces: collectOwnedSubtreeMap(
      rawTaskForces,
      (taskForce) => taskForce.task_force_id,
      subtreeNodeIds,
      majorPowerId,
      activeView.diplomacy
    ),
    portShips: collectOwnedSubtreeMap(
      rawPortShips,
      (ship) => ship.ship_id,
      subtreeNodeIds,
      majorPowerId,
      activeView.diplomacy
    )
  });
}

/** Creates a non-reflecting `SUBTREE_OWNERSHIP_VIOLATION` result. */
function subtreeViolation(path: string, summary: string): PromptMemoryResult<never> {
  return singleDetailError(
    "SUBTREE_OWNERSHIP_VIOLATION",
    "Stage 3 plan violated subtree ownership, precondition, or plan bound rules.",
    path,
    "SUBTREE_OWNERSHIP_VIOLATION",
    summary
  );
}

/** Verifies a coordinate falls inside `effectiveMapBounds` whenever map bounds are known. */
function checkCoordBounds(
  coord: HexCoord,
  effectiveMapBounds: EffectiveMapBounds | null,
  path: string
): PromptMemoryResult<void> {
  if (effectiveMapBounds === null) {
    return okResult(undefined);
  }
  if (
    coord.x < 0 ||
    coord.x >= effectiveMapBounds.mapWidth ||
    coord.y < 0 ||
    coord.y >= effectiveMapBounds.mapHeight
  ) {
    return subtreeViolation(path, "Target hex coordinate lies outside map bounds.");
  }
  return okResult(undefined);
}

/** Validates an objective's assigned land unit array against caps, ownership, and land custody. */
function validateAssignedLandUnits(
  unitIds: readonly string[],
  assets: SubtreeOwnedAssets,
  objectivePath: string
): PromptMemoryResult<void> {
  if (unitIds.length > MAX_ASSIGNED_UNITS_PER_OBJECTIVE) {
    return subtreeViolation(
      `${objectivePath}.assigned_units`,
      "Objective exceeds MAX_ASSIGNED_UNITS_PER_OBJECTIVE."
    );
  }
  for (let index = 0; index < unitIds.length; index += 1) {
    const unit = assets.groundUnits.get(unitIds[index]!);
    if (unit === undefined || unit.location.kind !== "land_hex") {
      return subtreeViolation(
        `${objectivePath}.assigned_units[${index}]`,
        "Assigned unit must be an owned, in-subtree land-deployed ground unit."
      );
    }
  }
  return okResult(undefined);
}

/** Validates one `GroundObjective` variant against map bounds, unit custody, and Field HQ ownership. */
function validateGroundObjective(
  objective: GroundObjective,
  assets: SubtreeOwnedAssets,
  effectiveMapBounds: EffectiveMapBounds | null,
  objectivePath: string
): PromptMemoryResult<void> {
  if (objective.kind === "capture_hex" || objective.kind === "hold_hex") {
    const boundsCheck = checkCoordBounds(
      objective.target_hex,
      effectiveMapBounds,
      `${objectivePath}.target_hex`
    );
    if (!boundsCheck.ok) {
      return boundsCheck;
    }
    return validateAssignedLandUnits(objective.assigned_units, assets, objectivePath);
  }

  if (objective.kind === "advance_axis") {
    if (
      objective.waypoints.length < 1 ||
      objective.waypoints.length > MAX_WAYPOINTS_PER_OBJECTIVE
    ) {
      return subtreeViolation(
        `${objectivePath}.waypoints`,
        "advance_axis waypoints count must be in 1..=MAX_WAYPOINTS_PER_OBJECTIVE."
      );
    }
    for (let waypointIndex = 0; waypointIndex < objective.waypoints.length; waypointIndex += 1) {
      const waypointBounds = checkCoordBounds(
        objective.waypoints[waypointIndex]!,
        effectiveMapBounds,
        `${objectivePath}.waypoints[${waypointIndex}]`
      );
      if (!waypointBounds.ok) {
        return waypointBounds;
      }
    }
    return validateAssignedLandUnits(objective.assigned_units, assets, objectivePath);
  }

  if (objective.kind === "relocate_field_hq") {
    const boundsCheck = checkCoordBounds(
      objective.target_hex,
      effectiveMapBounds,
      `${objectivePath}.target_hex`
    );
    if (!boundsCheck.ok) {
      return boundsCheck;
    }
    const targetNode = getOwnProperty(assets.commandNodes, objective.command_node_id);
    if (
      !assets.subtreeNodeIds.has(objective.command_node_id) ||
      targetNode === undefined ||
      targetNode.kind.kind !== "field_hq"
    ) {
      return subtreeViolation(
        `${objectivePath}.command_node_id`,
        "relocate_field_hq must target an active in-subtree FieldHq."
      );
    }
    return okResult(undefined);
  }

  return subtreeViolation(
    `${objectivePath}.kind`,
    "Unrecognized ground objective kind."
  );
}

/** Validates ground `OperationalPlan` caps, coordinates, unit ownership, and Field HQ targets. */
function validateOperationalSubPlan(
  plan: OperationalPlan,
  assets: SubtreeOwnedAssets,
  effectiveMapBounds: EffectiveMapBounds | null
): PromptMemoryResult<void> {
  const basePath = "plan_bundle.operational";
  if (plan.objectives.length > MAX_PLAN_OBJECTIVES) {
    return subtreeViolation(`${basePath}.objectives`, "Operational plan exceeds MAX_PLAN_OBJECTIVES.");
  }
  if (plan.notes !== null && plan.notes !== undefined && utf8ByteLength(plan.notes) > MAX_PLAN_NOTES_BYTES) {
    return subtreeViolation(`${basePath}.notes`, "Operational plan notes exceed MAX_PLAN_NOTES_BYTES.");
  }

  for (let index = 0; index < plan.objectives.length; index += 1) {
    const objectiveCheck = validateGroundObjective(
      plan.objectives[index]!,
      assets,
      effectiveMapBounds,
      `${basePath}.objectives[${index}]`
    );
    if (!objectiveCheck.ok) {
      return objectiveCheck;
    }
  }
  return okResult(undefined);
}

/** Validates `AirDirectivePlan` caps, owned in-subtree air wings, and coordinates. */
function validateAirSubPlan(
  plan: AirDirectivePlan,
  assets: SubtreeOwnedAssets,
  effectiveMapBounds: EffectiveMapBounds | null
): PromptMemoryResult<void> {
  const basePath = "plan_bundle.air";
  if (plan.directives.length > MAX_PLAN_OBJECTIVES) {
    return subtreeViolation(`${basePath}.directives`, "Air directive plan exceeds MAX_PLAN_OBJECTIVES.");
  }
  if (plan.notes !== null && plan.notes !== undefined && utf8ByteLength(plan.notes) > MAX_PLAN_NOTES_BYTES) {
    return subtreeViolation(`${basePath}.notes`, "Air directive plan notes exceed MAX_PLAN_NOTES_BYTES.");
  }

  for (let index = 0; index < plan.directives.length; index += 1) {
    const directive = plan.directives[index]!;
    const directivePath = `${basePath}.directives[${index}]`;
    if (!assets.airWings.has(directive.air_wing_id)) {
      return subtreeViolation(
        `${directivePath}.air_wing_id`,
        "Air directive references an air wing outside the owned theater subtree."
      );
    }
    const targetBounds = checkCoordBounds(
      directive.target_hex,
      effectiveMapBounds,
      `${directivePath}.target_hex`
    );
    if (!targetBounds.ok) {
      return targetBounds;
    }
    if (directive.rebase_to_airfield !== null && directive.rebase_to_airfield !== undefined) {
      const rebaseBounds = checkCoordBounds(
        directive.rebase_to_airfield,
        effectiveMapBounds,
        `${directivePath}.rebase_to_airfield`
      );
      if (!rebaseBounds.ok) {
        return rebaseBounds;
      }
    }
  }

  return okResult(undefined);
}

/** Validates an `assemble_fleet` naval mission including active minor-nation control and ship custody. */
function validateAssembleFleetMission(
  mission: Extract<NavalObjective, { readonly kind: "assemble_fleet" }>,
  assets: SubtreeOwnedAssets,
  activeView: FowView | TheaterFowSlice,
  majorPowerId: string,
  effectiveMapBounds: EffectiveMapBounds | null,
  missionPath: string
): PromptMemoryResult<void> {
  const portBounds = checkCoordBounds(
    mission.port_hex,
    effectiveMapBounds,
    `${missionPath}.port_hex`
  );
  if (!portBounds.ok) {
    return portBounds;
  }
  const seaBounds = checkCoordBounds(
    mission.sea_hex,
    effectiveMapBounds,
    `${missionPath}.sea_hex`
  );
  if (!seaBounds.ok) {
    return seaBounds;
  }
  if (
    !isActiveNationControlledByMajorPower(mission.owner_nation, majorPowerId, activeView.diplomacy)
  ) {
    return subtreeViolation(
      `${missionPath}.owner_nation`,
      "assemble_fleet owner_nation must be an active spawned, non-capitulated nation controlled by the active major power."
    );
  }
  if (mission.ship_ids.length < 1 || mission.ship_ids.length > MAX_SHIPS_PER_FLEET) {
    return subtreeViolation(
      `${missionPath}.ship_ids`,
      "assemble_fleet ship_ids count must be within 1..=MAX_SHIPS_PER_FLEET."
    );
  }
  const seenShipIds = new Set<string>();
  for (let shipIndex = 0; shipIndex < mission.ship_ids.length; shipIndex += 1) {
    const shipId = mission.ship_ids[shipIndex]!;
    if (seenShipIds.has(shipId)) {
      return subtreeViolation(
        `${missionPath}.ship_ids[${shipIndex}]`,
        "assemble_fleet ship_ids must not contain duplicates."
      );
    }
    seenShipIds.add(shipId);
    const ship = assets.portShips.get(shipId);
    if (ship === undefined || !hexCoordsEqual(ship.port_hex, mission.port_hex)) {
      return subtreeViolation(
        `${missionPath}.ship_ids[${shipIndex}]`,
        "assemble_fleet ship must be owned, in subtree, and docked at mission.port_hex."
      );
    }
  }
  return okResult(undefined);
}

/** Verifies that `taskForceId` belongs to the owned theater command subtree. */
function requireOwnedTaskForce(
  assets: SubtreeOwnedAssets,
  taskForceId: string,
  missionPath: string,
  summary: string
): PromptMemoryResult<void> {
  if (!assets.taskForces.has(taskForceId)) {
    return subtreeViolation(`${missionPath}.task_force_id`, summary);
  }
  return okResult(undefined);
}

/** Validates embarkation, disembarkation, or amphibious landing custody and target coordinates. */
function validateAmphibiousOrEmbarkMission(
  mission: Extract<
    NavalObjective,
    { readonly kind: "embark_unit" | "disembark_unit" | "amphibious_landing" }
  >,
  assets: SubtreeOwnedAssets,
  effectiveMapBounds: EffectiveMapBounds | null,
  missionPath: string
): PromptMemoryResult<void> {
  const taskForceCheck = requireOwnedTaskForce(
    assets,
    mission.task_force_id,
    missionPath,
    "Amphibious or embarkation mission targets a task force outside the owned theater subtree."
  );
  if (!taskForceCheck.ok) {
    return taskForceCheck;
  }

  const unit = assets.groundUnits.get(mission.unit_id);
  if (mission.kind === "embark_unit") {
    if (unit === undefined || unit.location.kind !== "land_hex") {
      return subtreeViolation(
        `${missionPath}.unit_id`,
        "embark_unit requires an owned in-subtree ground unit on a land hex."
      );
    }
    return okResult(undefined);
  }

  if (
    unit === undefined ||
    unit.location.kind !== "embarked" ||
    unit.location.task_force_id !== mission.task_force_id
  ) {
    return subtreeViolation(
      `${missionPath}.unit_id`,
      "Disembark or amphibious unit must be owned, in subtree, and embarked aboard the specified task force."
    );
  }
  return checkCoordBounds(mission.target_hex, effectiveMapBounds, `${missionPath}.target_hex`);
}

/** Validates one `NavalObjective` variant against subtree ownership, embarkation custody, and bounds. */
function validateSingleNavalMission(
  mission: NavalObjective,
  assets: SubtreeOwnedAssets,
  activeView: FowView | TheaterFowSlice,
  majorPowerId: string,
  effectiveMapBounds: EffectiveMapBounds | null,
  missionPath: string
): PromptMemoryResult<void> {
  switch (mission.kind) {
    case "patrol_or_move":
    case "naval_strike": {
      const taskForceCheck = requireOwnedTaskForce(
        assets,
        mission.task_force_id,
        missionPath,
        "Naval mission targets a task force outside the owned theater subtree."
      );
      if (!taskForceCheck.ok) {
        return taskForceCheck;
      }
      return checkCoordBounds(mission.target_hex, effectiveMapBounds, `${missionPath}.target_hex`);
    }
    case "convoy_mission":
      return requireOwnedTaskForce(
        assets,
        mission.task_force_id,
        missionPath,
        "Convoy mission targets a task force outside the owned theater subtree."
      );
    case "return_to_port": {
      const taskForceCheck = requireOwnedTaskForce(
        assets,
        mission.task_force_id,
        missionPath,
        "return_to_port targets a task force outside the owned theater subtree."
      );
      if (!taskForceCheck.ok) {
        return taskForceCheck;
      }
      return checkCoordBounds(mission.port_hex, effectiveMapBounds, `${missionPath}.port_hex`);
    }
    case "embark_unit":
    case "disembark_unit":
    case "amphibious_landing":
      return validateAmphibiousOrEmbarkMission(mission, assets, effectiveMapBounds, missionPath);
    case "assemble_fleet":
      return validateAssembleFleetMission(
        mission,
        assets,
        activeView,
        majorPowerId,
        effectiveMapBounds,
        missionPath
      );
    default:
      return subtreeViolation(
        `${missionPath}.kind`,
        "Unrecognized naval objective kind."
      );
  }
}

/** Validates `NavalMissionPlan` caps and all 8 `NavalObjective` ownership/custody rules. */
function validateNavalSubPlan(
  plan: NavalMissionPlan,
  assets: SubtreeOwnedAssets,
  activeView: FowView | TheaterFowSlice,
  majorPowerId: string,
  effectiveMapBounds: EffectiveMapBounds | null
): PromptMemoryResult<void> {
  const basePath = "plan_bundle.naval";
  if (plan.missions.length > MAX_PLAN_OBJECTIVES) {
    return subtreeViolation(`${basePath}.missions`, "Naval mission plan exceeds MAX_PLAN_OBJECTIVES.");
  }
  if (plan.notes !== null && plan.notes !== undefined && utf8ByteLength(plan.notes) > MAX_PLAN_NOTES_BYTES) {
    return subtreeViolation(`${basePath}.notes`, "Naval mission plan notes exceed MAX_PLAN_NOTES_BYTES.");
  }

  for (let index = 0; index < plan.missions.length; index += 1) {
    const missionCheck = validateSingleNavalMission(
      plan.missions[index]!,
      assets,
      activeView,
      majorPowerId,
      effectiveMapBounds,
      `${basePath}.missions[${index}]`
    );
    if (!missionCheck.ok) {
      return missionCheck;
    }
  }

  return okResult(undefined);
}

/**
 * Normalizes and validates a Stage 3 `TheaterOperationalOutput` against outer/inner headers,
 * root campaign preconditions, cycle-guarded subtree ownership, map-edge bounds, and all
 * ground, air, and naval sub-plan rules.
 *
 * @param output - Schema-validated Stage 3 `TheaterOperationalOutput`.
 * @param context - Original Stage 3 validation context carrying `expectedScope`.
 * @param validatedContext - Pre-audited views, effective map bounds, and `nationalHighCommandId`.
 * @returns Normalized `TheaterOperationalOutput` on success, or `CROSS_FACTION_ISOLATION_VIOLATION`,
 * `UNKNOWN_ROLE_OR_POWER`, `SCHEMA_VALIDATION_FAILED`, or `SUBTREE_OWNERSHIP_VIOLATION` on failure.
 */
export function validateStage3OperationalPlan(
  output: TheaterOperationalOutput,
  context: Stage3ValidationContext,
  validatedContext: ValidatedStage3Context
): PromptMemoryResult<TheaterOperationalOutput> {
  const normalized = normalizeTheaterOperationalOutput(output);

  const headerCheck = verifyStage3Headers(normalized, context.expectedScope);
  if (!headerCheck.ok) {
    return headerCheck;
  }

  const { activeView, effectiveMapBounds, nationalHighCommandId } = validatedContext;
  const powerView = getOwnProperty(
    activeView.diplomacy.major_powers,
    context.expectedScope.major_power_id
  );
  if (
    activeView.victor !== null ||
    activeView.active_power !== context.expectedScope.major_power_id ||
    !isPlainObject(powerView) ||
    powerView.capitulated !== false
  ) {
    return subtreeViolation(
      "$",
      "Root preconditions failed: campaign has a victor, power is not active, or power is capitulated."
    );
  }

  const assetsResult = buildSubtreeAssets(
    activeView,
    context.expectedScope.theater_command_id,
    context.expectedScope.major_power_id,
    nationalHighCommandId
  );
  if (!assetsResult.ok) {
    return assetsResult;
  }

  if (normalized.plan_bundle.operational !== null && normalized.plan_bundle.operational !== undefined) {
    const operationalCheck = validateOperationalSubPlan(
      normalized.plan_bundle.operational,
      assetsResult.value,
      effectiveMapBounds
    );
    if (!operationalCheck.ok) {
      return operationalCheck;
    }
  }

  if (normalized.plan_bundle.air !== null && normalized.plan_bundle.air !== undefined) {
    const airCheck = validateAirSubPlan(
      normalized.plan_bundle.air,
      assetsResult.value,
      effectiveMapBounds
    );
    if (!airCheck.ok) {
      return airCheck;
    }
  }

  if (normalized.plan_bundle.naval !== null && normalized.plan_bundle.naval !== undefined) {
    const navalCheck = validateNavalSubPlan(
      normalized.plan_bundle.naval,
      assetsResult.value,
      activeView,
      context.expectedScope.major_power_id,
      effectiveMapBounds
    );
    if (!navalCheck.ok) {
      return navalCheck;
    }
  }

  return okResult(normalized);
}
