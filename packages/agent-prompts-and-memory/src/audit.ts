/**
 * Cycle- and depth-guarded allowlist key auditing and semantic `CINV-2` isolation
 * verification across `FowView`, `TheaterFowSlice`, `TurnEventLog`, `CombatReportLog`,
 * `Stage2aDeltaSummary`, and Cut 6 prompt/memory inputs (`design.md` §2.3.3–§2.3.5, `INV-1`).
 */

import type {
  CombatReportLog,
  DetailedTaskForceView,
  FowDiplomacyView,
  FowEconomyView,
  FowHexView,
  FowView,
  MajorPowerId,
  NationId,
  PlayableSide,
  SideId,
  Stage2aDeltaSummary,
  TheaterFowSlice,
  TurnEventLog
} from "@open-hex/protocol-types";
import { PROTOCOL_INPUT_ALLOWLIST_TABLES } from "./allowlist_tables.js";
import { MAX_JSON_DEPTH } from "./constants.js";
import {
  getOwnProperty,
  isPlainObject,
  isPrototypePollutingKey,
  isSafeIntegerInRange,
  isValidIdentifier,
  okResult,
  singleDetailError
} from "./results.js";
import {
  isNationControlledByMajorPower,
  isNationOnSide,
  resolveViewingPlayableSide
} from "./subtree.js";
import type {
  PromptMemoryErrorCode,
  PromptMemoryResult,
  ProtocolAllowlistNode,
  StrategicMemoryBank
} from "./types.js";

/** Creates a non-reflecting `TAINTED_GROUND_TRUTH_FIELD` error at a canonical path. */
function taintedError(
  path: string,
  detailCode: string,
  summary: string
): PromptMemoryResult<never> {
  return singleDetailError(
    "TAINTED_GROUND_TRUTH_FIELD",
    "Input failed CINV-2 Fog-of-War allowlist or semantic isolation audit.",
    path,
    detailCode,
    summary
  );
}

/**
 * Recursively verifies that `candidate` contains strictly keys permitted by `allowlistNode`,
 * zero prototype-polluting keys, zero reference cycles, and nesting depth `<= MAX_JSON_DEPTH`.
 * Never reflects unknown or tainted key names in error paths or messages.
 */
export function auditAgainstAllowlist(
  candidate: unknown,
  allowlistNode: ProtocolAllowlistNode,
  rootPath: string
): PromptMemoryResult<void> {
  const activeAncestors = new Set<object>();

  /** Validates one node recursively against its structural allowlist descriptor. */
  function inspect(
    current: unknown,
    node: ProtocolAllowlistNode,
    path: string,
    containerDepth: number,
    allowNull: boolean
  ): PromptMemoryResult<void> {
    if (current === null || current === undefined) {
      if (allowNull) {
        return okResult(undefined);
      }
      return taintedError(path, "NULL_CONTAINER", "Required container value is missing or null.");
    }

    if (node.kind === "primitive") {
      if (typeof current === "object") {
        return taintedError(
          path,
          "UNEXPECTED_OBJECT",
          "Expected a primitive value rather than a structured container."
        );
      }
      return okResult(undefined);
    }

    const nextDepth = containerDepth + 1;
    if (nextDepth > MAX_JSON_DEPTH) {
      return taintedError(
        path,
        "MAX_DEPTH_EXCEEDED",
        "Input exceeds maximum allowed nesting depth during allowlist audit."
      );
    }
    if (typeof current !== "object" || activeAncestors.has(current as object)) {
      return taintedError(
        path,
        "INVALID_CONTAINER",
        "Expected an acyclic structured container."
      );
    }

    activeAncestors.add(current as object);
    let result: PromptMemoryResult<void> = okResult(undefined);

    if (node.kind === "array") {
      if (!Array.isArray(current)) {
        result = taintedError(path, "EXPECTED_ARRAY", "Expected an array value.");
      } else {
        for (let index = 0; index < current.length; index += 1) {
          const itemResult = inspect(current[index], node.items, `${path}[${index}]`, nextDepth, true);
          if (!itemResult.ok) {
            result = itemResult;
            break;
          }
        }
      }
    } else if (node.kind === "record") {
      if (!isPlainObject(current)) {
        result = taintedError(path, "EXPECTED_OBJECT", "Expected a plain map object.");
      } else {
        const keys = Object.keys(current);
        for (let index = 0; index < keys.length; index += 1) {
          const key = keys[index]!;
          if (isPrototypePollutingKey(key)) {
            result = taintedError(path, "FORBIDDEN_KEY", "Map contains a forbidden reserved key.");
            break;
          }
          const entryResult = inspect(current[key], node.values, path, nextDepth, true);
          if (!entryResult.ok) {
            result = entryResult;
            break;
          }
        }
      }
    } else if (node.kind === "object") {
      if (!isPlainObject(current)) {
        result = taintedError(path, "EXPECTED_OBJECT", "Expected a plain object.");
      } else {
        const keys = Object.keys(current);
        for (let index = 0; index < keys.length; index += 1) {
          const key = keys[index]!;
          if (isPrototypePollutingKey(key) || !Object.hasOwn(node.properties, key)) {
            result = taintedError(
              path,
              "DISALLOWED_FIELD",
              "Object contains a non-allowlisted or tainted field."
            );
            break;
          }
          const propertyResult = inspect(
            current[key],
            node.properties[key]!,
            `${path}.${key}`,
            nextDepth,
            true
          );
          if (!propertyResult.ok) {
            result = propertyResult;
            break;
          }
        }
      }
    } else {
      if (!isPlainObject(current)) {
        result = taintedError(path, "EXPECTED_OBJECT", "Expected a tagged union object.");
      } else {
        const tagValue = getOwnProperty(current, node.discriminator);
        if (typeof tagValue !== "string" || !Object.hasOwn(node.variants, tagValue)) {
          result = taintedError(
            path,
            "INVALID_DISCRIMINATOR",
            "Tagged union object has an invalid or missing discriminator."
          );
        } else {
          const allowedVariantProperties = node.variants[tagValue]!;
          const keys = Object.keys(current);
          for (let index = 0; index < keys.length; index += 1) {
            const key = keys[index]!;
            if (isPrototypePollutingKey(key) || !Object.hasOwn(allowedVariantProperties, key)) {
              result = taintedError(
                path,
                "DISALLOWED_FIELD",
                "Tagged union variant contains a non-allowlisted field."
              );
              break;
            }
            const propertyResult = inspect(
              current[key],
              allowedVariantProperties[key]!,
              `${path}.${key}`,
              nextDepth,
              true
            );
            if (!propertyResult.ok) {
              result = propertyResult;
              break;
            }
          }
        }
      }
    }

    activeAncestors.delete(current as object);
    return result;
  }

  return inspect(candidate, allowlistNode, rootPath, 0, false);
}

/** Verifies `FowDiplomacyView` redaction of morale, mobilization, default command nodes, and decisions. */
function auditDiplomacyView(
  diplomacy: FowDiplomacyView,
  viewingSide: SideId,
  basePath: string
): PromptMemoryResult<void> {
  if (
    !isPlainObject(diplomacy) ||
    !isPlainObject(diplomacy.major_powers) ||
    !isPlainObject(diplomacy.minor_nations) ||
    !isPlainObject(diplomacy.pending_decisions)
  ) {
    return taintedError(basePath, "INVALID_DIPLOMACY", "Diplomacy view is missing required maps.");
  }

  for (const powerId of Object.keys(diplomacy.major_powers)) {
    const powerView = diplomacy.major_powers[powerId];
    if (!isPlainObject(powerView)) {
      return taintedError(`${basePath}.major_powers`, "INVALID_DIPLOMACY", "Major power entry is invalid.");
    }
    if (powerView.side_id !== viewingSide) {
      if (
        (powerView.morale_bps !== null && powerView.morale_bps !== undefined) ||
        (powerView.mobilization_bps !== null && powerView.mobilization_bps !== undefined)
      ) {
        return taintedError(
          `${basePath}.major_powers`,
          "UNREDACTED_DIPLOMACY_FIELD",
          "Non-viewing-side major power exposes redacted morale or mobilization fields."
        );
      }
    }
  }

  for (const minorId of Object.keys(diplomacy.minor_nations)) {
    const minorView = diplomacy.minor_nations[minorId];
    if (!isPlainObject(minorView)) {
      return taintedError(`${basePath}.minor_nations`, "INVALID_DIPLOMACY", "Minor nation entry is invalid.");
    }
    if (minorView.side_id !== viewingSide) {
      if (
        (minorView.morale_bps !== null && minorView.morale_bps !== undefined) ||
        (minorView.mobilization_bps !== null && minorView.mobilization_bps !== undefined) ||
        (minorView.default_command_node_id !== null &&
          minorView.default_command_node_id !== undefined)
      ) {
        return taintedError(
          `${basePath}.minor_nations`,
          "UNREDACTED_MINOR_FIELD",
          "Non-viewing-side or neutral minor nation exposes redacted diplomatic fields."
        );
      }
    }
  }

  for (const decisionId of Object.keys(diplomacy.pending_decisions)) {
    const ownerPowerId = diplomacy.pending_decisions[decisionId];
    const ownerPower =
      typeof ownerPowerId === "string"
        ? getOwnProperty(diplomacy.major_powers, ownerPowerId)
        : undefined;
    if (ownerPower === undefined || ownerPower.side_id !== viewingSide) {
      return taintedError(
        `${basePath}.pending_decisions`,
        "FOREIGN_PENDING_DECISION",
        "Pending decisions contain an entry not owned by viewing_side."
      );
    }
  }

  return okResult(undefined);
}

/** Verifies `FowEconomyView` map-key side isolation, production queue ownership, and convoy bounds. */
function auditEconomyView(
  economy: FowEconomyView,
  diplomacy: FowDiplomacyView,
  viewingSide: SideId,
  basePath: string
): PromptMemoryResult<void> {
  if (
    !isPlainObject(economy) ||
    !isPlainObject(economy.stockpiles) ||
    !isPlainObject(economy.unlocked_tech_tier) ||
    !isPlainObject(economy.tech_progress_ic) ||
    !isPlainObject(economy.production_queue) ||
    !isPlainObject(economy.convoy_interdiction_bps)
  ) {
    return taintedError(basePath, "INVALID_ECONOMY", "Economy view is missing required maps.");
  }

  const powerScopedMaps: readonly (readonly [string, Readonly<Record<string, unknown>>])[] = [
    ["stockpiles", economy.stockpiles],
    ["unlocked_tech_tier", economy.unlocked_tech_tier],
    ["tech_progress_ic", economy.tech_progress_ic],
    ["production_queue", economy.production_queue]
  ];

  for (const [mapName, mapValue] of powerScopedMaps) {
    for (const powerId of Object.keys(mapValue)) {
      const powerView = getOwnProperty(diplomacy.major_powers, powerId);
      if (powerView === undefined || powerView.side_id !== viewingSide) {
        return taintedError(
          `${basePath}.${mapName}`,
          "FOREIGN_ECONOMY_POWER",
          "Economy map contains data for a major power outside viewing_side."
        );
      }
    }
  }

  for (const powerId of Object.keys(economy.production_queue)) {
    const queue = economy.production_queue[powerId];
    if (!Array.isArray(queue)) {
      return taintedError(
        `${basePath}.production_queue`,
        "INVALID_PRODUCTION_QUEUE",
        "Production queue entry must be an array."
      );
    }
    for (const item of queue) {
      if (!isPlainObject(item) || !isNationOnSide(item.owner_nation, viewingSide, diplomacy)) {
        return taintedError(
          `${basePath}.production_queue`,
          "FOREIGN_PRODUCTION_OWNER",
          "Production queue item owner_nation does not belong to viewing_side."
        );
      }
    }
  }

  for (const routeId of Object.keys(economy.convoy_interdiction_bps)) {
    const interdictionBps = economy.convoy_interdiction_bps[routeId];
    if (!isValidIdentifier(routeId) || !isSafeIntegerInRange(interdictionBps, 0, 10_000)) {
      return taintedError(
        `${basePath}.convoy_interdiction_bps`,
        "INVALID_CONVOY_INTERDICTION",
        "Convoy interdiction entry violates ConvoyRouteId pattern or 0..=10_000 bounds."
      );
    }
  }

  return okResult(undefined);
}

/** Verifies `FowHexView[]` supply redaction and unseen visibility-gated field redaction. */
function auditHexViews(
  hexes: readonly FowHexView[],
  diplomacy: FowDiplomacyView,
  viewingSide: SideId,
  basePath: string
): PromptMemoryResult<void> {
  if (!Array.isArray(hexes)) {
    return taintedError(basePath, "INVALID_HEXES", "Hex list must be an array.");
  }

  for (let index = 0; index < hexes.length; index += 1) {
    const rawHex = hexes[index];
    if (!isPlainObject(rawHex)) {
      return taintedError(`${basePath}[${index}]`, "INVALID_HEX", "Hex view entry must be an object.");
    }
    const hex = rawHex as unknown as FowHexView;
    const isFriendlyHex =
      hex.owner !== null &&
      hex.owner !== undefined &&
      isNationOnSide(hex.owner, viewingSide, diplomacy);

    if (!isFriendlyHex) {
      if (hex.supply_level !== null && hex.supply_level !== undefined) {
        return taintedError(
          `${basePath}[${index}].supply_level`,
          "UNREDACTED_HEX_SUPPLY",
          "Non-friendly hex exposes a non-null supply_level."
        );
      }
      if (hex.visibility === "unseen") {
        const gatedFields = [
          hex.infra_damage,
          hex.air_interdiction,
          hex.fort_level,
          hex.civilian_factories,
          hex.military_factories,
          hex.mine_developed
        ];
        if (gatedFields.some((field) => field !== null && field !== undefined)) {
          return taintedError(
            `${basePath}[${index}]`,
            "UNREDACTED_UNSEEN_HEX",
            "Unseen non-friendly hex exposes visibility-gated hex attributes."
          );
        }
      }
    }
  }

  return okResult(undefined);
}

/** Verifies every entity in a record map satisfies `viewingSide` and optional controlling-power ownership. */
function auditNationOwnedMap(
  recordMap: unknown,
  diplomacy: FowDiplomacyView,
  viewingSide: SideId,
  requiredMajorPowerId: MajorPowerId | null,
  path: string
): PromptMemoryResult<void> {
  if (!isPlainObject(recordMap)) {
    return taintedError(path, "INVALID_ENTITY_MAP", "Entity collection must be a plain map object.");
  }
  for (const entityId of Object.keys(recordMap)) {
    const entity = recordMap[entityId];
    if (!isPlainObject(entity)) {
      return taintedError(path, "INVALID_ENTITY", "Entity map entry must be an object.");
    }
    const ownerNation = entity.owner_nation as NationId;
    if (!isNationOnSide(ownerNation, viewingSide, diplomacy)) {
      return taintedError(
        path,
        "FOREIGN_ENTITY",
        "Entity collection contains an entry outside viewing_side."
      );
    }
    if (
      requiredMajorPowerId !== null &&
      !isNationControlledByMajorPower(ownerNation, requiredMajorPowerId, diplomacy)
    ) {
      return taintedError(
        path,
        "FOREIGN_SUBTREE_ENTITY",
        "Subtree entity collection contains an entry not controlled by target major_power_id."
      );
    }
  }
  return okResult(undefined);
}

/** Verifies every task force and all nested ships satisfy `viewingSide` and optional controlling-power ownership. */
function auditTaskForceMap(
  taskForces: unknown,
  diplomacy: FowDiplomacyView,
  viewingSide: SideId,
  requiredMajorPowerId: MajorPowerId | null,
  path: string
): PromptMemoryResult<void> {
  const outerCheck = auditNationOwnedMap(
    taskForces,
    diplomacy,
    viewingSide,
    requiredMajorPowerId,
    path
  );
  if (!outerCheck.ok) {
    return outerCheck;
  }
  const typedMap = taskForces as Record<string, DetailedTaskForceView>;
  for (const taskForceId of Object.keys(typedMap)) {
    const taskForce = typedMap[taskForceId]!;
    if (!Array.isArray(taskForce.ships)) {
      return taintedError(path, "INVALID_ENTITY", "Task force ships collection must be an array.");
    }
    for (const ship of taskForce.ships) {
      if (!isPlainObject(ship)) {
        return taintedError(path, "INVALID_ENTITY", "Task force ship entry must be an object.");
      }
      const shipOwnerNation = ship.owner_nation as NationId;
      if (
        !isNationOnSide(shipOwnerNation, viewingSide, diplomacy) ||
        (requiredMajorPowerId !== null &&
          !isNationControlledByMajorPower(shipOwnerNation, requiredMajorPowerId, diplomacy))
      ) {
        return taintedError(
          path,
          "FOREIGN_ENTITY",
          "Task force contains a ship outside permitted side or controlling major power."
        );
      }
    }
  }
  return okResult(undefined);
}

/** Verifies a command-node or fixed-attachment map belongs strictly to `viewingSide` and optional `requiredMajorPowerId`. */
function auditPowerOwnedMap(
  recordMap: unknown,
  powerFieldName: "major_power_id" | "owner_power",
  diplomacy: FowDiplomacyView,
  viewingSide: SideId,
  requiredMajorPowerId: MajorPowerId | null,
  path: string
): PromptMemoryResult<void> {
  if (!isPlainObject(recordMap)) {
    return taintedError(path, "INVALID_ENTITY_MAP", "Power-owned collection must be a plain map.");
  }
  for (const entryId of Object.keys(recordMap)) {
    const entry = recordMap[entryId];
    if (!isPlainObject(entry)) {
      return taintedError(path, "INVALID_ENTITY", "Map entry must be an object.");
    }
    const powerId = entry[powerFieldName];
    const powerView =
      typeof powerId === "string" ? getOwnProperty(diplomacy.major_powers, powerId) : undefined;
    if (
      powerView === undefined ||
      powerView.side_id !== viewingSide ||
      (requiredMajorPowerId !== null && powerId !== requiredMajorPowerId)
    ) {
      return taintedError(
        path,
        "FOREIGN_ENTITY",
        "Power-owned collection contains an entry outside permitted viewing_side or major power."
      );
    }
  }
  return okResult(undefined);
}

/**
 * Runs complete allowlist key and semantic `CINV-2` isolation auditing on a `FowView`.
 * Returns the deterministically resolved `viewingPlayableSide` on success.
 */
export function auditFowView(
  fowView: FowView
): PromptMemoryResult<{ readonly viewingPlayableSide: PlayableSide }> {
  const allowlistCheck = auditAgainstAllowlist(
    fowView,
    PROTOCOL_INPUT_ALLOWLIST_TABLES.FowView,
    "$.fow_view"
  );
  if (!allowlistCheck.ok) {
    return allowlistCheck;
  }

  const diplomacyCheck = auditDiplomacyView(
    fowView.diplomacy,
    fowView.viewing_side,
    "$.fow_view.diplomacy"
  );
  if (!diplomacyCheck.ok) {
    return diplomacyCheck;
  }

  const playableSideResult = resolveViewingPlayableSide(fowView);
  if (!playableSideResult.ok) {
    return playableSideResult;
  }

  const economyCheck = auditEconomyView(
    fowView.economy,
    fowView.diplomacy,
    fowView.viewing_side,
    "$.fow_view.economy"
  );
  if (!economyCheck.ok) {
    return economyCheck;
  }

  if (fowView.combat_support !== null && fowView.combat_support !== undefined) {
    const activePowerEntry = getOwnProperty(
      fowView.diplomacy.major_powers,
      fowView.active_power
    );
    if (
      !isPlainObject(fowView.combat_support) ||
      activePowerEntry === undefined ||
      activePowerEntry.side_id !== fowView.viewing_side ||
      fowView.combat_support.attacker_side !== fowView.active_side
    ) {
      return taintedError(
        "$.fow_view.combat_support",
        "UNREDACTED_COMBAT_SUPPORT",
        "Non-null combat_support does not match viewing_side active attacker_side."
      );
    }
  }

  const checks: readonly PromptMemoryResult<void>[] = [
    auditHexViews(fowView.hexes, fowView.diplomacy, fowView.viewing_side, "$.fow_view.hexes"),
    auditPowerOwnedMap(
      fowView.friendly_command_nodes,
      "major_power_id",
      fowView.diplomacy,
      fowView.viewing_side,
      null,
      "$.fow_view.friendly_command_nodes"
    ),
    auditNationOwnedMap(
      fowView.friendly_ground_units,
      fowView.diplomacy,
      fowView.viewing_side,
      null,
      "$.fow_view.friendly_ground_units"
    ),
    auditNationOwnedMap(
      fowView.friendly_port_ships,
      fowView.diplomacy,
      fowView.viewing_side,
      null,
      "$.fow_view.friendly_port_ships"
    ),
    auditTaskForceMap(
      fowView.friendly_task_forces,
      fowView.diplomacy,
      fowView.viewing_side,
      null,
      "$.fow_view.friendly_task_forces"
    ),
    auditNationOwnedMap(
      fowView.friendly_air_wings,
      fowView.diplomacy,
      fowView.viewing_side,
      null,
      "$.fow_view.friendly_air_wings"
    ),
    auditPowerOwnedMap(
      fowView.friendly_fixed_attachments,
      "owner_power",
      fowView.diplomacy,
      fowView.viewing_side,
      null,
      "$.fow_view.friendly_fixed_attachments"
    )
  ];

  for (const check of checks) {
    if (!check.ok) {
      return check;
    }
  }
  return okResult({ viewingPlayableSide: playableSideResult.value });
}

/**
 * Runs complete allowlist key and semantic `CINV-2` isolation auditing on a `TheaterFowSlice`.
 * Returns the deterministically resolved `viewingPlayableSide` on success.
 */
export function auditTheaterFowSlice(
  theaterSlice: TheaterFowSlice
): PromptMemoryResult<{ readonly viewingPlayableSide: PlayableSide }> {
  const allowlistCheck = auditAgainstAllowlist(
    theaterSlice,
    PROTOCOL_INPUT_ALLOWLIST_TABLES.TheaterFowSlice,
    "$.theater_slice"
  );
  if (!allowlistCheck.ok) {
    return allowlistCheck;
  }

  const diplomacyCheck = auditDiplomacyView(
    theaterSlice.diplomacy,
    theaterSlice.viewing_side,
    "$.theater_slice.diplomacy"
  );
  if (!diplomacyCheck.ok) {
    return diplomacyCheck;
  }

  const playableSideResult = resolveViewingPlayableSide(theaterSlice);
  if (!playableSideResult.ok) {
    return playableSideResult;
  }

  const checks: readonly PromptMemoryResult<void>[] = [
    auditHexViews(
      theaterSlice.hexes,
      theaterSlice.diplomacy,
      theaterSlice.viewing_side,
      "$.theater_slice.hexes"
    ),
    auditNationOwnedMap(
      theaterSlice.allied_in_ao_ground_units,
      theaterSlice.diplomacy,
      theaterSlice.viewing_side,
      null,
      "$.theater_slice.allied_in_ao_ground_units"
    ),
    auditPowerOwnedMap(
      theaterSlice.friendly_fixed_attachments,
      "owner_power",
      theaterSlice.diplomacy,
      theaterSlice.viewing_side,
      null,
      "$.theater_slice.friendly_fixed_attachments"
    ),
    auditPowerOwnedMap(
      theaterSlice.subtree_command_nodes,
      "major_power_id",
      theaterSlice.diplomacy,
      theaterSlice.viewing_side,
      theaterSlice.major_power_id,
      "$.theater_slice.subtree_command_nodes"
    ),
    auditNationOwnedMap(
      theaterSlice.subtree_ground_units,
      theaterSlice.diplomacy,
      theaterSlice.viewing_side,
      theaterSlice.major_power_id,
      "$.theater_slice.subtree_ground_units"
    ),
    auditNationOwnedMap(
      theaterSlice.subtree_port_ships,
      theaterSlice.diplomacy,
      theaterSlice.viewing_side,
      theaterSlice.major_power_id,
      "$.theater_slice.subtree_port_ships"
    ),
    auditTaskForceMap(
      theaterSlice.subtree_task_forces,
      theaterSlice.diplomacy,
      theaterSlice.viewing_side,
      theaterSlice.major_power_id,
      "$.theater_slice.subtree_task_forces"
    ),
    auditNationOwnedMap(
      theaterSlice.subtree_air_wings,
      theaterSlice.diplomacy,
      theaterSlice.viewing_side,
      theaterSlice.major_power_id,
      "$.theater_slice.subtree_air_wings"
    )
  ];

  for (const check of checks) {
    if (!check.ok) {
      return check;
    }
  }
  return okResult({ viewingPlayableSide: playableSideResult.value });
}

/** Audits `TurnEventLog` keys, viewing_side isolation, and `minor_*` command_node_id redaction. */
export function auditTurnEventLog(
  turnEventLog: TurnEventLog,
  targetSideId: SideId,
  diplomacy: FowDiplomacyView
): PromptMemoryResult<void> {
  const allowlistCheck = auditAgainstAllowlist(
    turnEventLog,
    PROTOCOL_INPUT_ALLOWLIST_TABLES.TurnEventLog,
    "$.turn_event_log"
  );
  if (!allowlistCheck.ok) {
    return allowlistCheck;
  }
  if (!Array.isArray(turnEventLog.entries)) {
    return taintedError("$.turn_event_log.entries", "INVALID_EVENT_LOG", "entries must be an array.");
  }

  if (turnEventLog.viewing_side !== targetSideId) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "TurnEventLog belongs to a different faction side.",
      "$.turn_event_log.viewing_side",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "TurnEventLog viewing_side does not match target role side."
    );
  }

  for (let index = 0; index < turnEventLog.entries.length; index += 1) {
    const entry = turnEventLog.entries[index];
    if (!isPlainObject(entry) || !isPlainObject(entry.event)) {
      return taintedError(
        `$.turn_event_log.entries[${index}]`,
        "INVALID_EVENT_ENTRY",
        "TurnEventLog entry is malformed."
      );
    }
    const event = entry.event;
    if (event.kind === "minor_aligned" || event.kind === "minor_spawned") {
      const controllerPower = getOwnProperty(
        diplomacy.major_powers,
        event.controlling_major_power
      );
      if (controllerPower === undefined || controllerPower.side_id !== targetSideId) {
        if (event.command_node_id !== null && event.command_node_id !== undefined) {
          return taintedError(
            `$.turn_event_log.entries[${index}].event.command_node_id`,
            "UNREDACTED_MINOR_EVENT_COMMAND_NODE",
            "Opposing-side minor event exposes a non-null command_node_id."
          );
        }
      }
    }
  }

  return okResult(undefined);
}

/** Audits `CombatReportLog` keys, viewing_side isolation, and `own_combat_support_summary` side alignment. */
export function auditCombatReportLog(
  combatReportLog: CombatReportLog,
  targetSideId: SideId,
  viewingPlayableSide: PlayableSide
): PromptMemoryResult<void> {
  const allowlistCheck = auditAgainstAllowlist(
    combatReportLog,
    PROTOCOL_INPUT_ALLOWLIST_TABLES.CombatReportLog,
    "$.combat_report_log"
  );
  if (!allowlistCheck.ok) {
    return allowlistCheck;
  }
  if (!Array.isArray(combatReportLog.reports)) {
    return taintedError("$.combat_report_log.reports", "INVALID_REPORT_LOG", "reports must be an array.");
  }

  if (combatReportLog.viewing_side !== targetSideId) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "CombatReportLog belongs to a different faction side.",
      "$.combat_report_log.viewing_side",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "CombatReportLog viewing_side does not match target role side."
    );
  }

  for (let index = 0; index < combatReportLog.reports.length; index += 1) {
    const report = combatReportLog.reports[index];
    if (!isPlainObject(report)) {
      return taintedError(
        `$.combat_report_log.reports[${index}]`,
        "INVALID_COMBAT_REPORT",
        "Combat report entry must be an object."
      );
    }
    if (
      report.own_combat_support_summary !== null &&
      report.own_combat_support_summary !== undefined
    ) {
      if (
        !isPlainObject(report.own_combat_support_summary) ||
        report.attacker_side !== targetSideId ||
        report.own_combat_support_summary.attacker_side !== viewingPlayableSide
      ) {
        return taintedError(
          `$.combat_report_log.reports[${index}].own_combat_support_summary`,
          "UNREDACTED_COMBAT_REPORT_SUPPORT",
          "Combat report exposes combat support summary for a non-viewing attacker side."
        );
      }
    }
  }

  return okResult(undefined);
}

/** Audits `Stage2aDeltaSummary` keys, power isolation, and turn parity. */
export function auditStage2aDeltaSummary(
  deltaSummary: Stage2aDeltaSummary,
  targetMajorPowerId: string,
  expectedTurn: number
): PromptMemoryResult<void> {
  const allowlistCheck = auditAgainstAllowlist(
    deltaSummary,
    PROTOCOL_INPUT_ALLOWLIST_TABLES.Stage2aDeltaSummary,
    "$.prior_stage2_delta"
  );
  if (!allowlistCheck.ok) {
    return allowlistCheck;
  }

  if (deltaSummary.major_power_id !== targetMajorPowerId) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Stage2aDeltaSummary belongs to a different major power.",
      "$.prior_stage2_delta.major_power_id",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Stage2aDeltaSummary major_power_id does not match target major power."
    );
  }

  if (deltaSummary.turn !== expectedTurn) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "Stage2aDeltaSummary turn does not match active view turn.",
      "$.prior_stage2_delta.turn",
      "TURN_MISMATCH",
      "Stage2aDeltaSummary turn differs from active view turn."
    );
  }

  return okResult(undefined);
}

/**
 * Shared fail-closed nested scope check verifying `active_standing_directives` and
 * every `directive_history[*]` entry match `(bank.side_id, bank.major_power_id)`.
 */
export function auditStrategicBankNestedScopes(
  bank: StrategicMemoryBank,
  mismatchErrorCode: PromptMemoryErrorCode
): PromptMemoryResult<void> {
  if (
    bank.active_standing_directives !== null &&
    bank.active_standing_directives !== undefined
  ) {
    if (
      bank.active_standing_directives.side_id !== bank.side_id ||
      bank.active_standing_directives.major_power_id !== bank.major_power_id
    ) {
      return singleDetailError(
        mismatchErrorCode,
        "Active standing directives scope does not match strategic memory bank scope.",
        "$.active_standing_directives",
        mismatchErrorCode,
        "Embedded active_standing_directives belongs to a different faction or major power."
      );
    }
  }

  if (Array.isArray(bank.directive_history)) {
    for (let index = 0; index < bank.directive_history.length; index += 1) {
      const archived = bank.directive_history[index]!;
      if (
        archived.side_id !== bank.side_id ||
        archived.major_power_id !== bank.major_power_id
      ) {
        return singleDetailError(
          mismatchErrorCode,
          "Archived standing directives entry scope does not match strategic memory bank scope.",
          `$.directive_history[${index}]`,
          mismatchErrorCode,
          "Embedded directive_history entry belongs to a different faction or major power."
        );
      }
    }
  }

  return okResult(undefined);
}

/**
 * Enforces exact `(viewing_side, active_side, turn, active_power, victor, state_revision)`
 * parity when both `fowView` and `theaterSlice` are supplied to a theater entrypoint.
 */
export function verifyDualViewParity(
  fowView: FowView,
  theaterSlice: TheaterFowSlice
): PromptMemoryResult<void> {
  if (fowView.viewing_side !== theaterSlice.viewing_side) {
    return singleDetailError(
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "Dual views disagree on viewing_side.",
      "$.theater_slice.viewing_side",
      "CROSS_FACTION_ISOLATION_VIOLATION",
      "fowView and theaterSlice viewing_side must match."
    );
  }
  if (
    fowView.active_side !== theaterSlice.active_side ||
    fowView.turn !== theaterSlice.turn ||
    fowView.active_power !== theaterSlice.active_power ||
    fowView.victor !== theaterSlice.victor ||
    fowView.state_revision !== theaterSlice.state_revision
  ) {
    return singleDetailError(
      "SCHEMA_VALIDATION_FAILED",
      "Dual views disagree on synchronized campaign state headers.",
      "$.theater_slice",
      "DUAL_VIEW_PARITY_MISMATCH",
      "fowView and theaterSlice must match on active_side, turn, active_power, victor, and state_revision."
    );
  }
  return okResult(undefined);
}
