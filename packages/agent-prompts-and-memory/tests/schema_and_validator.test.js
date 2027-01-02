/**
 * Unit tests for protocol ABI verification, normative constants, role output schemas,
 * provider structured-output schema projection, and pure-TypeScript Draft 2020-12
 * JSON Schema validation (`design.md` §2.2.1–§2.2.2, §2.3.1; G-1, G-3, INV-2, INV-6).
 */

import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  DEFAULT_FRONTLINE_DISTANCE_HEXES,
  DEFAULT_MAX_ANALYTICAL_ENTRIES,
  DEFAULT_MAX_DIRECTIVE_HISTORY_ENTRIES,
  DEFAULT_MAX_ENTRY_TEXT_BYTES,
  DEFAULT_MAX_INTEL_ANALYTICAL_BYTES,
  DEFAULT_MAX_INTEL_BANK_BYTES,
  DEFAULT_MAX_INTEL_SIGHTINGS_BYTES,
  DEFAULT_MAX_PROMPT_TOKENS,
  DEFAULT_MAX_SIGHTING_ENTRIES,
  DEFAULT_MAX_SIGHTING_STALENESS_TURNS,
  DEFAULT_MAX_STAGE1_REPORT_BYTES,
  DEFAULT_MAX_STAGE1_REPORTS_TOTAL_BYTES,
  DEFAULT_MAX_STRATEGIC_BANK_BYTES,
  DEFAULT_MAX_STRATEGIC_ENTRIES,
  DEFAULT_RETRY_RESERVE_TOKENS,
  INTEL_BANK_FRAMING_RESERVE_BYTES,
  MAX_ASSIGNED_UNITS_PER_OBJECTIVE,
  MAX_JSON_DEPTH,
  MAX_MEMORY_PAYLOAD_BYTES,
  MAX_PLAN_NOTES_BYTES,
  MAX_PLAN_OBJECTIVES,
  MAX_RAW_LLM_OUTPUT_BYTES,
  MAX_SHIPS_PER_FLEET,
  MAX_STAFF_STAGES,
  MAX_STAGE2_ACTIONS_PER_ROLE,
  MAX_THEATERS_PER_POWER,
  MAX_WAYPOINTS_PER_OBJECTIVE,
  MEMORY_SCHEMA_VERSION,
  MIN_INTEL_ANALYTICAL_BYTES,
  MIN_INTEL_SIGHTINGS_BYTES,
  MIN_STRATEGIC_BANK_BYTES,
  PROTOCOL_ABI_VERSION,
  getRoleOutputSchema,
  projectProviderStructuredOutputSchema,
  validateAgainstJsonSchema,
  verifyProtocolAbiVersion
} from "../dist/index.js";
import {
  assertNonReflectingError,
  createAxisCombatReportLog,
  createAxisFowView,
  createAxisTheaterFowSlice,
  createAxisTurnEventLog,
  createCivilianLeadershipOutput,
  createCombatReportLog,
  createDefaultStage2Partition,
  createFowView,
  createHighCommandOutput,
  createIntelligenceOutput,
  createRoleTopology,
  createStage2aDeltaSummary,
  createSwappedStage2Partition,
  createTheaterFowSlice,
  createTheaterOperationalOutput,
  createTheaterStaffReport,
  createTurnEventLog,
  loadProtocolSchema,
  nodeSha256Hex
} from "./fixtures.js";

const EXPECTED_ABI_DIGEST = "461980c49b543575e48e2a5c3ee77391f5dafa83325412c22892d929a27e8183";

const FORBIDDEN_PROVIDER_KEYWORDS = new Set([
  "$schema",
  "default",
  "format",
  "minimum",
  "maximum",
  "minItems",
  "maxItems",
  "uniqueItems",
  "minLength",
  "maxLength",
  "pattern",
  "const",
  "oneOf"
]);

/** Collects all `$defs` names transitively reachable via local `#/$defs/...` references. */
function collectReachableDefinitionNames(rootSchema) {
  const definitions =
    rootSchema && typeof rootSchema === "object" && rootSchema.$defs && typeof rootSchema.$defs === "object"
      ? rootSchema.$defs
      : {};
  const reachable = new Set();
  const pendingNodes = [rootSchema];

  while (pendingNodes.length > 0) {
    const current = pendingNodes.pop();
    if (current === null || typeof current !== "object") {
      continue;
    }
    if (Array.isArray(current)) {
      for (const element of current) {
        pendingNodes.push(element);
      }
      continue;
    }
    for (const [keyword, childValue] of Object.entries(current)) {
      if (keyword === "$defs" && current === rootSchema) {
        continue;
      }
      if (keyword === "$ref" && typeof childValue === "string" && childValue.startsWith("#/$defs/")) {
        const definitionName = childValue
          .slice("#/$defs/".length)
          .replaceAll("~1", "/")
          .replaceAll("~0", "~");
        if (!reachable.has(definitionName)) {
          reachable.add(definitionName);
          if (Object.hasOwn(definitions, definitionName)) {
            pendingNodes.push(definitions[definitionName]);
          }
        }
      } else {
        pendingNodes.push(childValue);
      }
    }
  }
  return reachable;
}

/** Asserts every object branch of a tagged `anyOf` union hoists its discriminator key first. */
function assertDiscriminatedAnyOfOrder(anyOfBranches, nodePath) {
  const objectBranches = anyOfBranches.filter(
    (branch) => branch && typeof branch === "object" && branch.type === "object" && branch.properties
  );
  if (objectBranches.length < 2) {
    return;
  }

  for (let index = 0; index < objectBranches.length; index += 1) {
    const branch = objectBranches[index];
    const propertyNames = Object.keys(branch.properties);
    const discriminatorKey = propertyNames.find((propertyName) => {
      const propertySchema = branch.properties[propertyName];
      return (
        propertySchema &&
        typeof propertySchema === "object" &&
        Array.isArray(propertySchema.enum) &&
        propertySchema.enum.length === 1 &&
        (propertyName === "domain" || propertyName === "kind")
      );
    });
    assert.notEqual(
      discriminatorKey,
      undefined,
      `Expected single-value enum discriminator on ${nodePath}.anyOf[${index}]`
    );
    assert.equal(propertyNames[0], discriminatorKey);
    assert.equal(branch.required[0], discriminatorKey);
    const trailingKeys = propertyNames.slice(1);
    const sortedTrailing = [...trailingKeys].sort((left, right) =>
      left < right ? -1 : left > right ? 1 : 0
    );
    assert.deepEqual(trailingKeys, sortedTrailing);
  }
}

/** Recursively asserts provider structured-output projection invariants on every schema node. */
function assertProviderProjectionInvariants(rootSchema) {
  const visited = new Set();

  /** Visits one projected schema node and verifies strict OpenAI/Anthropic subset constraints. */
  function inspectNode(schemaNode, nodePath) {
    if (schemaNode === null || typeof schemaNode !== "object" || visited.has(schemaNode)) {
      return;
    }
    visited.add(schemaNode);
    if (Array.isArray(schemaNode)) {
      for (let index = 0; index < schemaNode.length; index += 1) {
        inspectNode(schemaNode[index], `${nodePath}[${index}]`);
      }
      return;
    }

    const keys = Object.keys(schemaNode);
    if (Object.hasOwn(schemaNode, "$ref")) {
      assert.deepEqual(keys, ["$ref"], `Expected sole $ref key at ${nodePath}`);
      return;
    }
    for (const key of keys) {
      assert.equal(FORBIDDEN_PROVIDER_KEYWORDS.has(key), false, `Forbidden "${key}" at ${nodePath}`);
    }
    if (schemaNode.type === "array") {
      assert.equal(typeof schemaNode.items === "object" && schemaNode.items !== null, true);
    }
    if (schemaNode.type === "object" || Object.hasOwn(schemaNode, "properties")) {
      assert.equal(schemaNode.additionalProperties, false);
      const propertyKeys = Object.keys(schemaNode.properties ?? {});
      const requiredKeys = Array.isArray(schemaNode.required) ? schemaNode.required : [];
      assert.deepEqual([...requiredKeys].sort(), [...propertyKeys].sort());
    }
    if (Array.isArray(schemaNode.anyOf)) {
      assertDiscriminatedAnyOfOrder(schemaNode.anyOf, nodePath);
    }

    for (const [keyword, childValue] of Object.entries(schemaNode)) {
      if ((keyword === "properties" || keyword === "$defs") && childValue && typeof childValue === "object") {
        for (const [entryKey, entrySchema] of Object.entries(childValue)) {
          inspectNode(entrySchema, `${nodePath}.${keyword}.${entryKey}`);
        }
      } else {
        inspectNode(childValue, `${nodePath}.${keyword}`);
      }
    }
  }

  inspectNode(rootSchema, "$");
  const definedNames = Object.keys(rootSchema.$defs ?? {}).sort();
  const reachableNames = [...collectReachableDefinitionNames(rootSchema)].sort();
  assert.deepEqual(definedNames, reachableNames, "Projected schema contains unreachable $defs");
}

/** Verifies mutating a returned schema either throws (frozen) or never leaks into future calls. */
function assertSchemaImmutable(fetchSchema) {
  const firstSchema = fetchSchema();
  const baselineSnapshot = JSON.stringify(firstSchema);
  try {
    firstSchema.title = "MUTATED_TITLE";
    if (firstSchema.properties && typeof firstSchema.properties === "object") {
      firstSchema.properties.injected_property = { type: "string" };
    }
  } catch (caughtError) {
    assert.ok(caughtError instanceof TypeError);
  }
  const secondSchema = fetchSchema();
  assert.equal(JSON.stringify(secondSchema), baselineSnapshot);
}

/** Tests protocol ABI parity and normative constants (G-1). */
describe("G-1: Protocol ABI alignment and normative constants", () => {
  /** Verifies PROTOCOL_ABI_VERSION matches upstream protocol-types and verifyProtocolAbiVersion succeeds. */
  it("re-exports PROTOCOL_ABI_VERSION and accepts matching expected ABI version", () => {
    assert.equal(PROTOCOL_ABI_VERSION, EXPECTED_ABI_DIGEST);
    const result = verifyProtocolAbiVersion(PROTOCOL_ABI_VERSION);
    assert.deepEqual(result, { ok: true, value: undefined });
  });

  /** Verifies verifyProtocolAbiVersion rejects a mismatched ABI string with ABI_VERSION_MISMATCH. */
  it("rejects mismatched ABI version with ABI_VERSION_MISMATCH without throwing", () => {
    const mismatchedDigest = "0".repeat(64);
    const result = verifyProtocolAbiVersion(mismatchedDigest);
    assertNonReflectingError(result, "ABI_VERSION_MISMATCH", [mismatchedDigest]);
  });

  /** Verifies all normative constants in design.md §2.2.2 have exact exported values. */
  it("exports exact normative limit and default constants", () => {
    assert.equal(MEMORY_SCHEMA_VERSION, "1.0");
    assert.equal(MAX_MEMORY_PAYLOAD_BYTES, 4_194_304);
    assert.equal(MAX_RAW_LLM_OUTPUT_BYTES, 262_144);
    assert.equal(MAX_JSON_DEPTH, 32);
    assert.equal(MAX_STAGE2_ACTIONS_PER_ROLE, 64);
    assert.equal(MAX_STAFF_STAGES, 16);
    assert.equal(MAX_THEATERS_PER_POWER, 32);
    assert.equal(DEFAULT_MAX_INTEL_BANK_BYTES, 65_536);
    assert.equal(DEFAULT_MAX_INTEL_SIGHTINGS_BYTES, 32_768);
    assert.equal(DEFAULT_MAX_INTEL_ANALYTICAL_BYTES, 30_720);
    assert.equal(INTEL_BANK_FRAMING_RESERVE_BYTES, 2_048);
    assert.equal(DEFAULT_MAX_STRATEGIC_BANK_BYTES, 65_536);
    assert.equal(MIN_INTEL_SIGHTINGS_BYTES, 256);
    assert.equal(MIN_INTEL_ANALYTICAL_BYTES, 512);
    assert.equal(MIN_STRATEGIC_BANK_BYTES, 8_192);
    assert.equal(DEFAULT_MAX_SIGHTING_ENTRIES, 256);
    assert.equal(DEFAULT_MAX_ANALYTICAL_ENTRIES, 64);
    assert.equal(DEFAULT_MAX_STRATEGIC_ENTRIES, 64);
    assert.equal(DEFAULT_MAX_DIRECTIVE_HISTORY_ENTRIES, 8);
    assert.equal(DEFAULT_MAX_ENTRY_TEXT_BYTES, 1_024);
    assert.equal(DEFAULT_MAX_STAGE1_REPORT_BYTES, 4_096);
    assert.equal(DEFAULT_MAX_STAGE1_REPORTS_TOTAL_BYTES, 16_384);
    assert.equal(DEFAULT_MAX_PROMPT_TOKENS, 16_384);
    assert.equal(DEFAULT_RETRY_RESERVE_TOKENS, 512);
    assert.equal(DEFAULT_MAX_SIGHTING_STALENESS_TURNS, 12);
    assert.equal(DEFAULT_FRONTLINE_DISTANCE_HEXES, 3);
    assert.equal(MAX_PLAN_OBJECTIVES, 128);
    assert.equal(MAX_WAYPOINTS_PER_OBJECTIVE, 64);
    assert.equal(MAX_ASSIGNED_UNITS_PER_OBJECTIVE, 256);
    assert.equal(MAX_SHIPS_PER_FLEET, 128);
    assert.equal(MAX_PLAN_NOTES_BYTES, 2_048);
  });
});

/** Tests authoritative Draft 2020-12 role output schema registry (G-3, INV-2, INV-6). */
describe("G-3 / INV-2 / INV-6: getRoleOutputSchema", () => {
  /** Verifies all five valid (archetype, phase) combinations return pruned schemas that validate canonical outputs. */
  it("returns pruned authoritative Draft 2020-12 schemas for all five role phases", () => {
    const roleCases = [
      { archetype: "theater_branch_commander", phase: "report", sampleOutput: createTheaterStaffReport() },
      { archetype: "intelligence_office", phase: "strategic", sampleOutput: createIntelligenceOutput() },
      { archetype: "civilian_leadership", phase: "strategic", sampleOutput: createCivilianLeadershipOutput() },
      { archetype: "high_command", phase: "strategic", sampleOutput: createHighCommandOutput() },
      { archetype: "theater_branch_commander", phase: "operational", sampleOutput: createTheaterOperationalOutput() }
    ];

    for (const roleCase of roleCases) {
      const schemaResult = getRoleOutputSchema(roleCase.archetype, roleCase.phase);
      assert.equal(schemaResult.ok, true);
      const schema = schemaResult.value;
      assert.equal(schema.additionalProperties, false);

      const definedNames = Object.keys(schema.$defs ?? {}).sort();
      const reachableNames = [...collectReachableDefinitionNames(schema)].sort();
      assert.deepEqual(definedNames, reachableNames);

      if (roleCase.phase === "strategic") {
        assert.equal(Object.hasOwn(schema.$defs ?? {}, "NavalAirAction"), false);
      }
      if (roleCase.archetype === "intelligence_office") {
        assert.equal(Object.hasOwn(schema.properties ?? {}, "strategic_actions"), false);
        assert.equal(Object.hasOwn(schema.properties ?? {}, "actions"), false);
        assert.equal(Object.hasOwn(schema.properties ?? {}, "turn_actions"), false);
      }
      if (roleCase.archetype === "civilian_leadership") {
        assert.equal(Object.hasOwn(schema.$defs ?? {}, "GroundAction"), false);
      }
      if (roleCase.archetype === "high_command") {
        assert.equal(Object.hasOwn(schema.$defs ?? {}, "CampaignAction"), false);
      }

      assert.equal(validateAgainstJsonSchema(schema, roleCase.sampleOutput).ok, true);
    }
  });

  /** Verifies Stage 2 role schemas filter TurnAction variants strictly to default and custom swapped partitions. */
  it("filters Stage 2 TurnAction variants strictly to default and swapped custom partitions", () => {
    const civilianSchema = getRoleOutputSchema("civilian_leadership", "strategic");
    const highCommandSchema = getRoleOutputSchema("high_command", "strategic");
    assert.equal(civilianSchema.ok, true);
    assert.equal(highCommandSchema.ok, true);

    const tacticalActions = [
      { domain: "ground", action: { kind: "move_unit", unit_id: "uk_inf_1", path: [{ x: 4, y: 4 }] } },
      { domain: "ground", action: { kind: "attack_hex", attacker_id: "uk_inf_1", target_hex: { x: 5, y: 4 } } },
      { domain: "ground", action: { kind: "entrench_unit", unit_id: "uk_inf_1" } },
      { domain: "ground", action: { kind: "move_field_hq", command_node_id: "hq_west_1", target_hex: { x: 3, y: 4 } } }
    ];
    for (const tacticalAction of tacticalActions) {
      assertNonReflectingError(
        validateAgainstJsonSchema(
          civilianSchema.value,
          createCivilianLeadershipOutput({ strategic_actions: [tacticalAction] })
        ),
        "SCHEMA_VALIDATION_FAILED"
      );
      assertNonReflectingError(
        validateAgainstJsonSchema(
          highCommandSchema.value,
          createHighCommandOutput({ strategic_actions: [tacticalAction] })
        ),
        "SCHEMA_VALIDATION_FAILED"
      );
    }

    // Default cross-partition actions fail schema validation.
    assertNonReflectingError(
      validateAgainstJsonSchema(
        civilianSchema.value,
        createCivilianLeadershipOutput({
          strategic_actions: [{ domain: "economy", action: { kind: "reinforce_ground_unit", unit_id: "uk_arm_2" } }]
        })
      ),
      "SCHEMA_VALIDATION_FAILED"
    );
    assertNonReflectingError(
      validateAgainstJsonSchema(
        highCommandSchema.value,
        createHighCommandOutput({
          strategic_actions: [{ domain: "economy", action: { kind: "invest_research", tech_track_id: "armor", ic_spend: 10 } }]
        })
      ),
      "SCHEMA_VALIDATION_FAILED"
    );

    // Non-empty swapped custom partition accepts newly assigned actions and rejects revoked defaults.
    const swappedPartition = createSwappedStage2Partition();
    const swappedCivilian = getRoleOutputSchema("civilian_leadership", "strategic", swappedPartition);
    const swappedHighCommand = getRoleOutputSchema("high_command", "strategic", swappedPartition);
    assert.equal(swappedCivilian.ok, true);
    assert.equal(swappedHighCommand.ok, true);

    const reassignAction = {
      domain: "ground",
      action: { kind: "reassign_command", target: { kind: "ground_unit", id: "uk_inf_1" }, new_command_node_id: "theater_east" }
    };
    const declareWarAction = {
      domain: "campaign",
      action: { kind: "declare_war", target: { kind: "major", id: "germany" } }
    };
    assert.equal(
      validateAgainstJsonSchema(
        swappedCivilian.value,
        createCivilianLeadershipOutput({ strategic_actions: [reassignAction] })
      ).ok,
      true
    );
    assertNonReflectingError(
      validateAgainstJsonSchema(
        swappedCivilian.value,
        createCivilianLeadershipOutput({ strategic_actions: [declareWarAction] })
      ),
      "SCHEMA_VALIDATION_FAILED"
    );
    assert.equal(
      validateAgainstJsonSchema(
        swappedHighCommand.value,
        createHighCommandOutput({ strategic_actions: [declareWarAction] })
      ).ok,
      true
    );
    assertNonReflectingError(
      validateAgainstJsonSchema(
        swappedHighCommand.value,
        createHighCommandOutput({ strategic_actions: [reassignAction] })
      ),
      "SCHEMA_VALIDATION_FAILED"
    );
  });

  /** Verifies Cut 6 wrapper schemas enforce maxItems, maxLength, priority bounds, and nested additionalProperties: false. */
  it("enforces Cut 6 wrapper bounds for maxItems, maxLength, priority range, and nested closed objects", () => {
    const reportSchema = getRoleOutputSchema("theater_branch_commander", "report");
    const highCommandSchema = getRoleOutputSchema("high_command", "strategic");
    assert.equal(reportSchema.ok, true);
    assert.equal(highCommandSchema.ok, true);

    const wrapperViolations = [
      {
        schema: reportSchema.value,
        candidate: createTheaterStaffReport({
          recommended_priorities: Array.from({ length: 9 }, (_unused, index) => `item_${index}`)
        })
      },
      {
        schema: reportSchema.value,
        candidate: createTheaterStaffReport({
          frontline_assessment: "A".repeat(DEFAULT_MAX_ENTRY_TEXT_BYTES + 1)
        })
      },
      {
        schema: highCommandSchema.value,
        candidate: createHighCommandOutput({
          strategic_notes: [{ topic: "bad_low", priority: 0, summary: "Too low" }]
        })
      },
      {
        schema: highCommandSchema.value,
        candidate: createHighCommandOutput({
          strategic_notes: [{ topic: "bad_high", priority: 6, summary: "Too high" }]
        })
      },
      {
        schema: highCommandSchema.value,
        candidate: createHighCommandOutput({
          strategic_notes: [{ topic: "extra", priority: 3, summary: "ok", unexpected: true }]
        })
      }
    ];

    for (const violation of wrapperViolations) {
      assertNonReflectingError(
        validateAgainstJsonSchema(violation.schema, violation.candidate),
        "SCHEMA_VALIDATION_FAILED"
      );
    }
  });

  /** Verifies all seven incompatible (archetype, phase) combinations fail with INVALID_STAFF_STAGE. */
  it("rejects incompatible archetype and phase combinations with INVALID_STAFF_STAGE", () => {
    const incompatiblePairs = [
      ["theater_branch_commander", "strategic"],
      ["civilian_leadership", "report"],
      ["civilian_leadership", "operational"],
      ["intelligence_office", "report"],
      ["intelligence_office", "operational"],
      ["high_command", "report"],
      ["high_command", "operational"]
    ];

    for (const [archetype, phase] of incompatiblePairs) {
      assertNonReflectingError(getRoleOutputSchema(archetype, phase), "INVALID_STAFF_STAGE");
    }
  });

  /** Verifies custom partition validation rejects invalid partitions and emits maxItems 0 for empty strategic partitions. */
  it("rejects invalid partitions and emits maxItems 0 for empty custom strategic partitions", () => {
    const overlappingPartition = createDefaultStage2Partition();
    overlappingPartition.high_command.push("economy:invest_research");
    assertNonReflectingError(
      getRoleOutputSchema("high_command", "strategic", overlappingPartition),
      "INVALID_ACTION_PARTITION"
    );

    const emptyCivilianPartition = {
      civilian_leadership: [],
      high_command: [
        ...createDefaultStage2Partition().civilian_leadership,
        ...createDefaultStage2Partition().high_command
      ],
      intelligence_office: [],
      theater_branch_commander: []
    };
    const emptySchema = getRoleOutputSchema("civilian_leadership", "strategic", emptyCivilianPartition);
    assert.equal(emptySchema.ok, true);
    assert.deepEqual(emptySchema.value.properties.strategic_actions, { type: "array", maxItems: 0 });
    assert.equal(Object.hasOwn(emptySchema.value.$defs ?? {}, "TurnAction"), false);
    assert.equal(
      validateAgainstJsonSchema(emptySchema.value, createCivilianLeadershipOutput({ strategic_actions: [] })).ok,
      true
    );
    assertNonReflectingError(
      validateAgainstJsonSchema(emptySchema.value, createCivilianLeadershipOutput()),
      "SCHEMA_VALIDATION_FAILED"
    );
  });

  /** Verifies schemas returned by getRoleOutputSchema are deep-frozen or defensive-cloned. */
  it("preserves immutability of returned role output schemas", () => {
    assertSchemaImmutable(() => {
      const result = getRoleOutputSchema("high_command", "strategic");
      assert.equal(result.ok, true);
      return result.value;
    });
  });
});

/** Tests provider structured-output projection (G-3, INV-6). */
describe("G-3 / INV-6: projectProviderStructuredOutputSchema", () => {
  /** Verifies all five role schemas project strictly, preserve property sets, collapse enums, and validate outputs. */
  it("projects all five role schemas with preserved properties, collapsed enums, and output compatibility", () => {
    const roleCases = [
      { archetype: "theater_branch_commander", phase: "report", sampleOutput: createTheaterStaffReport() },
      { archetype: "intelligence_office", phase: "strategic", sampleOutput: createIntelligenceOutput() },
      { archetype: "civilian_leadership", phase: "strategic", sampleOutput: createCivilianLeadershipOutput() },
      { archetype: "high_command", phase: "strategic", sampleOutput: createHighCommandOutput() },
      { archetype: "theater_branch_commander", phase: "operational", sampleOutput: createTheaterOperationalOutput() }
    ];

    for (const roleCase of roleCases) {
      const localResult = getRoleOutputSchema(roleCase.archetype, roleCase.phase);
      assert.equal(localResult.ok, true);
      const projectedResult = projectProviderStructuredOutputSchema(localResult.value);
      assert.equal(projectedResult.ok, true);
      assertProviderProjectionInvariants(projectedResult.value);

      assert.deepEqual(
        Object.keys(projectedResult.value.properties).sort(),
        Object.keys(localResult.value.properties).sort()
      );
      assert.equal(validateAgainstJsonSchema(projectedResult.value, roleCase.sampleOutput).ok, true);

      if (roleCase.phase === "strategic") {
        assert.equal(Object.hasOwn(projectedResult.value.$defs ?? {}, "NavalAirAction"), false);
      }
      if (roleCase.phase === "report") {
        const statusSchema = projectedResult.value.properties.sector_status;
        assert.equal(statusSchema.type, "string");
        assert.deepEqual([...statusSchema.enum].sort(), [
          "advancing",
          "critical",
          "holding",
          "inactive",
          "pressured"
        ]);
      }
      if (roleCase.phase === "operational") {
        const explicitNullBundleOutput = createTheaterOperationalOutput({
          plan_bundle: { operational: null, air: null, naval: null },
          commander_summary: null
        });
        assert.equal(validateAgainstJsonSchema(projectedResult.value, explicitNullBundleOutput).ok, true);
        const postureSchema = projectedResult.value.$defs.OperationalPosture;
        const airDirectiveSchema = projectedResult.value.$defs.AirDirectiveKind;
        assert.deepEqual([...postureSchema.enum].sort(), ["balanced", "defensive", "hold", "offensive"]);
        assert.deepEqual([...airDirectiveSchema.enum].sort(), [
          "air_superiority",
          "close_air_support",
          "interdiction",
          "recon_naval_patrol",
          "stand_down",
          "strategic_bombing"
        ]);
      }
    }

    assertSchemaImmutable(() => {
      const localResult = getRoleOutputSchema("theater_branch_commander", "operational");
      assert.equal(localResult.ok, true);
      const projectedResult = projectProviderStructuredOutputSchema(localResult.value);
      assert.equal(projectedResult.ok, true);
      return projectedResult.value;
    });
  });

  /** Verifies $ref sibling stripping, optional-to-required-nullable conversion, and zero-action projection. */
  it("strips $ref siblings, converts optional fields to required nullables, and projects zero-action arrays", () => {
    const syntheticSchema = {
      type: "object",
      properties: {
        required_ref: { $ref: "#/$defs/Label", title: "SiblingTitle", description: "SiblingDesc" },
        optional_note: { type: "string", maxLength: 64 }
      },
      required: ["required_ref"],
      additionalProperties: false,
      $defs: {
        Label: { type: "string", minLength: 1 }
      }
    };
    const projectedSynthetic = projectProviderStructuredOutputSchema(syntheticSchema);
    assert.equal(projectedSynthetic.ok, true);
    assertProviderProjectionInvariants(projectedSynthetic.value);
    assert.deepEqual(projectedSynthetic.value.properties.required_ref, { $ref: "#/$defs/Label" });
    assert.equal(
      validateAgainstJsonSchema(projectedSynthetic.value, { required_ref: "ok", optional_note: null }).ok,
      true
    );

    const emptyCivilianPartition = {
      civilian_leadership: [],
      high_command: createDefaultStage2Partition().high_command,
      intelligence_office: [],
      theater_branch_commander: []
    };
    const localEmpty = getRoleOutputSchema("civilian_leadership", "strategic", emptyCivilianPartition);
    assert.equal(localEmpty.ok, true);
    const projectedEmpty = projectProviderStructuredOutputSchema(localEmpty.value);
    assert.equal(projectedEmpty.ok, true);
    assertProviderProjectionInvariants(projectedEmpty.value);
    assert.deepEqual(projectedEmpty.value.properties.strategic_actions, {
      type: "array",
      items: { type: "string" },
      description: "Must be an empty array []."
    });
  });

  /** Verifies unsupported Draft 2020-12 constructs fail closed with INVALID_CONFIGURATION. */
  it("fails closed with INVALID_CONFIGURATION on unprojectable schema constructs", () => {
    const unsupportedSchemas = [
      { allOf: [{ type: "object", properties: {} }] },
      { not: { type: "null" } },
      { if: { type: "string" }, then: { minLength: 1 } },
      { type: "object", additionalProperties: { type: "string" } },
      { type: "object", properties: {}, propertyNames: { type: "string" }, additionalProperties: false },
      { $ref: "https://example.com/external.schema.json" },
      { $ref: "#/$defs/MissingType" },
      {
        oneOf: [
          { type: "object", properties: { alpha: { type: "string" } }, required: ["alpha"], additionalProperties: false },
          { type: "object", properties: { beta: { type: "integer" } }, required: ["beta"], additionalProperties: false }
        ]
      }
    ];

    for (const unsupportedSchema of unsupportedSchemas) {
      assertNonReflectingError(
        projectProviderStructuredOutputSchema(unsupportedSchema),
        "INVALID_CONFIGURATION"
      );
    }
  });
});

/** Tests pure-TypeScript CSP-safe Draft 2020-12 schema validator (G-3, INV-2). */
describe("G-3 / INV-2: validateAgainstJsonSchema", () => {
  /** Verifies annotation keywords, RFC 6901 JSON Pointer unescaping, and core keyword rejections. */
  it("enforces annotations, RFC 6901 $ref unescaping, minLength/maxLength, minItems, enum, anyOf, and map values", () => {
    const schema = {
      $schema: "https://json-schema.org/draft/2020-12/schema",
      title: "EscapedRefEnvelope",
      description: "Verifies annotation keywords and escaped pointer segments.",
      default: { sector: "north" },
      type: "object",
      properties: {
        sector: { $ref: "#/$defs/sector~1north~0alpha" },
        note: { type: ["string", "null"], minLength: 2, maxLength: 6 },
        tags: { type: "array", minItems: 1, items: { type: "string", enum: ["a", "b"] } },
        mixed: { anyOf: [{ type: "integer" }, { type: "boolean" }] },
        counts: { type: "object", additionalProperties: { type: "integer", minimum: 0 } }
      },
      required: ["sector"],
      additionalProperties: false,
      $defs: { "sector/north~alpha": { type: "string", pattern: "^[a-z]+$" } }
    };

    assert.equal(
      validateAgainstJsonSchema(schema, {
        sector: "north",
        note: "ok",
        tags: ["a"],
        mixed: true,
        counts: { steel: 5 }
      }).ok,
      true
    );

    const invalidCandidates = [
      { sector: "NORTH_1" },
      { sector: "north", note: "x" },
      { sector: "north", note: "toolong" },
      { sector: "north", tags: [] },
      { sector: "north", tags: ["c"] },
      { sector: "north", mixed: "neither_int_nor_bool" },
      { sector: "north", counts: { steel: -1 } }
    ];
    for (const candidate of invalidCandidates) {
      assertNonReflectingError(
        validateAgainstJsonSchema(schema, candidate),
        "SCHEMA_VALIDATION_FAILED"
      );
    }
  });

  /** Verifies oneOf exact-1 semantics and canonical JSON equality for uniqueItems. */
  it("enforces oneOf exact-1 matching and canonical object equality for uniqueItems", () => {
    const overlappingOneOf = {
      oneOf: [
        { type: "integer", minimum: 0, maximum: 10 },
        { type: "integer", minimum: 5, maximum: 15 }
      ]
    };
    assert.equal(validateAgainstJsonSchema(overlappingOneOf, 3).ok, true);
    assertNonReflectingError(validateAgainstJsonSchema(overlappingOneOf, 7), "SCHEMA_VALIDATION_FAILED");
    assertNonReflectingError(validateAgainstJsonSchema(overlappingOneOf, 20), "SCHEMA_VALIDATION_FAILED");

    const uniqueItemsSchema = {
      type: "array",
      uniqueItems: true,
      items: {
        type: "object",
        properties: { x: { type: "integer" }, y: { type: "integer" } },
        required: ["x", "y"],
        additionalProperties: false
      }
    };
    assert.equal(validateAgainstJsonSchema(uniqueItemsSchema, [{ x: 1, y: 2 }, { x: 2, y: 1 }]).ok, true);
    assertNonReflectingError(
      validateAgainstJsonSchema(uniqueItemsSchema, [{ x: 1, y: 2 }, { y: 2, x: 1 }]),
      "SCHEMA_VALIDATION_FAILED"
    );
  });

  /** Verifies integer format bounds across uint8, uint16, uint32, int32, and int64 SafeI64. */
  it("enforces exact integer format bounds across uint8, uint16, uint32, int32, and int64", () => {
    const boundCases = [
      { format: "uint8", validValues: [0, 255], invalidValues: [-1, 256, 1.5] },
      { format: "uint16", validValues: [0, 65_535], invalidValues: [-1, 65_536, 2.25] },
      { format: "uint32", validValues: [0, 4_294_967_295], invalidValues: [-1, 4_294_967_296] },
      { format: "int32", validValues: [-2_147_483_648, 2_147_483_647], invalidValues: [-2_147_483_649, 2_147_483_648] },
      {
        format: "int64",
        validValues: [-9_007_199_254_740_991, 9_007_199_254_740_991],
        invalidValues: [-9_007_199_254_740_992, 9_007_199_254_740_992, Number.POSITIVE_INFINITY]
      }
    ];

    for (const boundCase of boundCases) {
      const schema = { type: "integer", format: boundCase.format };
      for (const validNumber of boundCase.validValues) {
        assert.equal(validateAgainstJsonSchema(schema, validNumber).ok, true);
      }
      for (const invalidNumber of boundCase.invalidValues) {
        assertNonReflectingError(validateAgainstJsonSchema(schema, invalidNumber), "SCHEMA_VALIDATION_FAILED");
      }
    }
  });

  /** Verifies exact MAX_JSON_DEPTH boundary acceptance, depth overflow rejection, and cyclic $ref protection. */
  it("accepts nesting at MAX_JSON_DEPTH, rejects MAX_JSON_DEPTH + 1, and guards cyclic $ref", () => {
    const recursiveSchema = {
      $ref: "#/$defs/Node",
      $defs: {
        Node: {
          type: "object",
          properties: { child: { $ref: "#/$defs/Node" } },
          additionalProperties: false
        }
      }
    };

    const buildNested = (objectLevels) => {
      let current = {};
      for (let level = 1; level < objectLevels; level += 1) {
        current = { child: current };
      }
      return current;
    };

    assert.equal(validateAgainstJsonSchema(recursiveSchema, buildNested(MAX_JSON_DEPTH)).ok, true);
    assertNonReflectingError(
      validateAgainstJsonSchema(recursiveSchema, buildNested(MAX_JSON_DEPTH + 1)),
      "SCHEMA_VALIDATION_FAILED"
    );

    const directCycleSchema = {
      $ref: "#/$defs/LoopA",
      $defs: { LoopA: { $ref: "#/$defs/LoopB" }, LoopB: { $ref: "#/$defs/LoopA" } }
    };
    const cycleResult = validateAgainstJsonSchema(directCycleSchema, {});
    assert.equal(cycleResult.ok, false);
    assert.ok(
      cycleResult.error.code === "INVALID_CONFIGURATION" ||
        cycleResult.error.code === "SCHEMA_VALIDATION_FAILED"
    );
  });

  /** Verifies prototype-polluting keys fail closed with identical non-reflecting diagnostics. */
  it("rejects __proto__, constructor, and prototype keys without interpolating key names or values", () => {
    const closedSchema = {
      type: "object",
      properties: { name: { type: "string" } },
      required: ["name"],
      additionalProperties: false
    };
    const mapSchema = { type: "object", additionalProperties: { type: "string" } };
    const secretCanary = "CANARY_PROTO_SECRET_441";
    const pollutingKeys = ["__proto__", "constructor", "prototype"];

    const closedErrors = [];
    const mapErrors = [];
    for (const forbiddenKey of pollutingKeys) {
      const closedResult = validateAgainstJsonSchema(
        closedSchema,
        JSON.parse(`{"name":"ok","${forbiddenKey}":"${secretCanary}"}`)
      );
      assertNonReflectingError(closedResult, "SCHEMA_VALIDATION_FAILED", [secretCanary], {
        forbiddenPathTokens: [forbiddenKey],
        forbiddenProseTokens: forbiddenKey === "__proto__" ? ["__proto__"] : []
      });
      closedErrors.push(JSON.stringify({ message: closedResult.error.message, details: closedResult.error.details }));

      const mapResult = validateAgainstJsonSchema(
        mapSchema,
        JSON.parse(`{"${forbiddenKey}":"${secretCanary}"}`)
      );
      assertNonReflectingError(mapResult, "SCHEMA_VALIDATION_FAILED", [secretCanary], {
        forbiddenPathTokens: [forbiddenKey],
        forbiddenProseTokens: forbiddenKey === "__proto__" ? ["__proto__"] : []
      });
      mapErrors.push(JSON.stringify({ message: mapResult.error.message, details: mapResult.error.details }));
    }

    assert.equal(closedErrors[0], closedErrors[1]);
    assert.equal(closedErrors[1], closedErrors[2]);
    assert.equal(mapErrors[0], mapErrors[1]);
    assert.equal(mapErrors[1], mapErrors[2]);
  });

  /** Verifies unsupported Draft 2020-12 keywords and unknown formats fail closed with INVALID_CONFIGURATION. */
  it("fails closed with INVALID_CONFIGURATION on unsupported keywords and unknown formats", () => {
    const invalidConfigs = [
      { allOf: [{ type: "string" }] },
      { not: { type: "string" } },
      { if: { type: "string" }, then: { minLength: 1 } },
      { type: "number", exclusiveMinimum: 0 },
      { type: "integer", multipleOf: 5 },
      { $ref: "https://example.com/remote.json" },
      { type: "string", format: "uuid" }
    ];

    for (const invalidSchema of invalidConfigs) {
      assertNonReflectingError(validateAgainstJsonSchema(invalidSchema, "sample"), "INVALID_CONFIGURATION");
    }
  });

  /** Verifies validation across runtime schemas and unit-tested protocol-types schemas (Allied and Axis fixtures). */
  it("validates fixtures against runtime and unit-tested @open-hex/protocol-types schemas", () => {
    const payloadText = JSON.stringify({ bank_kind: "intel" });
    const schemaCases = [
      {
        schemaFileName: "TurnAction.schema.json",
        validCandidate: createCivilianLeadershipOutput().strategic_actions[0],
        invalidCandidate: { domain: "economy", action: { kind: "develop_mine" } }
      },
      {
        schemaFileName: "TheaterPlanBundle.schema.json",
        validCandidate: createTheaterOperationalOutput().plan_bundle,
        invalidCandidate: { operational: null, air: null, naval: null, extra_field: true }
      },
      {
        schemaFileName: "MemoryEnvelope.schema.json",
        validCandidate: {
          memory_schema_version: MEMORY_SCHEMA_VERSION,
          side_id: "allies",
          major_power_id: "britain",
          turn_updated: 3,
          bank_kind: "intel",
          payload_utf8: payloadText,
          payload_digest: nodeSha256Hex(payloadText)
        },
        invalidCandidate: {
          memory_schema_version: MEMORY_SCHEMA_VERSION,
          side_id: "allies",
          major_power_id: "britain",
          turn_updated: 3,
          bank_kind: "intel",
          payload_utf8: payloadText,
          payload_digest: "NOT_HEX"
        }
      },
      { schemaFileName: "FowView.schema.json", validCandidate: createFowView(), invalidCandidate: { ...createFowView(), action_seq: 99 } },
      { schemaFileName: "FowView.schema.json", validCandidate: createAxisFowView(), invalidCandidate: { ...createAxisFowView(), action_seq: 1 } },
      { schemaFileName: "TheaterFowSlice.schema.json", validCandidate: createTheaterFowSlice(), invalidCandidate: { ...createTheaterFowSlice(), map_width: 20 } },
      { schemaFileName: "TheaterFowSlice.schema.json", validCandidate: createAxisTheaterFowSlice(), invalidCandidate: { ...createAxisTheaterFowSlice(), map_width: 20 } },
      { schemaFileName: "TurnEventLog.schema.json", validCandidate: createTurnEventLog(), invalidCandidate: { ...createTurnEventLog(), turn: -1 } },
      { schemaFileName: "TurnEventLog.schema.json", validCandidate: createAxisTurnEventLog(), invalidCandidate: { ...createAxisTurnEventLog(), turn: -1 } },
      { schemaFileName: "CombatReportLog.schema.json", validCandidate: createCombatReportLog(), invalidCandidate: { ...createCombatReportLog(), viewing_side: "BAD SIDE" } },
      { schemaFileName: "CombatReportLog.schema.json", validCandidate: createAxisCombatReportLog(), invalidCandidate: { ...createAxisCombatReportLog(), viewing_side: "BAD SIDE" } },
      { schemaFileName: "Stage2aDeltaSummary.schema.json", validCandidate: createStage2aDeltaSummary(), invalidCandidate: { ...createStage2aDeltaSummary(), material_deltas: { "BAD KEY": 1 } } },
      { schemaFileName: "RoleTopology.schema.json", validCandidate: createRoleTopology(), invalidCandidate: { staff_cycle: [], major_powers: {}, extra: 1 } }
    ];

    for (const schemaCase of schemaCases) {
      const schema = loadProtocolSchema(schemaCase.schemaFileName);
      assert.equal(validateAgainstJsonSchema(schema, schemaCase.validCandidate).ok, true);
      assertNonReflectingError(
        validateAgainstJsonSchema(schema, schemaCase.invalidCandidate),
        "SCHEMA_VALIDATION_FAILED"
      );
    }
  });
});

/** Tests Step 5.3 regressions for cyclic schemas, nullable projection, non-JSON const/enum, and open-schema bounds (G-3, INV-2, INV-6; CODE-002, CODE-009, CODE-010, CODE-026). */
describe("Step 5.3 regressions: Schema cycles, nullable projection, non-JSON const/enum, and open-schema bounds", () => {
  /** Verifies cyclic JS schema graphs and prototype-polluting const schemas fail closed with INVALID_CONFIGURATION. */
  it("rejects cyclic JS schemas and prototype-polluting const schemas with INVALID_CONFIGURATION without throwing (CODE-002)", () => {
    const cyclicAnyOf = {};
    cyclicAnyOf.anyOf = [cyclicAnyOf];

    const cyclicItems = { type: "array" };
    cyclicItems.items = cyclicItems;

    const cyclicTarget = {};
    cyclicTarget.self = cyclicTarget;
    const cyclicConst = { const: cyclicTarget };

    const cyclicDefinition = { type: "array" };
    cyclicDefinition.items = cyclicDefinition;
    const cyclicDefsSchema = {
      $ref: "#/$defs/CyclicLoop",
      $defs: { CyclicLoop: cyclicDefinition }
    };

    const pollutingConstSchema = JSON.parse("{\"const\":{\"__proto__\":{\"polluted\":true}}}");

    const invalidSchemas = [
      cyclicAnyOf,
      cyclicItems,
      cyclicConst,
      cyclicDefsSchema,
      pollutingConstSchema
    ];
    for (const invalidSchema of invalidSchemas) {
      assertNonReflectingError(
        validateAgainstJsonSchema(invalidSchema, {}),
        "INVALID_CONFIGURATION"
      );
      assertNonReflectingError(
        projectProviderStructuredOutputSchema(invalidSchema),
        "INVALID_CONFIGURATION"
      );
    }

    const validAcyclicSchema = {
      type: "object",
      properties: { label: { const: "active" } },
      required: ["label"],
      additionalProperties: false
    };
    assert.equal(validateAgainstJsonSchema(validAcyclicSchema, { label: "active" }).ok, true);
    assert.equal(projectProviderStructuredOutputSchema(validAcyclicSchema).ok, true);
  });

  /** Verifies provider projection preserves null acceptance and inner constraints on optional enums and nullable containers. */
  it("projects optional enums and nullable array or object containers while preserving null and inner constraints (CODE-009)", () => {
    const optionalEnumSchema = {
      type: "object",
      properties: { mode: { type: "string", enum: ["fast", "slow"] } },
      required: [],
      additionalProperties: false
    };
    const projectedEnum = projectProviderStructuredOutputSchema(optionalEnumSchema);
    assert.equal(projectedEnum.ok, true);
    assert.equal(validateAgainstJsonSchema(projectedEnum.value, { mode: "fast" }).ok, true);
    assert.equal(validateAgainstJsonSchema(projectedEnum.value, { mode: null }).ok, true);
    assertNonReflectingError(
      validateAgainstJsonSchema(projectedEnum.value, { mode: "unexpected" }),
      "SCHEMA_VALIDATION_FAILED"
    );

    const nullableArraySchema = { type: ["array", "null"], items: { type: "string" } };
    const projectedArray = projectProviderStructuredOutputSchema(nullableArraySchema);
    assert.equal(projectedArray.ok, true);
    assert.equal(validateAgainstJsonSchema(projectedArray.value, ["alpha"]).ok, true);
    assert.equal(validateAgainstJsonSchema(projectedArray.value, null).ok, true);
    assertNonReflectingError(
      validateAgainstJsonSchema(projectedArray.value, [42]),
      "SCHEMA_VALIDATION_FAILED"
    );

    const nullableObjectSchema = {
      type: ["object", "null"],
      properties: { name: { type: "string" } },
      required: ["name"],
      additionalProperties: false
    };
    const projectedObject = projectProviderStructuredOutputSchema(nullableObjectSchema);
    assert.equal(projectedObject.ok, true);
    assert.equal(validateAgainstJsonSchema(projectedObject.value, { name: "west" }).ok, true);
    assert.equal(validateAgainstJsonSchema(projectedObject.value, null).ok, true);
    assertNonReflectingError(
      validateAgainstJsonSchema(projectedObject.value, { name: "west", extra: true }),
      "SCHEMA_VALIDATION_FAILED"
    );
  });

  /** Verifies bare schema-valued additionalProperties without type object fails closed with INVALID_CONFIGURATION. */
  it("rejects bare schema-valued additionalProperties with INVALID_CONFIGURATION while projecting closed objects (CODE-009)", () => {
    assertNonReflectingError(
      projectProviderStructuredOutputSchema({ additionalProperties: { type: "string" } }),
      "INVALID_CONFIGURATION"
    );

    const closedObjectSchema = {
      type: "object",
      properties: { name: { type: "string" } },
      required: ["name"],
      additionalProperties: false
    };
    assert.equal(projectProviderStructuredOutputSchema(closedObjectSchema).ok, true);
  });

  /** Verifies NaN, Infinity, undefined, and objects with undefined properties fail const and enum validation. */
  it("rejects NaN, Infinity, undefined, and undefined-valued object properties against const and enum schemas (CODE-010)", () => {
    const invalidCases = [
      { schema: { const: null }, candidate: Number.NaN },
      { schema: { const: null }, candidate: Number.POSITIVE_INFINITY },
      { schema: { const: null }, candidate: undefined },
      { schema: { enum: [null, "alpha"] }, candidate: Number.NaN },
      { schema: { enum: [null, "alpha"] }, candidate: Number.POSITIVE_INFINITY },
      { schema: { enum: [null, "alpha"] }, candidate: undefined },
      { schema: { const: { count: 1 } }, candidate: { count: 1, extra: undefined } }
    ];
    for (const invalidCase of invalidCases) {
      assertNonReflectingError(
        validateAgainstJsonSchema(invalidCase.schema, invalidCase.candidate),
        "SCHEMA_VALIDATION_FAILED"
      );
    }

    assert.equal(validateAgainstJsonSchema({ const: null }, null).ok, true);
    assert.equal(validateAgainstJsonSchema({ enum: [null, "alpha"] }, "alpha").ok, true);
    assert.equal(validateAgainstJsonSchema({ const: { count: 1 } }, { count: 1 }).ok, true);
  });

  /** Verifies open schema enforces MAX_JSON_DEPTH and invalid non-numeric keyword bounds fail closed. */
  it("rejects over-deep candidates on open schema and non-numeric minimum keyword bounds (CODE-026)", () => {
    const buildNestedChain = (depthLevels) => {
      let currentNode = {};
      for (let level = 1; level < depthLevels; level += 1) {
        currentNode = { child: currentNode };
      }
      return currentNode;
    };

    assert.equal(validateAgainstJsonSchema({}, buildNestedChain(MAX_JSON_DEPTH)).ok, true);
    assertNonReflectingError(
      validateAgainstJsonSchema({}, buildNestedChain(MAX_JSON_DEPTH + 1)),
      "SCHEMA_VALIDATION_FAILED"
    );

    assertNonReflectingError(
      validateAgainstJsonSchema({ type: "integer", minimum: "bad" }, 5),
      "INVALID_CONFIGURATION"
    );
    assert.equal(validateAgainstJsonSchema({ type: "integer", minimum: 0 }, 5).ok, true);
  });
});

/** Tests Step 5.3 Iteration 2 regressions for deep schema projection bounds and untyped numeric NaN/Infinity validation (G-3, INV-2, INV-6; CODE-002, CODE-009). */
describe("Step 5.3 Iteration 2 regressions: Deep schema projection depth and non-finite numeric bounds", () => {
  /** Verifies deeply nested closed and optional object schemas project cleanly and deep const arrays never throw RangeError. */
  it("projects 16-level closed and 9-level optional object schemas cleanly and guards 31-level const arrays without throwing RangeError (CODE-002)", () => {
    /** Builds a closed object schema nested `levels` deep with optional or required `next` links. */
    const buildNestedObjectSchema = (levels, requireChild) => {
      let currentSchema = { type: "string" };
      for (let level = 0; level < levels; level += 1) {
        currentSchema = {
          type: "object",
          properties: { next: currentSchema },
          required: requireChild ? ["next"] : [],
          additionalProperties: false
        };
      }
      return currentSchema;
    };

    /** Wraps `1` inside `levels` nested single-element arrays. */
    const buildNestedSingleElementArrays = (levels) => {
      let currentValue = 1;
      for (let level = 0; level < levels; level += 1) {
        currentValue = [currentValue];
      }
      return currentValue;
    };

    const sixteenLevelClosed = projectProviderStructuredOutputSchema(
      buildNestedObjectSchema(16, true)
    );
    assert.equal(sixteenLevelClosed.ok, true);
    assertProviderProjectionInvariants(sixteenLevelClosed.value);

    const nineLevelOptional = projectProviderStructuredOutputSchema(
      buildNestedObjectSchema(9, false)
    );
    assert.equal(nineLevelOptional.ok, true);
    assertProviderProjectionInvariants(nineLevelOptional.value);

    const deepConstResult = projectProviderStructuredOutputSchema({
      const: buildNestedSingleElementArrays(31)
    });
    if (deepConstResult.ok) {
      assertProviderProjectionInvariants(deepConstResult.value);
    } else {
      assertNonReflectingError(deepConstResult, "INVALID_CONFIGURATION");
    }

    const shallowNeighbor = projectProviderStructuredOutputSchema(
      buildNestedObjectSchema(2, true)
    );
    assert.equal(shallowNeighbor.ok, true);
    assertProviderProjectionInvariants(shallowNeighbor.value);
  });

  /** Verifies untyped minimum/maximum numeric schemas reject NaN and Infinity while accepting finite numbers. */
  it("rejects NaN and Infinity on untyped minimum and maximum schemas with SCHEMA_VALIDATION_FAILED while accepting 5 (CODE-009)", () => {
    const nonFiniteCases = [
      { schema: { minimum: 0, maximum: 10 }, candidate: Number.NaN },
      { schema: { minimum: 0 }, candidate: Number.POSITIVE_INFINITY },
      { schema: { maximum: 10 }, candidate: Number.NEGATIVE_INFINITY }
    ];
    for (const nonFiniteCase of nonFiniteCases) {
      assertNonReflectingError(
        validateAgainstJsonSchema(nonFiniteCase.schema, nonFiniteCase.candidate),
        "SCHEMA_VALIDATION_FAILED"
      );
    }

    assert.equal(validateAgainstJsonSchema({ minimum: 0, maximum: 10 }, 5).ok, true);
  });
});

/** Tests Step 5.3 Iteration 3 regressions for non-finite nested numbers under open and unconstrained schemas (G-3, INV-2; CODE-003). */
describe("Step 5.3 Iteration 3 regressions: Nested non-finite numbers in open and unconstrained schemas (CODE-003)", () => {
  /** Verifies nested NaN and Infinity fail with SCHEMA_VALIDATION_FAILED and INVALID_NUMBER on open/unconstrained schemas while finite numbers pass. */
  it("rejects nested NaN and Infinity under open, untyped, array, and extra-property schemas with INVALID_NUMBER while accepting finite numbers (CODE-003)", () => {
    const nonFiniteCases = [
      {
        label: "open schema containing nested NaN",
        schema: {},
        candidate: { nested: Number.NaN }
      },
      {
        label: "unconstrained object schema containing nested positive Infinity",
        schema: { type: "object" },
        candidate: { nested: Number.POSITIVE_INFINITY }
      },
      {
        label: "unconstrained array schema containing NaN element",
        schema: { type: "array" },
        candidate: [Number.NaN]
      },
      {
        label: "open object schema containing negative Infinity in undeclared extra property",
        schema: { type: "object", properties: { known: { type: "string" } } },
        candidate: { known: "ok", extra: Number.NEGATIVE_INFINITY }
      }
    ];

    for (const nonFiniteCase of nonFiniteCases) {
      const validationResult = validateAgainstJsonSchema(
        nonFiniteCase.schema,
        nonFiniteCase.candidate
      );
      assertNonReflectingError(validationResult, "SCHEMA_VALIDATION_FAILED");
      assert.equal(
        validationResult.error.details.some((detail) => detail.code === "INVALID_NUMBER"),
        true,
        `Expected INVALID_NUMBER detail for ${nonFiniteCase.label}`
      );
    }

    const validNeighborResult = validateAgainstJsonSchema(
      { type: "object", properties: { known: { type: "string" } } },
      { known: "ok", extra: 42 }
    );
    assert.equal(validNeighborResult.ok, true);
  });
});
