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
  isValidIdentifier,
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

/**
 * Reports whether `nation` belongs to `targetSide` according to `diplomacy`.
 * Guards against malformed diplomacy objects without throwing.
 *
 * @param nation - Major power or minor nation identifier.
 * @param targetSide - Faction side identifier to match against.
 * @param diplomacy - Public and own-side-gated diplomacy table.
 * @returns `true` if `nation` exists in `diplomacy` with `side_id === targetSide`.
 */
export function isNationOnSide(
  nation: NationId,
  targetSide: SideId,
  diplomacy: FowDiplomacyView
): boolean {
  if (!isPlainObject(nation) || typeof nation.id !== "string" || !isPlainObject(diplomacy)) {
    return false;
  }
  if (nation.kind === "major" && isPlainObject(diplomacy.major_powers)) {
    const powerView = getOwnProperty(diplomacy.major_powers, nation.id);
    return isPlainObject(powerView) && powerView.side_id === targetSide;
  }
  if (nation.kind === "minor" && isPlainObject(diplomacy.minor_nations)) {
    const minorView = getOwnProperty(diplomacy.minor_nations, nation.id);
    return isPlainObject(minorView) && minorView.side_id === targetSide;
  }
  return false;
}

/**
 * Reports whether `nation` is `majorPowerId` itself or a minor nation aligned under
 * `majorPowerId` (used for CINV-2 isolation and read-only prompt projection).
 *
 * @param nation - Major power or minor nation identifier.
 * @param majorPowerId - Controlling major power identifier.
 * @param diplomacy - Public and own-side-gated diplomacy table.
 * @returns `true` if `nation` is `majorPowerId` or a minor controlled by `majorPowerId`.
 */
export function isNationControlledByMajorPower(
  nation: NationId,
  majorPowerId: MajorPowerId,
  diplomacy: FowDiplomacyView
): boolean {
  if (!isPlainObject(nation) || typeof nation.id !== "string" || !isPlainObject(diplomacy)) {
    return false;
  }
  if (nation.kind === "major") {
    return nation.id === majorPowerId;
  }
  if (nation.kind === "minor" && isPlainObject(diplomacy.minor_nations)) {
    const minorView = getOwnProperty(diplomacy.minor_nations, nation.id);
    return isPlainObject(minorView) && minorView.controlling_major_power === majorPowerId;
  }
  return false;
}

/**
 * Reports whether `nation` is active (spawned and non-capitulated) and controlled by
 * `majorPowerId`, matching Cut 5 `tactical_executor::is_nation_controlled_by_power`.
 *
 * @param nation - Major power or minor nation identifier.
 * @param majorPowerId - Controlling major power identifier.
 * @param diplomacy - Public and own-side-gated diplomacy table.
 * @returns `true` only when `nation` is spawned, non-capitulated, and controlled by `majorPowerId`.
 */
export function isActiveNationControlledByMajorPower(
  nation: NationId,
  majorPowerId: MajorPowerId,
  diplomacy: FowDiplomacyView
): boolean {
  if (!isPlainObject(nation) || typeof nation.id !== "string" || !isPlainObject(diplomacy)) {
    return false;
  }
  if (nation.kind === "major" && isPlainObject(diplomacy.major_powers)) {
    if (nation.id !== majorPowerId) {
      return false;
    }
    const powerView = getOwnProperty(diplomacy.major_powers, nation.id);
    return isPlainObject(powerView) && powerView.capitulated === false;
  }
  if (nation.kind === "minor" && isPlainObject(diplomacy.minor_nations)) {
    const minorView = getOwnProperty(diplomacy.minor_nations, nation.id);
    return (
      isPlainObject(minorView) &&
      minorView.spawned === true &&
      minorView.capitulated === false &&
      minorView.controlling_major_power === majorPowerId
    );
  }
  return false;
}

/**
 * Resolves `viewingPlayableSide` deterministically and fail-closed from an active
 * `FowView` or `TheaterFowSlice` without comparing `PlayableSide` directly to `SideId`.
 *
 * @param view - View header exposing `viewing_side`, `active_side`, `active_power`, and `diplomacy`.
 * @returns Resolved `"allies" | "axis"` `PlayableSide` on success, or `TAINTED_GROUND_TRUTH_FIELD`
 * when `viewing_side`, `active_side`, or `active_power`'s diplomacy `side_id` is missing or invalid.
 */
export function resolveViewingPlayableSide(view: {
  readonly viewing_side: SideId;
  readonly active_side: PlayableSide;
  readonly active_power: MajorPowerId;
  readonly diplomacy: FowDiplomacyView;
}): PromptMemoryResult<PlayableSide> {
  if (!isValidIdentifier(view.viewing_side)) {
    return singleDetailError(
      "TAINTED_GROUND_TRUTH_FIELD",
      "Viewing side on view is missing or invalid.",
      "$.viewing_side",
      "INVALID_VIEWING_SIDE",
      "Unable to resolve viewingPlayableSide without a valid viewing_side identifier."
    );
  }

  if (view.active_side !== "allies" && view.active_side !== "axis") {
    return singleDetailError(
      "TAINTED_GROUND_TRUTH_FIELD",
      "Active playable side on view is invalid.",
      "$.active_side",
      "INVALID_ACTIVE_SIDE",
      "View active_side must be allies or axis."
    );
  }

  if (!isPlainObject(view.diplomacy) || !isPlainObject(view.diplomacy.major_powers)) {
    return singleDetailError(
      "TAINTED_GROUND_TRUTH_FIELD",
      "Diplomacy major_powers table is missing.",
      "$.diplomacy.major_powers",
      "INVALID_DIPLOMACY",
      "Unable to resolve viewingPlayableSide without diplomacy.major_powers."
    );
  }

  const activePowerEntry =
    typeof view.active_power === "string"
      ? getOwnProperty(view.diplomacy.major_powers, view.active_power)
      : undefined;
  if (!isPlainObject(activePowerEntry)) {
    return singleDetailError(
      "TAINTED_GROUND_TRUTH_FIELD",
      "Active power is absent from diplomacy.major_powers.",
      "$.active_power",
      "MISSING_ACTIVE_POWER",
      "Unable to resolve viewingPlayableSide without an active_power diplomacy entry."
    );
  }

  if (!isValidIdentifier(activePowerEntry.side_id)) {
    return singleDetailError(
      "TAINTED_GROUND_TRUTH_FIELD",
      "Active power side_id is missing or invalid.",
      "$.diplomacy.major_powers",
      "INVALID_ACTIVE_POWER_SIDE",
      "Unable to resolve viewingPlayableSide without a valid active_power side_id."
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

/** Walks parent links from one `field_hq` node to check cycle freedom and theater-root ancestry. */
function traceFieldHqToTheaterRoot(
  commandNodes: Readonly<Record<string, CommandNodeState>>,
  startNodeId: CommandNodeId,
  theaterCommandId: CommandNodeId,
  targetMajorPowerId: MajorPowerId
): PromptMemoryResult<boolean> {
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

    const currentNode: CommandNodeState | undefined = getOwnProperty(commandNodes, currentId);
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

  if (!reachedTheaterRoot) {
    return okResult(false);
  }

  for (let index = 0; index < traversedFieldHqs.length; index += 1) {
    if (traversedFieldHqs[index]!.major_power_id !== targetMajorPowerId) {
      return singleDetailError(
        "SUBTREE_OWNERSHIP_VIOLATION",
        "FieldHq descendant under theater root belongs to another major power.",
        "$.command_nodes",
        "FOREIGN_SUBTREE_HQ",
        "Every FieldHq descending from the theater root must belong to the target major power."
      );
    }
  }
  return okResult(true);
}

/**
 * Resolves `{ theaterCommandId } ∪` active descendant `FieldHq` command nodes from
 * either `FowView.friendly_command_nodes` or `TheaterFowSlice.subtree_command_nodes`.
 *
 * @param commandNodes - Command node map from `FowView` or `TheaterFowSlice`.
 * @param theaterCommandId - Target `TheaterBranchCommand` root identifier.
 * @param targetMajorPowerId - Major power expected to own the theater root and every descendant `FieldHq`.
 * @param expectedNationalHighCommandId - Expected `parent` of `theaterCommandId`.
 * @returns `ResolvedCommandSubtree` on success, or `SUBTREE_OWNERSHIP_VIOLATION` on invalid
 * theater root, corrupted `FieldHq` parent cycles, or foreign-owned descendant `FieldHq`s.
 */
export function resolveCommandSubtree(
  commandNodes: Readonly<Record<string, CommandNodeState>>,
  theaterCommandId: CommandNodeId,
  targetMajorPowerId: MajorPowerId,
  expectedNationalHighCommandId: CommandNodeId
): PromptMemoryResult<ResolvedCommandSubtree> {
  if (!isPlainObject(commandNodes)) {
    return singleDetailError(
      "SUBTREE_OWNERSHIP_VIOLATION",
      "Command nodes map is missing or invalid.",
      "$.command_nodes",
      "INVALID_THEATER_ROOT",
      "Expected a plain map of command nodes."
    );
  }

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

    const traceResult = traceFieldHqToTheaterRoot(
      commandNodes,
      startNodeId,
      theaterCommandId,
      targetMajorPowerId
    );
    if (!traceResult.ok) {
      return traceResult;
    }
    if (traceResult.value) {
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
