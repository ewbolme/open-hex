/**
 * Shared cycle-guarded command-subtree resolver, nation side/control helpers,
 * and deterministic `PlayableSide` resolution shared across prompt projection,
 * `CINV-2` auditing, and pre-move Stage 3 validation (`design.md` §2.3.3–§2.3.4).
 */

import type {
  CommandNodeId,
  CommandNodeState,
  FowDiplomacyView,
  MajorPowerId,
  NationId,
  PlayableSide,
  SideId
} from "@open-hex/protocol-types";
import {
  compareCodePoints,
  getOwnProperty,
  isPlainObject,
  okResult,
  singleDetailError
} from "./results.js";
import type { PromptMemoryResult } from "./types.js";

/** Result of resolving a theater's owned command subtree. */
export interface ResolvedCommandSubtree {
  readonly theaterCommandId: CommandNodeId;
  readonly subtreeNodeIds: ReadonlySet<CommandNodeId>;
  readonly fieldHqNodeIds: readonly CommandNodeId[];
}

/** Returns true when `nation` belongs to `targetSide` according to `diplomacy`. */
export function isNationOnSide(
  nation: NationId,
  targetSide: SideId,
  diplomacy: FowDiplomacyView
): boolean {
  if (!isPlainObject(nation) || typeof nation.id !== "string") {
    return false;
  }
  if (nation.kind === "major") {
    const powerView = getOwnProperty(diplomacy.major_powers, nation.id);
    return powerView !== undefined && powerView.side_id === targetSide;
  }
  if (nation.kind === "minor") {
    const minorView = getOwnProperty(diplomacy.minor_nations, nation.id);
    return minorView !== undefined && minorView.side_id === targetSide;
  }
  return false;
}

/** Returns true when `nation` is `majorPowerId` itself or a minor controlled by `majorPowerId`. */
export function isNationControlledByMajorPower(
  nation: NationId,
  majorPowerId: MajorPowerId,
  diplomacy: FowDiplomacyView
): boolean {
  if (!isPlainObject(nation) || typeof nation.id !== "string") {
    return false;
  }
  if (nation.kind === "major") {
    return nation.id === majorPowerId;
  }
  if (nation.kind === "minor") {
    const minorView = getOwnProperty(diplomacy.minor_nations, nation.id);
    return minorView !== undefined && minorView.controlling_major_power === majorPowerId;
  }
  return false;
}

/**
 * Resolves `viewingPlayableSide` deterministically and fail-closed from an active
 * `FowView` or `TheaterFowSlice` without comparing `PlayableSide` directly to `SideId`.
 */
export function resolveViewingPlayableSide(view: {
  readonly viewing_side: SideId;
  readonly active_side: PlayableSide;
  readonly active_power: MajorPowerId;
  readonly diplomacy: FowDiplomacyView;
}): PromptMemoryResult<PlayableSide> {
  if (view.active_side !== "allies" && view.active_side !== "axis") {
    return singleDetailError(
      "TAINTED_GROUND_TRUTH_FIELD",
      "Active playable side on view is invalid.",
      "$.active_side",
      "INVALID_ACTIVE_SIDE",
      "View active_side must be allies or axis."
    );
  }

  const activePowerEntry = getOwnProperty(view.diplomacy.major_powers, view.active_power);
  if (activePowerEntry === undefined) {
    return singleDetailError(
      "TAINTED_GROUND_TRUTH_FIELD",
      "Active power is absent from diplomacy.major_powers.",
      "$.active_power",
      "MISSING_ACTIVE_POWER",
      "Unable to resolve viewingPlayableSide without an active_power diplomacy entry."
    );
  }

  const viewingPlayableSide: PlayableSide =
    activePowerEntry.side_id === view.viewing_side
      ? view.active_side
      : view.active_side === "allies"
        ? "axis"
        : "allies";
  return okResult(viewingPlayableSide);
}

/**
 * Resolves `{ theaterCommandId } ∪` active descendant `FieldHq` command nodes from
 * either `FowView.friendly_command_nodes` or `TheaterFowSlice.subtree_command_nodes`.
 * Fails closed with `SUBTREE_OWNERSHIP_VIOLATION` on invalid theater root, corrupted
 * `FieldHq` `parent`-ID cycles, or wrong-power descendants under the theater root.
 */
export function resolveCommandSubtree(
  commandNodes: Readonly<Record<string, CommandNodeState>>,
  theaterCommandId: CommandNodeId,
  targetMajorPowerId: MajorPowerId,
  expectedNationalHighCommandId: CommandNodeId
): PromptMemoryResult<ResolvedCommandSubtree> {
  const rootNode = getOwnProperty(commandNodes, theaterCommandId);
  if (
    rootNode === undefined ||
    !isPlainObject(rootNode) ||
    !isPlainObject(rootNode.kind) ||
    rootNode.kind.kind !== "theater_branch_command" ||
    rootNode.major_power_id !== targetMajorPowerId ||
    rootNode.parent !== expectedNationalHighCommandId
  ) {
    return singleDetailError(
      "SUBTREE_OWNERSHIP_VIOLATION",
      "Theater command root failed ownership or parent preconditions.",
      "$.command_nodes",
      "INVALID_THEATER_ROOT",
      "Theater root must be a theater_branch_command owned by the target power under national_high_command."
    );
  }

  const subtreeNodeIds = new Set<CommandNodeId>([theaterCommandId]);
  const fieldHqNodeIds: CommandNodeId[] = [];
  const allNodeIds = Object.keys(commandNodes).sort(compareCodePoints);

  for (let index = 0; index < allNodeIds.length; index += 1) {
    const startNodeId = allNodeIds[index]!;
    const startNode = getOwnProperty(commandNodes, startNodeId);
    if (
      startNode === undefined ||
      !isPlainObject(startNode) ||
      !isPlainObject(startNode.kind) ||
      startNode.kind.kind !== "field_hq"
    ) {
      continue;
    }

    const visitedIds = new Set<string>();
    const traversedFieldHqs: CommandNodeState[] = [];
    let currentId: string | null = startNodeId;
    let reachedTheaterRoot = false;

    while (currentId !== null) {
      if (currentId === theaterCommandId) {
        reachedTheaterRoot = true;
        break;
      }
      if (visitedIds.has(currentId)) {
        return singleDetailError(
          "SUBTREE_OWNERSHIP_VIOLATION",
          "Command hierarchy contains a FieldHq parent cycle.",
          "$.command_nodes",
          "COMMAND_NODE_CYCLE",
          "Encountered a cycle while traversing FieldHq parent references."
        );
      }
      visitedIds.add(currentId);

      const currentNode: CommandNodeState | undefined = getOwnProperty(
        commandNodes,
        currentId
      );
      if (
        currentNode === undefined ||
        !isPlainObject(currentNode) ||
        !isPlainObject(currentNode.kind)
      ) {
        break;
      }
      const typedNode = currentNode as CommandNodeState;
      if (typedNode.kind.kind !== "field_hq") {
        break;
      }
      traversedFieldHqs.push(typedNode);
      currentId = typeof typedNode.parent === "string" ? typedNode.parent : null;
    }

    if (reachedTheaterRoot) {
      for (
        let fieldHqIndex = 0;
        fieldHqIndex < traversedFieldHqs.length;
        fieldHqIndex += 1
      ) {
        if (traversedFieldHqs[fieldHqIndex]!.major_power_id !== targetMajorPowerId) {
          return singleDetailError(
            "SUBTREE_OWNERSHIP_VIOLATION",
            "FieldHq descendant under theater root belongs to another major power.",
            "$.command_nodes",
            "FOREIGN_SUBTREE_HQ",
            "Every FieldHq descending from the theater root must belong to the target major power."
          );
        }
      }
      subtreeNodeIds.add(startNodeId);
      fieldHqNodeIds.push(startNodeId);
    }
  }

  return okResult({
    theaterCommandId,
    subtreeNodeIds,
    fieldHqNodeIds
  });
}
