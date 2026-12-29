/**
 * Configurable staff-cycle resolution and write-disjoint Stage 2 action partitioning
 * (`design.md` §2.3.2, `G-3`, `INV-2`, `INV-6`).
 */

import type {
  CommandNodeId,
  MajorPowerId,
  PowerRoleTopology,
  RoleArchetype,
  RoleTopology,
  StaffStagePhase
} from "@open-hex/protocol-types";
import { MAX_STAFF_STAGES, MAX_THEATERS_PER_POWER } from "./constants.js";
import {
  compareCodePoints,
  deepFreeze,
  getOwnProperty,
  isPlainObject,
  isPrototypePollutingKey,
  isValidIdentifier,
  okResult,
  singleDetailError
} from "./results.js";
import type {
  PromptMemoryResult,
  ResolvedStaffCyclePlan,
  ResolvedStaffSeat,
  ResolvedStaffStage,
  Stage2ActionKind,
  Stage2ActionPartition,
  ValidatedStage2ActionPartition
} from "./types.js";

/** Frozen ordered list of all four fixed v1 staff role archetypes. */
export const ALL_ROLE_ARCHETYPES: readonly RoleArchetype[] = Object.freeze([
  "civilian_leadership",
  "intelligence_office",
  "high_command",
  "theater_branch_commander"
]);

/** Private unexported national-archetype set isolating internal authorization checks from external mutation. */
const INTERNAL_NATIONAL_ROLE_ARCHETYPES: ReadonlySet<RoleArchetype> = new Set<RoleArchetype>([
  "civilian_leadership",
  "intelligence_office",
  "high_command"
]);

/** Set of the three national-level role archetypes. */
export const NATIONAL_ROLE_ARCHETYPES: ReadonlySet<RoleArchetype> = new Set<RoleArchetype>(
  INTERNAL_NATIONAL_ROLE_ARCHETYPES
);

/** Monotonic numeric rank for `StaffStagePhase` (`report < strategic < operational`). */
const PHASE_ORDER: Readonly<Record<StaffStagePhase, number>> = {
  report: 0,
  strategic: 1,
  operational: 2
};

/** Default write-disjoint 8 + 6 + 0 + 0 Stage 2 strategic action partition (`design.md` §2.3.2). */
export const DEFAULT_STAGE2_ACTION_PARTITION: Stage2ActionPartition = deepFreeze({
  civilian_leadership: [
    "economy:convert_civilian_factory",
    "economy:build_military_factory",
    "economy:develop_mine",
    "economy:repair_infra",
    "economy:invest_research",
    "campaign:declare_war",
    "campaign:influence_minor",
    "campaign:respond_decision"
  ],
  high_command: [
    "economy:queue_production",
    "economy:reinforce_ground_unit",
    "economy:repair_port_ship",
    "economy:reinforce_air_wing",
    "economy:refit_entity",
    "ground:reassign_command"
  ],
  intelligence_office: [],
  theater_branch_commander: []
});

/** Private unexported 14-kind legal Stage 2 action catalog isolating internal partition checks from external mutation. */
const INTERNAL_LEGAL_STAGE2_ACTION_CATALOG: ReadonlySet<Stage2ActionKind> =
  new Set<Stage2ActionKind>([
    ...DEFAULT_STAGE2_ACTION_PARTITION.civilian_leadership,
    ...DEFAULT_STAGE2_ACTION_PARTITION.high_command
  ]);

/** Complete 14-kind legal Stage 2 strategic action catalog (`domain:kind`). */
export const LEGAL_STAGE2_ACTION_CATALOG: ReadonlySet<Stage2ActionKind> = new Set<Stage2ActionKind>(
  INTERNAL_LEGAL_STAGE2_ACTION_CATALOG
);

/**
 * Reports whether `(archetype, phase)` is a compatible v1 role/stage combination
 * (`report`/`operational` permit strictly `theater_branch_commander`; `strategic` permits
 * strictly national archetypes).
 *
 * @param archetype - Role archetype to test.
 * @param phase - Staff stage execution phase.
 * @returns `true` if the archetype is permitted to execute in `phase`.
 */
export function isArchetypeCompatibleWithPhase(
  archetype: RoleArchetype,
  phase: StaffStagePhase
): boolean {
  if (phase === "report" || phase === "operational") {
    return archetype === "theater_branch_commander";
  }
  if (phase === "strategic") {
    return INTERNAL_NATIONAL_ROLE_ARCHETYPES.has(archetype);
  }
  return false;
}

/** Verifies that `partition` declares strictly the four canonical role archetype keys. */
function validatePartitionArchetypeKeys(
  partition: Record<string, unknown>
): PromptMemoryResult<void> {
  const ownKeys = Object.keys(partition);
  if (ownKeys.length !== ALL_ROLE_ARCHETYPES.length) {
    return singleDetailError(
      "INVALID_ACTION_PARTITION",
      "Stage 2 action partition must declare exactly the four role archetypes.",
      "$",
      "INVALID_ACTION_PARTITION",
      "Partition is missing required archetype keys or includes unknown archetype keys."
    );
  }
  for (let index = 0; index < ownKeys.length; index += 1) {
    const key = ownKeys[index]!;
    if (
      isPrototypePollutingKey(key) ||
      !ALL_ROLE_ARCHETYPES.includes(key as RoleArchetype)
    ) {
      return singleDetailError(
        "INVALID_ACTION_PARTITION",
        "Stage 2 action partition contains an unknown role archetype.",
        "$",
        "INVALID_ACTION_PARTITION",
        "Partition keys must match the four canonical role archetypes."
      );
    }
  }
  return okResult(undefined);
}

/** Validates one archetype's Stage 2 action list and records ownership into `ownerByActionKind`. */
function validateArchetypeActionList(
  archetype: RoleArchetype,
  rawActions: unknown,
  ownerByActionKind: Record<string, "civilian_leadership" | "high_command">
): PromptMemoryResult<readonly Stage2ActionKind[]> {
  if (!Array.isArray(rawActions)) {
    return singleDetailError(
      "INVALID_ACTION_PARTITION",
      "Stage 2 action partition entry must be an array.",
      `$.${archetype}`,
      "INVALID_ACTION_PARTITION",
      "Expected an array of Stage 2 action identifiers."
    );
  }

  if (
    (archetype === "intelligence_office" || archetype === "theater_branch_commander") &&
    rawActions.length > 0
  ) {
    return singleDetailError(
      "INVALID_ACTION_PARTITION",
      "Non-strategic role archetype must have an empty Stage 2 action partition.",
      `$.${archetype}`,
      "INVALID_ACTION_PARTITION",
      "Only civilian_leadership and high_command may own Stage 2 actions."
    );
  }

  const seenInArchetype = new Set<string>();
  const copiedActions: Stage2ActionKind[] = [];
  for (let index = 0; index < rawActions.length; index += 1) {
    const actionKind = rawActions[index];
    if (
      typeof actionKind !== "string" ||
      !INTERNAL_LEGAL_STAGE2_ACTION_CATALOG.has(actionKind as Stage2ActionKind)
    ) {
      return singleDetailError(
        "INVALID_ACTION_PARTITION",
        "Stage 2 action partition includes an illegal or tactical action kind.",
        `$.${archetype}[${index}]`,
        "INVALID_ACTION_PARTITION",
        "Action is outside the 14-kind legal Stage 2 strategic action catalog."
      );
    }
    if (seenInArchetype.has(actionKind)) {
      return singleDetailError(
        "INVALID_ACTION_PARTITION",
        "Stage 2 action partition contains a duplicate action kind within one role.",
        `$.${archetype}[${index}]`,
        "INVALID_ACTION_PARTITION",
        "Duplicate Stage 2 action kind is not permitted."
      );
    }
    if (Object.hasOwn(ownerByActionKind, actionKind)) {
      return singleDetailError(
        "INVALID_ACTION_PARTITION",
        "Stage 2 action partition violates pairwise write-disjointness across strategic roles.",
        `$.${archetype}[${index}]`,
        "INVALID_ACTION_PARTITION",
        "Stage 2 action kind is already assigned to another strategic archetype."
      );
    }
    seenInArchetype.add(actionKind);
    ownerByActionKind[actionKind] = archetype as "civilian_leadership" | "high_command";
    copiedActions.push(actionKind as Stage2ActionKind);
  }
  return okResult(copiedActions);
}

/**
 * Validates a Stage 2 strategic action partition against the 14-kind Stage 2 catalog,
 * archetype completeness, pairwise write-disjointness, and empty non-strategic archetype rules.
 *
 * @param partition - Mapping from every `RoleArchetype` to its allowed Stage 2 action kinds.
 * @returns Deep-frozen `ValidatedStage2ActionPartition` with reverse `ownerByActionKind` map,
 * or `INVALID_ACTION_PARTITION` on missing/unknown keys, duplicates, overlaps, or illegal actions.
 */
export function validateStage2ActionPartition(
  partition: Stage2ActionPartition
): PromptMemoryResult<ValidatedStage2ActionPartition> {
  if (!isPlainObject(partition)) {
    return singleDetailError(
      "INVALID_ACTION_PARTITION",
      "Stage 2 action partition must be an object.",
      "$",
      "INVALID_ACTION_PARTITION",
      "Expected a plain object keyed by the four role archetypes."
    );
  }

  const keyCheck = validatePartitionArchetypeKeys(partition);
  if (!keyCheck.ok) {
    return keyCheck;
  }

  const ownerByActionKind: Record<string, "civilian_leadership" | "high_command"> = {};
  const byArchetype: Record<RoleArchetype, readonly Stage2ActionKind[]> = {
    civilian_leadership: [],
    intelligence_office: [],
    high_command: [],
    theater_branch_commander: []
  };

  for (let archetypeIndex = 0; archetypeIndex < ALL_ROLE_ARCHETYPES.length; archetypeIndex += 1) {
    const archetype = ALL_ROLE_ARCHETYPES[archetypeIndex]!;
    const listCheck = validateArchetypeActionList(
      archetype,
      partition[archetype],
      ownerByActionKind
    );
    if (!listCheck.ok) {
      return listCheck;
    }
    byArchetype[archetype] = listCheck.value;
  }

  return okResult(
    deepFreeze({
      byArchetype,
      ownerByActionKind: ownerByActionKind as Readonly<
        Record<Stage2ActionKind, "civilian_leadership" | "high_command">
      >
    })
  );
}

/** Validates one staff wave's non-empty, deduplicated, phase-compatible `roles` array. */
function validateStaffStageRoleList(
  roles: unknown,
  phase: StaffStagePhase,
  stageIndex: number,
  seenPhaseArchetype: Set<string>
): PromptMemoryResult<void> {
  if (!Array.isArray(roles) || roles.length === 0) {
    return singleDetailError(
      "INVALID_STAFF_STAGE",
      "Staff stage must list at least one role archetype.",
      `$.staff_cycle[${stageIndex}].roles`,
      "INVALID_STAFF_STAGE",
      "StaffStageDef.roles must be a non-empty array."
    );
  }

  const seenInStage = new Set<string>();
  for (let roleIndex = 0; roleIndex < roles.length; roleIndex += 1) {
    const archetype = roles[roleIndex];
    if (
      typeof archetype !== "string" ||
      !ALL_ROLE_ARCHETYPES.includes(archetype as RoleArchetype)
    ) {
      return singleDetailError(
        "INVALID_STAFF_STAGE",
        "Staff stage references an unknown role archetype.",
        `$.staff_cycle[${stageIndex}].roles[${roleIndex}]`,
        "INVALID_STAFF_STAGE",
        "Role archetype is not one of the four v1 archetypes."
      );
    }
    if (seenInStage.has(archetype)) {
      return singleDetailError(
        "INVALID_STAFF_STAGE",
        "Staff stage lists a duplicate role archetype.",
        `$.staff_cycle[${stageIndex}].roles[${roleIndex}]`,
        "INVALID_STAFF_STAGE",
        "Duplicate role archetype inside StaffStageDef.roles."
      );
    }
    seenInStage.add(archetype);

    if (!isArchetypeCompatibleWithPhase(archetype as RoleArchetype, phase)) {
      return singleDetailError(
        "INVALID_STAFF_STAGE",
        "Role archetype is incompatible with the staff stage phase.",
        `$.staff_cycle[${stageIndex}].roles[${roleIndex}]`,
        "INVALID_STAFF_STAGE",
        "Archetype is not permitted to execute during this staff stage phase."
      );
    }

    const phaseArchetypeKey = `${phase}:${archetype}`;
    if (seenPhaseArchetype.has(phaseArchetypeKey)) {
      return singleDetailError(
        "INVALID_STAFF_STAGE",
        "Duplicate (phase, archetype) assignment across staff waves.",
        `$.staff_cycle[${stageIndex}].roles[${roleIndex}]`,
        "INVALID_STAFF_STAGE",
        "Each (phase, archetype) pair may appear at most once in staff_cycle."
      );
    }
    seenPhaseArchetype.add(phaseArchetypeKey);
  }
  return okResult(undefined);
}

/** Validates one `StaffStageDef` entry's identifier, phase monotonicity, and role list. */
function validateSingleStaffStage(
  stageDefinition: unknown,
  stageIndex: number,
  previousPhaseOrder: number,
  seenStageIds: Set<string>,
  seenPhaseArchetype: Set<string>
): PromptMemoryResult<number> {
  if (!isPlainObject(stageDefinition)) {
    return singleDetailError(
      "INVALID_STAFF_STAGE",
      "Staff stage definition must be an object.",
      `$.staff_cycle[${stageIndex}]`,
      "INVALID_STAFF_STAGE",
      "Expected a plain object for each staff stage wave."
    );
  }
  const { stage_id: stageId, phase, roles } = stageDefinition;
  if (!isValidIdentifier(stageId) || seenStageIds.has(stageId)) {
    return singleDetailError(
      "INVALID_STAFF_STAGE",
      "Staff stage identifier is missing, malformed, or duplicated.",
      `$.staff_cycle[${stageIndex}].stage_id`,
      "INVALID_STAFF_STAGE",
      "Each staff stage must declare a unique valid stage_id."
    );
  }
  seenStageIds.add(stageId);

  if (typeof phase !== "string" || !Object.hasOwn(PHASE_ORDER, phase)) {
    return singleDetailError(
      "INVALID_STAFF_STAGE",
      "Staff stage phase is unrecognized.",
      `$.staff_cycle[${stageIndex}].phase`,
      "INVALID_STAFF_STAGE",
      "Phase must be one of report, strategic, or operational."
    );
  }
  const phaseRank = PHASE_ORDER[phase as StaffStagePhase];
  if (phaseRank < previousPhaseOrder) {
    return singleDetailError(
      "INVALID_STAFF_STAGE",
      "Staff cycle phases must be monotonically non-decreasing.",
      `$.staff_cycle[${stageIndex}].phase`,
      "INVALID_STAFF_STAGE",
      "Phases must follow report <= strategic <= operational order."
    );
  }

  const rolesCheck = validateStaffStageRoleList(
    roles,
    phase as StaffStagePhase,
    stageIndex,
    seenPhaseArchetype
  );
  if (!rolesCheck.ok) {
    return rolesCheck;
  }
  return okResult(phaseRank);
}

/** Validates `RoleTopology.staff_cycle` waves, ordering, uniqueness, and phase compatibility. */
function validateStaffCycleStages(staffCycle: unknown): PromptMemoryResult<void> {
  if (!Array.isArray(staffCycle) || staffCycle.length === 0 || staffCycle.length > MAX_STAFF_STAGES) {
    return singleDetailError(
      "INVALID_STAFF_STAGE",
      "RoleTopology.staff_cycle must contain between 1 and MAX_STAFF_STAGES waves.",
      "$.staff_cycle",
      "INVALID_STAFF_STAGE",
      "Staff cycle wave count is empty or exceeds MAX_STAFF_STAGES."
    );
  }

  const seenStageIds = new Set<string>();
  const seenPhaseArchetype = new Set<string>();
  let previousPhaseOrder = -1;

  for (let stageIndex = 0; stageIndex < staffCycle.length; stageIndex += 1) {
    const stageResult = validateSingleStaffStage(
      staffCycle[stageIndex],
      stageIndex,
      previousPhaseOrder,
      seenStageIds,
      seenPhaseArchetype
    );
    if (!stageResult.ok) {
      return stageResult;
    }
    previousPhaseOrder = stageResult.value;
  }

  return okResult(undefined);
}

/** Validates all `command_tree` identifier keys and root `national_high_command` node integrity. */
function validateCommandTreeKeysAndRoot(
  commandTree: Record<string, unknown>,
  rootId: CommandNodeId
): PromptMemoryResult<readonly CommandNodeId[]> {
  const commandNodeIds = Object.keys(commandTree);
  for (let index = 0; index < commandNodeIds.length; index += 1) {
    if (
      isPrototypePollutingKey(commandNodeIds[index]!) ||
      !isValidIdentifier(commandNodeIds[index]!)
    ) {
      return singleDetailError(
        "UNKNOWN_ROLE_OR_POWER",
        "Command tree contains an invalid or reserved command node key.",
        "$.major_powers.command_tree",
        "UNKNOWN_ROLE_OR_POWER",
        "Command tree keys must be valid non-reserved protocol identifiers."
      );
    }
  }

  const rootNode = getOwnProperty(commandTree, rootId);
  if (
    !isPlainObject(rootNode) ||
    rootNode.kind !== "national_high_command" ||
    rootNode.parent !== null
  ) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Power command_tree is missing a valid national_high_command root.",
      "$.major_powers.command_tree",
      "UNKNOWN_ROLE_OR_POWER",
      "Root node must exist with kind national_high_command and parent null."
    );
  }

  return okResult(commandNodeIds);
}

/** Validates a major power's strategic `command_tree` root, acyclicity, and active theater cap. */
function validateCommandTreeNodes(
  commandTree: Record<string, unknown>,
  rootId: CommandNodeId
): PromptMemoryResult<CommandNodeId[]> {
  const keysCheck = validateCommandTreeKeysAndRoot(commandTree, rootId);
  if (!keysCheck.ok) {
    return keysCheck;
  }
  const commandNodeIds = keysCheck.value;

  const activeTheaterIds: CommandNodeId[] = [];
  for (let index = 0; index < commandNodeIds.length; index += 1) {
    const nodeId = commandNodeIds[index]!;
    const node = commandTree[nodeId];
    if (!isPlainObject(node)) {
      return singleDetailError(
        "UNKNOWN_ROLE_OR_POWER",
        "Command tree node is invalid.",
        "$.major_powers.command_tree",
        "UNKNOWN_ROLE_OR_POWER",
        "Every command_tree entry must be a plain object."
      );
    }
    if (nodeId === rootId) {
      continue;
    }
    if (node.kind !== "theater_branch_command") {
      return singleDetailError(
        "UNKNOWN_ROLE_OR_POWER",
        "Non-root strategic command node has an invalid kind.",
        "$.major_powers.command_tree",
        "UNKNOWN_ROLE_OR_POWER",
        "Only national_high_command may have kind national_high_command."
      );
    }

    const ancestorCheck = verifyCommandNodeReachesRoot(commandTree, nodeId, rootId);
    if (!ancestorCheck.ok) {
      return ancestorCheck;
    }
    activeTheaterIds.push(nodeId);
  }

  if (activeTheaterIds.length > MAX_THEATERS_PER_POWER) {
    return singleDetailError(
      "INVALID_STAFF_STAGE",
      "Active theater count exceeds MAX_THEATERS_PER_POWER.",
      "$.major_powers.command_tree",
      "INVALID_STAFF_STAGE",
      "Major power exceeds the maximum permitted number of theater branch commands."
    );
  }

  activeTheaterIds.sort(compareCodePoints);
  return okResult(activeTheaterIds);
}

/** Walks parent pointers from one non-root command node to verify acyclicity and root termination. */
function verifyCommandNodeReachesRoot(
  commandTree: Record<string, unknown>,
  nodeId: CommandNodeId,
  rootId: CommandNodeId
): PromptMemoryResult<void> {
  const startNode = commandTree[nodeId] as Record<string, unknown>;
  const visited = new Set<string>([nodeId]);
  let parentId: string | null = typeof startNode.parent === "string" ? startNode.parent : null;

  while (parentId !== null) {
    if (visited.has(parentId)) {
      return singleDetailError(
        "UNKNOWN_ROLE_OR_POWER",
        "Power command_tree contains a parent cycle.",
        "$.major_powers.command_tree",
        "UNKNOWN_ROLE_OR_POWER",
        "Strategic command_tree must be acyclic."
      );
    }
    visited.add(parentId);
    const parentNode = getOwnProperty(commandTree, parentId);
    if (!isPlainObject(parentNode)) {
      return singleDetailError(
        "UNKNOWN_ROLE_OR_POWER",
        "Power command_tree contains a dangling parent reference.",
        "$.major_powers.command_tree",
        "UNKNOWN_ROLE_OR_POWER",
        "Every command_tree parent identifier must exist in command_tree."
      );
    }
    if (parentId === rootId) {
      return okResult(undefined);
    }
    parentId = typeof parentNode.parent === "string" ? parentNode.parent : null;
  }

  return singleDetailError(
    "UNKNOWN_ROLE_OR_POWER",
    "Strategic command node does not terminate at national_high_command.",
    "$.major_powers.command_tree",
    "UNKNOWN_ROLE_OR_POWER",
    "Every theater command node must descend from national_high_command."
  );
}

/** Creates an `UNKNOWN_ROLE_OR_POWER` diagnostic anchored at `$.major_powers.roles`. */
function invalidRoleBinding(message: string, summary: string): PromptMemoryResult<never> {
  return singleDetailError(
    "UNKNOWN_ROLE_OR_POWER",
    message,
    "$.major_powers.roles",
    "UNKNOWN_ROLE_OR_POWER",
    summary
  );
}

/** Validates a single role entry's structure, target command node, and cardinality constraints. */
function validateSingleRoleBinding(
  roleId: string,
  binding: unknown,
  commandTree: Record<string, unknown>,
  rootId: CommandNodeId,
  theaterSet: ReadonlySet<string>,
  boundTheaters: Set<string>,
  seenNationalArchetypes: Set<string>
): PromptMemoryResult<void> {
  if (isPrototypePollutingKey(roleId) || !isValidIdentifier(roleId)) {
    return invalidRoleBinding(
      "Role identifier is invalid.",
      "Role keys must be valid protocol identifiers."
    );
  }
  if (
    !isPlainObject(binding) ||
    typeof binding.archetype !== "string" ||
    !ALL_ROLE_ARCHETYPES.includes(binding.archetype as RoleArchetype) ||
    typeof binding.command_node_id !== "string"
  ) {
    return invalidRoleBinding(
      "Role binding is structurally invalid.",
      "Role binding must declare a valid archetype and command_node_id."
    );
  }
  if (!isPlainObject(getOwnProperty(commandTree, binding.command_node_id))) {
    return invalidRoleBinding(
      "Role binding references a missing command node.",
      "Role command_node_id must exist in powerTopology.command_tree."
    );
  }

  const archetype = binding.archetype as RoleArchetype;
  if (INTERNAL_NATIONAL_ROLE_ARCHETYPES.has(archetype)) {
    if (binding.command_node_id !== rootId) {
      return invalidRoleBinding(
        "National role must bind strictly to national_high_command.",
        "National role archetypes cannot bind to theater command nodes."
      );
    }
    if (seenNationalArchetypes.has(archetype)) {
      return invalidRoleBinding(
        "Duplicate national role archetype declared for major power.",
        "Each national role archetype has cardinality 0..=1 per major power."
      );
    }
    seenNationalArchetypes.add(archetype);
    return okResult(undefined);
  }

  if (!theaterSet.has(binding.command_node_id)) {
    return invalidRoleBinding(
      "Theater commander must bind strictly to a theater_branch_command node.",
      "Theater commander cannot bind to national_high_command."
    );
  }
  if (boundTheaters.has(binding.command_node_id)) {
    return invalidRoleBinding(
      "Multiple theater commanders bound to the same theater node.",
      "Theater branch commands require a 1:1 theater_branch_commander bijection."
    );
  }
  boundTheaters.add(binding.command_node_id);
  return okResult(undefined);
}

/** Validates national role cardinality (`0..=1`) and 1:1 `theater_branch_commander` bijection. */
function validatePowerRoleBindings(
  roles: Record<string, unknown>,
  commandTree: Record<string, unknown>,
  rootId: CommandNodeId,
  activeTheaterIds: readonly CommandNodeId[]
): PromptMemoryResult<void> {
  const theaterSet = new Set<string>(activeTheaterIds);
  const boundTheaters = new Set<string>();
  const seenNationalArchetypes = new Set<string>();
  const roleIds = Object.keys(roles);

  for (let index = 0; index < roleIds.length; index += 1) {
    const roleId = roleIds[index]!;
    const bindingCheck = validateSingleRoleBinding(
      roleId,
      roles[roleId],
      commandTree,
      rootId,
      theaterSet,
      boundTheaters,
      seenNationalArchetypes
    );
    if (!bindingCheck.ok) {
      return bindingCheck;
    }
  }

  if (boundTheaters.size !== theaterSet.size) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Theater branch command lacks a bound theater_branch_commander role.",
      "$.major_powers.roles",
      "UNKNOWN_ROLE_OR_POWER",
      "Every theater_branch_command must have exactly one theater_branch_commander role."
    );
  }

  return okResult(undefined);
}

/**
 * Validates one major power's `command_tree`, root integrity, active theater ceiling,
 * national role cardinality, and 1:1 `theater_branch_commander <-> TheaterBranchCommand` bijection.
 *
 * @param powerTopology - Single major power entry from `RoleTopology.major_powers`.
 * @returns Code-point sorted active `CommandNodeId` list on success; `UNKNOWN_ROLE_OR_POWER`
 * on structural, cycle, or binding errors; `INVALID_STAFF_STAGE` when theater count exceeds `MAX_THEATERS_PER_POWER`.
 */
export function validatePowerRoleTopology(
  powerTopology: PowerRoleTopology
): PromptMemoryResult<{ readonly activeTheaterIds: readonly CommandNodeId[] }> {
  if (
    !isPlainObject(powerTopology) ||
    !isValidIdentifier(powerTopology.side_id) ||
    !isValidIdentifier(powerTopology.national_high_command) ||
    !isPlainObject(powerTopology.command_tree) ||
    !isPlainObject(powerTopology.roles)
  ) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Major power topology entry is structurally invalid.",
      "$.major_powers",
      "UNKNOWN_ROLE_OR_POWER",
      "Power topology is missing required identifiers, command_tree, or roles."
    );
  }

  const treeCheck = validateCommandTreeNodes(
    powerTopology.command_tree as Record<string, unknown>,
    powerTopology.national_high_command
  );
  if (!treeCheck.ok) {
    return treeCheck;
  }

  const bindingsCheck = validatePowerRoleBindings(
    powerTopology.roles as Record<string, unknown>,
    powerTopology.command_tree as Record<string, unknown>,
    powerTopology.national_high_command,
    treeCheck.value
  );
  if (!bindingsCheck.ok) {
    return bindingsCheck;
  }

  return okResult({ activeTheaterIds: treeCheck.value });
}

/** Resolves each `staff_cycle` wave into code-point sorted active seats with Stage 2 action subsets. */
function buildResolvedStaffStages(
  staffCycle: RoleTopology["staff_cycle"],
  powerTopology: PowerRoleTopology,
  validatedPartition: ValidatedStage2ActionPartition
): ResolvedStaffStage[] {
  const sortedRoleIds = Object.keys(powerTopology.roles).sort(compareCodePoints);
  const resolvedStages: ResolvedStaffStage[] = [];

  for (let stageIndex = 0; stageIndex < staffCycle.length; stageIndex += 1) {
    const stageDefinition = staffCycle[stageIndex]!;
    const allowedArchetypes = new Set<RoleArchetype>(stageDefinition.roles);
    const seats: ResolvedStaffSeat[] = [];

    for (let roleIndex = 0; roleIndex < sortedRoleIds.length; roleIndex += 1) {
      const roleId = sortedRoleIds[roleIndex]!;
      const binding = powerTopology.roles[roleId]!;
      if (!allowedArchetypes.has(binding.archetype)) {
        continue;
      }
      seats.push({
        roleId,
        archetype: binding.archetype,
        commandNodeId: binding.command_node_id,
        allowedStage2Actions:
          stageDefinition.phase === "strategic"
            ? validatedPartition.byArchetype[binding.archetype]
            : []
      });
    }

    resolvedStages.push({
      stageId: stageDefinition.stage_id,
      phase: stageDefinition.phase,
      seats
    });
  }

  return resolvedStages;
}

/**
 * Resolves a major power's configured `RoleTopology.staff_cycle` into ordered waves and
 * active seats sorted ascending by `roleId` in UTF-16 code-point order without hard-coding
 * stage IDs or wave counts.
 *
 * @param roleTopology - Scenario role topology declaring `staff_cycle` and `major_powers`.
 * @param majorPowerId - Target major power identifier to resolve.
 * @param partition - Optional custom write-disjoint Stage 2 action partition.
 * @returns Deep-frozen `ResolvedStaffCyclePlan` on success; `UNKNOWN_ROLE_OR_POWER`,
 * `INVALID_STAFF_STAGE`, or `INVALID_ACTION_PARTITION` on validation failure.
 */
export function resolveStaffCyclePlan(
  roleTopology: RoleTopology,
  majorPowerId: MajorPowerId,
  partition?: Stage2ActionPartition
): PromptMemoryResult<ResolvedStaffCyclePlan> {
  const partitionResult = validateStage2ActionPartition(
    partition ?? DEFAULT_STAGE2_ACTION_PARTITION
  );
  if (!partitionResult.ok) {
    return partitionResult;
  }

  if (!isPlainObject(roleTopology) || !isPlainObject(roleTopology.major_powers)) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "RoleTopology is missing a valid major_powers map.",
      "$",
      "UNKNOWN_ROLE_OR_POWER",
      "Expected a valid RoleTopology object."
    );
  }

  if (!isValidIdentifier(majorPowerId)) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Requested major power identifier is invalid.",
      "$.major_powers",
      "UNKNOWN_ROLE_OR_POWER",
      "Major power identifier does not match protocol identifier rules."
    );
  }

  const powerTopology = getOwnProperty(roleTopology.major_powers, majorPowerId);
  if (powerTopology === undefined) {
    return singleDetailError(
      "UNKNOWN_ROLE_OR_POWER",
      "Requested major power is absent from RoleTopology.",
      "$.major_powers",
      "UNKNOWN_ROLE_OR_POWER",
      "Major power identifier was not found in RoleTopology.major_powers."
    );
  }

  const stagesCheck = validateStaffCycleStages(roleTopology.staff_cycle);
  if (!stagesCheck.ok) {
    return stagesCheck;
  }

  const powerCheck = validatePowerRoleTopology(powerTopology);
  if (!powerCheck.ok) {
    return powerCheck;
  }

  const resolvedStages = buildResolvedStaffStages(
    roleTopology.staff_cycle,
    powerTopology,
    partitionResult.value
  );

  return okResult(
    deepFreeze({
      majorPowerId,
      sideId: powerTopology.side_id,
      nationalHighCommandId: powerTopology.national_high_command,
      stages: resolvedStages,
      partition: partitionResult.value
    })
  );
}
