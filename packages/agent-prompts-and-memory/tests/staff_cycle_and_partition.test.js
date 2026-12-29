/**
 * Unit tests for write-disjoint Stage 2 action partitioning and topology-generic
 * `RoleTopology.staff_cycle` resolution (`design.md` §2.3.2; G-3, INV-2, INV-6).
 */

import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  MAX_STAFF_STAGES,
  MAX_THEATERS_PER_POWER,
  resolveStaffCyclePlan,
  validateStage2ActionPartition
} from "../dist/index.js";
import {
  assertNonReflectingError,
  cloneFixture,
  createDefaultStage2Partition,
  createRoleTopology,
  createSwappedStage2Partition
} from "./fixtures.js";

/** Builds a valid `RoleTopology` with an exact `theaterCount` of active theaters for `britain`. */
function createTopologyWithTheaterCount(theaterCount) {
  const topology = createRoleTopology();
  const children = [];
  const commandTree = {
    uk_high_command: { kind: "national_high_command", parent: null, children }
  };
  const roles = {
    uk_civilian: { archetype: "civilian_leadership", command_node_id: "uk_high_command" },
    uk_intel: { archetype: "intelligence_office", command_node_id: "uk_high_command" },
    uk_hc: { archetype: "high_command", command_node_id: "uk_high_command" }
  };

  for (let index = 0; index < theaterCount; index += 1) {
    const theaterId = `theater_${String(index).padStart(2, "0")}`;
    children.push(theaterId);
    commandTree[theaterId] = {
      kind: "theater_branch_command",
      parent: "uk_high_command",
      children: []
    };
    roles[`role_theater_${String(index).padStart(2, "0")}`] = {
      archetype: "theater_branch_commander",
      command_node_id: theaterId
    };
  }

  topology.major_powers.britain.command_tree = commandTree;
  topology.major_powers.britain.roles = roles;
  return topology;
}

/** Tests write-disjoint Stage 2 strategic action partitioning (G-3, INV-2). */
describe("G-3 / INV-2: validateStage2ActionPartition", () => {
  /** Verifies the default 8 + 6 + 0 + 0 partition validates and maps every catalog action to its owner. */
  it("validates the default 8 + 6 write-disjoint catalog and populates ownerByActionKind", () => {
    const defaultPartition = createDefaultStage2Partition();
    const result = validateStage2ActionPartition(defaultPartition);
    assert.equal(result.ok, true);
    assert.equal(result.value.byArchetype.civilian_leadership.length, 8);
    assert.equal(result.value.byArchetype.high_command.length, 6);
    assert.deepEqual(result.value.byArchetype.intelligence_office, []);
    assert.deepEqual(result.value.byArchetype.theater_branch_commander, []);
    assert.equal(Object.keys(result.value.ownerByActionKind).length, 14);
    assert.equal(result.value.ownerByActionKind["economy:invest_research"], "civilian_leadership");
    assert.equal(result.value.ownerByActionKind["ground:reassign_command"], "high_command");
  });

  /** Verifies custom empty and swapped write-disjoint partitions validate cleanly. */
  it("permits custom partitions with an empty strategic archetype or swapped ownership", () => {
    const emptyStrategic = {
      civilian_leadership: [],
      high_command: ["economy:queue_production", "ground:reassign_command"],
      intelligence_office: [],
      theater_branch_commander: []
    };
    const emptyResult = validateStage2ActionPartition(emptyStrategic);
    assert.equal(emptyResult.ok, true);
    assert.deepEqual(emptyResult.value.byArchetype.civilian_leadership, []);
    assert.equal(emptyResult.value.ownerByActionKind["economy:queue_production"], "high_command");

    const swappedResult = validateStage2ActionPartition(createSwappedStage2Partition());
    assert.equal(swappedResult.ok, true);
    assert.equal(swappedResult.value.ownerByActionKind["campaign:declare_war"], "high_command");
    assert.equal(
      swappedResult.value.ownerByActionKind["ground:reassign_command"],
      "civilian_leadership"
    );
  });

  /** Verifies invalid partitions fail closed with INVALID_ACTION_PARTITION across all catalog and role rules. */
  it("rejects missing keys, unknown keys, tactical actions, duplicates, overlaps, and non-strategic actions", () => {
    const invalidPartitions = [
      {
        civilian_leadership: createDefaultStage2Partition().civilian_leadership,
        high_command: createDefaultStage2Partition().high_command,
        theater_branch_commander: []
      },
      { ...createDefaultStage2Partition(), naval_command: [] },
      { ...createDefaultStage2Partition(), civilian_leadership: ["economy:print_currency"] },
      { ...createDefaultStage2Partition(), high_command: ["ground:move_unit"] },
      { ...createDefaultStage2Partition(), high_command: ["ground:attack_hex"] },
      { ...createDefaultStage2Partition(), high_command: ["naval_air:set_air_directive"] },
      {
        ...createDefaultStage2Partition(),
        civilian_leadership: ["economy:invest_research", "economy:invest_research"]
      },
      {
        ...createDefaultStage2Partition(),
        high_command: [...createDefaultStage2Partition().high_command, "campaign:declare_war"]
      },
      { ...createDefaultStage2Partition(), intelligence_office: ["campaign:respond_decision"] },
      { ...createDefaultStage2Partition(), theater_branch_commander: ["ground:reassign_command"] }
    ];

    for (const partition of invalidPartitions) {
      assertNonReflectingError(validateStage2ActionPartition(partition), "INVALID_ACTION_PARTITION");
    }
  });
});

/** Tests configurable staff-cycle and command-tree resolution (G-3, INV-2, INV-6). */
describe("G-3 / INV-2 / INV-6: resolveStaffCyclePlan", () => {
  /** Verifies default 4-stage resolution, UTF-16 roleId ASC sorting, and default Stage 2 actions. */
  it("resolves default 4-stage cycle with code-point sorted seats and default action sets", () => {
    const topology = createRoleTopology();
    topology.major_powers.britain.command_tree.uk_high_command.children = [
      "theater_west",
      "theater_east",
      "theater_alpha",
      "theater_zero"
    ];
    topology.major_powers.britain.command_tree.theater_alpha = {
      kind: "theater_branch_command",
      parent: "uk_high_command",
      children: []
    };
    topology.major_powers.britain.command_tree.theater_zero = {
      kind: "theater_branch_command",
      parent: "uk_high_command",
      children: []
    };
    topology.major_powers.britain.roles["a_cmd"] = {
      archetype: "theater_branch_commander",
      command_node_id: "theater_alpha"
    };
    topology.major_powers.britain.roles["a-cmd"] = {
      archetype: "theater_branch_commander",
      command_node_id: "theater_zero"
    };

    const result = resolveStaffCyclePlan(topology, "britain");
    assert.equal(result.ok, true);
    assert.equal(result.value.majorPowerId, "britain");
    assert.equal(result.value.sideId, "allies");
    assert.equal(result.value.nationalHighCommandId, "uk_high_command");
    assert.equal(result.value.stages.length, 4);

    // '-' (45) < '_' (95) < 'u' (117) strictly under UTF-16 code-point ordering.
    assert.deepEqual(
      result.value.stages[0].seats.map((seat) => seat.roleId),
      ["a-cmd", "a_cmd", "uk_east_cmd", "uk_west_cmd"]
    );
    assert.deepEqual(result.value.stages[1].seats.map((seat) => seat.roleId), ["uk_intel"]);
    assert.deepEqual(result.value.stages[1].seats[0].allowedStage2Actions, []);
    assert.deepEqual(
      result.value.stages[2].seats.map((seat) => seat.roleId),
      ["uk_civilian", "uk_hc"]
    );
    assert.equal(result.value.stages[2].seats[0].allowedStage2Actions.length, 8);
    assert.equal(result.value.stages[2].seats[1].allowedStage2Actions.length, 6);
  });

  /** Verifies swapped custom partitions propagate cleanly to strategic seats and exact MAX_THEATERS_PER_POWER succeeds. */
  it("applies swapped custom partitions and accepts exact MAX_THEATERS_PER_POWER active theaters", () => {
    const swappedResult = resolveStaffCyclePlan(
      createRoleTopology(),
      "britain",
      createSwappedStage2Partition()
    );
    assert.equal(swappedResult.ok, true);
    const civilianSeat = swappedResult.value.stages[2].seats.find(
      (seat) => seat.archetype === "civilian_leadership"
    );
    const highCommandSeat = swappedResult.value.stages[2].seats.find(
      (seat) => seat.archetype === "high_command"
    );
    assert.ok(civilianSeat.allowedStage2Actions.includes("ground:reassign_command"));
    assert.equal(civilianSeat.allowedStage2Actions.includes("campaign:declare_war"), false);
    assert.ok(highCommandSeat.allowedStage2Actions.includes("campaign:declare_war"));
    assert.equal(highCommandSeat.allowedStage2Actions.includes("ground:reassign_command"), false);

    const maxTheatersResult = resolveStaffCyclePlan(
      createTopologyWithTheaterCount(MAX_THEATERS_PER_POWER),
      "britain"
    );
    assert.equal(maxTheatersResult.ok, true);
    assert.equal(maxTheatersResult.value.stages[0].seats.length, MAX_THEATERS_PER_POWER);
  });

  /** Verifies arbitrary custom wave counts and sparse power_roles omitting optional national seats. */
  it("supports custom wave counts and sparse major power roles without hardcoding stage IDs", () => {
    const topology = createRoleTopology({
      staff_cycle: [
        { stage_id: "custom_intel_wave", phase: "strategic", roles: ["intelligence_office"] },
        { stage_id: "custom_exec_wave", phase: "strategic", roles: ["high_command"] },
        { stage_id: "custom_ops_wave", phase: "operational", roles: ["theater_branch_commander"] }
      ]
    });

    const result = resolveStaffCyclePlan(topology, "france");
    assert.equal(result.ok, true);
    assert.equal(result.value.stages.length, 3);
    assert.equal(result.value.stages[0].stageId, "custom_intel_wave");
    assert.deepEqual(result.value.stages[0].seats, []);
    assert.deepEqual(result.value.stages[1].seats.map((seat) => seat.roleId), ["fr_hc"]);
    assert.deepEqual(result.value.stages[2].seats.map((seat) => seat.roleId), ["fr_south_cmd"]);
  });

  /** Verifies invalid staff_cycle definitions and theater ceilings fail with INVALID_STAFF_STAGE. */
  it("rejects invalid staff_cycle waves, phase ordering, compatibility, duplicates, and ceilings", () => {
    const tooManyStages = Array.from({ length: MAX_STAFF_STAGES + 1 }, (_unused, index) => ({
      stage_id: `wave_${index}`,
      phase: "strategic",
      roles: ["high_command"]
    }));

    const invalidStageTopologies = [
      createRoleTopology({ staff_cycle: [] }),
      createRoleTopology({ staff_cycle: tooManyStages }),
      createRoleTopology({
        staff_cycle: [
          { stage_id: "dup_wave", phase: "report", roles: ["theater_branch_commander"] },
          { stage_id: "dup_wave", phase: "operational", roles: ["theater_branch_commander"] }
        ]
      }),
      createRoleTopology({
        staff_cycle: [
          { stage_id: "w1", phase: "strategic", roles: ["high_command"] },
          { stage_id: "w2", phase: "report", roles: ["theater_branch_commander"] }
        ]
      }),
      createRoleTopology({
        staff_cycle: [
          { stage_id: "w1", phase: "operational", roles: ["theater_branch_commander"] },
          { stage_id: "w2", phase: "strategic", roles: ["high_command"] }
        ]
      }),
      createRoleTopology({ staff_cycle: [{ stage_id: "empty_roles", phase: "strategic", roles: [] }] }),
      createRoleTopology({
        staff_cycle: [{ stage_id: "dup_role", phase: "strategic", roles: ["high_command", "high_command"] }]
      }),
      createRoleTopology({
        staff_cycle: [{ stage_id: "bad_report", phase: "report", roles: ["intelligence_office"] }]
      }),
      createRoleTopology({
        staff_cycle: [{ stage_id: "bad_strat", phase: "strategic", roles: ["theater_branch_commander"] }]
      }),
      createRoleTopology({
        staff_cycle: [{ stage_id: "bad_ops", phase: "operational", roles: ["high_command"] }]
      }),
      createRoleTopology({
        staff_cycle: [
          { stage_id: "w1", phase: "strategic", roles: ["high_command"] },
          { stage_id: "w2", phase: "strategic", roles: ["high_command"] }
        ]
      }),
      createTopologyWithTheaterCount(MAX_THEATERS_PER_POWER + 1)
    ];

    for (const invalidTopology of invalidStageTopologies) {
      assertNonReflectingError(resolveStaffCyclePlan(invalidTopology, "britain"), "INVALID_STAFF_STAGE");
    }
  });

  /** Verifies power lookup, command_tree integrity, dangling references, bijection, and bindings fail with UNKNOWN_ROLE_OR_POWER. */
  it("rejects missing powers, command_tree cycles, dangling parents, broken bijection, and invalid bindings", () => {
    const missingRoot = createRoleTopology();
    delete missingRoot.major_powers.britain.command_tree.uk_high_command;

    const nonNullRootParent = createRoleTopology();
    nonNullRootParent.major_powers.britain.command_tree.uk_high_command.parent = "theater_west";

    const wrongRootKind = createRoleTopology();
    wrongRootKind.major_powers.britain.command_tree.uk_high_command.kind = "theater_branch_command";

    const cyclicCommandTree = createRoleTopology();
    cyclicCommandTree.major_powers.britain.command_tree.theater_west.parent = "theater_east";
    cyclicCommandTree.major_powers.britain.command_tree.theater_east.parent = "theater_west";

    const danglingParent = createRoleTopology();
    danglingParent.major_powers.britain.command_tree.theater_west.parent = "nonexistent_node";

    const missingNodeBinding = createRoleTopology();
    missingNodeBinding.major_powers.britain.roles.uk_west_cmd.command_node_id = "nonexistent_node";

    const missingTheaterCommander = createRoleTopology();
    delete missingTheaterCommander.major_powers.britain.roles.uk_east_cmd;

    const duplicateTheaterCommander = createRoleTopology();
    duplicateTheaterCommander.major_powers.britain.roles.uk_west_cmd_2 = {
      archetype: "theater_branch_commander",
      command_node_id: "theater_west"
    };

    const duplicateNationalArchetype = createRoleTopology();
    duplicateNationalArchetype.major_powers.britain.roles.uk_hc_2 = {
      archetype: "high_command",
      command_node_id: "uk_high_command"
    };

    const nationalBoundToTheater = createRoleTopology();
    nationalBoundToTheater.major_powers.britain.roles.uk_intel.command_node_id = "theater_west";

    const theaterBoundToRoot = createRoleTopology();
    theaterBoundToRoot.major_powers.britain.roles.uk_west_cmd.command_node_id = "uk_high_command";

    const invalidPowerCases = [
      { topology: createRoleTopology(), powerId: "italy" },
      { topology: createRoleTopology(), powerId: "constructor" },
      { topology: missingRoot, powerId: "britain" },
      { topology: nonNullRootParent, powerId: "britain" },
      { topology: wrongRootKind, powerId: "britain" },
      { topology: cyclicCommandTree, powerId: "britain" },
      { topology: danglingParent, powerId: "britain" },
      { topology: missingNodeBinding, powerId: "britain" },
      { topology: missingTheaterCommander, powerId: "britain" },
      { topology: duplicateTheaterCommander, powerId: "britain" },
      { topology: duplicateNationalArchetype, powerId: "britain" },
      { topology: nationalBoundToTheater, powerId: "britain" },
      { topology: theaterBoundToRoot, powerId: "britain" }
    ];

    for (const testCase of invalidPowerCases) {
      assertNonReflectingError(
        resolveStaffCyclePlan(testCase.topology, testCase.powerId),
        "UNKNOWN_ROLE_OR_POWER"
      );
    }
  });

  /** Verifies resolveStaffCyclePlan rejects an invalid custom Stage 2 partition. */
  it("fails closed with INVALID_ACTION_PARTITION when an invalid custom partition is supplied", () => {
    const invalidPartition = cloneFixture(createDefaultStage2Partition());
    invalidPartition.intelligence_office = ["economy:invest_research"];
    assertNonReflectingError(
      resolveStaffCyclePlan(createRoleTopology(), "britain", invalidPartition),
      "INVALID_ACTION_PARTITION"
    );
  });
});

/** Tests Step 5.3 Iteration 2 regressions for command_tree identifier validation in resolveStaffCyclePlan (G-3, INV-2, INV-6; CODE-014). */
describe("Step 5.3 Iteration 2 regressions: Command tree identifier validation", () => {
  /** Verifies resolveStaffCyclePlan rejects invalid command_tree keys with UNKNOWN_ROLE_OR_POWER while accepting canonical IDs. */
  it("rejects uppercase and empty command_tree keys with UNKNOWN_ROLE_OR_POWER while accepting theater_west (CODE-014)", () => {
    for (const invalidNodeKey of ["Theater_1", ""]) {
      const topology = createRoleTopology();
      topology.major_powers.britain.command_tree.uk_high_command.children.push(invalidNodeKey);
      topology.major_powers.britain.command_tree[invalidNodeKey] = {
        kind: "theater_branch_command",
        parent: "uk_high_command",
        children: []
      };
      topology.major_powers.britain.roles.uk_extra_cmd = {
        archetype: "theater_branch_commander",
        command_node_id: invalidNodeKey
      };
      assertNonReflectingError(
        resolveStaffCyclePlan(topology, "britain"),
        "UNKNOWN_ROLE_OR_POWER"
      );
    }

    const validResult = resolveStaffCyclePlan(createRoleTopology(), "britain");
    assert.equal(validResult.ok, true);
    assert.equal(
      validResult.value.stages[0].seats.some((seat) => seat.commandNodeId === "theater_west"),
      true
    );
  });
});
