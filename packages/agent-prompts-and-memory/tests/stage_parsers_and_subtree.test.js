/**
 * Unit tests for Stage 1–3 structured LLM output parsers, Stage 2 strategic
 * action translation and RBAC, and pre-move Stage 3 `TheaterPlanBundle` subtree
 * ownership validation (`design.md` §2.3.4; G-3, G-4, INV-2, INV-3).
 */

import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  MAX_ASSIGNED_UNITS_PER_OBJECTIVE,
  MAX_JSON_DEPTH,
  MAX_PLAN_NOTES_BYTES,
  MAX_PLAN_OBJECTIVES,
  MAX_RAW_LLM_OUTPUT_BYTES,
  MAX_SHIPS_PER_FLEET,
  MAX_STAGE2_ACTIONS_PER_ROLE,
  MAX_WAYPOINTS_PER_OBJECTIVE,
  parseAndTranslateStage2Output,
  parseAndValidateTheaterOperationalOutput,
  parseIntelligenceOfficeOutput,
  parseTheaterStaffReport
} from "../dist/index.js";
import {
  assertNonReflectingError,
  cloneFixture,
  createAxisFowView,
  createAxisTheaterFowSlice,
  createCivilianLeadershipOutput,
  createDefaultStage2Partition,
  createFowView,
  createHighCommandOutput,
  createIntelligenceOutput,
  createRoleTopology,
  createSwappedStage2Partition,
  createTheaterFowSlice,
  createTheaterOperationalOutput,
  createTheaterStaffReport
} from "./fixtures.js";

const WEST_THEATER_SCOPE = {
  side_id: "allies",
  major_power_id: "britain",
  theater_command_id: "theater_west",
  role_id: "uk_west_cmd",
  turn: 3
};

const INTEL_SCOPE = {
  side_id: "allies",
  major_power_id: "britain",
  role_id: "uk_intel",
  turn: 3
};

const CIVILIAN_SCOPE = {
  side_id: "allies",
  major_power_id: "britain",
  role_id: "uk_civilian",
  turn: 3,
  archetype: "civilian_leadership"
};

const HIGH_COMMAND_SCOPE = {
  side_id: "allies",
  major_power_id: "britain",
  role_id: "uk_hc",
  turn: 3,
  archetype: "high_command"
};

/** Tests shared pre-JSON.parse byte ceiling, UTF-16 well-formedness, and syntax guards (G-3, INV-2). */
describe("G-3 / INV-2: Shared pre-parse payload, surrogate, depth, and syntax guards", () => {
  /** Verifies lone surrogates, oversized syntactically broken multi-byte payloads, syntax errors, and depth fail across all four parsers. */
  it("enforces pre-parse UTF-16 well-formedness, MAX_RAW_LLM_OUTPUT_BYTES before JSON.parse, and depth guards", () => {
    const topology = createRoleTopology();
    const stage3Context = {
      roleTopology: topology,
      expectedScope: WEST_THEATER_SCOPE,
      fowView: createFowView()
    };

    const parsers = [
      (rawText) => parseTheaterStaffReport(rawText, WEST_THEATER_SCOPE),
      (rawText) => parseIntelligenceOfficeOutput(rawText, INTEL_SCOPE, topology),
      (rawText) => parseAndTranslateStage2Output(rawText, HIGH_COMMAND_SCOPE, topology),
      (rawText) => parseAndValidateTheaterOperationalOutput(rawText, stage3Context)
    ];

    // Syntactically broken AND > 262,144 UTF-8 bytes proves byte cap executes prior to JSON.parse.
    const brokenOversized = `{broken"${"€".repeat(Math.ceil(MAX_RAW_LLM_OUTPUT_BYTES / 3) + 1)}`;
    const loneSurrogate = "{\"broken\":\"\uD800\"}";
    const deeplyNestedJson = `${"{\"a\":".repeat(MAX_JSON_DEPTH + 4)}1${"}".repeat(MAX_JSON_DEPTH + 4)}`;

    for (const invokeParser of parsers) {
      assertNonReflectingError(invokeParser(loneSurrogate), "INVALID_JSON");
      assertNonReflectingError(invokeParser(brokenOversized), "PAYLOAD_TOO_LARGE");
      assertNonReflectingError(invokeParser("{malformed json"), "INVALID_JSON");
      assertNonReflectingError(invokeParser("[]"), "INVALID_JSON");
      assertNonReflectingError(invokeParser("null"), "INVALID_JSON");
      assertNonReflectingError(invokeParser(deeplyNestedJson), "SCHEMA_VALIDATION_FAILED");
    }
  });
});

/** Tests Stage 1 theater staff report parsing and canonical minified byte limits (G-3, INV-2). */
describe("G-3 / INV-2: parseTheaterStaffReport", () => {
  /** Verifies canonical minified byte capping passes pretty-printed reports under limit and rejects oversized reports. */
  it("enforces maxStage1ReportBytes strictly on canonical minified UTF-8 serialization post-parse", () => {
    const validReport = createTheaterStaffReport();
    const prettyWithLargeIndent = `${" ".repeat(5_000)}${JSON.stringify(validReport, null, 4)}`;
    const parsedPretty = parseTheaterStaffReport(prettyWithLargeIndent, WEST_THEATER_SCOPE);
    assert.equal(parsedPretty.ok, true);
    assert.equal(parsedPretty.value.sector_status, "pressured");

    const oversizedReport = createTheaterStaffReport({
      frontline_assessment: "A".repeat(1_000),
      logistics_and_supply_summary: "B".repeat(1_000)
    });
    assertNonReflectingError(
      parseTheaterStaffReport(JSON.stringify(oversizedReport), WEST_THEATER_SCOPE, {
        maxStage1ReportBytes: 512
      }),
      "STAGE1_REPORT_TOO_LARGE"
    );
  });

  /** Verifies Stage 1 scope mismatches and invalid report limits map deterministically. */
  it("maps Stage 1 scope mismatches and invalid report limits deterministically", () => {
    const scopeCases = [
      { patch: { side_id: "axis" }, expectedCode: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { patch: { major_power_id: "germany" }, expectedCode: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { patch: { role_id: "uk_east_cmd" }, expectedCode: "UNKNOWN_ROLE_OR_POWER" },
      { patch: { theater_command_id: "theater_east" }, expectedCode: "UNKNOWN_ROLE_OR_POWER" },
      { patch: { turn: 4 }, expectedCode: "SCHEMA_VALIDATION_FAILED" }
    ];

    for (const scopeCase of scopeCases) {
      assertNonReflectingError(
        parseTheaterStaffReport(JSON.stringify(createTheaterStaffReport(scopeCase.patch)), WEST_THEATER_SCOPE),
        scopeCase.expectedCode
      );
    }
    assertNonReflectingError(
      parseTheaterStaffReport(JSON.stringify(createTheaterStaffReport()), WEST_THEATER_SCOPE, {
        maxStage1ReportBytes: 0
      }),
      "INVALID_CONFIGURATION"
    );
  });
});

/** Tests Stage 2 Intelligence Office read-only parsing and RBAC (G-3, INV-2). */
describe("G-3 / INV-2: parseIntelligenceOfficeOutput", () => {
  /** Verifies valid intelligence output parses cleanly, including omitted active theaters in sector_briefs. */
  it("parses valid IntelligenceOfficeOutput including omitted active theaters", () => {
    const output = createIntelligenceOutput({
      sector_briefs: [createIntelligenceOutput().sector_briefs[0]]
    });
    const result = parseIntelligenceOfficeOutput(JSON.stringify(output), INTEL_SCOPE, createRoleTopology());
    assert.equal(result.ok, true);
    assert.equal(result.value.sector_briefs.length, 1);
  });

  /** Verifies forbidden action keys return identical non-reflecting INTELLIGENCE_ACTION_FORBIDDEN diagnostics. */
  it("rejects strategic_actions, actions, and turn_actions with identical non-reflecting INTELLIGENCE_ACTION_FORBIDDEN", () => {
    const topology = createRoleTopology();
    const canaryValue = "CANARY_INTEL_ACTION_772";
    const forbiddenActionKeys = ["strategic_actions", "actions", "turn_actions"];
    const serializedErrors = [];

    for (const actionKey of forbiddenActionKeys) {
      const taintedOutput = { ...createIntelligenceOutput(), [actionKey]: [canaryValue] };
      const result = parseIntelligenceOfficeOutput(JSON.stringify(taintedOutput), INTEL_SCOPE, topology);
      assertNonReflectingError(result, "INTELLIGENCE_ACTION_FORBIDDEN", [canaryValue], {
        forbiddenPathTokens: [actionKey],
        forbiddenProseTokens: actionKey === "actions" ? [] : [actionKey]
      });
      serializedErrors.push(JSON.stringify({ message: result.error.message, details: result.error.details }));
    }
    assert.equal(serializedErrors[0], serializedErrors[1]);
    assert.equal(serializedErrors[1], serializedErrors[2]);
  });

  /** Verifies upfront roleTopology RBAC, payload scope mismatches, and sector_briefs validation. */
  it("enforces upfront RBAC, parsed payload scope parity, and active-theater uniqueness on sector_briefs", () => {
    const topology = createRoleTopology();
    const validRaw = JSON.stringify(createIntelligenceOutput());

    assertNonReflectingError(
      parseIntelligenceOfficeOutput(validRaw, { ...INTEL_SCOPE, side_id: "axis" }, topology),
      "CROSS_FACTION_ISOLATION_VIOLATION"
    );
    assertNonReflectingError(
      parseIntelligenceOfficeOutput(validRaw, { ...INTEL_SCOPE, role_id: "uk_hc" }, topology),
      "UNKNOWN_ROLE_OR_POWER"
    );
    assertNonReflectingError(
      parseIntelligenceOfficeOutput(validRaw, { ...INTEL_SCOPE, major_power_id: "italy" }, topology),
      "UNKNOWN_ROLE_OR_POWER"
    );

    const payloadScopeCases = [
      { patch: { side_id: "axis" }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { patch: { major_power_id: "france" }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { patch: { role_id: "uk_hc" }, code: "UNKNOWN_ROLE_OR_POWER" },
      { patch: { turn: 4 }, code: "SCHEMA_VALIDATION_FAILED" }
    ];
    for (const scopeCase of payloadScopeCases) {
      assertNonReflectingError(
        parseIntelligenceOfficeOutput(JSON.stringify(createIntelligenceOutput(scopeCase.patch)), INTEL_SCOPE, topology),
        scopeCase.code
      );
    }

    const foreignTheaterOutput = createIntelligenceOutput({
      sector_briefs: [{ theater_command_id: "fr_theater_south", threat_summary: "Foreign", priority_targets: [], suspected_enemy_intent: "None" }]
    });
    assertNonReflectingError(
      parseIntelligenceOfficeOutput(JSON.stringify(foreignTheaterOutput), INTEL_SCOPE, topology),
      "UNKNOWN_ROLE_OR_POWER"
    );

    const duplicateBrief = createIntelligenceOutput().sector_briefs[0];
    assertNonReflectingError(
      parseIntelligenceOfficeOutput(
        JSON.stringify(createIntelligenceOutput({ sector_briefs: [duplicateBrief, duplicateBrief] })),
        INTEL_SCOPE,
        topology
      ),
      "SCHEMA_VALIDATION_FAILED"
    );
  });
});

/** Tests Stage 2 strategic translation, RBAC, action cap, and partition precedence (G-3, INV-2). */
describe("G-3 / INV-2: parseAndTranslateStage2Output", () => {
  /** Verifies Civilian Leadership and High Command outputs translate summary, directives, notes, and swapped custom partitions. */
  it("translates default and swapped custom-partition Civilian Leadership and High Command outputs", () => {
    const topology = createRoleTopology();

    const civilianResult = parseAndTranslateStage2Output(
      JSON.stringify(createCivilianLeadershipOutput()),
      CIVILIAN_SCOPE,
      topology
    );
    assert.equal(civilianResult.ok, true);
    assert.equal(civilianResult.value.archetype, "civilian_leadership");
    assert.equal(civilianResult.value.summary, createCivilianLeadershipOutput().policy_summary);
    assert.equal(civilianResult.value.industrialOutlook, createCivilianLeadershipOutput().industrial_outlook);

    const highCommandResult = parseAndTranslateStage2Output(
      JSON.stringify(createHighCommandOutput()),
      HIGH_COMMAND_SCOPE,
      topology
    );
    assert.equal(highCommandResult.ok, true);
    assert.equal(highCommandResult.value.archetype, "high_command");
    assert.equal(highCommandResult.value.summary, createHighCommandOutput().standing_directives.national_intent);

    // Non-empty swapped custom partition grants declare_war to High Command and reassign_command to Civilian Leadership.
    const swappedPartition = createSwappedStage2Partition();
    const swappedHighCommand = createHighCommandOutput({
      strategic_actions: [{ domain: "campaign", action: { kind: "declare_war", target: { kind: "major", id: "germany" } } }]
    });
    const swappedCivilian = createCivilianLeadershipOutput({
      strategic_actions: [
        { domain: "ground", action: { kind: "reassign_command", target: { kind: "ground_unit", id: "uk_inf_1" }, new_command_node_id: "theater_east" } }
      ]
    });
    assert.equal(
      parseAndTranslateStage2Output(JSON.stringify(swappedHighCommand), HIGH_COMMAND_SCOPE, topology, swappedPartition).ok,
      true
    );
    assert.equal(
      parseAndTranslateStage2Output(JSON.stringify(swappedCivilian), CIVILIAN_SCOPE, topology, swappedPartition).ok,
      true
    );
    assertNonReflectingError(
      parseAndTranslateStage2Output(
        JSON.stringify(createCivilianLeadershipOutput({ strategic_actions: swappedHighCommand.strategic_actions })),
        CIVILIAN_SCOPE,
        topology,
        swappedPartition
      ),
      "DISALLOWED_ACTION_FOR_ROLE"
    );

    const invalidPartition = { ...createDefaultStage2Partition(), intelligence_office: ["campaign:declare_war"] };
    assertNonReflectingError(
      parseAndTranslateStage2Output(JSON.stringify(createHighCommandOutput()), HIGH_COMMAND_SCOPE, topology, invalidPartition),
      "INVALID_ACTION_PARTITION"
    );
  });

  /** Verifies upfront roleTopology RBAC and parsed payload scope parity on Stage 2 strategic roles. */
  it("enforces upfront RBAC and parsed payload scope parity across strategic roles", () => {
    const topology = createRoleTopology();
    const rawHighCommand = JSON.stringify(createHighCommandOutput());

    const rbacCases = [
      { scope: { ...HIGH_COMMAND_SCOPE, side_id: "axis" }, expectedCode: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { scope: { ...HIGH_COMMAND_SCOPE, role_id: "uk_intel" }, expectedCode: "INTELLIGENCE_ACTION_FORBIDDEN" },
      { scope: { ...HIGH_COMMAND_SCOPE, role_id: "uk_west_cmd" }, expectedCode: "DISALLOWED_ACTION_FOR_ROLE" },
      { scope: { ...HIGH_COMMAND_SCOPE, role_id: "uk_civilian" }, expectedCode: "UNKNOWN_ROLE_OR_POWER" },
      { scope: { ...HIGH_COMMAND_SCOPE, role_id: "unknown_role" }, expectedCode: "UNKNOWN_ROLE_OR_POWER" }
    ];
    for (const rbacCase of rbacCases) {
      assertNonReflectingError(
        parseAndTranslateStage2Output(rawHighCommand, rbacCase.scope, topology),
        rbacCase.expectedCode
      );
    }

    const payloadScopeCases = [
      { patch: { side_id: "axis" }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { patch: { major_power_id: "france" }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { patch: { role_id: "uk_civilian" }, code: "UNKNOWN_ROLE_OR_POWER" },
      { patch: { turn: 4 }, code: "SCHEMA_VALIDATION_FAILED" }
    ];
    for (const scopeCase of payloadScopeCases) {
      assertNonReflectingError(
        parseAndTranslateStage2Output(JSON.stringify(createHighCommandOutput(scopeCase.patch)), HIGH_COMMAND_SCOPE, topology),
        scopeCase.code
      );
    }
  });

  /** Verifies pre-union MAX_STAGE2_ACTIONS_PER_ROLE guard and DISALLOWED_ACTION_FOR_ROLE precedence over filtered schema errors. */
  it("enforces MAX_STAGE2_ACTIONS_PER_ROLE before union checks and prioritizes DISALLOWED_ACTION_FOR_ROLE", () => {
    const topology = createRoleTopology();

    const tooManyActionsOutput = createHighCommandOutput({
      strategic_actions: Array.from({ length: MAX_STAGE2_ACTIONS_PER_ROLE + 1 }, () => ({
        domain: "ground",
        action: { kind: "move_unit", unit_id: "uk_inf_1", path: [{ x: 4, y: 4 }] }
      }))
    });
    assertNonReflectingError(
      parseAndTranslateStage2Output(JSON.stringify(tooManyActionsOutput), HIGH_COMMAND_SCOPE, topology),
      "SCHEMA_VALIDATION_FAILED"
    );

    const disallowedCases = [
      {
        scope: CIVILIAN_SCOPE,
        payload: createCivilianLeadershipOutput({
          strategic_actions: [{ domain: "economy", action: { kind: "reinforce_ground_unit", unit_id: "uk_arm_2" } }]
        })
      },
      {
        scope: HIGH_COMMAND_SCOPE,
        payload: createHighCommandOutput({
          strategic_actions: [{ domain: "campaign", action: { kind: "declare_war", target: { kind: "major", id: "germany" } } }]
        })
      },
      {
        scope: HIGH_COMMAND_SCOPE,
        payload: createHighCommandOutput({
          strategic_actions: [{ domain: "ground", action: { kind: "move_unit", unit_id: "uk_inf_1", path: [{ x: 4, y: 4 }] } }]
        })
      },
      {
        scope: CIVILIAN_SCOPE,
        payload: createCivilianLeadershipOutput({
          strategic_actions: [
            { domain: "naval_air", action: { kind: "set_air_directive", air_wing_id: "uk_raf_1", directive: "stand_down", target_hex: { x: 4, y: 4 }, radius_hexes: 1 } }
          ]
        })
      }
    ];
    for (const disallowedCase of disallowedCases) {
      assertNonReflectingError(
        parseAndTranslateStage2Output(JSON.stringify(disallowedCase.payload), disallowedCase.scope, topology),
        "DISALLOWED_ACTION_FOR_ROLE"
      );
    }

    assertNonReflectingError(
      parseAndTranslateStage2Output(
        JSON.stringify(createCivilianLeadershipOutput()),
        CIVILIAN_SCOPE,
        topology,
        { ...createDefaultStage2Partition(), civilian_leadership: [] }
      ),
      "DISALLOWED_ACTION_FOR_ROLE"
    );
  });

  /** Verifies malformed TurnAction payloads and invalid High Command theater_directives fail cleanly. */
  it("rejects malformed TurnAction payloads and foreign or duplicate High Command theater_directives", () => {
    const topology = createRoleTopology();

    assertNonReflectingError(
      parseAndTranslateStage2Output(
        JSON.stringify(createCivilianLeadershipOutput({ strategic_actions: [{ domain: "economy", action: { kind: "develop_mine" } }] })),
        CIVILIAN_SCOPE,
        topology
      ),
      "SCHEMA_VALIDATION_FAILED"
    );

    const foreignDirective = createHighCommandOutput();
    foreignDirective.standing_directives.theater_directives[0].theater_command_id = "fr_theater_south";
    assertNonReflectingError(
      parseAndTranslateStage2Output(JSON.stringify(foreignDirective), HIGH_COMMAND_SCOPE, topology),
      "UNKNOWN_ROLE_OR_POWER"
    );

    const duplicateDirective = createHighCommandOutput();
    duplicateDirective.standing_directives.theater_directives = [
      duplicateDirective.standing_directives.theater_directives[0],
      duplicateDirective.standing_directives.theater_directives[0]
    ];
    assertNonReflectingError(
      parseAndTranslateStage2Output(JSON.stringify(duplicateDirective), HIGH_COMMAND_SCOPE, topology),
      "SCHEMA_VALIDATION_FAILED"
    );
  });
});

/** Tests Stage 3 TheaterOperationalOutput parsing, parity, and subtree validation (G-4, INV-3). */
describe("G-4 / INV-3: parseAndValidateTheaterOperationalOutput", () => {
  /** Verifies valid complete plans (including all 8 NavalObjective variants) pass on FowView, TheaterFowSlice, and dual views. */
  it("validates full ground, air, and all eight NavalObjective variants and normalizes omitted nullables", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();
    const theaterSlice = createTheaterFowSlice();

    const allEightNavalOutput = createTheaterOperationalOutput();
    allEightNavalOutput.plan_bundle.naval.missions = [
      { kind: "patrol_or_move", task_force_id: "uk_tf_1", target_hex: { x: 0, y: 3 } },
      { kind: "convoy_mission", task_force_id: "uk_tf_1", route_id: "atlantic_north", mission: "escort" },
      { kind: "naval_strike", task_force_id: "uk_tf_1", target_hex: { x: 7, y: 1 } },
      { kind: "embark_unit", task_force_id: "uk_tf_1", unit_id: "uk_inf_1" },
      { kind: "disembark_unit", task_force_id: "uk_tf_1", unit_id: "uk_marines_1", target_hex: { x: 2, y: 2 } },
      { kind: "amphibious_landing", task_force_id: "uk_tf_1", unit_id: "uk_marines_1", target_hex: { x: 5, y: 4 } },
      { kind: "assemble_fleet", port_hex: { x: 1, y: 2 }, ship_ids: ["uk_dd_1", "uk_cl_2"], sea_hex: { x: 0, y: 2 }, owner_nation: { kind: "major", id: "britain" } },
      { kind: "return_to_port", task_force_id: "uk_tf_1", port_hex: { x: 1, y: 2 } }
    ];

    const rawAllEight = JSON.stringify(allEightNavalOutput);
    for (const viewContext of [
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView },
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, theaterSlice },
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView, theaterSlice }
    ]) {
      assert.equal(parseAndValidateTheaterOperationalOutput(rawAllEight, viewContext).ok, true);
    }

    const omittedNullableOutput = {
      ...WEST_THEATER_SCOPE,
      plan_bundle: {
        air: {
          major_power_id: "britain",
          theater_command_id: "theater_west",
          role_id: "uk_west_cmd",
          turn: 3,
          directives: [{ air_wing_id: "uk_raf_1", directive: "stand_down", target_hex: { x: 2, y: 3 }, radius_hexes: 1 }]
        }
      },
      commander_summary: null
    };
    const normalizedResult = parseAndValidateTheaterOperationalOutput(
      JSON.stringify(omittedNullableOutput),
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, theaterSlice }
    );
    assert.equal(normalizedResult.ok, true);
    assert.equal(normalizedResult.value.plan_bundle.operational, null);
    assert.equal(normalizedResult.value.plan_bundle.naval, null);
    assert.equal(normalizedResult.value.plan_bundle.air.notes, null);
    assert.equal(normalizedResult.value.plan_bundle.air.directives[0].rebase_to_airfield, null);
  });

  /** Verifies Stage 3 dual-view parity, view scope/taint auditing, and RoleTopology bijection checks. */
  it("enforces dual-view parity, CINV-2 view auditing, view scope alignment, and topology bijection", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();
    const theaterSlice = createTheaterFowSlice();
    const validRaw = JSON.stringify(createTheaterOperationalOutput());

    assertNonReflectingError(
      parseAndValidateTheaterOperationalOutput(validRaw, { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE }),
      "INVALID_CONFIGURATION"
    );

    const taintedFow = { ...createFowView(), action_seq: 99 };
    const taintedSlice = { ...createTheaterFowSlice(), action_seq: 99 };
    assertNonReflectingError(
      parseAndValidateTheaterOperationalOutput(validRaw, { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView: taintedFow }),
      "TAINTED_GROUND_TRUTH_FIELD",
      ["action_seq"]
    );
    assertNonReflectingError(
      parseAndValidateTheaterOperationalOutput(validRaw, { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, theaterSlice: taintedSlice }),
      "TAINTED_GROUND_TRUTH_FIELD",
      ["action_seq"]
    );

    const franceSlice = createTheaterFowSlice({ major_power_id: "france" });
    franceSlice.subtree_command_nodes = {
      theater_west: { major_power_id: "france", kind: { kind: "theater_branch_command" }, parent: "fr_high_command" }
    };
    franceSlice.subtree_ground_units = {};
    franceSlice.subtree_port_ships = {};
    franceSlice.subtree_task_forces = {};
    franceSlice.subtree_air_wings = {};

    const dualViewCases = [
      { context: { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView, theaterSlice: createAxisTheaterFowSlice({ active_side: "allies", active_power: "britain" }) }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { context: { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView: createAxisFowView() }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { context: { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, theaterSlice: createAxisTheaterFowSlice() }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { context: { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, theaterSlice: franceSlice }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { context: { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, theaterSlice: createTheaterFowSlice({ theater_node_id: "theater_east" }) }, code: "UNKNOWN_ROLE_OR_POWER" },
      { context: { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView, theaterSlice: createTheaterFowSlice({ active_side: "axis" }) }, code: "SCHEMA_VALIDATION_FAILED" },
      { context: { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView: createFowView({ turn: 4 }), theaterSlice }, code: "SCHEMA_VALIDATION_FAILED" },
      { context: { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView: createFowView({ turn: 4 }) }, code: "SCHEMA_VALIDATION_FAILED" },
      { context: { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, theaterSlice: createTheaterFowSlice({ turn: 4 }) }, code: "SCHEMA_VALIDATION_FAILED" },
      { context: { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView, theaterSlice: createTheaterFowSlice({ active_power: "france" }) }, code: "SCHEMA_VALIDATION_FAILED" },
      { context: { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView, theaterSlice: createTheaterFowSlice({ victor: "allies" }) }, code: "SCHEMA_VALIDATION_FAILED" },
      { context: { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView, theaterSlice: createTheaterFowSlice({ state_revision: 99 }) }, code: "SCHEMA_VALIDATION_FAILED" }
    ];
    for (const dualViewCase of dualViewCases) {
      assertNonReflectingError(
        parseAndValidateTheaterOperationalOutput(validRaw, dualViewCase.context),
        dualViewCase.code
      );
    }

    const brokenTopology = createRoleTopology();
    delete brokenTopology.major_powers.britain.roles.uk_east_cmd;
    assertNonReflectingError(
      parseAndValidateTheaterOperationalOutput(validRaw, { roleTopology: brokenTopology, expectedScope: WEST_THEATER_SCOPE, fowView }),
      "UNKNOWN_ROLE_OR_POWER"
    );
  });

  /** Verifies Stage 3 mapBounds configuration validation and exact map-edge coordinate boundaries. */
  it("enforces mapBounds configuration validation and exact map-edge coordinate boundaries", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();
    const theaterSlice = createTheaterFowSlice();
    const validRaw = JSON.stringify(createTheaterOperationalOutput());

    for (const invalidBounds of [
      { map_width: 0, map_height: 20 },
      { map_width: 20, map_height: 65_536 },
      { map_width: 12.5, map_height: 20 },
      { map_width: 25, map_height: 20 }
    ]) {
      assertNonReflectingError(
        parseAndValidateTheaterOperationalOutput(validRaw, { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView, mapBounds: invalidBounds }),
        "INVALID_CONFIGURATION"
      );
    }

    const edgeInBounds = createTheaterOperationalOutput();
    edgeInBounds.plan_bundle.operational.objectives = [
      { kind: "capture_hex", target_hex: { x: 19, y: 19 }, priority: 5, assigned_units: ["uk_inf_1"] }
    ];
    edgeInBounds.plan_bundle.air.directives[0].rebase_to_airfield = { x: 19, y: 19 };
    assert.equal(
      parseAndValidateTheaterOperationalOutput(JSON.stringify(edgeInBounds), { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView }).ok,
      true
    );

    const outOfBoundsCases = [
      (output) => { output.plan_bundle.operational.objectives[0].target_hex = { x: 20, y: 19 }; },
      (output) => { output.plan_bundle.operational.objectives[0].target_hex = { x: 19, y: 20 }; },
      (output) => { output.plan_bundle.air.directives[0].rebase_to_airfield = { x: 20, y: 2 }; }
    ];
    for (const mutate of outOfBoundsCases) {
      const candidate = createTheaterOperationalOutput();
      mutate(candidate);
      assertNonReflectingError(
        parseAndValidateTheaterOperationalOutput(JSON.stringify(candidate), { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView }),
        "SUBTREE_OWNERSHIP_VIOLATION"
      );
    }

    const highCoord = createTheaterOperationalOutput();
    highCoord.plan_bundle.operational.objectives = [
      { kind: "capture_hex", target_hex: { x: 500, y: 500 }, priority: 5, assigned_units: ["uk_inf_1"] }
    ];
    assert.equal(
      parseAndValidateTheaterOperationalOutput(JSON.stringify(highCoord), { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, theaterSlice }).ok,
      true
    );
    assertNonReflectingError(
      parseAndValidateTheaterOperationalOutput(JSON.stringify(highCoord), {
        roleTopology: topology,
        expectedScope: WEST_THEATER_SCOPE,
        theaterSlice,
        mapBounds: { map_width: 20, map_height: 20 }
      }),
      "SUBTREE_OWNERSHIP_VIOLATION"
    );
  });

  /** Verifies Stage 3 root preconditions (victor, active_power, non-capitulated) on both view types. */
  it("enforces root preconditions for victor, active_power, and capitulation on FowView and TheaterFowSlice", () => {
    const topology = createRoleTopology();
    const validRaw = JSON.stringify(createTheaterOperationalOutput());
    const capitulatedSlice = createTheaterFowSlice();
    capitulatedSlice.diplomacy.major_powers.britain.capitulated = true;

    for (const patch of [
      { fowView: createFowView({ victor: "allies" }) },
      { fowView: createFowView({ active_power: "france" }) },
      { theaterSlice: createTheaterFowSlice({ victor: "axis" }) },
      { theaterSlice: capitulatedSlice }
    ]) {
      assertNonReflectingError(
        parseAndValidateTheaterOperationalOutput(validRaw, { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, ...patch }),
        "SUBTREE_OWNERSHIP_VIOLATION"
      );
    }
  });

  /** Verifies Stage 3 outer wrapper and inner sub-plan header parity against expectedScope. */
  it("enforces exact outer wrapper and inner sub-plan header parity", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();

    const headerCases = [
      { mutate: (output) => { output.side_id = "axis"; }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { mutate: (output) => { output.major_power_id = "france"; }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { mutate: (output) => { output.theater_command_id = "theater_east"; }, code: "UNKNOWN_ROLE_OR_POWER" },
      { mutate: (output) => { output.role_id = "uk_east_cmd"; }, code: "UNKNOWN_ROLE_OR_POWER" },
      { mutate: (output) => { output.turn = 4; }, code: "SCHEMA_VALIDATION_FAILED" },
      { mutate: (output) => { output.plan_bundle.operational.major_power_id = "france"; }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { mutate: (output) => { output.plan_bundle.air.theater_command_id = "theater_east"; }, code: "UNKNOWN_ROLE_OR_POWER" },
      { mutate: (output) => { output.plan_bundle.naval.role_id = "uk_east_cmd"; }, code: "UNKNOWN_ROLE_OR_POWER" },
      { mutate: (output) => { output.plan_bundle.operational.turn = 4; }, code: "SCHEMA_VALIDATION_FAILED" }
    ];
    for (const headerCase of headerCases) {
      const candidate = createTheaterOperationalOutput();
      headerCase.mutate(candidate);
      assertNonReflectingError(
        parseAndValidateTheaterOperationalOutput(JSON.stringify(candidate), { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView }),
        headerCase.code
      );
    }
  });

  /** Verifies command-subtree root integrity, FieldHq cycles, wrong-power descendants, and allied_in_ao exclusion. */
  it("rejects corrupted command roots, FieldHq cycles, wrong-power descendants, and allied_in_ao targets", () => {
    const topology = createRoleTopology();
    const validRaw = JSON.stringify(createTheaterOperationalOutput());

    const badParentSlice = createTheaterFowSlice();
    badParentSlice.subtree_command_nodes.theater_west.parent = "fr_high_command";

    const cyclicSlice = createTheaterFowSlice();
    cyclicSlice.subtree_command_nodes.hq_west_1.parent = "hq_cycle";
    cyclicSlice.subtree_command_nodes.hq_cycle = {
      major_power_id: "britain",
      kind: { kind: "field_hq", hex: { x: 2, y: 2 } },
      parent: "hq_west_1"
    };

    const badRootParentFow = createFowView();
    badRootParentFow.friendly_command_nodes.theater_west.parent = "fr_high_command";

    const badRootKindFow = createFowView();
    badRootKindFow.friendly_command_nodes.theater_west.kind = { kind: "field_hq", hex: { x: 2, y: 2 } };

    const wrongPowerDescendantFow = createFowView();
    wrongPowerDescendantFow.friendly_command_nodes.hq_west_1.major_power_id = "france";

    const cyclicFow = createFowView();
    cyclicFow.friendly_command_nodes.hq_west_1.parent = "hq_cycle";
    cyclicFow.friendly_command_nodes.hq_cycle = {
      major_power_id: "britain",
      kind: { kind: "field_hq", hex: { x: 2, y: 2 } },
      parent: "hq_west_1"
    };

    for (const badContext of [
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, theaterSlice: badParentSlice },
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, theaterSlice: cyclicSlice },
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView: badRootParentFow },
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView: badRootKindFow },
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView: wrongPowerDescendantFow },
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView: cyclicFow }
    ]) {
      assertNonReflectingError(
        parseAndValidateTheaterOperationalOutput(validRaw, badContext),
        "SUBTREE_OWNERSHIP_VIOLATION"
      );
    }

    const alliedTarget = createTheaterOperationalOutput();
    alliedTarget.plan_bundle.operational.objectives[0].assigned_units = ["fr_inf_1"];
    assertNonReflectingError(
      parseAndValidateTheaterOperationalOutput(JSON.stringify(alliedTarget), {
        roleTopology: topology,
        expectedScope: WEST_THEATER_SCOPE,
        theaterSlice: createTheaterFowSlice()
      }),
      "SUBTREE_OWNERSHIP_VIOLATION"
    );
  });

  /** Verifies assemble_fleet exact boundary (0 fail, 128 distinct ships pass, 129 distinct ships fail) and naval custody checks. */
  it("enforces assemble_fleet ship count boundaries (0, 128, 129) and exact task-force embarkation custody", () => {
    const topology = createRoleTopology();
    const fowWithFleet = createFowView();
    const baseShip = fowWithFleet.friendly_port_ships.uk_dd_1;
    const shipIds = [];
    for (let index = 0; index < MAX_SHIPS_PER_FLEET + 1; index += 1) {
      const shipId = `uk_port_ship_${String(index).padStart(3, "0")}`;
      shipIds.push(shipId);
      fowWithFleet.friendly_port_ships[shipId] = { ...baseShip, ship_id: shipId };
    }
    // Second in-subtree task force to verify disembark/amphibious reject units embarked on a different TF.
    fowWithFleet.friendly_task_forces.uk_tf_1b = {
      ...fowWithFleet.friendly_task_forces.uk_tf_1,
      task_force_id: "uk_tf_1b",
      embarked_ground_units: []
    };

    const makeFleetOutput = (selectedShipIds) => {
      const output = createTheaterOperationalOutput();
      output.plan_bundle.naval.missions = [
        {
          kind: "assemble_fleet",
          port_hex: { x: 1, y: 2 },
          ship_ids: selectedShipIds,
          sea_hex: { x: 0, y: 2 },
          owner_nation: { kind: "major", id: "britain" }
        }
      ];
      return JSON.stringify(output);
    };

    const context = { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView: fowWithFleet };
    assert.equal(parseAndValidateTheaterOperationalOutput(makeFleetOutput(shipIds.slice(0, MAX_SHIPS_PER_FLEET)), context).ok, true);
    assertNonReflectingError(parseAndValidateTheaterOperationalOutput(makeFleetOutput([]), context), "SUBTREE_OWNERSHIP_VIOLATION");
    assertNonReflectingError(parseAndValidateTheaterOperationalOutput(makeFleetOutput(shipIds), context), "SUBTREE_OWNERSHIP_VIOLATION");

    // Unit uk_marines_1 is embarked on uk_tf_1, NOT uk_tf_1b.
    for (const missionKind of ["disembark_unit", "amphibious_landing"]) {
      const wrongCarrier = createTheaterOperationalOutput();
      wrongCarrier.plan_bundle.naval.missions = [
        { kind: missionKind, task_force_id: "uk_tf_1b", unit_id: "uk_marines_1", target_hex: { x: 5, y: 4 } }
      ];
      assertNonReflectingError(
        parseAndValidateTheaterOperationalOutput(JSON.stringify(wrongCarrier), context),
        "SUBTREE_OWNERSHIP_VIOLATION"
      );
    }
  });

  /** Verifies ground, air, and naval ownership violations and MAX_PLAN_* cap breaches (including multi-byte notes). */
  it("rejects ground, air, and naval entity ownership violations and MAX_PLAN_* cap breaches", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();
    fowView.friendly_port_ships.uk_east_dd = {
      ...fowView.friendly_port_ships.uk_dd_1,
      ship_id: "uk_east_dd",
      command_node_id: "theater_east"
    };
    const context = { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView };
    // 683 * 3 = 2049 UTF-8 bytes (> MAX_PLAN_NOTES_BYTES = 2048) while JS .length < 2048.
    const multiByteOversizedNotes = "€".repeat(Math.floor(MAX_PLAN_NOTES_BYTES / 3) + 1);

    const violationMutators = [
      (output) => { output.plan_bundle.operational.objectives[0].assigned_units = ["uk_marines_1"]; },
      (output) => { output.plan_bundle.operational.objectives[3].command_node_id = "theater_west"; },
      (output) => { output.plan_bundle.operational.objectives[2].waypoints = []; },
      (output) => { output.plan_bundle.operational.objectives[2].waypoints = Array.from({ length: MAX_WAYPOINTS_PER_OBJECTIVE + 1 }, () => ({ x: 4, y: 4 })); },
      (output) => { output.plan_bundle.operational.objectives = Array.from({ length: MAX_PLAN_OBJECTIVES + 1 }, () => ({ kind: "capture_hex", target_hex: { x: 5, y: 4 }, priority: 1, assigned_units: [] })); },
      (output) => { output.plan_bundle.operational.objectives[0].assigned_units = Array.from({ length: MAX_ASSIGNED_UNITS_PER_OBJECTIVE + 1 }, () => "uk_inf_1"); },
      (output) => { output.plan_bundle.operational.notes = multiByteOversizedNotes; },
      (output) => { output.plan_bundle.air.directives[0].air_wing_id = "uk_raf_east"; },
      (output) => { output.plan_bundle.air.directives = Array.from({ length: MAX_PLAN_OBJECTIVES + 1 }, () => output.plan_bundle.air.directives[0]); },
      (output) => { output.plan_bundle.air.notes = multiByteOversizedNotes; },
      (output) => { output.plan_bundle.naval.missions = [{ kind: "patrol_or_move", task_force_id: "uk_tf_2", target_hex: { x: 15, y: 3 } }]; },
      (output) => { output.plan_bundle.naval.missions = [{ kind: "embark_unit", task_force_id: "uk_tf_1", unit_id: "uk_marines_1" }]; },
      (output) => { output.plan_bundle.naval.missions = [{ kind: "amphibious_landing", task_force_id: "uk_tf_1", unit_id: "uk_inf_1", target_hex: { x: 5, y: 4 } }]; },
      (output) => { output.plan_bundle.naval.missions = [{ kind: "assemble_fleet", port_hex: { x: 1, y: 2 }, ship_ids: ["uk_dd_1", "uk_dd_1"], sea_hex: { x: 0, y: 2 }, owner_nation: { kind: "major", id: "britain" } }]; },
      (output) => { output.plan_bundle.naval.missions = [{ kind: "assemble_fleet", port_hex: { x: 1, y: 2 }, ship_ids: ["uk_bb_far"], sea_hex: { x: 0, y: 2 }, owner_nation: { kind: "major", id: "britain" } }]; },
      (output) => { output.plan_bundle.naval.missions = [{ kind: "assemble_fleet", port_hex: { x: 1, y: 2 }, ship_ids: ["uk_east_dd"], sea_hex: { x: 0, y: 2 }, owner_nation: { kind: "major", id: "britain" } }]; },
      (output) => { output.plan_bundle.naval.missions = [{ kind: "assemble_fleet", port_hex: { x: 1, y: 2 }, ship_ids: ["uk_dd_1"], sea_hex: { x: 0, y: 2 }, owner_nation: { kind: "major", id: "france" } }]; },
      (output) => { output.plan_bundle.naval.missions = Array.from({ length: MAX_PLAN_OBJECTIVES + 1 }, () => ({ kind: "patrol_or_move", task_force_id: "uk_tf_1", target_hex: { x: 0, y: 3 } })); },
      (output) => { output.plan_bundle.naval.notes = multiByteOversizedNotes; }
    ];

    for (const mutate of violationMutators) {
      const candidate = cloneFixture(createTheaterOperationalOutput());
      mutate(candidate);
      assertNonReflectingError(
        parseAndValidateTheaterOperationalOutput(JSON.stringify(candidate), context),
        "SUBTREE_OWNERSHIP_VIOLATION"
      );
    }
  });
});

/** Tests Step 5.3 regressions for escaped lone surrogates, Stage 3 bounds and minor custody, and Stage 2 action paths (G-3, G-4, INV-2, INV-3; CODE-005, CODE-006, CODE-007, CODE-015). */
describe("Step 5.3 regressions: Escaped surrogates, Stage 3 bounds/minor custody, and Stage 2 action error paths", () => {
  /** Verifies JSON-escaped lone surrogates inside narrative fields fail INVALID_JSON across all four Stage 1–3 parsers. */
  it("rejects JSON-escaped lone surrogates across all four Stage 1–3 parsers while accepting valid Unicode escapes (CODE-005)", () => {
    const topology = createRoleTopology();
    const stage3Context = {
      roleTopology: topology,
      expectedScope: WEST_THEATER_SCOPE,
      fowView: createFowView()
    };
    const parserCases = [
      {
        templateJson: JSON.stringify(createTheaterStaffReport({ frontline_assessment: "SURROGATE_SLOT" })),
        invokeParser: (rawJson) => parseTheaterStaffReport(rawJson, WEST_THEATER_SCOPE)
      },
      {
        templateJson: JSON.stringify(createIntelligenceOutput({ strategic_intel_summary: "SURROGATE_SLOT" })),
        invokeParser: (rawJson) => parseIntelligenceOfficeOutput(rawJson, INTEL_SCOPE, topology)
      },
      {
        templateJson: JSON.stringify(createCivilianLeadershipOutput({ policy_summary: "SURROGATE_SLOT" })),
        invokeParser: (rawJson) => parseAndTranslateStage2Output(rawJson, CIVILIAN_SCOPE, topology)
      },
      {
        templateJson: JSON.stringify(createTheaterOperationalOutput({ commander_summary: "SURROGATE_SLOT" })),
        invokeParser: (rawJson) => parseAndValidateTheaterOperationalOutput(rawJson, stage3Context)
      }
    ];

    for (const parserCase of parserCases) {
      assertNonReflectingError(
        parserCase.invokeParser(parserCase.templateJson.replace("SURROGATE_SLOT", "\\ud800")),
        "INVALID_JSON"
      );
      assertNonReflectingError(
        parserCase.invokeParser(parserCase.templateJson.replace("SURROGATE_SLOT", "\\udfff")),
        "INVALID_JSON"
      );
      assert.equal(
        parserCase.invokeParser(parserCase.templateJson.replace("SURROGATE_SLOT", "\\u00e9")).ok,
        true
      );
    }
  });

  /** Verifies Stage 3 rejects null fowView and invalid fowView map dimensions without throwing TypeError. */
  it("returns structured errors without throwing on null fowView or invalid fowView map dimensions when mapBounds is omitted (CODE-006)", () => {
    const topology = createRoleTopology();
    const emptyPlanRaw = JSON.stringify(
      createTheaterOperationalOutput({
        plan_bundle: { operational: null, air: null, naval: null }
      })
    );

    const invalidContexts = [
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView: null },
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView: createFowView({ map_width: 0 }) },
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView: createFowView({ map_width: undefined }) },
      { roleTopology: topology, expectedScope: WEST_THEATER_SCOPE, fowView: createFowView({ map_height: 70_000 }) }
    ];
    for (const invalidContext of invalidContexts) {
      const result = parseAndValidateTheaterOperationalOutput(emptyPlanRaw, invalidContext);
      assert.equal(result.ok, false);
      assert.equal(typeof result.error.code, "string");
      assert.ok(result.error.message.length > 0);
    }

    const validResult = parseAndValidateTheaterOperationalOutput(emptyPlanRaw, {
      roleTopology: topology,
      expectedScope: WEST_THEATER_SCOPE,
      fowView: createFowView({ map_width: 20, map_height: 20 })
    });
    assert.equal(validResult.ok, true);
  });

  /** Verifies assemble_fleet rejects unspawned or capitulated controlled minor nations while accepting active ones. */
  it("rejects assemble_fleet for unspawned or capitulated minor nations while accepting active controlled minors (CODE-007)", () => {
    const topology = createRoleTopology();
    const minorFleetOutput = createTheaterOperationalOutput();
    minorFleetOutput.plan_bundle.naval.missions = [
      {
        kind: "assemble_fleet",
        port_hex: { x: 1, y: 2 },
        ship_ids: ["uk_dd_1"],
        sea_hex: { x: 0, y: 2 },
        owner_nation: { kind: "minor", id: "belgium" }
      }
    ];
    const rawFleetOutput = JSON.stringify(minorFleetOutput);

    const activeMinorFow = createFowView();
    assert.equal(
      parseAndValidateTheaterOperationalOutput(rawFleetOutput, {
        roleTopology: topology,
        expectedScope: WEST_THEATER_SCOPE,
        fowView: activeMinorFow
      }).ok,
      true
    );

    const unspawnedMinorFow = createFowView();
    unspawnedMinorFow.diplomacy.minor_nations.belgium.spawned = false;
    assertNonReflectingError(
      parseAndValidateTheaterOperationalOutput(rawFleetOutput, {
        roleTopology: topology,
        expectedScope: WEST_THEATER_SCOPE,
        fowView: unspawnedMinorFow
      }),
      "SUBTREE_OWNERSHIP_VIOLATION"
    );

    const capitulatedMinorFow = createFowView();
    capitulatedMinorFow.diplomacy.minor_nations.belgium.capitulated = true;
    assertNonReflectingError(
      parseAndValidateTheaterOperationalOutput(rawFleetOutput, {
        roleTopology: topology,
        expectedScope: WEST_THEATER_SCOPE,
        fowView: capitulatedMinorFow
      }),
      "SUBTREE_OWNERSHIP_VIOLATION"
    );
  });

  /** Verifies Stage 2 malformed TurnAction diagnostics report full $.strategic_actions[index] paths. */
  it("prefixes malformed Stage 2 TurnAction error details with $.strategic_actions[index] (CODE-015)", () => {
    const topology = createRoleTopology();
    const validFirstAction = createCivilianLeadershipOutput().strategic_actions[0];
    const malformedOutput = createCivilianLeadershipOutput({
      strategic_actions: [
        validFirstAction,
        { domain: "economy", action: { kind: "develop_mine", hex: { x: -1, y: 0 } } }
      ]
    });

    const malformedResult = parseAndTranslateStage2Output(
      JSON.stringify(malformedOutput),
      CIVILIAN_SCOPE,
      topology
    );
    assertNonReflectingError(malformedResult, "SCHEMA_VALIDATION_FAILED");
    assert.ok(malformedResult.error.details.length > 0);
    assert.equal(
      malformedResult.error.details.every((detail) => detail.path.startsWith("$.strategic_actions[1]")),
      true
    );

    const validNeighborOutput = createCivilianLeadershipOutput({
      strategic_actions: [
        validFirstAction,
        { domain: "economy", action: { kind: "develop_mine", hex: { x: 2, y: 2 } } }
      ]
    });
    assert.equal(
      parseAndTranslateStage2Output(JSON.stringify(validNeighborOutput), CIVILIAN_SCOPE, topology).ok,
      true
    );
  });
});

/** Tests Step 5.3 Iteration 2 regressions for strict Stage 3 capitulation root precondition checks (G-4, INV-3; CODE-013). */
describe("Step 5.3 Iteration 2 regressions: Strict major-power capitulation checks", () => {
  /** Verifies null or undefined major-power capitulated flag fails closed on empty and relocate_field_hq Stage 3 plans while false passes. */
  it("rejects null and undefined capitulated flag on empty and relocate_field_hq plans while accepting false (CODE-013)", () => {
    const topology = createRoleTopology();
    const emptyPlanRaw = JSON.stringify(
      createTheaterOperationalOutput({
        plan_bundle: { operational: null, air: null, naval: null }
      })
    );
    const relocateOutput = createTheaterOperationalOutput();
    relocateOutput.plan_bundle.operational.objectives = [
      { kind: "relocate_field_hq", command_node_id: "hq_west_1", target_hex: { x: 3, y: 4 } }
    ];
    relocateOutput.plan_bundle.air = null;
    relocateOutput.plan_bundle.naval = null;
    const relocatePlanRaw = JSON.stringify(relocateOutput);

    /** Sets or deletes `britain.capitulated` on a cloned view for root-precondition checks. */
    const applyCapitulatedFlag = (view, capitulatedValue) => {
      if (capitulatedValue === undefined) {
        delete view.diplomacy.major_powers.britain.capitulated;
      } else {
        view.diplomacy.major_powers.britain.capitulated = capitulatedValue;
      }
      return view;
    };

    const invalidCases = [
      { planRaw: emptyPlanRaw, capitulatedValue: null },
      { planRaw: emptyPlanRaw, capitulatedValue: undefined },
      { planRaw: relocatePlanRaw, capitulatedValue: null },
      { planRaw: relocatePlanRaw, capitulatedValue: undefined }
    ];
    for (const invalidCase of invalidCases) {
      const contexts = [
        {
          roleTopology: topology,
          expectedScope: WEST_THEATER_SCOPE,
          fowView: applyCapitulatedFlag(createFowView(), invalidCase.capitulatedValue)
        },
        {
          roleTopology: topology,
          expectedScope: WEST_THEATER_SCOPE,
          theaterSlice: applyCapitulatedFlag(createTheaterFowSlice(), invalidCase.capitulatedValue)
        }
      ];
      for (const stage3Context of contexts) {
        const result = parseAndValidateTheaterOperationalOutput(invalidCase.planRaw, stage3Context);
        assert.equal(result.ok, false);
        assert.ok(
          ["SUBTREE_OWNERSHIP_VIOLATION", "TAINTED_GROUND_TRUTH_FIELD"].includes(result.error.code),
          `Unexpected error code ${result.error.code}`
        );
        assertNonReflectingError(result, result.error.code);
      }
    }

    for (const validPlanRaw of [emptyPlanRaw, relocatePlanRaw]) {
      assert.equal(
        parseAndValidateTheaterOperationalOutput(validPlanRaw, {
          roleTopology: topology,
          expectedScope: WEST_THEATER_SCOPE,
          fowView: applyCapitulatedFlag(createFowView(), false)
        }).ok,
        true
      );
      assert.equal(
        parseAndValidateTheaterOperationalOutput(validPlanRaw, {
          roleTopology: topology,
          expectedScope: WEST_THEATER_SCOPE,
          theaterSlice: applyCapitulatedFlag(createTheaterFowSlice(), false)
        }).ok,
        true
      );
    }
  });
});
