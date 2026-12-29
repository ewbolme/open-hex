/**
 * Unit tests for static-prefix-first prompt builders, typed phase wrappers,
 * national aggregates, Stage 1 report capping, archetype-partitioned memory,
 * priority-bucketed token packing, normative protocol allowlist parity, and
 * CINV-2 taint/cross-faction isolation (`design.md` §2.3.3, §4.3.1; G-2, G-6, INV-1, INV-6).
 */

import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  DEFAULT_RETRY_RESERVE_TOKENS,
  buildCivilianLeadershipPrompt,
  buildHighCommandPrompt,
  buildIntelligencePrompt,
  buildOperationalPrompt,
  buildReportPrompt,
  buildRolePrompt,
  getProtocolInputAllowlistTables,
  validateAgainstJsonSchema
} from "../dist/index.js";
import {
  assertNonReflectingError,
  cloneFixture,
  createAxisCombatReportLog,
  createAxisFowView,
  createAxisTheaterFowSlice,
  createAxisTurnEventLog,
  createCombatReportLog,
  createFowView,
  createHighCommandOutput,
  createIntelMemoryBank,
  createIntelligenceOutput,
  createRetryFeedback,
  createRoleTopology,
  createStage2aDeltaSummary,
  createStandingDirectivesSnapshot,
  createStrategicMemoryBank,
  createSwappedStage2Partition,
  createTheaterFowSlice,
  createTheaterStaffReport,
  createTurnEventLog,
  loadProtocolSchema,
  utf8ByteLength
} from "./fixtures.js";

/** Compiles one `@open-hex/protocol-types` JSON Schema into a canonical `ProtocolAllowlistNode` tree. */
function compileSchemaToAllowlistNode(rootSchema, schemaNode = rootSchema) {
  if (typeof schemaNode.$ref === "string") {
    assert.ok(schemaNode.$ref.startsWith("#/$defs/"), `Unexpected $ref ${schemaNode.$ref}`);
    const targetDefinition = rootSchema.$defs[schemaNode.$ref.slice("#/$defs/".length)];
    assert.ok(targetDefinition, `Missing $defs target ${schemaNode.$ref}`);
    return compileSchemaToAllowlistNode(rootSchema, targetDefinition);
  }
  if (Array.isArray(schemaNode.anyOf)) {
    const nonNullBranches = schemaNode.anyOf.filter((branch) => branch.type !== "null");
    assert.equal(nonNullBranches.length, 1);
    return compileSchemaToAllowlistNode(rootSchema, nonNullBranches[0]);
  }
  if (Array.isArray(schemaNode.oneOf)) {
    if (schemaNode.oneOf.every((branch) => branch.type === "string" && typeof branch.const === "string")) {
      return { kind: "primitive" };
    }
    const variants = {};
    let discriminatorName = null;
    for (const branch of schemaNode.oneOf) {
      const branchProperties = branch.properties ?? {};
      const foundDiscriminator = Object.keys(branchProperties).find(
        (propertyName) => typeof branchProperties[propertyName].const === "string"
      );
      assert.ok(foundDiscriminator);
      discriminatorName = discriminatorName ?? foundDiscriminator;
      assert.equal(foundDiscriminator, discriminatorName);
      const compiledProperties = {};
      for (const propertyName of Object.keys(branchProperties).sort()) {
        compiledProperties[propertyName] = compileSchemaToAllowlistNode(rootSchema, branchProperties[propertyName]);
      }
      variants[branchProperties[foundDiscriminator].const] = compiledProperties;
    }
    return { kind: "tagged_union", discriminator: discriminatorName, variants };
  }
  if (schemaNode.type === "array") {
    return { kind: "array", items: compileSchemaToAllowlistNode(rootSchema, schemaNode.items) };
  }
  if (schemaNode.type === "object" && schemaNode.properties) {
    const compiledProperties = {};
    for (const propertyName of Object.keys(schemaNode.properties).sort()) {
      compiledProperties[propertyName] = compileSchemaToAllowlistNode(rootSchema, schemaNode.properties[propertyName]);
    }
    return { kind: "object", properties: compiledProperties };
  }
  if (schemaNode.type === "object" && schemaNode.additionalProperties && typeof schemaNode.additionalProperties === "object") {
    return { kind: "record", values: compileSchemaToAllowlistNode(rootSchema, schemaNode.additionalProperties) };
  }
  return { kind: "primitive" };
}

/** Extracts every parsed JSON object (at any depth) within `sourceText` owning `propertyKey`. */
function extractJsonObjectsContainingKey(sourceText, propertyKey) {
  const roots = [];
  let index = 0;
  while (index < sourceText.length) {
    if (sourceText[index] !== "{") {
      index += 1;
      continue;
    }
    let depth = 0;
    let inString = false;
    const startIndex = index;
    while (index < sourceText.length) {
      const character = sourceText[index];
      if (inString) {
        if (character === "\\") {
          index += 2;
          continue;
        }
        if (character === "\"") {
          inString = false;
        }
      } else if (character === "\"") {
        inString = true;
      } else if (character === "{") {
        depth += 1;
      } else if (character === "}") {
        depth -= 1;
        if (depth === 0) {
          try {
            roots.push(JSON.parse(sourceText.slice(startIndex, index + 1)));
          } catch {
            // Skip non-JSON brace fragments in prose labels.
          }
          index += 1;
          break;
        }
      }
      index += 1;
    }
  }

  const matches = [];
  const pending = [...roots].reverse();
  while (pending.length > 0) {
    const current = pending.pop();
    if (current === null || typeof current !== "object") {
      continue;
    }
    if (Array.isArray(current)) {
      for (let itemIndex = current.length - 1; itemIndex >= 0; itemIndex -= 1) {
        pending.push(current[itemIndex]);
      }
      continue;
    }
    if (Object.hasOwn(current, propertyKey)) {
      matches.push(current);
    }
    const childValues = Object.values(current);
    for (let valueIndex = childValues.length - 1; valueIndex >= 0; valueIndex -= 1) {
      pending.push(childValues[valueIndex]);
    }
  }
  return matches;
}

/** Creates a cloned Allied `FowView` mutated by `mutator`. */
function createMutatedFowView(mutator) {
  const fowView = createFowView();
  mutator(fowView);
  return fowView;
}

/** Creates a cloned Allied `TheaterFowSlice` mutated by `mutator`. */
function createMutatedTheaterSlice(mutator) {
  const theaterSlice = createTheaterFowSlice();
  mutator(theaterSlice);
  return theaterSlice;
}

/** Tests static-prefix KV-cache invariance and typed phase wrappers (G-2, INV-6). */
describe("G-2 / INV-6: Static-prefix KV-cache invariance and typed phase builders", () => {
  /** Verifies staticPrefix is byte-identical across turns, theaters, memory updates, and retries. */
  it("emits byte-identical staticPrefix and appends retryFeedback strictly at dynamicContext tail", () => {
    const topology = createRoleTopology();
    const turnThreeFow = createFowView({ turn: 3 });

    const attemptOne = buildOperationalPrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      fowView: turnThreeFow,
      standingDirectives: createStandingDirectivesSnapshot(),
      intelBank: createIntelMemoryBank()
    });
    const laterTurn = buildOperationalPrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      fowView: createFowView({ turn: 9 }),
      standingDirectives: createStandingDirectivesSnapshot({ turn: 8 })
    });
    const siblingTheater = buildOperationalPrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_east_cmd",
      stageId: "stage_3_ops",
      fowView: turnThreeFow
    });
    const retryFeedback = createRetryFeedback();
    const retryAttempt = buildOperationalPrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      fowView: turnThreeFow,
      standingDirectives: createStandingDirectivesSnapshot(),
      intelBank: createIntelMemoryBank(),
      retryFeedback
    });

    assert.equal(attemptOne.ok, true);
    assert.equal(laterTurn.ok, true);
    assert.equal(siblingTheater.ok, true);
    assert.equal(retryAttempt.ok, true);

    assert.equal(attemptOne.value.staticPrefix, laterTurn.value.staticPrefix);
    assert.equal(attemptOne.value.staticPrefix, siblingTheater.value.staticPrefix);
    assert.equal(attemptOne.value.staticPrefix, retryAttempt.value.staticPrefix);

    const attemptOneDynamic = attemptOne.value.dynamicContext;
    const retryDynamic = retryAttempt.value.dynamicContext;
    const isSingleJsonObject =
      attemptOneDynamic.startsWith("{") &&
      attemptOneDynamic.trimEnd().endsWith("}") &&
      retryDynamic.startsWith("{") &&
      retryDynamic.trimEnd().endsWith("}");
    const bucketsPrefix = isSingleJsonObject
      ? attemptOneDynamic.trimEnd().slice(0, -1).trimEnd()
      : attemptOneDynamic;

    assert.equal(retryDynamic.startsWith(bucketsPrefix), true);
    assert.ok(retryDynamic.slice(bucketsPrefix.length).includes(retryFeedback.errors[0].summary));
    assert.deepEqual(
      {
        bucket1: retryAttempt.value.budgetReport.bucketTokens.bucket1,
        bucket2: retryAttempt.value.budgetReport.bucketTokens.bucket2,
        bucket3: retryAttempt.value.budgetReport.bucketTokens.bucket3,
        bucket4: retryAttempt.value.budgetReport.bucketTokens.bucket4
      },
      {
        bucket1: attemptOne.value.budgetReport.bucketTokens.bucket1,
        bucket2: attemptOne.value.budgetReport.bucketTokens.bucket2,
        bucket3: attemptOne.value.budgetReport.bucketTokens.bucket3,
        bucket4: attemptOne.value.budgetReport.bucketTokens.bucket4
      }
    );
    assert.ok(retryAttempt.value.budgetReport.bucketTokens.retryFeedback > 0);
  });

  /** Verifies schemaInPrompt "omit" vs "compact" determinism and custom swapped actionPartition propagation. */
  it("supports schemaInPrompt omit and compact modes and custom actionPartition schemas", () => {
    const baseInput = {
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_civilian",
      stageId: "stage_2b_command",
      fowView: createFowView()
    };

    const defaultResult = buildCivilianLeadershipPrompt(baseInput);
    const emptyConfigResult = buildCivilianLeadershipPrompt({ ...baseInput, budgetConfig: {} });
    const omitResult = buildCivilianLeadershipPrompt({ ...baseInput, budgetConfig: { schemaInPrompt: "omit" } });
    const compactFirst = buildCivilianLeadershipPrompt({ ...baseInput, budgetConfig: { schemaInPrompt: "compact" } });
    const compactLater = buildCivilianLeadershipPrompt({
      ...baseInput,
      fowView: createFowView({ turn: 7 }),
      budgetConfig: { schemaInPrompt: "compact" }
    });

    assert.equal(defaultResult.ok, true);
    assert.equal(emptyConfigResult.ok, true);
    assert.equal(omitResult.ok, true);
    assert.equal(compactFirst.ok, true);
    assert.equal(compactLater.ok, true);
    assert.equal(defaultResult.value.staticPrefix, omitResult.value.staticPrefix);
    assert.equal(emptyConfigResult.value.staticPrefix, omitResult.value.staticPrefix);
    assert.ok(omitResult.value.staticPrefix.trim().length > 0);
    assert.ok(omitResult.value.budgetReport.estimatedStaticPrefixTokens > 0);
    assert.equal(compactFirst.value.staticPrefix, compactLater.value.staticPrefix);
    assert.ok(compactFirst.value.staticPrefix.length > omitResult.value.staticPrefix.length);
    assert.ok(compactFirst.value.staticPrefix.includes("\"strategic_actions\""));
    assert.equal(compactFirst.value.staticPrefix.includes("\"NavalAirAction\""), false);
    assert.equal(compactFirst.value.staticPrefix.includes("\"description\""), false);

    // Custom swapped partition reflects declare_war on High Command's prompt schemas.
    const swappedPrompt = buildRolePrompt({
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_hc",
      stageId: "stage_2b_command",
      fowView: createFowView(),
      actionPartition: createSwappedStage2Partition()
    });
    assert.equal(swappedPrompt.ok, true);
    const declareWarOutput = createHighCommandOutput({
      strategic_actions: [{ domain: "campaign", action: { kind: "declare_war", target: { kind: "major", id: "germany" } } }]
    });
    assert.equal(validateAgainstJsonSchema(swappedPrompt.value.outputSchema, declareWarOutput).ok, true);
    assert.equal(validateAgainstJsonSchema(swappedPrompt.value.providerOutputSchema, declareWarOutput).ok, true);
  });

  /** Verifies all five typed phase wrappers accept matching seats and reject mismatched phases/archetypes. */
  it("enforces phase and archetype alignment across all five typed prompt builders", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();

    const validResults = [
      buildReportPrompt({ roleTopology: topology, majorPowerId: "britain", roleId: "uk_west_cmd", stageId: "stage_1_report", fowView }),
      buildIntelligencePrompt({ roleTopology: topology, majorPowerId: "britain", roleId: "uk_intel", stageId: "stage_2a_intel", fowView }),
      buildCivilianLeadershipPrompt({ roleTopology: topology, majorPowerId: "britain", roleId: "uk_civilian", stageId: "stage_2b_command", fowView }),
      buildHighCommandPrompt({ roleTopology: topology, majorPowerId: "britain", roleId: "uk_hc", stageId: "stage_2b_command", fowView }),
      buildOperationalPrompt({ roleTopology: topology, majorPowerId: "britain", roleId: "uk_west_cmd", stageId: "stage_3_ops", theaterSlice: createTheaterFowSlice() })
    ];
    for (const validResult of validResults) {
      assert.equal(validResult.ok, true);
      assert.ok(validResult.value.staticPrefix.trim().length > 0);
    }
    assert.equal(
      new Set(validResults.map((entry) => entry.value.staticPrefix)).size,
      validResults.length
    );

    const mismatchedResults = [
      buildReportPrompt({ roleTopology: topology, majorPowerId: "britain", roleId: "uk_west_cmd", stageId: "stage_3_ops", fowView }),
      buildIntelligencePrompt({ roleTopology: topology, majorPowerId: "britain", roleId: "uk_hc", stageId: "stage_2b_command", fowView }),
      buildCivilianLeadershipPrompt({ roleTopology: topology, majorPowerId: "britain", roleId: "uk_hc", stageId: "stage_2b_command", fowView }),
      buildHighCommandPrompt({ roleTopology: topology, majorPowerId: "britain", roleId: "uk_civilian", stageId: "stage_2b_command", fowView }),
      buildOperationalPrompt({ roleTopology: topology, majorPowerId: "britain", roleId: "uk_west_cmd", stageId: "stage_1_report", fowView })
    ];
    for (const mismatchResult of mismatchedResults) {
      assertNonReflectingError(mismatchResult, "INVALID_STAFF_STAGE");
    }
  });

  /** Verifies buildRolePrompt rejects unknown seats/stages, role-not-in-stage, and phase-inappropriate optional inputs. */
  it("rejects unknown seats, invalid stages, and phase-inappropriate optional inputs on buildRolePrompt", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();
    const theaterSlice = createTheaterFowSlice();
    const scopedBrief = {
      side_id: "allies",
      major_power_id: "britain",
      turn: 3,
      brief: createIntelligenceOutput().sector_briefs[0]
    };

    assertNonReflectingError(
      buildRolePrompt({ roleTopology: topology, majorPowerId: "italy", roleId: "uk_hc", stageId: "stage_2b_command", fowView }),
      "UNKNOWN_ROLE_OR_POWER"
    );
    assertNonReflectingError(
      buildRolePrompt({ roleTopology: topology, majorPowerId: "britain", roleId: "missing_role", stageId: "stage_2b_command", fowView }),
      "UNKNOWN_ROLE_OR_POWER"
    );
    assertNonReflectingError(
      buildRolePrompt({ roleTopology: topology, majorPowerId: "britain", roleId: "uk_hc", stageId: "missing_stage", fowView }),
      "INVALID_STAFF_STAGE"
    );
    assertNonReflectingError(
      buildRolePrompt({ roleTopology: topology, majorPowerId: "britain", roleId: "uk_hc", stageId: "stage_2a_intel", fowView }),
      "INVALID_STAFF_STAGE"
    );

    const invalidConfigInputs = [
      { roleTopology: topology, majorPowerId: "britain", roleId: "uk_hc", stageId: "stage_2b_command" },
      { roleTopology: topology, majorPowerId: "britain", roleId: "uk_hc", stageId: "stage_2b_command", fowView, theaterSlice },
      { roleTopology: topology, majorPowerId: "britain", roleId: "uk_hc", stageId: "stage_2b_command", fowView, sectorBrief: scopedBrief },
      { roleTopology: topology, majorPowerId: "britain", roleId: "uk_civilian", stageId: "stage_2b_command", fowView, sectorBrief: scopedBrief },
      { roleTopology: topology, majorPowerId: "britain", roleId: "uk_west_cmd", stageId: "stage_3_ops" },
      { roleTopology: topology, majorPowerId: "britain", roleId: "uk_west_cmd", stageId: "stage_1_report", fowView, stage1Reports: [createTheaterStaffReport()] },
      { roleTopology: topology, majorPowerId: "britain", roleId: "uk_west_cmd", stageId: "stage_1_report", fowView, intelBank: createIntelMemoryBank() },
      { roleTopology: topology, majorPowerId: "britain", roleId: "uk_west_cmd", stageId: "stage_1_report", fowView, sectorBrief: scopedBrief },
      { roleTopology: topology, majorPowerId: "britain", roleId: "uk_intel", stageId: "stage_2a_intel", fowView, strategicBank: createStrategicMemoryBank() },
      { roleTopology: topology, majorPowerId: "britain", roleId: "uk_intel", stageId: "stage_2a_intel", fowView, standingDirectives: createStandingDirectivesSnapshot() },
      { roleTopology: topology, majorPowerId: "britain", roleId: "uk_intel", stageId: "stage_2a_intel", fowView, actionPartition: createSwappedStage2Partition() },
      { roleTopology: topology, majorPowerId: "britain", roleId: "uk_intel", stageId: "stage_2a_intel", fowView, intelligenceOutput: createIntelligenceOutput() },
      { roleTopology: topology, majorPowerId: "britain", roleId: "uk_west_cmd", stageId: "stage_3_ops", fowView, priorStage2Delta: createStage2aDeltaSummary() }
    ];
    for (const badInput of invalidConfigInputs) {
      assertNonReflectingError(buildRolePrompt(badInput), "INVALID_CONFIGURATION");
    }
  });

  /** Verifies theater dual-view parity rejects viewing_side mismatch and all 5 metadata field mismatches. */
  it("enforces dual-view parity across viewing_side and all five state metadata headers", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();

    assertNonReflectingError(
      buildOperationalPrompt({
        roleTopology: topology,
        majorPowerId: "britain",
        roleId: "uk_west_cmd",
        stageId: "stage_3_ops",
        fowView,
        theaterSlice: createAxisTheaterFowSlice({ active_side: "allies", active_power: "britain" })
      }),
      "CROSS_FACTION_ISOLATION_VIOLATION"
    );

    const mismatchPatches = [
      { active_side: "axis" },
      { turn: 4 },
      { active_power: "france" },
      { victor: "allies" },
      { state_revision: 99 }
    ];
    for (const patch of mismatchPatches) {
      assertNonReflectingError(
        buildOperationalPrompt({
          roleTopology: topology,
          majorPowerId: "britain",
          roleId: "uk_west_cmd",
          stageId: "stage_3_ops",
          fowView,
          theaterSlice: createTheaterFowSlice(patch)
        }),
        "SCHEMA_VALIDATION_FAILED"
      );
    }
  });

  /** Verifies theaterSlice drives prompt projection when both matching fowView and theaterSlice are supplied. */
  it("projects from theaterSlice rather than fowView when both matching views are provided", () => {
    const unitTemplate = createFowView().friendly_ground_units.uk_inf_1;
    const fowView = createMutatedFowView((view) => {
      view.friendly_ground_units.uk_fow_only_unit = {
        ...unitTemplate,
        unit_id: "uk_fow_only_unit",
        command_node_id: "theater_west"
      };
    });
    const theaterSlice = createMutatedTheaterSlice((slice) => {
      slice.subtree_ground_units.uk_slice_only_unit = {
        ...unitTemplate,
        unit_id: "uk_slice_only_unit",
        command_node_id: "theater_west"
      };
    });

    const dualViewResult = buildOperationalPrompt({
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      fowView,
      theaterSlice
    });
    assert.equal(dualViewResult.ok, true);
    assert.ok(dualViewResult.value.dynamicContext.includes("uk_slice_only_unit"));
    assert.equal(dualViewResult.value.dynamicContext.includes("uk_fow_only_unit"), false);
  });
});

/** Tests national aggregates, Stage 1 report capping, directives, briefs, and Bucket 4 partitioning (G-2, INV-6). */
describe("G-2 / INV-6: National aggregates, directives, Stage 1 reports, and Bucket 4 partitioning", () => {
  /** Verifies national roles receive own_power, convoy interdiction, allied summary, archetype memory, intelligenceOutput, and explicit directive override. */
  it("projects national aggregates, archetype memory, handoffs, and explicit standingDirectives override", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();

    const highCommandPrompt = buildHighCommandPrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_hc",
      stageId: "stage_2b_command",
      fowView,
      intelligenceOutput: createIntelligenceOutput({ strategic_intel_summary: "CURRENT_TURN_INTEL_MARKER" }),
      priorStage2Delta: createStage2aDeltaSummary(),
      intelBank: createIntelMemoryBank(),
      strategicBank: createStrategicMemoryBank(),
      standingDirectives: createStandingDirectivesSnapshot({
        national_intent: "EXPLICIT_STANDING_INTENT_OVERRIDE"
      })
    });
    assert.equal(highCommandPrompt.ok, true);
    const highCommandText = highCommandPrompt.value.dynamicContext;
    assert.ok(highCommandText.includes("\"own_power\""));
    assert.ok(highCommandText.includes("\"side_convoy_interdiction_bps\""));
    assert.ok(highCommandText.includes("\"allied_powers_read_only\""));
    assert.ok(highCommandText.includes("\"uk_conscription\""));
    assert.equal(highCommandText.includes("\"fr_mobilize\""), false);
    assert.ok(highCommandText.includes("\"theater_east\""));
    assert.equal(highCommandText.includes("NaN"), false);
    assert.ok(highCommandText.includes("CURRENT_TURN_INTEL_MARKER"));
    assert.ok(highCommandText.includes("EXPLICIT_STANDING_INTENT_OVERRIDE"));
    assert.equal(highCommandText.includes("Consolidate western line and protect convoys."), false);
    assert.ok(highCommandText.includes("ger_inf_1"));
    assert.ok(highCommandText.includes("STRATEGIC_NOTE_WESTERN_SUPPLY_SECRET"));
    assert.ok(highCommandText.includes("STRATEGIC_HISTORY_TURN_1_INTENT"));
    assert.equal(highCommandText.includes("INTEL_BANK_SUMMARY_TURN_2"), false);

    // Intelligence Office receives intelBank.analytical in Bucket 4 and intelBank.sightings in Bucket 2.
    const intelPrompt = buildIntelligencePrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_intel",
      stageId: "stage_2a_intel",
      fowView,
      intelBank: createIntelMemoryBank(),
      priorStage2Delta: createStage2aDeltaSummary()
    });
    assert.equal(intelPrompt.ok, true);
    assert.ok(intelPrompt.value.dynamicContext.includes("INTEL_BANK_SUMMARY_TURN_2"));
    assert.ok(intelPrompt.value.dynamicContext.includes("ger_inf_1"));
    assert.ok(intelPrompt.value.dynamicContext.includes("available_ic_delta"));
  });

  /** Verifies Stage 1 reports enforce per-report and combined UTF-8 byte caps and sort by severity descending. */
  it("caps Stage 1 reports by per-report and combined UTF-8 bytes and sorts by sector_status severity", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();
    const criticalWest = createTheaterStaffReport({
      theater_command_id: "theater_west",
      role_id: "uk_west_cmd",
      sector_status: "critical",
      frontline_assessment: "CRITICAL_WEST_FRONT_MARKER",
      logistics_and_supply_summary: "S".repeat(800),
      enemy_activity_summary: "E".repeat(800),
      recommended_priorities: ["P".repeat(300)],
      resource_requests: ["R".repeat(300)]
    });
    const inactiveEast = createTheaterStaffReport({
      theater_command_id: "theater_east",
      role_id: "uk_east_cmd",
      sector_status: "inactive",
      frontline_assessment: "INACTIVE_EAST_FRONT_MARKER",
      logistics_and_supply_summary: "L".repeat(800)
    });

    const cappedPrompt = buildIntelligencePrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_intel",
      stageId: "stage_2a_intel",
      fowView,
      stage1Reports: [inactiveEast, criticalWest],
      budgetConfig: { maxStage1ReportBytes: 512, maxStage1ReportsTotalBytes: 900 }
    });
    assert.equal(cappedPrompt.ok, true);
    const reports = extractJsonObjectsContainingKey(cappedPrompt.value.dynamicContext, "frontline_assessment");
    assert.equal(reports.length, 2);
    for (const report of reports) {
      assert.ok(utf8ByteLength(JSON.stringify(report)) <= 512);
      assert.equal(JSON.stringify(report).isWellFormed(), true);
    }
    assert.ok(utf8ByteLength(JSON.stringify(reports)) <= 900);
    assert.equal(reports[0].theater_command_id, "theater_west");
    assert.equal(reports[0].sector_status, "critical");
    assert.equal(reports[0].frontline_assessment, "CRITICAL_WEST_FRONT_MARKER");
    assert.ok((reports[0].logistics_and_supply_summary ?? "").length < 800);
    assert.ok(
      cappedPrompt.value.dynamicContext.indexOf("CRITICAL_WEST_FRONT_MARKER") <
        cappedPrompt.value.dynamicContext.indexOf("INACTIVE_EAST_FRONT_MARKER")
    );
  });

  /** Verifies same-severity Stage 1 reports tie-break ascending by theater_command_id. */
  it("tie-breaks same-severity Stage 1 reports ascending by theater_command_id", () => {
    const tieBreakPrompt = buildCivilianLeadershipPrompt({
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_civilian",
      stageId: "stage_2b_command",
      fowView: createFowView(),
      stage1Reports: [
        createTheaterStaffReport({
          theater_command_id: "theater_west",
          role_id: "uk_west_cmd",
          sector_status: "pressured",
          frontline_assessment: "TIE_WEST_MARKER"
        }),
        createTheaterStaffReport({
          theater_command_id: "theater_east",
          role_id: "uk_east_cmd",
          sector_status: "pressured",
          frontline_assessment: "TIE_EAST_MARKER"
        })
      ]
    });
    assert.equal(tieBreakPrompt.ok, true);
    assert.ok(
      tieBreakPrompt.value.dynamicContext.indexOf("TIE_EAST_MARKER") <
        tieBreakPrompt.value.dynamicContext.indexOf("TIE_WEST_MARKER")
    );
  });

  /** Verifies Stage 1 report injection rejects unbound theater seats and duplicate theater_command_id entries. */
  it("rejects Stage 1 reports with mismatched theater seat bindings or duplicate theater_command_id", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();

    assertNonReflectingError(
      buildIntelligencePrompt({
        roleTopology: topology,
        majorPowerId: "britain",
        roleId: "uk_intel",
        stageId: "stage_2a_intel",
        fowView,
        stage1Reports: [createTheaterStaffReport({ role_id: "uk_east_cmd" })]
      }),
      "UNKNOWN_ROLE_OR_POWER"
    );
    assertNonReflectingError(
      buildIntelligencePrompt({
        roleTopology: topology,
        majorPowerId: "britain",
        roleId: "uk_intel",
        stageId: "stage_2a_intel",
        fowView,
        stage1Reports: [createTheaterStaffReport(), createTheaterStaffReport()]
      }),
      "SCHEMA_VALIDATION_FAILED"
    );
  });

  /** Verifies Stage 1 report prompts inject strictly target-theater directives with zero Bucket 4 memory. */
  it("scopes Stage 1 report directives to the target theater and emits zero Bucket 4 memory", () => {
    const reportResult = buildReportPrompt({
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_1_report",
      fowView: createFowView(),
      strategicBank: createStrategicMemoryBank()
    });
    assert.equal(reportResult.ok, true);
    const contextText = reportResult.value.dynamicContext;
    assert.ok(contextText.includes("WEST_DIRECTIVE_CONTEST_RIVER"));
    assert.equal(contextText.includes("EAST_DIRECTIVE_HOLD_GUARD"), false);
    assert.equal(contextText.includes("STRATEGIC_NOTE_WESTERN_SUPPLY_SECRET"), false);
    assert.equal(contextText.includes("STRATEGIC_HISTORY_TURN_1_INTENT"), false);
  });

  /** Verifies Stage 3 operational prompts extract target-theater directives and bank sector_brief with exact last_analytical_turn. */
  it("scopes Stage 3 directives and bank-extracted sector_brief carrying last_analytical_turn with explicit override", () => {
    const topology = createRoleTopology();
    const fowView = createFowView({ turn: 3 });
    // Distinct turns: directives turn 1, intel analytical turn 2, fowView turn 3.
    const strategicBank = createStrategicMemoryBank({
      active_standing_directives: createStandingDirectivesSnapshot({ turn: 1 })
    });
    const intelBank = createIntelMemoryBank({
      analytical: { ...createIntelMemoryBank().analytical, last_analytical_turn: 2 }
    });

    const fromBanks = buildOperationalPrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      fowView,
      strategicBank,
      intelBank
    });
    assert.equal(fromBanks.ok, true);
    const contextText = fromBanks.value.dynamicContext;
    assert.ok(contextText.includes("WEST_DIRECTIVE_CONTEST_RIVER"));
    assert.equal(contextText.includes("EAST_DIRECTIVE_HOLD_GUARD"), false);
    assert.ok(contextText.includes("WEST_BANK_BRIEF_THREAT"));
    assert.equal(contextText.includes("EAST_BANK_BRIEF_THREAT"), false);
    const scopedBriefObjects = extractJsonObjectsContainingKey(contextText, "brief").filter(
      (entry) => entry.brief && entry.brief.theater_command_id === "theater_west"
    );
    assert.equal(scopedBriefObjects.length, 1);
    assert.equal(scopedBriefObjects[0].turn, 2);

    // Strictly zero Bucket 4 memory on theater commanders.
    assert.equal(contextText.includes("STRATEGIC_NOTE_WESTERN_SUPPLY_SECRET"), false);
    assert.equal(contextText.includes("STRATEGIC_HISTORY_TURN_1_INTENT"), false);
    assert.equal(contextText.includes("INTEL_BANK_SUMMARY_TURN_2"), false);
    assert.equal(contextText.includes("Reserve Panzer Group"), false);

    // Explicit scoped sectorBrief overrides bank extraction.
    const withExplicitBrief = buildOperationalPrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      fowView,
      strategicBank,
      intelBank,
      sectorBrief: {
        side_id: "allies",
        major_power_id: "britain",
        turn: 3,
        brief: {
          theater_command_id: "theater_west",
          threat_summary: "EXPLICIT_OVERRIDE_BRIEF_THREAT",
          priority_targets: ["ger_inf_1"],
          suspected_enemy_intent: "Immediate counterattack."
        }
      }
    });
    assert.equal(withExplicitBrief.ok, true);
    assert.ok(withExplicitBrief.value.dynamicContext.includes("EXPLICIT_OVERRIDE_BRIEF_THREAT"));
    assert.equal(withExplicitBrief.value.dynamicContext.includes("WEST_BANK_BRIEF_THREAT"), false);
  });
});

/** Tests priority-bucketed token packing, frontline classification, retry reservation, and estimateTokens (G-2, INV-6). */
describe("G-2 / INV-6: Priority-bucketed token packing and estimateTokens validation", () => {
  /** Verifies tight budgets evict Bucket 4 before Bucket 3/2 while keeping Bucket 1 directives and total tokens within cap. */
  it("packs dynamic context by bucket priority with omission markers without truncating Bucket 2 or 3 first", () => {
    const richStrategicBank = createStrategicMemoryBank({
      strategic_notes: Array.from({ length: 24 }, (_unused, index) => ({
        id: `t2_high_command_${String(index).padStart(12, "0")}`,
        turn_recorded: 2,
        author_archetype: "high_command",
        topic: `note_topic_${index}`,
        priority: 1,
        summary: `LOW_PRIORITY_NOTE_${index}_` + "X".repeat(300)
      }))
    });

    const fullResult = buildHighCommandPrompt({
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_hc",
      stageId: "stage_2b_command",
      fowView: createFowView(),
      strategicBank: richStrategicBank,
      turnEventLog: createTurnEventLog(),
      combatReportLog: createCombatReportLog()
    });
    assert.equal(fullResult.ok, true);

    const constrainedBudget =
      fullResult.value.budgetReport.estimatedStaticPrefixTokens +
      fullResult.value.budgetReport.bucketTokens.bucket1 +
      fullResult.value.budgetReport.bucketTokens.bucket2 +
      fullResult.value.budgetReport.bucketTokens.bucket3 +
      DEFAULT_RETRY_RESERVE_TOKENS +
      250;

    const packedResult = buildHighCommandPrompt({
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_hc",
      stageId: "stage_2b_command",
      fowView: createFowView(),
      strategicBank: richStrategicBank,
      turnEventLog: createTurnEventLog(),
      combatReportLog: createCombatReportLog(),
      budgetConfig: { maxPromptTokens: constrainedBudget }
    });
    assert.equal(packedResult.ok, true);
    assert.ok(packedResult.value.budgetReport.estimatedTotalTokens <= constrainedBudget);
    assert.ok(packedResult.value.budgetReport.truncatedBuckets.includes("bucket4"));
    assert.equal(packedResult.value.budgetReport.truncatedBuckets.includes("bucket2"), false);
    assert.equal(packedResult.value.budgetReport.truncatedBuckets.includes("bucket3"), false);
    assert.ok(packedResult.value.dynamicContext.includes("\"omitted_count\""));
    assert.ok(packedResult.value.dynamicContext.includes("max_prompt_tokens"));
    assert.ok(packedResult.value.dynamicContext.includes("WEST_DIRECTIVE_CONTEST_RIVER"));
  });

  /** Verifies theater packing retains frontline-boundary and damaged units in Bucket 2 while evicting distance-4 and rear reserves in Bucket 4. */
  it("retains boundary frontline and damaged units in Bucket 2 while evicting distance-4 and distant undamaged rear units in Bucket 4", () => {
    const templateUnit = createFowView().friendly_ground_units.uk_inf_1;
    const theaterSlice = createTheaterFowSlice({
      hexes: [],
      spotted_ground_units: {
        ger_contact: {
          unit_id: "ger_contact",
          unit_type_id: "infantry_div",
          owner_nation: { kind: "major", id: "germany" },
          hex: { x: 5, y: 4 },
          strength_bps: 9000,
          entrenchment: 1
        }
      },
      spotted_port_ships: {},
      spotted_task_forces: {},
      spotted_air_wings: {},
      spotted_field_hqs: {},
      subtree_ground_units: {
        // Prefixed with uk_zz_ to sort after rear reserves, proving Bucket 2 classification (not ID order) preserves them.
        // Odd-q distance from (5,4) to (2,3) is exactly 3 (frontline boundary, full strength).
        uk_zz_front_boundary: {
          ...templateUnit,
          unit_id: "uk_zz_front_boundary",
          location: { kind: "land_hex", coord: { x: 2, y: 3 } },
          strength_bps: 10_000
        },
        // Distant from (5,4) (distance 10) but damaged (strength_bps < 10_000 -> Bucket 2).
        uk_zz_distant_damaged: {
          ...templateUnit,
          unit_id: "uk_zz_distant_damaged",
          location: { kind: "land_hex", coord: { x: 15, y: 4 } },
          strength_bps: 9_999
        },
        // Odd-q distance from (5,4) to (1,3) is exactly 4 (> 3) with full strength -> Bucket 4 rear reserve.
        uk_zz_dist4_undamaged: {
          ...templateUnit,
          unit_id: "uk_zz_dist4_undamaged",
          location: { kind: "land_hex", coord: { x: 1, y: 3 } },
          strength_bps: 10_000
        }
      }
    });
    for (let index = 0; index < 20; index += 1) {
      const rearId = `uk_rear_reserve_${String(index).padStart(2, "0")}`;
      theaterSlice.subtree_ground_units[rearId] = {
        ...templateUnit,
        unit_id: rearId,
        location: { kind: "land_hex", coord: { x: 15, y: 15 } },
        strength_bps: 10_000
      };
    }

    const baseline = buildOperationalPrompt({
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      theaterSlice,
      budgetConfig: { frontlineDistanceHexes: 3 }
    });
    assert.equal(baseline.ok, true);

    // 35 tokens of Bucket 4 room fits framing + omission marker without fitting an ~88-token rear unit.
    const tightBudget =
      baseline.value.budgetReport.estimatedStaticPrefixTokens +
      baseline.value.budgetReport.bucketTokens.bucket1 +
      baseline.value.budgetReport.bucketTokens.bucket2 +
      baseline.value.budgetReport.bucketTokens.bucket3 +
      DEFAULT_RETRY_RESERVE_TOKENS +
      35;

    const packed = buildOperationalPrompt({
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      theaterSlice,
      budgetConfig: { maxPromptTokens: tightBudget, frontlineDistanceHexes: 3 }
    });
    assert.equal(packed.ok, true);
    assert.ok(packed.value.dynamicContext.includes("uk_zz_front_boundary"));
    assert.ok(packed.value.dynamicContext.includes("uk_zz_distant_damaged"));
    assert.ok(packed.value.budgetReport.truncatedBuckets.includes("bucket4"));
    assert.equal(packed.value.dynamicContext.includes("uk_zz_dist4_undamaged"), false);
    assert.equal(packed.value.dynamicContext.includes("uk_rear_reserve_19"), false);
  });

  /** Verifies upfront retryReserveTokens reservation, oversized retryFeedback tail capping, and PROMPT_BUDGET_INSUFFICIENT. */
  it("reserves retryReserveTokens upfront, caps oversized retryFeedback, and rejects insufficient budget", () => {
    const baseInput = {
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      fowView: createFowView(),
      standingDirectives: createStandingDirectivesSnapshot()
    };

    assertNonReflectingError(
      buildOperationalPrompt({ ...baseInput, budgetConfig: { maxPromptTokens: 100, retryReserveTokens: 64 } }),
      "PROMPT_BUDGET_INSUFFICIENT"
    );

    const hugeRetryFeedback = createRetryFeedback({
      errors: Array.from({ length: 40 }, (_unused, index) => ({
        code: "SUBTREE_OWNERSHIP_VIOLATION",
        path: `plan_bundle.operational.objectives[${index}]`,
        summary: `Objective ${index} failed subtree validation: ` + "D".repeat(200)
      }))
    });
    const cappedRetry = buildOperationalPrompt({
      ...baseInput,
      retryFeedback: hugeRetryFeedback,
      budgetConfig: { maxPromptTokens: 16_384, retryReserveTokens: 128 }
    });
    assert.equal(cappedRetry.ok, true);
    assert.ok(cappedRetry.value.budgetReport.bucketTokens.retryFeedback <= 128);
    assert.ok(cappedRetry.value.budgetReport.truncatedBuckets.includes("retryFeedback"));

    assertNonReflectingError(
      buildOperationalPrompt({
        ...baseInput,
        retryFeedback: createRetryFeedback(),
        budgetConfig: { maxPromptTokens: 16_384, retryReserveTokens: 1 }
      }),
      "INVALID_CONFIGURATION"
    );
  });

  /** Verifies invalid estimateTokens callbacks fail closed and non-additive overshoot triggers bounded re-packing. */
  it("rejects invalid estimateTokens outputs and enforces post-serialization bound on non-additive estimators", () => {
    const invalidEstimators = [
      () => Number.NaN,
      () => Number.POSITIVE_INFINITY,
      () => -5,
      () => 12.5,
      () => {
        throw new Error("tokenizer failure");
      }
    ];
    for (const estimateTokens of invalidEstimators) {
      assertNonReflectingError(
        buildReportPrompt({
          roleTopology: createRoleTopology(),
          majorPowerId: "britain",
          roleId: "uk_west_cmd",
          stageId: "stage_1_report",
          fowView: createFowView(),
          budgetConfig: { estimateTokens }
        }),
        "INVALID_CONFIGURATION"
      );
    }

    assertNonReflectingError(
      buildReportPrompt({
        roleTopology: createRoleTopology(),
        majorPowerId: "britain",
        roleId: "uk_west_cmd",
        stageId: "stage_1_report",
        fowView: createFowView(),
        budgetConfig: {
          maxPromptTokens: 250,
          retryReserveTokens: 64,
          estimateTokens: (text) => Math.ceil(text.length / 4) + (text.includes("\n") ? 1_000 : 0)
        }
      }),
      "PROMPT_BUDGET_INSUFFICIENT"
    );

    const nonAdditiveEstimator = (text) => Math.ceil(text.length / 4) + (text.length > 4_000 ? 600 : 0);
    const recovered = buildHighCommandPrompt({
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_hc",
      stageId: "stage_2b_command",
      fowView: createFowView(),
      strategicBank: createStrategicMemoryBank({
        strategic_notes: Array.from({ length: 12 }, (_unused, index) => ({
          id: `t2_high_command_${String(index).padStart(12, "0")}`,
          turn_recorded: 2,
          author_archetype: "high_command",
          topic: `topic_${index}`,
          priority: 1,
          summary: "N".repeat(250)
        }))
      }),
      budgetConfig: { maxPromptTokens: 1_800, retryReserveTokens: 128, estimateTokens: nonAdditiveEstimator }
    });
    assert.equal(recovered.ok, true);
    assert.ok(recovered.value.budgetReport.estimatedTotalTokens <= 1_800);
    assert.ok(
      nonAdditiveEstimator(`${recovered.value.staticPrefix}\n${recovered.value.dynamicContext}`) <= 1_800
    );
  });
});

/** Tests normative CI allowlist parity against the five protocol-types input schemas (G-6, INV-1). */
describe("G-6 / INV-1: Normative protocol-types input allowlist parity", () => {
  /** Verifies exact recursive key-set equality between production allowlist tables and the 5 JSON Schemas. */
  it("matches the recursive key sets of all five @open-hex/protocol-types input DTO schemas", () => {
    const productionTables = getProtocolInputAllowlistTables();
    const auditedDtos = [
      ["FowView", "FowView.schema.json"],
      ["TheaterFowSlice", "TheaterFowSlice.schema.json"],
      ["TurnEventLog", "TurnEventLog.schema.json"],
      ["CombatReportLog", "CombatReportLog.schema.json"],
      ["Stage2aDeltaSummary", "Stage2aDeltaSummary.schema.json"]
    ];

    assert.deepEqual(
      Object.keys(productionTables).sort(),
      auditedDtos.map(([dtoName]) => dtoName).sort()
    );
    for (const [dtoName, schemaFileName] of auditedDtos) {
      assert.deepEqual(
        productionTables[dtoName],
        compileSchemaToAllowlistNode(loadProtocolSchema(schemaFileName)),
        `Production allowlist table drifted from ${schemaFileName}`
      );
    }
  });
});

/** Tests CINV-2 Fog-of-War taint, unseen hex redaction, cross-faction, and cycle isolation (G-6, INV-1). */
describe("G-6 / INV-1: CINV-2 taint, canary, cross-faction, and FieldHq cycle isolation", () => {
  /** Verifies non-allowlisted keys, economy/diplomacy/entity leaks, and combat-support faults fail with TAINTED_GROUND_TRUTH_FIELD. */
  it("rejects non-allowlisted keys and semantic economy, diplomacy, combat, and ownership leaks", () => {
    const canarySecret = "CANARY_GROUND_TRUTH_SECRET_991";
    const unknownKey = "canary_unredacted_secret_key";
    const topology = createRoleTopology();
    const highCommandBase = { roleTopology: topology, majorPowerId: "britain", roleId: "uk_hc", stageId: "stage_2b_command" };
    const westOpsBase = { roleTopology: topology, majorPowerId: "britain", roleId: "uk_west_cmd", stageId: "stage_3_ops" };

    // Positive (A=true, B=true) non-null combat_support control: own active_power and matching attacker_side pass cleanly.
    const validCombatSupportFow = createMutatedFowView((view) => {
      view.combat_support = {
        target_hex: { x: 5, y: 4 },
        attacker_side: "allies",
        cas_attack_bonus_bps: 500,
        cas_defense_penalty_bps: 0,
        shore_bombardment_attack_bonus_bps: 0,
        shore_bombardment_defense_penalty_bps: 0,
        supporting_air_wings: ["uk_raf_1"],
        supporting_task_forces: []
      };
    });
    assert.equal(buildRolePrompt({ ...highCommandBase, fowView: validCombatSupportFow }).ok, true);

    const taintCases = [
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.action_seq = canarySecret; }) }, tokens: [canarySecret, "action_seq"] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view[unknownKey] = canarySecret; }) }, tokens: [canarySecret, unknownKey] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.spotted_ground_units.ger_inf_1.command_node_id = canarySecret; }) }, tokens: [canarySecret, "command_node_id"] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.economy.stockpiles.germany = cloneFixture(view.economy.stockpiles.britain); }) }, tokens: ["germany"] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.economy.unlocked_tech_tier.germany = { armor: 2 }; }) }, tokens: ["germany"] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.economy.tech_progress_ic.germany = { armor: 10 }; }) }, tokens: ["germany"] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.economy.production_queue.germany = []; }) }, tokens: ["germany"] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.economy.production_queue.britain[0].owner_nation = { kind: "major", id: "germany" }; }) }, tokens: ["germany"] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.economy.convoy_interdiction_bps["BAD ROUTE"] = 500; }) }, tokens: ["BAD ROUTE"] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.economy.convoy_interdiction_bps.atlantic_north = 10_001; }) }, tokens: [] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.diplomacy.pending_decisions.ger_event = "germany"; }) }, tokens: [] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.diplomacy.minor_nations.switzerland.morale_bps = 9100; }) }, tokens: ["9100"] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.diplomacy.minor_nations.switzerland.mobilization_bps = 4200; }) }, tokens: ["4200"] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.diplomacy.minor_nations.switzerland.default_command_node_id = "ger_theater_west"; }) }, tokens: ["ger_theater_west"] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.diplomacy.major_powers.germany.morale_bps = 8200; }) }, tokens: ["8200"] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.active_power = "unknown_power"; }) }, tokens: [] },
      {
        input: {
          ...highCommandBase,
          fowView: createMutatedFowView((view) => {
            view.active_side = "axis";
            view.active_power = "germany";
            view.combat_support = {
              target_hex: { x: 5, y: 4 },
              attacker_side: "axis",
              cas_attack_bonus_bps: 500,
              cas_defense_penalty_bps: 0,
              shore_bombardment_attack_bonus_bps: 0,
              shore_bombardment_defense_penalty_bps: 0,
              supporting_air_wings: [],
              supporting_task_forces: []
            };
          })
        },
        tokens: []
      },
      {
        input: {
          ...highCommandBase,
          fowView: createMutatedFowView((view) => {
            view.combat_support = {
              target_hex: { x: 5, y: 4 },
              attacker_side: "axis",
              cas_attack_bonus_bps: 500,
              cas_defense_penalty_bps: 0,
              shore_bombardment_attack_bonus_bps: 0,
              shore_bombardment_defense_penalty_bps: 0,
              supporting_air_wings: [],
              supporting_task_forces: []
            };
          })
        },
        tokens: []
      },
      {
        input: {
          ...highCommandBase,
          fowView: createFowView(),
          combatReportLog: createCombatReportLog({
            reports: [{ ...createCombatReportLog().reports[0], own_combat_support_summary: { ...createCombatReportLog().reports[0].own_combat_support_summary, attacker_side: "axis" } }]
          })
        },
        tokens: []
      },
      {
        input: {
          ...westOpsBase,
          theaterSlice: createTheaterFowSlice(),
          combatReportLog: createCombatReportLog({
            reports: [{ ...createCombatReportLog().reports[0], attacker_side: "axis", defender_side: "allies" }]
          })
        },
        tokens: []
      },
      {
        input: {
          ...highCommandBase,
          fowView: createFowView(),
          turnEventLog: createTurnEventLog({
            entries: [{ sequence: 0, event: { kind: "minor_spawned", minor_nation_id: "hungary", controlling_major_power: "germany", command_node_id: "ger_theater_west" } }]
          })
        },
        tokens: ["ger_theater_west"]
      },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.hexes[1].supply_level = 7777; }) }, tokens: ["7777"] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.friendly_fixed_attachments.uk_fort_1.owner_power = "germany"; }) }, tokens: [] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.friendly_command_nodes.theater_east.major_power_id = "germany"; }) }, tokens: [] },
      { input: { ...highCommandBase, fowView: createMutatedFowView((view) => { view.friendly_task_forces.uk_tf_1.ships[0].owner_nation = { kind: "major", id: "germany" }; }) }, tokens: [] },
      { input: { ...westOpsBase, theaterSlice: createMutatedTheaterSlice((slice) => { slice.allied_in_ao_ground_units.fr_inf_1.owner_nation = { kind: "major", id: "germany" }; }) }, tokens: [] },
      { input: { ...westOpsBase, theaterSlice: createMutatedTheaterSlice((slice) => { slice.subtree_command_nodes.hq_west_1.major_power_id = "france"; }) }, tokens: [] },
      { input: { ...westOpsBase, theaterSlice: createMutatedTheaterSlice((slice) => { slice.subtree_ground_units.uk_inf_1.owner_nation = { kind: "major", id: "france" }; }) }, tokens: [] },
      { input: { ...westOpsBase, theaterSlice: createMutatedTheaterSlice((slice) => { slice.subtree_task_forces.uk_tf_1.ships[0].owner_nation = { kind: "major", id: "france" }; }) }, tokens: [] },
      { input: { ...highCommandBase, fowView: createFowView(), standingDirectives: { ...createStandingDirectivesSnapshot(), [unknownKey]: canarySecret } }, tokens: [canarySecret, unknownKey] },
      { input: { ...highCommandBase, fowView: createFowView(), standingDirectives: createStandingDirectivesSnapshot(), strategicBank: { ...createStrategicMemoryBank(), [unknownKey]: canarySecret } }, tokens: [canarySecret, unknownKey] },
      { input: { ...westOpsBase, fowView: createMutatedFowView((view) => { view[unknownKey] = canarySecret; }), theaterSlice: createTheaterFowSlice() }, tokens: [canarySecret, unknownKey] }
    ];

    for (const taintCase of taintCases) {
      assertNonReflectingError(
        buildRolePrompt(taintCase.input),
        "TAINTED_GROUND_TRUTH_FIELD",
        taintCase.tokens
      );
    }
  });

  /** Verifies each of the six unseen non-friendly FowHexView visibility-gated fields fails independently. */
  it("rejects each of the six unseen non-friendly FowHexView visibility-gated fields independently", () => {
    const gatedFields = [
      ["infra_damage", 10],
      ["air_interdiction", 5],
      ["fort_level", 2],
      ["civilian_factories", 1],
      ["military_factories", 1],
      ["mine_developed", true]
    ];

    for (const [fieldName, leakedValue] of gatedFields) {
      const fowView = createMutatedFowView((view) => {
        view.hexes[1] = {
          hex_id: 85,
          coord: { x: 5, y: 4 },
          visibility: "unseen",
          owner: { kind: "major", id: "germany" },
          supply_level: null,
          infra_damage: null,
          air_interdiction: null,
          fort_level: null,
          civilian_factories: null,
          military_factories: null,
          mine_developed: null,
          [fieldName]: leakedValue
        };
      });
      assertNonReflectingError(
        buildHighCommandPrompt({
          roleTopology: createRoleTopology(),
          majorPowerId: "britain",
          roleId: "uk_hc",
          stageId: "stage_2b_command",
          fowView
        }),
        "TAINTED_GROUND_TRUTH_FIELD"
      );
    }
  });

  /** Verifies CombatReport PlayableSide resolution succeeds on TheaterFowSlice-only prompts when opposing side is active. */
  it("resolves viewingPlayableSide deterministically on TheaterFowSlice-only prompts when opposing side is active", () => {
    const opposingActiveSlice = createTheaterFowSlice({
      viewing_side: "allies",
      active_side: "axis",
      active_power: "germany"
    });
    const result = buildOperationalPrompt({
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      theaterSlice: opposingActiveSlice,
      combatReportLog: createCombatReportLog()
    });
    assert.equal(result.ok, true);
  });

  /** Verifies opposing-faction and same-side wrong-power inputs fail with non-reflecting CROSS_FACTION_ISOLATION_VIOLATION. */
  it("rejects clean opposing-faction views, same-side allied wrong-power handoffs, and nested bank scopes", () => {
    const canaryText = "AXIS_SECRET_OPERATION_CANARY_77";
    const topology = createRoleTopology();
    const fowView = createFowView();
    const highCommandBase = { roleTopology: topology, majorPowerId: "britain", roleId: "uk_hc", stageId: "stage_2b_command" };
    const westOpsBase = { roleTopology: topology, majorPowerId: "britain", roleId: "uk_west_cmd", stageId: "stage_3_ops" };

    // CINV-2-clean Allied view whose diplomacy assigns britain to axis so side-parity triggers CROSS_FACTION_ISOLATION_VIOLATION cleanly.
    const franceOnlyFow = createMutatedFowView((view) => {
      view.active_power = "france";
      view.diplomacy.major_powers.britain.side_id = "axis";
      view.diplomacy.major_powers.britain.morale_bps = null;
      view.diplomacy.major_powers.britain.mobilization_bps = null;
      delete view.diplomacy.minor_nations.belgium;
      view.diplomacy.pending_decisions = { fr_mobilize: "france" };
      view.economy = {
        stockpiles: { france: cloneFixture(view.economy.stockpiles.france) },
        unlocked_tech_tier: { france: cloneFixture(view.economy.unlocked_tech_tier.france) },
        tech_progress_ic: { france: cloneFixture(view.economy.tech_progress_ic.france) },
        production_queue: { france: [] },
        convoy_interdiction_bps: { atlantic_north: 1200 }
      };
      view.hexes = [];
      view.friendly_command_nodes = {
        fr_high_command: cloneFixture(view.friendly_command_nodes.fr_high_command),
        fr_theater_south: cloneFixture(view.friendly_command_nodes.fr_theater_south)
      };
      view.friendly_ground_units = { fr_inf_1: cloneFixture(view.friendly_ground_units.fr_inf_1) };
      view.friendly_port_ships = {};
      view.friendly_task_forces = {};
      view.friendly_air_wings = {};
      view.friendly_fixed_attachments = {};
    });

    const crossFactionCases = [
      { ...highCommandBase, fowView: createAxisFowView() },
      { ...highCommandBase, fowView: franceOnlyFow },
      { ...highCommandBase, fowView, turnEventLog: createAxisTurnEventLog({ entries: [] }) },
      { ...highCommandBase, fowView, combatReportLog: createAxisCombatReportLog({ reports: [] }) },
      { ...highCommandBase, fowView, priorStage2Delta: createStage2aDeltaSummary({ major_power_id: "germany" }) },
      { ...highCommandBase, fowView, intelligenceOutput: createIntelligenceOutput({ side_id: "axis", major_power_id: "germany", strategic_intel_summary: canaryText }) },
      { ...highCommandBase, fowView, intelligenceOutput: createIntelligenceOutput({ side_id: "allies", major_power_id: "france" }) },
      { ...highCommandBase, fowView, strategicBank: createStrategicMemoryBank({ side_id: "allies", major_power_id: "france" }) },
      { ...highCommandBase, fowView, intelBank: createIntelMemoryBank({ side_id: "allies", major_power_id: "france" }) },
      { ...highCommandBase, fowView, standingDirectives: createStandingDirectivesSnapshot({ side_id: "allies", major_power_id: "france" }) },
      { ...highCommandBase, fowView, stage1Reports: [createTheaterStaffReport({ side_id: "allies", major_power_id: "france" })] },
      { ...highCommandBase, fowView, strategicBank: createStrategicMemoryBank({ active_standing_directives: createStandingDirectivesSnapshot({ side_id: "axis", major_power_id: "germany", national_intent: canaryText }) }) },
      { ...highCommandBase, fowView, strategicBank: createStrategicMemoryBank({ directive_history: [createStandingDirectivesSnapshot({ side_id: "axis", major_power_id: "germany", national_intent: canaryText })] }) },
      { ...westOpsBase, theaterSlice: createAxisTheaterFowSlice() },
      { ...westOpsBase, fowView, sectorBrief: { side_id: "allies", major_power_id: "france", turn: 3, brief: createIntelligenceOutput().sector_briefs[0] } },
      { ...westOpsBase, fowView, retryFeedback: createRetryFeedback({ side_id: "axis", major_power_id: "germany" }) },
      { ...westOpsBase, fowView, retryFeedback: createRetryFeedback({ side_id: "allies", major_power_id: "france" }) }
    ];

    for (const crossFactionInput of crossFactionCases) {
      assertNonReflectingError(
        buildRolePrompt(crossFactionInput),
        "CROSS_FACTION_ISOLATION_VIOLATION",
        [canaryText]
      );
    }
  });

  /** Verifies handoff turn parity, theaterSlice/brief seat bindings, retryFeedback seat parity, and FieldHq cycles. */
  it("enforces handoff turn parity, theaterSlice and retryFeedback seat bindings, and FieldHq cycle rejection", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();
    const highCommandBase = { roleTopology: topology, majorPowerId: "britain", roleId: "uk_hc", stageId: "stage_2b_command", fowView };
    const westOpsBase = { roleTopology: topology, majorPowerId: "britain", roleId: "uk_west_cmd", stageId: "stage_3_ops", fowView };

    const scopedCases = [
      { input: { ...highCommandBase, stage1Reports: [createTheaterStaffReport({ turn: 2 })] }, code: "SCHEMA_VALIDATION_FAILED" },
      { input: { ...highCommandBase, intelligenceOutput: createIntelligenceOutput({ turn: 2 }) }, code: "SCHEMA_VALIDATION_FAILED" },
      { input: { ...highCommandBase, priorStage2Delta: createStage2aDeltaSummary({ turn: 2 }) }, code: "SCHEMA_VALIDATION_FAILED" },
      { input: { ...westOpsBase, sectorBrief: { side_id: "allies", major_power_id: "britain", turn: 2, brief: createIntelligenceOutput().sector_briefs[0] } }, code: "SCHEMA_VALIDATION_FAILED" },
      { input: { ...westOpsBase, sectorBrief: { side_id: "allies", major_power_id: "britain", turn: 3, brief: createIntelligenceOutput().sector_briefs[1] } }, code: "UNKNOWN_ROLE_OR_POWER" },
      { input: { ...westOpsBase, retryFeedback: createRetryFeedback({ role_id: "uk_east_cmd" }) }, code: "UNKNOWN_ROLE_OR_POWER" },
      { input: { ...westOpsBase, retryFeedback: createRetryFeedback({ theater_command_id: "theater_east" }) }, code: "UNKNOWN_ROLE_OR_POWER" },
      { input: { ...westOpsBase, retryFeedback: createRetryFeedback({ phase: "report" }) }, code: "INVALID_STAFF_STAGE" },
      { input: { ...westOpsBase, retryFeedback: createRetryFeedback({ turn: 2 }) }, code: "SCHEMA_VALIDATION_FAILED" },
      {
        input: {
          roleTopology: topology,
          majorPowerId: "britain",
          roleId: "uk_west_cmd",
          stageId: "stage_3_ops",
          theaterSlice: createTheaterFowSlice({ theater_node_id: "theater_east" })
        },
        code: "UNKNOWN_ROLE_OR_POWER"
      },
      {
        input: {
          roleTopology: topology,
          majorPowerId: "britain",
          roleId: "uk_west_cmd",
          stageId: "stage_3_ops",
          theaterSlice: createMutatedTheaterSlice((slice) => {
            slice.major_power_id = "france";
            slice.subtree_command_nodes = {
              theater_west: { major_power_id: "france", kind: { kind: "theater_branch_command" }, parent: "fr_high_command" }
            };
            slice.subtree_ground_units = {};
            slice.subtree_port_ships = {};
            slice.subtree_task_forces = {};
            slice.subtree_air_wings = {};
          })
        },
        code: "CROSS_FACTION_ISOLATION_VIOLATION"
      }
    ];
    for (const scopedCase of scopedCases) {
      assertNonReflectingError(buildRolePrompt(scopedCase.input), scopedCase.code);
    }

    const cyclicFow = createMutatedFowView((view) => {
      view.friendly_command_nodes.hq_west_1.parent = "hq_west_2";
      view.friendly_command_nodes.hq_west_2 = {
        major_power_id: "britain",
        kind: { kind: "field_hq", hex: { x: 3, y: 2 } },
        parent: "hq_west_1"
      };
    });
    assertNonReflectingError(
      buildOperationalPrompt({
        roleTopology: topology,
        majorPowerId: "britain",
        roleId: "uk_west_cmd",
        stageId: "stage_3_ops",
        fowView: cyclicFow
      }),
      "SUBTREE_OWNERSHIP_VIOLATION"
    );
  });
});

/** Tests Step 5.3 regressions for prompt CINV-2 redaction, null containers, supply tiers, tight packing, and bucket completeness (G-2, G-6, INV-1, INV-6; CODE-001, CODE-003, CODE-004, CODE-012, CODE-013, CODE-014). */
describe("Step 5.3 regressions: Prompt hygiene, supply tiers, tight packing, and bucket completeness", () => {
  /** Verifies non-friendly FowHexView with missing or non-visible visibility rejects fort_level while visible neighbors pass. */
  it("rejects non-friendly FowHexView with undefined, null, or non-visible visibility carrying fort_level while allowing visible hexes (CODE-001)", () => {
    const topology = createRoleTopology();
    const buildWithVisibility = (visibilityValue, includeKey = true) =>
      buildHighCommandPrompt({
        roleTopology: topology,
        majorPowerId: "britain",
        roleId: "uk_hc",
        stageId: "stage_2b_command",
        fowView: createMutatedFowView((view) => {
          const enemyHex = {
            hex_id: 85,
            coord: { x: 5, y: 4 },
            owner: { kind: "major", id: "germany" },
            supply_level: null,
            infra_damage: null,
            air_interdiction: null,
            fort_level: 2,
            civilian_factories: null,
            military_factories: null,
            mine_developed: null
          };
          if (includeKey) {
            enemyHex.visibility = visibilityValue;
          }
          view.hexes[1] = enemyHex;
        })
      });

    const invalidVisibilityCases = [
      { visibility: undefined, includeKey: true, tokens: [] },
      { visibility: undefined, includeKey: false, tokens: [] },
      { visibility: null, includeKey: true, tokens: [] },
      { visibility: "UNSEEN", includeKey: true, tokens: ["UNSEEN"] }
    ];
    for (const visibilityCase of invalidVisibilityCases) {
      assertNonReflectingError(
        buildWithVisibility(visibilityCase.visibility, visibilityCase.includeKey),
        "TAINTED_GROUND_TRUTH_FIELD",
        visibilityCase.tokens
      );
    }

    for (const visibleState of ["transient", "persistent"]) {
      assert.equal(buildWithVisibility(visibleState, true).ok, true);
    }
  });

  /** Verifies missing or null required prompt containers fail with structured errors instead of throwing TypeError. */
  it("returns structured errors without throwing TypeError on missing or null required prompt containers (CODE-003)", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();
    const malformedInvocations = [
      () =>
        buildHighCommandPrompt({
          roleTopology: topology,
          majorPowerId: "britain",
          roleId: "uk_hc",
          stageId: "stage_2b_command",
          fowView: createFowView({ spotted_ground_units: null })
        }),
      () =>
        buildHighCommandPrompt({
          roleTopology: topology,
          majorPowerId: "britain",
          roleId: "uk_hc",
          stageId: "stage_2b_command",
          fowView: createFowView({ viewing_side: undefined })
        }),
      () =>
        buildHighCommandPrompt({
          roleTopology: topology,
          majorPowerId: "britain",
          roleId: "uk_hc",
          stageId: "stage_2b_command",
          fowView,
          strategicBank: createStrategicMemoryBank({ directive_history: [null] })
        }),
      () =>
        buildIntelligencePrompt({
          roleTopology: topology,
          majorPowerId: "britain",
          roleId: "uk_intel",
          stageId: "stage_2a_intel",
          fowView,
          stage1Reports: [null]
        }),
      () =>
        buildOperationalPrompt({
          roleTopology: topology,
          majorPowerId: "britain",
          roleId: "uk_west_cmd",
          stageId: "stage_3_ops",
          fowView,
          sectorBrief: { side_id: "allies", major_power_id: "britain", turn: 3, brief: null }
        }),
      () =>
        buildOperationalPrompt({
          roleTopology: topology,
          majorPowerId: "britain",
          roleId: "uk_west_cmd",
          stageId: "stage_3_ops",
          fowView,
          retryFeedback: createRetryFeedback({ errors: null })
        })
    ];

    for (const invokeBuilder of malformedInvocations) {
      const result = invokeBuilder();
      assert.equal(result.ok, false);
      assert.equal(typeof result.error.code, "string");
      assert.ok(result.error.message.length > 0);
    }

    const validOperational = buildOperationalPrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      fowView,
      sectorBrief: {
        side_id: "allies",
        major_power_id: "britain",
        turn: 3,
        brief: createIntelligenceOutput().sector_briefs[0]
      },
      retryFeedback: createRetryFeedback()
    });
    assert.equal(validOperational.ok, true);
  });

  /** Verifies national supply_distribution classifies friendly hexes on 0..=100 thresholds (good >= 70, moderate >= 30, low < 30). */
  it("classifies national supply_distribution as good, moderate, and low using 0..=100 supply_level thresholds (CODE-004)", () => {
    const supplyLevels = [100, 70, 69, 30, 29, 0];
    const hexCoords = [
      { x: 2, y: 2 },
      { x: 2, y: 3 },
      { x: 3, y: 2 },
      { x: 3, y: 3 },
      { x: 3, y: 4 },
      { x: 4, y: 4 }
    ];
    const fowWithSupplyBands = createMutatedFowView((view) => {
      view.hexes = supplyLevels.map((supplyLevel, index) => ({
        hex_id: 40 + index,
        coord: hexCoords[index],
        visibility: "persistent",
        owner: { kind: "major", id: "britain" },
        supply_level: supplyLevel,
        infra_damage: 0,
        air_interdiction: 0,
        fort_level: 0,
        civilian_factories: 0,
        military_factories: 0,
        mine_developed: false
      }));
    });

    const promptResult = buildHighCommandPrompt({
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_hc",
      stageId: "stage_2b_command",
      fowView: fowWithSupplyBands
    });
    assert.equal(promptResult.ok, true);

    const aggregates = extractJsonObjectsContainingKey(
      promptResult.value.dynamicContext,
      "supply_distribution"
    );
    const westAggregate = aggregates.find((entry) => entry.theater_command_id === "theater_west");
    assert.ok(westAggregate);
    assert.deepEqual(westAggregate.supply_distribution, { good: 2, moderate: 2, low: 2 });
  });

  /** Verifies tight-ceiling Attempt 2 succeeds under super-additive newline token overhead while preserving Buckets 1–4 prefix. */
  it("preserves Buckets 1–4 prefix on tight-ceiling Attempt 2 under super-additive newline token overhead (CODE-012)", () => {
    const superAdditiveEstimator = (text) =>
      Math.ceil(utf8ByteLength(text) / 4) + 5 * (text.split("\n").length - 1);
    const baseInput = {
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_hc",
      stageId: "stage_2b_command",
      fowView: createFowView(),
      strategicBank: createStrategicMemoryBank()
    };
    const retryFeedback = createRetryFeedback({
      role_id: "uk_hc",
      phase: "strategic",
      theater_command_id: null,
      errors: [
        {
          code: "DISALLOWED_ACTION_FOR_ROLE",
          path: "$.strategic_actions[0]",
          summary: "First action is outside the High Command strategic action partition."
        },
        {
          code: "SCHEMA_VALIDATION_FAILED",
          path: "$.standing_directives.theater_directives[0]",
          summary: "Standing directive missing required posture guidance field for theater."
        },
        {
          code: "SCHEMA_VALIDATION_FAILED",
          path: "$.strategic_notes[0].priority",
          summary: "Strategic memory note priority must be an integer within 1..=5."
        }
      ]
    });

    const baselineAttemptOne = buildHighCommandPrompt({
      ...baseInput,
      budgetConfig: { maxPromptTokens: 20_000, retryReserveTokens: 512, estimateTokens: superAdditiveEstimator }
    });
    const baselineRetry = buildHighCommandPrompt({
      ...baseInput,
      retryFeedback,
      budgetConfig: { maxPromptTokens: 20_000, retryReserveTokens: 512, estimateTokens: superAdditiveEstimator }
    });
    assert.equal(baselineAttemptOne.ok, true);
    assert.equal(baselineRetry.ok, true);

    const exactAttemptOneTokens = baselineAttemptOne.value.budgetReport.estimatedTotalTokens;
    const exactRetryTokens = baselineRetry.value.budgetReport.bucketTokens.retryFeedback;
    const tightBudgetConfig = {
      maxPromptTokens: exactAttemptOneTokens + exactRetryTokens,
      retryReserveTokens: exactRetryTokens,
      estimateTokens: superAdditiveEstimator
    };

    const attemptOne = buildHighCommandPrompt({ ...baseInput, budgetConfig: tightBudgetConfig });
    const attemptTwo = buildHighCommandPrompt({
      ...baseInput,
      retryFeedback,
      budgetConfig: tightBudgetConfig
    });

    assert.equal(attemptOne.ok, true);
    assert.equal(attemptTwo.ok, true);
    assert.ok(attemptTwo.value.budgetReport.estimatedTotalTokens <= tightBudgetConfig.maxPromptTokens);
    assert.ok(
      superAdditiveEstimator(`${attemptTwo.value.staticPrefix}\n${attemptTwo.value.dynamicContext}`) <=
        tightBudgetConfig.maxPromptTokens
    );
    assert.equal(attemptTwo.value.dynamicContext.startsWith(attemptOne.value.dynamicContext), true);
  });

  /** Verifies tight Bucket 1 budget succeeds without failing PROMPT_BUDGET_INSUFFICIENT due to empty Bucket 2–4 shells. */
  it("succeeds on a tight Bucket 1 budget without failing on empty Bucket 2–4 shells (CODE-013)", () => {
    const baseInput = {
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_civilian",
      stageId: "stage_2b_command",
      fowView: createFowView(),
      strategicBank: createStrategicMemoryBank(),
      stage1Reports: [createTheaterStaffReport()]
    };
    const baseline = buildCivilianLeadershipPrompt(baseInput);
    assert.equal(baseline.ok, true);

    const tightBucketOneBudget =
      baseline.value.budgetReport.estimatedStaticPrefixTokens +
      baseline.value.budgetReport.bucketTokens.bucket1 +
      DEFAULT_RETRY_RESERVE_TOKENS +
      40;

    const packed = buildCivilianLeadershipPrompt({
      ...baseInput,
      budgetConfig: { maxPromptTokens: tightBucketOneBudget }
    });
    assert.equal(packed.ok, true);
    assert.ok(packed.value.budgetReport.estimatedTotalTokens <= tightBucketOneBudget);
  });

  /** Verifies tight Bucket 2 budget retains Bucket 2 items without empty Bucket 3–4 shells displacing Bucket 2. */
  it("retains Bucket 2 items under tight headroom without empty Bucket 3–4 shells displacing Bucket 2 (CODE-013)", () => {
    const baseInput = {
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_civilian",
      stageId: "stage_2b_command",
      fowView: createFowView(),
      strategicBank: createStrategicMemoryBank(),
      stage1Reports: [createTheaterStaffReport()]
    };
    const baseline = buildCivilianLeadershipPrompt(baseInput);
    assert.equal(baseline.ok, true);

    const tightBucketTwoBudget =
      baseline.value.budgetReport.estimatedStaticPrefixTokens +
      baseline.value.budgetReport.bucketTokens.bucket1 +
      baseline.value.budgetReport.bucketTokens.bucket2 +
      DEFAULT_RETRY_RESERVE_TOKENS +
      20;

    const packed = buildCivilianLeadershipPrompt({
      ...baseInput,
      budgetConfig: { maxPromptTokens: tightBucketTwoBudget }
    });
    assert.equal(packed.ok, true);
    assert.ok(packed.value.budgetReport.estimatedTotalTokens <= tightBucketTwoBudget);
    assert.equal(packed.value.budgetReport.truncatedBuckets.includes("bucket2"), false);
    assert.ok(packed.value.dynamicContext.includes("theater_west"));
  });

  /** Verifies Civilian Leadership and High Command include sightings 16..19 in Bucket 4 secondary_sightings while excluding analytical. */
  it("includes secondary_sightings 16..19 in Bucket 4 for Civilian Leadership and High Command while excluding intelBank.analytical (CODE-014)", () => {
    const templateSighting = createIntelMemoryBank().sightings[0];
    const twentySightingsBank = createIntelMemoryBank({
      sightings: Array.from({ length: 20 }, (_unused, index) => ({
        ...templateSighting,
        entity_id: `ger_sighting_${String(index).padStart(2, "0")}`,
        priority_score: 900 - index
      }))
    });

    const rolePrompts = [
      buildCivilianLeadershipPrompt({
        roleTopology: createRoleTopology(),
        majorPowerId: "britain",
        roleId: "uk_civilian",
        stageId: "stage_2b_command",
        fowView: createFowView(),
        intelBank: twentySightingsBank
      }),
      buildHighCommandPrompt({
        roleTopology: createRoleTopology(),
        majorPowerId: "britain",
        roleId: "uk_hc",
        stageId: "stage_2b_command",
        fowView: createFowView(),
        intelBank: twentySightingsBank
      })
    ];

    for (const promptResult of rolePrompts) {
      assert.equal(promptResult.ok, true);
      const dynamicText = promptResult.value.dynamicContext;
      assert.ok(dynamicText.includes("\"secondary_sightings\""));
      for (const expectedId of ["ger_sighting_16", "ger_sighting_17", "ger_sighting_18", "ger_sighting_19"]) {
        assert.ok(dynamicText.includes(expectedId));
      }
      assert.equal(dynamicText.includes("INTEL_BANK_SUMMARY_TURN_2"), false);
    }
  });

  /** Verifies Stage 1 report and Stage 3 operational prompts include own_diplomacy_summary in Bucket 1. */
  it("includes own_diplomacy_summary in Bucket 1 for Stage 1 report and Stage 3 operational prompts (CODE-014)", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();
    const theaterPrompts = [
      buildReportPrompt({
        roleTopology: topology,
        majorPowerId: "britain",
        roleId: "uk_west_cmd",
        stageId: "stage_1_report",
        fowView
      }),
      buildOperationalPrompt({
        roleTopology: topology,
        majorPowerId: "britain",
        roleId: "uk_west_cmd",
        stageId: "stage_3_ops",
        theaterSlice: createTheaterFowSlice()
      })
    ];

    for (const promptResult of theaterPrompts) {
      assert.equal(promptResult.ok, true);
      const bucketOneSection = promptResult.value.dynamicContext.split("\nBUCKET_2:")[0];
      const diplomacyHolders = extractJsonObjectsContainingKey(
        bucketOneSection,
        "own_diplomacy_summary"
      );
      assert.equal(diplomacyHolders.length, 1);
      assert.ok(Object.hasOwn(diplomacyHolders[0].own_diplomacy_summary, "britain"));
      assert.ok(Object.hasOwn(diplomacyHolders[0].own_diplomacy_summary, "germany"));
    }
  });
});

/** Tests Step 5.3 Iteration 2 regressions for viewingPlayableSide inversion, null slice power, bucket eviction order, Stage 1 report dropping, and naval anchor sorting (G-2, G-6, INV-1, INV-6; CODE-001, CODE-004, CODE-005, CODE-006, CODE-008). */
describe("Step 5.3 Iteration 2 regressions: Side inversion, null slice power, bucket priority, report dropping, and naval anchors", () => {
  /** Mutates `franceEntry` side_id and redacts morale/mobilization when side_id is non-friendly. */
  function setFranceSideField(franceEntry, sideIdValue, includeSideKey) {
    if (sideIdValue !== "allies") {
      franceEntry.morale_bps = null;
      franceEntry.mobilization_bps = null;
    }
    if (includeSideKey) {
      franceEntry.side_id = sideIdValue;
    } else {
      delete franceEntry.side_id;
    }
  }

  /** Builds a minimal Stage 3 theater slice with one large frontline unit and one small rear reserve unit. */
  function createTightFrontlineVsRearSlice(longFieldHqId, frontlineUnitId, rearUnitId) {
    const templateUnit = createFowView().friendly_ground_units.uk_inf_1;
    return createMutatedTheaterSlice((slice) => {
      slice.hexes = [];
      slice.weather_zones = {};
      slice.subtree_command_nodes = {
        theater_west: cloneFixture(slice.subtree_command_nodes.theater_west),
        [longFieldHqId]: {
          major_power_id: "britain",
          kind: { kind: "field_hq", hex: { x: 3, y: 3 } },
          parent: "theater_west"
        }
      };
      slice.subtree_ground_units = {
        [frontlineUnitId]: {
          ...cloneFixture(templateUnit),
          unit_id: frontlineUnitId,
          unit_type_id: `armored_${"t".repeat(56)}`,
          command_node_id: longFieldHqId,
          strength_bps: 7500
        },
        [rearUnitId]: {
          ...cloneFixture(templateUnit),
          unit_id: rearUnitId,
          unit_type_id: "inf",
          command_node_id: "theater_west",
          location: { kind: "land_hex", coord: { x: 1, y: 1 } },
          strength_bps: 10000,
          veterancy_xp: 0,
          veterancy_tier: "green",
          entrenchment: 0,
          movement_points_remaining: 0,
          refit_tier: 0,
          has_acted: false
        }
      };
      slice.subtree_port_ships = {};
      slice.subtree_task_forces = {};
      slice.subtree_air_wings = {};
      slice.allied_in_ao_ground_units = {};
      slice.friendly_fixed_attachments = {};
      slice.spotted_ground_units = {};
      slice.spotted_port_ships = {};
      slice.spotted_task_forces = {};
      slice.spotted_air_wings = {};
      slice.spotted_field_hqs = {};
      slice.spotted_fixed_attachments = {};
    });
  }

  /** Verifies missing or null active_power side_id fails TAINTED_GROUND_TRUTH_FIELD on FowView and TheaterFowSlice instead of inverting viewingPlayableSide. */
  it("rejects null or undefined active_power side_id before resolving viewingPlayableSide while allowing aligned Allied views (CODE-001)", () => {
    const topology = createRoleTopology();
    /** Builds an Allied FowView with france active and cleaned france economy/unit collections. */
    const buildFranceActiveFow = (sideIdValue, includeSideKey) =>
      createMutatedFowView((view) => {
        view.active_power = "france";
        delete view.diplomacy.pending_decisions.fr_mobilize;
        delete view.economy.stockpiles.france;
        delete view.economy.unlocked_tech_tier.france;
        delete view.economy.tech_progress_ic.france;
        delete view.economy.production_queue.france;
        delete view.friendly_command_nodes.fr_high_command;
        delete view.friendly_command_nodes.fr_theater_south;
        delete view.friendly_ground_units.fr_inf_1;
        setFranceSideField(view.diplomacy.major_powers.france, sideIdValue, includeSideKey);
      });
    /** Builds an Allied TheaterFowSlice with france active and empty allied-in-AO units. */
    const buildFranceActiveSlice = (sideIdValue, includeSideKey) =>
      createMutatedTheaterSlice((slice) => {
        slice.active_power = "france";
        delete slice.diplomacy.pending_decisions.fr_mobilize;
        slice.allied_in_ao_ground_units = {};
        setFranceSideField(slice.diplomacy.major_powers.france, sideIdValue, includeSideKey);
      });

    const axisSupportCombatLog = createCombatReportLog();
    axisSupportCombatLog.reports[0].own_combat_support_summary.attacker_side = "axis";
    const highCommandSeat = { roleTopology: topology, majorPowerId: "britain", roleId: "uk_hc", stageId: "stage_2b_command" };
    const operationalSeat = { roleTopology: topology, majorPowerId: "britain", roleId: "uk_west_cmd", stageId: "stage_3_ops" };

    for (const [sideIdValue, includeSideKey] of [[null, true], [undefined, false]]) {
      assertNonReflectingError(
        buildHighCommandPrompt({ ...highCommandSeat, fowView: buildFranceActiveFow(sideIdValue, includeSideKey), combatReportLog: axisSupportCombatLog }),
        "TAINTED_GROUND_TRUTH_FIELD"
      );
      assertNonReflectingError(
        buildOperationalPrompt({ ...operationalSeat, theaterSlice: buildFranceActiveSlice(sideIdValue, includeSideKey), combatReportLog: axisSupportCombatLog }),
        "TAINTED_GROUND_TRUTH_FIELD"
      );
    }

    assert.equal(
      buildHighCommandPrompt({ ...highCommandSeat, fowView: buildFranceActiveFow("allies", true), combatReportLog: createCombatReportLog() }).ok,
      true
    );
    assert.equal(
      buildOperationalPrompt({ ...operationalSeat, theaterSlice: buildFranceActiveSlice("allies", true), combatReportLog: createCombatReportLog() }).ok,
      true
    );
  });

  /** Verifies TheaterFowSlice with null major_power_id and a planted allied unit fails TAINTED_GROUND_TRUTH_FIELD immediately. */
  it("rejects TheaterFowSlice with null major_power_id and planted allied subtree unit as TAINTED_GROUND_TRUTH_FIELD (CODE-004)", () => {
    const topology = createRoleTopology();
    const taintedSlice = createMutatedTheaterSlice((slice) => {
      slice.major_power_id = null;
      slice.subtree_ground_units.fr_planted = {
        ...cloneFixture(slice.allied_in_ao_ground_units.fr_inf_1),
        unit_id: "fr_planted",
        command_node_id: "theater_west"
      };
    });

    assertNonReflectingError(
      buildOperationalPrompt({
        roleTopology: topology,
        majorPowerId: "britain",
        roleId: "uk_west_cmd",
        stageId: "stage_3_ops",
        theaterSlice: taintedSlice
      }),
      "TAINTED_GROUND_TRUTH_FIELD"
    );

    assert.equal(
      buildOperationalPrompt({
        roleTopology: topology,
        majorPowerId: "britain",
        roleId: "uk_west_cmd",
        stageId: "stage_3_ops",
        theaterSlice: createTheaterFowSlice()
      }).ok,
      true
    );
  });

  /** Verifies Stage 3 budget packing omits Bucket 4 rear reserves whenever Bucket 2 drops an engaged frontline unit. */
  it("omits Bucket 4 rear reserves whenever Bucket 2 drops an engaged frontline unit into an omission shell (CODE-005)", () => {
    const longFieldHqId = `hq_${"a".repeat(61)}`;
    const frontlineUnitId = `uk_front_${"f".repeat(55)}`;
    const rearUnitId = "uk_r1";
    const baseInput = {
      roleTopology: createRoleTopology(),
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      theaterSlice: createTightFrontlineVsRearSlice(longFieldHqId, frontlineUnitId, rearUnitId)
    };

    const generousResult = buildOperationalPrompt(baseInput);
    assert.equal(generousResult.ok, true);
    assert.equal(generousResult.value.dynamicContext.includes(frontlineUnitId), true);
    assert.equal(generousResult.value.dynamicContext.includes(rearUnitId), true);
    assert.deepEqual(generousResult.value.budgetReport.truncatedBuckets, []);

    const dynamicSegments = generousResult.value.dynamicContext.split("\nBUCKET_");
    const bucketTwoOmissionShell =
      "BUCKET_2:\n{\"omitted_count\":2,\"truncation_reason\":\"max_prompt_tokens\"}";
    const tightCeilingTokens = Math.ceil(
      utf8ByteLength(
        `${generousResult.value.staticPrefix}\n${dynamicSegments[0]}\n${bucketTwoOmissionShell}\nBUCKET_${dynamicSegments[2]}\nBUCKET_${dynamicSegments[3]}`
      ) / 4
    );

    const packedResult = buildOperationalPrompt({
      ...baseInput,
      budgetConfig: { maxPromptTokens: tightCeilingTokens + DEFAULT_RETRY_RESERVE_TOKENS }
    });
    assert.equal(packedResult.ok, true);
    assert.equal(packedResult.value.dynamicContext.includes(frontlineUnitId), false);
    assert.equal(packedResult.value.dynamicContext.includes(rearUnitId), false);
    assert.equal(packedResult.value.budgetReport.truncatedBuckets.includes("bucket2"), true);
    assert.equal(packedResult.value.budgetReport.truncatedBuckets.includes("bucket4"), true);
  });

  /** Verifies Stage 1 report total-byte capping drops trailing low-severity reports before truncating a higher-severity frontline_assessment. */
  it("preserves critical Stage 1 frontline_assessment intact when dropping an inactive report under combined byte cap (CODE-006)", () => {
    const topology = createRoleTopology();
    const fowView = createFowView();
    const criticalFrontline = `CRITICAL_FRONT_INTACT_${"C".repeat(128)}`;
    const inactiveFrontline = `INACTIVE_FRONT_DROP_${"I".repeat(130)}`;
    const criticalReport = createTheaterStaffReport({
      theater_command_id: "theater_west",
      role_id: "uk_west_cmd",
      sector_status: "critical",
      frontline_assessment: criticalFrontline,
      logistics_and_supply_summary: "Supply lines steady.",
      enemy_activity_summary: "Heavy armored assault.",
      recommended_priorities: ["Reinforce center"],
      resource_requests: ["One infantry division"]
    });
    const inactiveReport = createTheaterStaffReport({
      theater_command_id: "theater_east",
      role_id: "uk_east_cmd",
      sector_status: "inactive",
      frontline_assessment: inactiveFrontline,
      logistics_and_supply_summary: "Quiet sector.",
      enemy_activity_summary: "No contact.",
      recommended_priorities: [],
      resource_requests: []
    });

    const tightPrompt = buildIntelligencePrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_intel",
      stageId: "stage_2a_intel",
      fowView,
      stage1Reports: [criticalReport, inactiveReport],
      budgetConfig: { maxStage1ReportBytes: 4_096, maxStage1ReportsTotalBytes: 550 }
    });
    assert.equal(tightPrompt.ok, true);
    const retainedReports = extractJsonObjectsContainingKey(
      tightPrompt.value.dynamicContext,
      "frontline_assessment"
    );
    assert.equal(retainedReports.length, 1);
    assert.equal(retainedReports[0].theater_command_id, "theater_west");
    assert.equal(retainedReports[0].frontline_assessment, criticalFrontline);
    assert.ok(utf8ByteLength(JSON.stringify(retainedReports)) <= 550);

    const generousPrompt = buildIntelligencePrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_intel",
      stageId: "stage_2a_intel",
      fowView,
      stage1Reports: [criticalReport, inactiveReport],
      budgetConfig: { maxStage1ReportBytes: 4_096, maxStage1ReportsTotalBytes: 2_048 }
    });
    assert.equal(generousPrompt.ok, true);
    const generousReports = extractJsonObjectsContainingKey(
      generousPrompt.value.dynamicContext,
      "frontline_assessment"
    );
    assert.equal(generousReports.length, 2);
    assert.equal(generousReports[0].frontline_assessment, criticalFrontline);
    assert.equal(generousReports[1].frontline_assessment, inactiveFrontline);
  });

  /** Verifies naval-only Stage 3 prompts anchor spotted enemy sorting to friendly task forces when no ground units or Field HQs exist. */
  it("sorts spotted enemy task forces by proximity to friendly task forces in naval-only theaters (CODE-008)", () => {
    const topology = createRoleTopology();
    /** Builds a naval-only TheaterFowSlice with one friendly task force and two spotted enemy task forces. */
    const buildNavalOnlySlice = (friendlySeaHex) =>
      createMutatedTheaterSlice((slice) => {
        const friendlyTemplate = cloneFixture(slice.subtree_task_forces.uk_tf_1);
        const spottedTemplate = cloneFixture(slice.spotted_task_forces.ger_tf_1);
        slice.subtree_command_nodes = {
          theater_west: cloneFixture(slice.subtree_command_nodes.theater_west)
        };
        slice.subtree_ground_units = {};
        slice.subtree_port_ships = {};
        slice.subtree_air_wings = {};
        slice.allied_in_ao_ground_units = {};
        slice.friendly_fixed_attachments = {};
        slice.spotted_ground_units = {};
        slice.spotted_port_ships = {};
        slice.spotted_air_wings = {};
        slice.spotted_field_hqs = {};
        slice.spotted_fixed_attachments = {};
        slice.subtree_task_forces = {
          uk_tf_1: { ...friendlyTemplate, sea_hex: friendlySeaHex }
        };
        slice.spotted_task_forces = {
          tf_z: { ...cloneFixture(spottedTemplate), task_force_id: "tf_z", sea_hex: { x: 5, y: 6 } },
          tf_a: { ...cloneFixture(spottedTemplate), task_force_id: "tf_a", sea_hex: { x: 18, y: 18 } }
        };
      });

    const nearZuluResult = buildOperationalPrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      theaterSlice: buildNavalOnlySlice({ x: 5, y: 5 })
    });
    assert.equal(nearZuluResult.ok, true);
    assert.ok(
      nearZuluResult.value.dynamicContext.indexOf("tf_z") <
        nearZuluResult.value.dynamicContext.indexOf("tf_a")
    );

    const nearAlphaResult = buildOperationalPrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_west_cmd",
      stageId: "stage_3_ops",
      theaterSlice: buildNavalOnlySlice({ x: 18, y: 17 })
    });
    assert.equal(nearAlphaResult.ok, true);
    assert.ok(
      nearAlphaResult.value.dynamicContext.indexOf("tf_a") <
        nearAlphaResult.value.dynamicContext.indexOf("tf_z")
    );
  });
});

/** Tests Step 5.3 Iteration 3 regressions for non-JSON JavaScript primitive rejection during CINV-2 allowlist auditing (G-6, INV-1; CODE-007). */
describe("Step 5.3 Iteration 3 regressions: Non-JSON primitive rejection in allowlist audit (CODE-007)", () => {
  /** Verifies BigInt, NaN, Infinity, Symbol, and Function values on a primitive FowView field fail with TAINTED_GROUND_TRUTH_FIELD and INVALID_PRIMITIVE while finite numbers pass. */
  it("rejects non-JSON JavaScript primitives on FowView.turn with TAINTED_GROUND_TRUTH_FIELD and INVALID_PRIMITIVE without throwing while accepting finite turns (CODE-007)", () => {
    const topology = createRoleTopology();
    const invalidPrimitiveCases = [
      { label: "BigInt primitive", turnValue: 1n },
      { label: "NaN primitive", turnValue: Number.NaN },
      { label: "positive Infinity primitive", turnValue: Number.POSITIVE_INFINITY },
      { label: "Symbol primitive", turnValue: Symbol("invalid") },
      { label: "Function primitive", turnValue: () => "bad" }
    ];

    for (const primitiveCase of invalidPrimitiveCases) {
      const mutatedFowView = createMutatedFowView((fowView) => {
        fowView.turn = primitiveCase.turnValue;
      });
      const promptResult = buildCivilianLeadershipPrompt({
        roleTopology: topology,
        majorPowerId: "britain",
        roleId: "uk_civilian",
        stageId: "stage_2b_command",
        fowView: mutatedFowView
      });
      assertNonReflectingError(promptResult, "TAINTED_GROUND_TRUTH_FIELD");
      assert.equal(
        promptResult.error.details.some((detail) => detail.code === "INVALID_PRIMITIVE"),
        true,
        `Expected INVALID_PRIMITIVE detail for ${primitiveCase.label}`
      );
    }

    const validNeighborResult = buildCivilianLeadershipPrompt({
      roleTopology: topology,
      majorPowerId: "britain",
      roleId: "uk_civilian",
      stageId: "stage_2b_command",
      fowView: createFowView()
    });
    assert.equal(validNeighborResult.ok, true);
  });
});
