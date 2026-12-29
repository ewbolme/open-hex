/**
 * Unit tests for dual-layer `IntelMemoryBank`, `StrategicMemoryBank`,
 * fallback standing directive synthesis, synchronous pure-TypeScript SHA-256,
 * and `MemoryEnvelope` sealing/unsealing (`design.md` §2.3.5; G-5, INV-1, INV-4, INV-5).
 */

import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  INTEL_BANK_FRAMING_RESERVE_BYTES,
  MAX_JSON_DEPTH,
  MAX_MEMORY_PAYLOAD_BYTES,
  MAX_THEATERS_PER_POWER,
  MEMORY_SCHEMA_VERSION,
  MIN_INTEL_ANALYTICAL_BYTES,
  MIN_INTEL_SIGHTINGS_BYTES,
  MIN_STRATEGIC_BANK_BYTES,
  applyIntelligenceAnalyticalUpdate,
  applyStrategicMemoryUpdate,
  computeSha256Hex,
  createEmptyIntelMemoryBank,
  createEmptyStrategicMemoryBank,
  sealMemoryEnvelope,
  syncIntelSightingsFromFowView,
  synthesizeFallbackStandingDirectives,
  unsealMemoryEnvelope,
  validateAgainstJsonSchema
} from "../dist/index.js";
import {
  assertNonReflectingError,
  createAxisFowView,
  createFowView,
  createIntelMemoryBank,
  createIntelligenceOutput,
  createRoleTopology,
  createStandingDirectivesSnapshot,
  createStrategicMemoryBank,
  loadProtocolSchema,
  nodeSha256Hex,
  utf8ByteLength
} from "./fixtures.js";

/** Builds a minimal single-anchor Allied `FowView` at `(1, 1)` for exact flat-top `odd-q` sighting tests. */
function createSingleAnchorFowView(turn, spottedOverrides = {}) {
  return createFowView({
    turn,
    hexes: [],
    friendly_command_nodes: {
      uk_high_command: { major_power_id: "britain", kind: { kind: "national_high_command" }, parent: null },
      theater_west: { major_power_id: "britain", kind: { kind: "theater_branch_command" }, parent: "uk_high_command" }
    },
    friendly_ground_units: {
      uk_anchor: {
        ...createFowView().friendly_ground_units.uk_inf_1,
        unit_id: "uk_anchor",
        location: { kind: "land_hex", coord: { x: 1, y: 1 } }
      }
    },
    friendly_port_ships: {},
    friendly_task_forces: {},
    friendly_air_wings: {},
    friendly_fixed_attachments: {},
    spotted_ground_units: {},
    spotted_port_ships: {},
    spotted_task_forces: {},
    spotted_air_wings: {},
    spotted_field_hqs: {},
    spotted_fixed_attachments: {},
    ...spottedOverrides
  });
}

/** Tests empty bank constructors and ID/turn validation (G-5). */
describe("G-5: createEmptyIntelMemoryBank and createEmptyStrategicMemoryBank", () => {
  /** Verifies valid empty banks initialize all metadata and turn stamps cleanly. */
  it("initializes zero-entry intel and strategic memory banks for valid scope and turn", () => {
    const intelResult = createEmptyIntelMemoryBank("allies", "britain", 1);
    assert.equal(intelResult.ok, true);
    assert.equal(intelResult.value.bank_kind, "intel");
    assert.equal(intelResult.value.side_id, "allies");
    assert.equal(intelResult.value.major_power_id, "britain");
    assert.equal(intelResult.value.last_updated_turn, 1);
    assert.equal(intelResult.value.last_sightings_sync_turn, 1);
    assert.equal(intelResult.value.analytical.last_analytical_turn, 1);
    assert.deepEqual(intelResult.value.sightings, []);

    const strategicResult = createEmptyStrategicMemoryBank("allies", "britain", 1);
    assert.equal(strategicResult.ok, true);
    assert.equal(strategicResult.value.bank_kind, "strategic");
    assert.equal(strategicResult.value.last_updated_turn, 1);
    assert.equal(strategicResult.value.active_standing_directives, null);
    assert.deepEqual(strategicResult.value.directive_history, []);
    assert.deepEqual(strategicResult.value.strategic_notes, []);
  });

  /** Verifies invalid IDs or non-uint32 turns fail closed with INVALID_CONFIGURATION. */
  it("rejects malformed IDs and non-uint32 turns with INVALID_CONFIGURATION", () => {
    const invalidInputs = [
      ["", "britain", 1],
      ["ALLIES", "britain", 1],
      ["allies", "bad power", 1],
      ["allies", "britain", -1],
      ["allies", "britain", 1.5],
      ["allies", "britain", Number.NaN],
      ["allies", "britain", 4_294_967_296]
    ];
    for (const [sideId, powerId, turn] of invalidInputs) {
      assertNonReflectingError(createEmptyIntelMemoryBank(sideId, powerId, turn), "INVALID_CONFIGURATION");
      assertNonReflectingError(createEmptyStrategicMemoryBank(sideId, powerId, turn), "INVALID_CONFIGURATION");
    }
  });
});

/** Tests Layer 1 sightings sync, flat-top odd-q priority scoring, staleness pruning, and disjointness (G-5, INV-4). */
describe("G-5 / INV-4: syncIntelSightingsFromFowView", () => {
  /** Verifies composite (entity_kind, entity_id) upserts and exact flat-top odd-q priority_score calculations. */
  it("upserts all five spotted entity kinds with exact flat-top odd-q priority_score calculations", () => {
    const baseBank = createIntelMemoryBank({
      last_updated_turn: 2,
      last_sightings_sync_turn: 2,
      sightings: [
        {
          entity_kind: "ground_unit",
          entity_id: "a_1",
          owner_nation: { kind: "major", id: "germany" },
          unit_type_id: "infantry_div",
          ship_count: null,
          last_seen_hex: { x: 2, y: 2 },
          first_seen_turn: 1,
          last_seen_turn: 2,
          strength_bps: 5000,
          entrenchment: 1,
          priority_score: 800
        }
      ]
    });

    // Anchor at (1,1): (2,2) is odd-q distance 1; (2,0) is odd-q distance 2.
    const controlledFow = createSingleAnchorFowView(14, {
      spotted_ground_units: {
        a_1: { unit_id: "a_1", unit_type_id: "infantry_div", owner_nation: { kind: "major", id: "germany" }, hex: { x: 2, y: 2 }, strength_bps: 5000, entrenchment: 2 },
        enemy_ne: { unit_id: "enemy_ne", unit_type_id: "infantry_div", owner_nation: { kind: "major", id: "germany" }, hex: { x: 2, y: 0 }, strength_bps: 5000, entrenchment: 0 }
      },
      spotted_air_wings: {
        a_1: { air_wing_id: "a_1", unit_type_id: "fighter_wing", owner_nation: { kind: "major", id: "germany" }, airfield_hex: { x: 2, y: 2 }, strength_bps: 6000 }
      },
      spotted_port_ships: {
        ger_port_dd: { ship_id: "ger_port_dd", unit_type_id: "destroyer", owner_nation: { kind: "major", id: "germany" }, port_hex: { x: 2, y: 2 }, hp_bps: 8400 }
      },
      spotted_task_forces: {
        ger_sea_tf: { task_force_id: "ger_sea_tf", owner_nation: { kind: "major", id: "germany" }, sea_hex: { x: 2, y: 2 }, ship_count: 3, ships: [] }
      },
      spotted_field_hqs: {
        ger_field_hq: { command_node_id: "ger_field_hq", major_power_id: "germany", hex: { x: 2, y: 2 } }
      }
    });

    const syncedResult = syncIntelSightingsFromFowView(baseBank, controlledFow);
    assert.equal(syncedResult.ok, true);
    assert.equal(syncedResult.value.last_sightings_sync_turn, 14);
    assert.deepEqual(syncedResult.value.analytical, baseBank.analytical);

    const byKey = new Map(syncedResult.value.sightings.map((entry) => [`${entry.entity_kind}:${entry.entity_id}`, entry]));
    assert.equal(byKey.get("ground_unit:a_1").first_seen_turn, 1);
    assert.equal(byKey.get("ground_unit:a_1").priority_score, 830);
    assert.equal(byKey.get("ground_unit:enemy_ne").priority_score, 810);
    assert.equal(byKey.get("air_wing:a_1").priority_score, 350 + 30 + 380);
    assert.deepEqual(byKey.get("field_hq:ger_field_hq").owner_nation, { kind: "major", id: "germany" });
    assert.equal(byKey.get("port_ship:ger_port_dd").strength_bps, 8400);
    assert.equal(byKey.get("port_ship:ger_port_dd").priority_score, 672);
    assert.equal(byKey.get("task_force:ger_sea_tf").ship_count, 3);
    assert.equal(byKey.get("task_force:ger_sea_tf").priority_score, 880);
  });

  /** Verifies exact age 12/13 staleness pruning, zero floor clamping, and deterministic 4-tuple tie-breaking sort. */
  it("enforces age 12 vs 13 staleness pruning, zero score floor, and deterministic 4-tuple tie-break ordering", () => {
    const seededBank = createIntelMemoryBank({
      last_updated_turn: 13,
      last_sightings_sync_turn: 13,
      sightings: [
        { entity_kind: "ground_unit", entity_id: "ger_stale_age_13", owner_nation: { kind: "major", id: "germany" }, unit_type_id: "infantry_div", ship_count: null, last_seen_hex: { x: 10, y: 10 }, first_seen_turn: 1, last_seen_turn: 1, strength_bps: 5000, entrenchment: 0, priority_score: 400 },
        { entity_kind: "ground_unit", entity_id: "ger_boundary_age_12", owner_nation: { kind: "major", id: "germany" }, unit_type_id: "infantry_div", ship_count: null, last_seen_hex: { x: 2, y: 2 }, first_seen_turn: 1, last_seen_turn: 2, strength_bps: 5000, entrenchment: 0, priority_score: 400 },
        { entity_kind: "port_ship", entity_id: "ger_clamp_zero", owner_nation: { kind: "major", id: "germany" }, unit_type_id: "destroyer", ship_count: null, last_seen_hex: { x: 25, y: 25 }, first_seen_turn: 2, last_seen_turn: 2, strength_bps: 0, entrenchment: null, priority_score: 100 },
        { entity_kind: "ground_unit", entity_id: "ger_tie_older", owner_nation: { kind: "major", id: "germany" }, unit_type_id: "infantry_div", ship_count: null, last_seen_hex: { x: 2, y: 2 }, first_seen_turn: 10, last_seen_turn: 13, strength_bps: 10_000, entrenchment: 0, priority_score: 800 }
      ]
    });

    const controlledFow = createSingleAnchorFowView(14, {
      spotted_ground_units: {
        ger_tie_newer: { unit_id: "ger_tie_newer", unit_type_id: "infantry_div", owner_nation: { kind: "major", id: "germany" }, hex: { x: 2, y: 2 }, strength_bps: 6500, entrenchment: 0 },
        a_1: { unit_id: "a_1", unit_type_id: "infantry_div", owner_nation: { kind: "major", id: "germany" }, hex: { x: 2, y: 2 }, strength_bps: 5000, entrenchment: 0 },
        "a-1": { unit_id: "a-1", unit_type_id: "infantry_div", owner_nation: { kind: "major", id: "germany" }, hex: { x: 2, y: 2 }, strength_bps: 5000, entrenchment: 0 }
      },
      spotted_field_hqs: {
        ger_field_hq: { command_node_id: "ger_field_hq", major_power_id: "germany", hex: { x: 2, y: 2 } }
      }
    });

    const syncedResult = syncIntelSightingsFromFowView(seededBank, controlledFow);
    assert.equal(syncedResult.ok, true);
    const byKey = new Map(syncedResult.value.sightings.map((entry) => [`${entry.entity_kind}:${entry.entity_id}`, entry]));

    assert.equal(byKey.has("ground_unit:ger_stale_age_13"), false);
    assert.equal(byKey.get("ground_unit:ger_boundary_age_12").priority_score, 410);
    assert.equal(byKey.get("port_ship:ger_clamp_zero").priority_score, 0);

    // Tied 845 entries order by last_seen_turn DESC: ger_tie_newer (turn 14) before ger_tie_older (turn 13).
    assert.deepEqual(
      syncedResult.value.sightings.filter((entry) => entry.priority_score === 845).map((entry) => entry.entity_id),
      ["ger_tie_newer", "ger_tie_older"]
    );
    // Tied 830 entries order by (entity_kind ASC, entity_id ASC): field_hq < ground_unit, and "a-1" (45) < "a_1" (95).
    assert.deepEqual(
      syncedResult.value.sightings
        .filter((entry) => entry.priority_score === 830)
        .map((entry) => `${entry.entity_kind}:${entry.entity_id}`),
      ["field_hq:ger_field_hq", "ground_unit:a-1", "ground_unit:a_1"]
    );
  });

  /** Verifies Layer 1 compaction bounds sightings strictly within maxIntelSightingsBytes without touching analytical. */
  it("compacts sightings strictly within maxIntelSightingsBytes while preserving analytical verbatim", () => {
    const baseBank = createIntelMemoryBank();
    const fowWithManyContacts = createFowView({ turn: 4 });
    for (let index = 0; index < 25; index += 1) {
      const unitId = `ger_div_${String(index).padStart(2, "0")}`;
      fowWithManyContacts.spotted_ground_units[unitId] = {
        unit_id: unitId,
        unit_type_id: "infantry_div",
        owner_nation: { kind: "major", id: "germany" },
        hex: { x: 10, y: 10 },
        strength_bps: 4000 + index * 100,
        entrenchment: 1
      };
    }

    const compactedResult = syncIntelSightingsFromFowView(baseBank, fowWithManyContacts, {
      maxIntelSightingsBytes: 1_024
    });
    assert.equal(compactedResult.ok, true);
    assert.ok(utf8ByteLength(JSON.stringify(compactedResult.value.sightings)) <= 1_024);
    assert.deepEqual(compactedResult.value.analytical, baseBank.analytical);
  });

  /** Verifies CINV-2 taint, clean Axis cross-faction mismatch, separated turn regressions, and sighting turn-range bounds fail closed. */
  it("rejects tainted views, clean Axis cross-faction views, regressive turns, and invalid sighting ranges", () => {
    const baseBank = createIntelMemoryBank({ last_updated_turn: 6, last_sightings_sync_turn: 4 });

    const taintedFow = { ...createFowView({ turn: 7 }), action_seq: 999 };
    assertNonReflectingError(
      syncIntelSightingsFromFowView(baseBank, taintedFow),
      "TAINTED_GROUND_TRUTH_FIELD",
      ["action_seq"]
    );
    assertNonReflectingError(
      syncIntelSightingsFromFowView(baseBank, createAxisFowView({ turn: 7 })),
      "CROSS_FACTION_ISOLATION_VIOLATION"
    );
    // fowView.turn = 5 is >= last_sightings_sync_turn (4) but < last_updated_turn (6) -> fail.
    assertNonReflectingError(
      syncIntelSightingsFromFowView(baseBank, createFowView({ turn: 5 })),
      "SCHEMA_VALIDATION_FAILED"
    );

    const badSightingRange = createIntelMemoryBank({ last_updated_turn: 3, last_sightings_sync_turn: 3 });
    badSightingRange.sightings[0].first_seen_turn = 3;
    badSightingRange.sightings[0].last_seen_turn = 2;
    assertNonReflectingError(
      syncIntelSightingsFromFowView(badSightingRange, createFowView({ turn: 4 })),
      "SCHEMA_VALIDATION_FAILED"
    );

    const futureSighting = createIntelMemoryBank({ last_updated_turn: 3, last_sightings_sync_turn: 3 });
    futureSighting.sightings[0].last_seen_turn = 5;
    assertNonReflectingError(
      syncIntelSightingsFromFowView(futureSighting, createFowView({ turn: 4 })),
      "SCHEMA_VALIDATION_FAILED"
    );
  });
});

/** Tests Layer 2 analytical updates, sightings immutability, and locked 5-step eviction cascade (G-5, INV-4). */
describe("G-5 / INV-4: applyIntelligenceAnalyticalUpdate", () => {
  /** Verifies locked eviction cascade order across Steps 1 through 5 without mutating sightings. */
  it("evicts analytical fields in locked Steps 1–5 priority order while leaving sightings untouched", () => {
    const baseBank = createIntelMemoryBank({ last_updated_turn: 2, last_sightings_sync_turn: 2 });
    const fullOutput = createIntelligenceOutput({
      turn: 3,
      strategic_intel_summary: "SUMMARY_KEEP_" + "Z".repeat(220),
      estimated_enemy_spare_resources: "RESOURCES_TRIM_" + "R".repeat(220),
      inferred_enemy_priorities: ["PRIO_0_" + "P".repeat(90), "PRIO_1_" + "P".repeat(90)],
      estimated_whereabouts: [
        { entity_label: "Low Conf", estimated_region: "North", estimated_hex: null, confidence: "low", rationale: "L".repeat(120) },
        { entity_label: "High Conf", estimated_region: "West", estimated_hex: { x: 8, y: 4 }, confidence: "high", rationale: "H".repeat(120) }
      ],
      sector_assessments: [
        { sector_id: "sector_a", threat_level: "low", strategic_importance: "low", assessment: "A".repeat(120) },
        { sector_id: "sector_z", threat_level: "low", strategic_importance: "low", assessment: "B".repeat(120) },
        { sector_id: "sector_crit", threat_level: "critical", strategic_importance: "critical", assessment: "C".repeat(120) }
      ],
      sector_briefs: [
        { theater_command_id: "theater_east", threat_summary: "EAST_BRIEF_" + "E".repeat(80), priority_targets: ["t1", "t2"], suspected_enemy_intent: "Screen" },
        { theater_command_id: "theater_west", threat_summary: "WEST_BRIEF_" + "W".repeat(80), priority_targets: ["t3", "t4"], suspected_enemy_intent: "Attack" }
      ]
    });

    // Step 1 cap (2,320 in [2,301, 2,400]): evicts trailing inferred_enemy_priorities[1] while keeping both whereabouts intact.
    const step1Cap = applyIntelligenceAnalyticalUpdate(baseBank, fullOutput, { maxIntelAnalyticalBytes: 2_320 });
    assert.equal(step1Cap.ok, true);
    assert.ok(utf8ByteLength(JSON.stringify(step1Cap.value.analytical)) <= 2_320);
    assert.deepEqual(step1Cap.value.analytical.inferred_enemy_priorities, [fullOutput.inferred_enemy_priorities[0]]);
    assert.equal(step1Cap.value.analytical.estimated_whereabouts.length, 2);

    // Step 2 cap (2,050 in [1,972, 2,201]): evicts Step 1 priorities and low-confidence whereabouts while retaining high-confidence whereabouts.
    const step2Cap = applyIntelligenceAnalyticalUpdate(baseBank, fullOutput, { maxIntelAnalyticalBytes: 2_050 });
    assert.equal(step2Cap.ok, true);
    assert.deepEqual(step2Cap.value.sightings, baseBank.sightings);
    assert.ok(utf8ByteLength(JSON.stringify(step2Cap.value.analytical)) <= 2_050);
    assert.equal(step2Cap.value.analytical.inferred_enemy_priorities.length, 0);
    assert.equal(step2Cap.value.analytical.estimated_whereabouts.some((entry) => entry.confidence === "high"), true);
    assert.equal(step2Cap.value.analytical.estimated_whereabouts.some((entry) => entry.confidence === "low"), false);

    // Step 3a tie-break cap (1,580 in [1,522, 1,732]): evicts sector_z before sector_a while keeping sector_a and sector_crit.
    const step3TieCap = applyIntelligenceAnalyticalUpdate(baseBank, fullOutput, { maxIntelAnalyticalBytes: 1_580 });
    assert.equal(step3TieCap.ok, true);
    assert.ok(utf8ByteLength(JSON.stringify(step3TieCap.value.analytical)) <= 1_580);
    assert.equal(step3TieCap.value.analytical.sector_assessments.some((entry) => entry.sector_id === "sector_z"), false);
    assert.equal(step3TieCap.value.analytical.sector_assessments.some((entry) => entry.sector_id === "sector_a"), true);
    assert.equal(step3TieCap.value.analytical.sector_assessments.some((entry) => entry.sector_id === "sector_crit"), true);

    // Step 3b cap (1,350 in [1,311, 1,521]): evicts both low assessments while retaining sector_crit and both sector_briefs.
    const step3CritCap = applyIntelligenceAnalyticalUpdate(baseBank, fullOutput, { maxIntelAnalyticalBytes: 1_350 });
    assert.equal(step3CritCap.ok, true);
    assert.ok(utf8ByteLength(JSON.stringify(step3CritCap.value.analytical)) <= 1_350);
    assert.equal(step3CritCap.value.analytical.sector_assessments.some((entry) => entry.sector_id === "sector_crit"), true);
    assert.equal(step3CritCap.value.analytical.sector_briefs.length, 2);

    // Step 4a trim cap (950 in [876, 972]): trims brief targets/text while retaining both briefs and untouched Step 5 scalars.
    const step4TrimCap = applyIntelligenceAnalyticalUpdate(baseBank, fullOutput, { maxIntelAnalyticalBytes: 950 });
    assert.equal(step4TrimCap.ok, true);
    assert.ok(utf8ByteLength(JSON.stringify(step4TrimCap.value.analytical)) <= 950);
    assert.equal(step4TrimCap.value.analytical.sector_briefs.length, 2);
    assert.ok(
      utf8ByteLength(JSON.stringify(step4TrimCap.value.analytical.sector_briefs)) <
        utf8ByteLength(JSON.stringify(fullOutput.sector_briefs))
    );
    assert.equal(step4TrimCap.value.analytical.estimated_enemy_spare_resources, fullOutput.estimated_enemy_spare_resources);
    assert.equal(step4TrimCap.value.analytical.strategic_intel_summary, fullOutput.strategic_intel_summary);

    // Step 4b drop cap (820 in [768, 875]): drops theater_west in reverse code-point order while keeping theater_east and Step 5 scalars.
    const step4DropCap = applyIntelligenceAnalyticalUpdate(baseBank, fullOutput, { maxIntelAnalyticalBytes: 820 });
    assert.equal(step4DropCap.ok, true);
    assert.ok(utf8ByteLength(JSON.stringify(step4DropCap.value.analytical)) <= 820);
    assert.deepEqual(
      step4DropCap.value.analytical.sector_briefs.map((entry) => entry.theater_command_id),
      ["theater_east"]
    );
    assert.equal(step4DropCap.value.analytical.estimated_enemy_spare_resources, fullOutput.estimated_enemy_spare_resources);
    assert.equal(step4DropCap.value.analytical.strategic_intel_summary, fullOutput.strategic_intel_summary);

    // Step 5 floor cap (512 < 661): truncates estimated_enemy_spare_resources first while keeping strategic_intel_summary intact.
    const step5Cap = applyIntelligenceAnalyticalUpdate(baseBank, fullOutput, {
      maxIntelAnalyticalBytes: MIN_INTEL_ANALYTICAL_BYTES
    });
    assert.equal(step5Cap.ok, true);
    assert.deepEqual(step5Cap.value.sightings, baseBank.sightings);
    assert.ok(utf8ByteLength(JSON.stringify(step5Cap.value.analytical)) <= MIN_INTEL_ANALYTICAL_BYTES);
    assert.equal(step5Cap.value.analytical.strategic_intel_summary, fullOutput.strategic_intel_summary);
    assert.ok(
      step5Cap.value.analytical.estimated_enemy_spare_resources.length <
        fullOutput.estimated_enemy_spare_resources.length
    );
  });

  /** Verifies Step 2 whereabouts eviction orders by confidence ascending then reverse array order. */
  it("evicts estimated_whereabouts by confidence ascending then reverse array order", () => {
    const baseBank = createIntelMemoryBank({ last_updated_turn: 2, last_sightings_sync_turn: 2 });
    const output = createIntelligenceOutput({
      turn: 3,
      strategic_intel_summary: "Summary",
      estimated_enemy_spare_resources: "Spare",
      inferred_enemy_priorities: [],
      estimated_whereabouts: [
        { entity_label: "high_unit", estimated_region: "West", estimated_hex: null, confidence: "high", rationale: "H".repeat(160) },
        { entity_label: "low_first", estimated_region: "North", estimated_hex: null, confidence: "low", rationale: "A".repeat(160) },
        { entity_label: "medium_unit", estimated_region: "Center", estimated_hex: null, confidence: "medium", rationale: "M".repeat(160) },
        { entity_label: "low_second", estimated_region: "South", estimated_hex: null, confidence: "low", rationale: "B".repeat(160) }
      ],
      sector_assessments: [],
      sector_briefs: []
    });

    // Exact serialized sizes: 4 items = 1,295 B; 3 = 1,023 B; 2 = 752 B; 1 = 475 B.
    const capSteps = [
      { maxBytes: 1_150, expectedLabels: ["high_unit", "low_first", "medium_unit"] },
      { maxBytes: 900, expectedLabels: ["high_unit", "medium_unit"] },
      { maxBytes: 600, expectedLabels: ["high_unit"] }
    ];
    for (const step of capSteps) {
      const result = applyIntelligenceAnalyticalUpdate(baseBank, output, {
        maxIntelAnalyticalBytes: step.maxBytes
      });
      assert.equal(result.ok, true);
      assert.ok(utf8ByteLength(JSON.stringify(result.value.analytical)) <= step.maxBytes);
      assert.deepEqual(
        result.value.analytical.estimated_whereabouts.map((entry) => entry.entity_label).sort(),
        step.expectedLabels
      );
    }
  });

  /** Verifies Step 3 sector_assessments eviction orders lexicographically by (threat_level, strategic_importance). */
  it("evicts sector_assessments lexicographically by (threat_level, strategic_importance) across off-diagonal pairs", () => {
    const baseBank = createIntelMemoryBank({ last_updated_turn: 2, last_sightings_sync_turn: 2 });
    const output = createIntelligenceOutput({
      turn: 3,
      strategic_intel_summary: "Summary",
      estimated_enemy_spare_resources: "Spare",
      inferred_enemy_priorities: [],
      estimated_whereabouts: [],
      sector_assessments: [
        { sector_id: "low_low", threat_level: "low", strategic_importance: "low", assessment: "A".repeat(180) },
        { sector_id: "low_crit", threat_level: "low", strategic_importance: "critical", assessment: "B".repeat(180) },
        { sector_id: "mod_low", threat_level: "moderate", strategic_importance: "low", assessment: "C".repeat(180) },
        { sector_id: "high_low", threat_level: "high", strategic_importance: "low", assessment: "D".repeat(180) }
      ],
      sector_briefs: []
    });

    // Exact serialized sizes: 4 items = 1,297 B; 3 = 1,027 B; 2 = 751 B; 1 = 476 B.
    const capSteps = [
      { maxBytes: 1_150, expectedIds: ["high_low", "low_crit", "mod_low"] },
      { maxBytes: 900, expectedIds: ["high_low", "mod_low"] },
      { maxBytes: 600, expectedIds: ["high_low"] }
    ];
    for (const step of capSteps) {
      const result = applyIntelligenceAnalyticalUpdate(baseBank, output, {
        maxIntelAnalyticalBytes: step.maxBytes
      });
      assert.equal(result.ok, true);
      assert.ok(utf8ByteLength(JSON.stringify(result.value.analytical)) <= step.maxBytes);
      assert.deepEqual(
        result.value.analytical.sector_assessments.map((entry) => entry.sector_id).sort(),
        step.expectedIds
      );
    }
  });

  /** Verifies multi-byte truncation, cross-faction, taint, regressive turns, and exact IntelMemoryBank framing boundary. */
  it("truncates multi-byte text safely, validates exact framing budget boundary, and rejects invalid analytical inputs", () => {
    const baseBank = createIntelMemoryBank({
      last_updated_turn: 4,
      last_sightings_sync_turn: 4,
      analytical: { ...createIntelMemoryBank().analytical, last_analytical_turn: 4 }
    });
    const emojiSummary = "⚔️".repeat(120);
    const exactBoundaryConfig = {
      maxEntryTextBytes: 35,
      maxIntelSightingsBytes: 1_024,
      maxIntelAnalyticalBytes: 1_024,
      maxIntelBankBytes: 1_024 + 1_024 + INTEL_BANK_FRAMING_RESERVE_BYTES
    };
    const truncated = applyIntelligenceAnalyticalUpdate(
      baseBank,
      createIntelligenceOutput({ turn: 4, strategic_intel_summary: emojiSummary }),
      exactBoundaryConfig
    );
    assert.equal(truncated.ok, true);
    assert.equal(truncated.value.analytical.strategic_intel_summary.isWellFormed(), true);
    assert.ok(utf8ByteLength(truncated.value.analytical.strategic_intel_summary) <= 35);

    // Off-by-one framing reserve overflow fails INVALID_CONFIGURATION.
    assertNonReflectingError(
      applyIntelligenceAnalyticalUpdate(baseBank, createIntelligenceOutput({ turn: 4 }), {
        ...exactBoundaryConfig,
        maxIntelBankBytes: exactBoundaryConfig.maxIntelBankBytes - 1
      }),
      "INVALID_CONFIGURATION"
    );

    // Separated-turn regression: output.turn (5) >= last_analytical_turn (4) but < last_updated_turn (6).
    const separatedTurnBank = createIntelMemoryBank({
      last_updated_turn: 6,
      last_sightings_sync_turn: 6,
      analytical: { ...createIntelMemoryBank().analytical, last_analytical_turn: 4 }
    });
    assertNonReflectingError(
      applyIntelligenceAnalyticalUpdate(separatedTurnBank, createIntelligenceOutput({ turn: 5 })),
      "SCHEMA_VALIDATION_FAILED"
    );

    const invalidCases = [
      { output: createIntelligenceOutput({ turn: 3 }), code: "SCHEMA_VALIDATION_FAILED" },
      { output: createIntelligenceOutput({ turn: 5, side_id: "axis", major_power_id: "germany" }), code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { output: { ...createIntelligenceOutput({ turn: 5 }), extra_canary_key: "CANARY_ANALYTICAL_55" }, code: "TAINTED_GROUND_TRUTH_FIELD", tokens: ["extra_canary_key", "CANARY_ANALYTICAL_55"] },
      { output: createIntelligenceOutput({ turn: 5, strategic_intel_summary: "bad\uD800surrogate" }), code: "INVALID_JSON" }
    ];
    for (const invalidCase of invalidCases) {
      assertNonReflectingError(
        applyIntelligenceAnalyticalUpdate(baseBank, invalidCase.output),
        invalidCase.code,
        invalidCase.tokens ?? []
      );
    }
  });
});

/** Tests StrategicMemoryBank updates, post-truncation note deduplication, mode-aware compaction, and fallback synthesis (G-5, INV-1, INV-5). */
describe("G-5 / INV-1 / INV-5: applyStrategicMemoryUpdate and synthesizeFallbackStandingDirectives", () => {
  /** Verifies topology reconciliation, post-truncation deterministic note IDs, and deterministic collision deduplication. */
  it("reconciles High Command directives, derives post-truncation note IDs, and deduplicates colliding IDs", () => {
    const topology = createRoleTopology();
    topology.major_powers.britain.command_tree.uk_high_command.children = ["theater_west", "theater_north"];
    delete topology.major_powers.britain.command_tree.theater_east;
    delete topology.major_powers.britain.roles.uk_east_cmd;
    topology.major_powers.britain.command_tree.theater_north = {
      kind: "theater_branch_command",
      parent: "uk_high_command",
      children: []
    };
    topology.major_powers.britain.roles.uk_north_cmd = {
      archetype: "theater_branch_commander",
      command_node_id: "theater_north"
    };

    const sharedPrefix = "Preserve northern convoy escort lanes across winter ";
    const updatedResult = applyStrategicMemoryUpdate(
      createStrategicMemoryBank(),
      {
        side_id: "allies",
        major_power_id: "britain",
        turn: 3,
        roleTopology: topology,
        highCommandDirectives: {
          national_intent: "Focus on western breakthrough while holding north.",
          theater_directives: []
        },
        strategicNotes: [
          // Both notes share identical post-truncation topic+summary -> collide on same id; priority 5 wins over priority 2.
          { author_archetype: "civilian_leadership", note: { topic: "convoy_policy", priority: 2, summary: `${sharedPrefix}variant_alpha` } },
          { author_archetype: "civilian_leadership", note: { topic: "convoy_policy", priority: 5, summary: `${sharedPrefix}variant_beta` } }
        ]
      },
      { maxEntryTextBytes: 48 }
    );

    assert.equal(updatedResult.ok, true);
    const bank = updatedResult.value;
    assert.equal(bank.directive_history.length, 2);
    assert.deepEqual(
      bank.active_standing_directives.theater_directives.map((entry) => entry.theater_command_id),
      ["theater_north", "theater_west"]
    );
    assert.equal(bank.active_standing_directives.theater_directives[0].posture_guidance, "defensive");
    assert.equal(bank.active_standing_directives.theater_directives[1].objectives_summary, "WEST_DIRECTIVE_CONTEST_RIVER");

    const convoyNotes = bank.strategic_notes.filter((entry) => entry.topic === "convoy_policy");
    assert.equal(convoyNotes.length, 1);
    assert.equal(convoyNotes[0].priority, 5);
    assert.ok(utf8ByteLength(convoyNotes[0].summary) <= 48);
    assert.equal(
      convoyNotes[0].id,
      `t3_civilian_leadership_${nodeSha256Hex(`${convoyNotes[0].topic}\0${convoyNotes[0].summary}`).slice(0, 12)}`
    );

    // Second turn-3 update colliding on the same derived ID retains the higher priority (5 over 1).
    const sameTurnCollision = applyStrategicMemoryUpdate(
      bank,
      {
        side_id: "allies",
        major_power_id: "britain",
        turn: 3,
        strategicNotes: [
          { author_archetype: "civilian_leadership", note: { topic: "convoy_policy", priority: 1, summary: `${sharedPrefix}variant_gamma` } }
        ]
      },
      { maxEntryTextBytes: 48 }
    );
    assert.equal(sameTurnCollision.ok, true);
    const dedupedNotes = sameTurnCollision.value.strategic_notes.filter((entry) => entry.topic === "convoy_policy");
    assert.equal(dedupedNotes.length, 1);
    assert.equal(dedupedNotes[0].priority, 5);
  });

  /** Verifies update-mode-aware compaction for notes-only, directives-only, and 32 worst-case 64-byte theater IDs at MIN_STRATEGIC_BANK_BYTES. */
  it("applies mode-aware compaction preserving untouched sections and terminates at MIN_STRATEGIC_BANK_BYTES with 32 64-byte theater IDs", () => {
    const baseBank = createStrategicMemoryBank();
    const manyNotes = Array.from({ length: 40 }, (_unused, index) => ({
      author_archetype: "civilian_leadership",
      note: { topic: `note_${String(index).padStart(2, "0")}`, priority: (index % 5) + 1, summary: `Summary ${index}: ` + "S".repeat(300) }
    }));

    // Notes-only update keeps directives/history verbatim and retains highest-priority notes sorted by (priority DESC, turn_recorded DESC, id ASC).
    const notesOnly = applyStrategicMemoryUpdate(
      baseBank,
      { side_id: "allies", major_power_id: "britain", turn: 3, strategicNotes: manyNotes },
      { maxStrategicBankBytes: MIN_STRATEGIC_BANK_BYTES }
    );
    assert.equal(notesOnly.ok, true);
    assert.ok(utf8ByteLength(JSON.stringify(notesOnly.value)) <= MIN_STRATEGIC_BANK_BYTES);
    assert.deepEqual(notesOnly.value.active_standing_directives, baseBank.active_standing_directives);
    assert.deepEqual(notesOnly.value.directive_history, baseBank.directive_history);
    assert.equal(notesOnly.value.strategic_notes[0].priority, 5);
    assert.ok(
      notesOnly.value.strategic_notes.filter((entry) => entry.priority === 5 && entry.turn_recorded === 3).length >= 2
    );
    for (let index = 1; index < notesOnly.value.strategic_notes.length; index += 1) {
      const previous = notesOnly.value.strategic_notes[index - 1];
      const current = notesOnly.value.strategic_notes[index];
      assert.ok(
        previous.priority > current.priority ||
          (previous.priority === current.priority && previous.turn_recorded > current.turn_recorded) ||
          (previous.priority === current.priority &&
            previous.turn_recorded === current.turn_recorded &&
            previous.id < current.id)
      );
    }

    // Directives-only update preserves strategic_notes while compacting directive_history and worst-case 64-byte theater IDs.
    const directivesOnly = applyStrategicMemoryUpdate(
      baseBank,
      {
        side_id: "allies",
        major_power_id: "britain",
        turn: 3,
        standingDirectives: createStandingDirectivesSnapshot({
          turn: 3,
          national_intent: "I".repeat(900),
          theater_directives: Array.from({ length: MAX_THEATERS_PER_POWER }, (_unused, index) => ({
            theater_command_id: `t_${"a".repeat(60)}${String(index).padStart(2, "0")}`,
            posture_guidance: "defensive",
            priority: 3,
            objectives_summary: "O".repeat(400),
            constraints: ["C".repeat(200)]
          }))
        })
      },
      { maxStrategicBankBytes: MIN_STRATEGIC_BANK_BYTES }
    );
    assert.equal(directivesOnly.ok, true);
    assert.ok(utf8ByteLength(JSON.stringify(directivesOnly.value)) <= MIN_STRATEGIC_BANK_BYTES);
    assert.deepEqual(directivesOnly.value.strategic_notes, baseBank.strategic_notes);
    assert.ok(directivesOnly.value.directive_history.length <= baseBank.directive_history.length);
    assert.equal(directivesOnly.value.active_standing_directives.theater_directives.length, MAX_THEATERS_PER_POWER);
    assert.equal(directivesOnly.value.active_standing_directives.theater_directives[0].posture_guidance, "defensive");
    assert.equal(directivesOnly.value.active_standing_directives.theater_directives[0].priority, 3);
  });

  /** Verifies combined-update and sealMemoryEnvelope compaction evict history and notes before truncating active objectives_summary. */
  it("evicts directive_history and strategic_notes before active objectives_summary on combined updates and sealing", () => {
    const directivesInput = createStandingDirectivesSnapshot({
      turn: 3,
      national_intent: "COMBINED_INTENT_KEEP",
      theater_directives: Array.from({ length: 16 }, (_unused, index) => ({
        theater_command_id: `theater_${String(index).padStart(2, "0")}`,
        posture_guidance: "balanced",
        priority: 4,
        objectives_summary: `OBJECTIVE_KEEP_${index}_` + "O".repeat(260),
        constraints: ["CONSTRAINT_DROP_" + "C".repeat(120)]
      }))
    });
    const combinedNotes = Array.from({ length: 10 }, (_unused, index) => ({
      author_archetype: "high_command",
      note: { topic: `note_${index}`, priority: 3, summary: "NOTE_DROP_" + "N".repeat(250) }
    }));

    // Full combined bank is 13,590 B; dropping history+notes leaves 8,900 B; trimming constraints leaves 6,692 B <= 8,192 B.
    const combined = applyStrategicMemoryUpdate(
      createStrategicMemoryBank(),
      {
        side_id: "allies",
        major_power_id: "britain",
        turn: 3,
        standingDirectives: directivesInput,
        strategicNotes: combinedNotes
      },
      { maxStrategicBankBytes: MIN_STRATEGIC_BANK_BYTES }
    );
    const inputConstraintsBytes = utf8ByteLength(
      JSON.stringify(directivesInput.theater_directives.map((entry) => entry.constraints))
    );
    assert.equal(combined.ok, true);
    assert.ok(utf8ByteLength(JSON.stringify(combined.value)) <= MIN_STRATEGIC_BANK_BYTES);
    assert.equal(combined.value.directive_history.length, 0);
    assert.equal(combined.value.strategic_notes.length, 0);
    assert.equal(combined.value.active_standing_directives.national_intent, "COMBINED_INTENT_KEEP");
    assert.ok(
      utf8ByteLength(
        JSON.stringify(
          combined.value.active_standing_directives.theater_directives.map((entry) => entry.constraints)
        )
      ) < inputConstraintsBytes
    );
    for (let index = 0; index < directivesInput.theater_directives.length; index += 1) {
      assert.equal(
        combined.value.active_standing_directives.theater_directives[index].objectives_summary,
        directivesInput.theater_directives[index].objectives_summary
      );
    }

    const uncompactedBank = createStrategicMemoryBank({
      last_updated_turn: 3,
      active_standing_directives: directivesInput,
      directive_history: [
        createStandingDirectivesSnapshot({ turn: 2, national_intent: "HISTORY_DROP_" + "H".repeat(600), theater_directives: [] })
      ],
      strategic_notes: combinedNotes.map((entry, index) => ({
        id: `t3_high_command_${String(index).padStart(12, "0")}`,
        turn_recorded: 3,
        author_archetype: "high_command",
        topic: entry.note.topic,
        priority: entry.note.priority,
        summary: entry.note.summary
      }))
    });
    const sealed = sealMemoryEnvelope(uncompactedBank, 3, { maxStrategicBankBytes: MIN_STRATEGIC_BANK_BYTES });
    assert.equal(sealed.ok, true);
    assert.ok(utf8ByteLength(sealed.value.payload_utf8) <= MIN_STRATEGIC_BANK_BYTES);
    const unsealed = unsealMemoryEnvelope(sealed.value, { side_id: "allies", major_power_id: "britain", bank_kind: "strategic" });
    assert.equal(unsealed.ok, true);
    assert.equal(unsealed.value.directive_history.length, 0);
    assert.equal(unsealed.value.strategic_notes.length, 0);
    assert.equal(unsealed.value.active_standing_directives.national_intent, "COMBINED_INTENT_KEEP");
    assert.ok(
      utf8ByteLength(
        JSON.stringify(
          unsealed.value.active_standing_directives.theater_directives.map((entry) => entry.constraints)
        )
      ) < inputConstraintsBytes
    );
    for (let index = 0; index < directivesInput.theater_directives.length; index += 1) {
      assert.equal(
        unsealed.value.active_standing_directives.theater_directives[index].objectives_summary,
        directivesInput.theater_directives[index].objectives_summary
      );
    }
  });

  /** Verifies mutual exclusivity, pre-existing theater caps, topology checks, scopes, and MemoryCompactionConfig floors. */
  it("enforces mutual exclusivity, pre-existing bounds, topology/scope parity, and compaction config floors", () => {
    const baseBank = createStrategicMemoryBank();
    const topology = createRoleTopology();
    const badTopology = createRoleTopology({ staff_cycle: [] });
    const axisSideTopology = createRoleTopology();
    axisSideTopology.major_powers.britain.side_id = "axis";

    const overflowingBank = createStrategicMemoryBank({
      active_standing_directives: createStandingDirectivesSnapshot({
        theater_directives: Array.from({ length: MAX_THEATERS_PER_POWER + 1 }, (_unused, index) => ({
          theater_command_id: `theater_${String(index).padStart(2, "0")}`,
          posture_guidance: "defensive",
          priority: 3,
          objectives_summary: "Hold",
          constraints: []
        }))
      })
    });
    const duplicateDirectiveBank = createStrategicMemoryBank({
      active_standing_directives: createStandingDirectivesSnapshot({
        theater_directives: [
          createStandingDirectivesSnapshot().theater_directives[0],
          createStandingDirectivesSnapshot().theater_directives[0]
        ]
      })
    });

    const invalidUpdateCases = [
      { bank: baseBank, update: { side_id: "allies", major_power_id: "britain", turn: 3, roleTopology: topology, standingDirectives: createStandingDirectivesSnapshot({ turn: 3 }), highCommandDirectives: { national_intent: "X", theater_directives: [] } }, code: "INVALID_CONFIGURATION" },
      { bank: baseBank, update: { side_id: "allies", major_power_id: "britain", turn: 3, highCommandDirectives: { national_intent: "X", theater_directives: [] } }, code: "INVALID_CONFIGURATION" },
      { bank: { ...baseBank, extra_canary: "CANARY_STRAT_88" }, update: { side_id: "allies", major_power_id: "britain", turn: 3 }, code: "TAINTED_GROUND_TRUTH_FIELD", tokens: ["extra_canary", "CANARY_STRAT_88"] },
      { bank: createStrategicMemoryBank({ directive_history: [createStandingDirectivesSnapshot({ side_id: "axis", major_power_id: "germany" })] }), update: { side_id: "allies", major_power_id: "britain", turn: 3 }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { bank: baseBank, update: { side_id: "allies", major_power_id: "britain", turn: 3, roleTopology: badTopology }, code: "INVALID_STAFF_STAGE" },
      { bank: baseBank, update: { side_id: "allies", major_power_id: "britain", turn: 3, roleTopology: axisSideTopology }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { bank: overflowingBank, update: { side_id: "allies", major_power_id: "britain", turn: 3 }, code: "SCHEMA_VALIDATION_FAILED" },
      { bank: duplicateDirectiveBank, update: { side_id: "allies", major_power_id: "britain", turn: 3 }, code: "SCHEMA_VALIDATION_FAILED" },
      { bank: baseBank, update: { side_id: "allies", major_power_id: "britain", turn: 1 }, code: "SCHEMA_VALIDATION_FAILED" },
      { bank: baseBank, update: { side_id: "allies", major_power_id: "britain", turn: 3, standingDirectives: createStandingDirectivesSnapshot({ side_id: "axis", major_power_id: "germany", turn: 3 }) }, code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { bank: baseBank, update: { side_id: "allies", major_power_id: "britain", turn: 3, standingDirectives: createStandingDirectivesSnapshot({ turn: 2 }) }, code: "SCHEMA_VALIDATION_FAILED" },
      { bank: baseBank, update: { side_id: "allies", major_power_id: "britain", turn: 3, roleTopology: topology, highCommandDirectives: { national_intent: "X", theater_directives: [{ theater_command_id: "fr_theater_south", posture_guidance: "hold", priority: 3, objectives_summary: "Hold", constraints: [] }] } }, code: "UNKNOWN_ROLE_OR_POWER" },
      { bank: baseBank, update: { side_id: "allies", major_power_id: "britain", turn: 3, roleTopology: topology, highCommandDirectives: { national_intent: "X", theater_directives: [createStandingDirectivesSnapshot().theater_directives[1], createStandingDirectivesSnapshot().theater_directives[1]] } }, code: "SCHEMA_VALIDATION_FAILED" },
      { bank: baseBank, update: { side_id: "allies", major_power_id: "britain", turn: 3, strategicNotes: [{ author_archetype: "high_command", note: { topic: "bad\uD800", priority: 3, summary: "ok" } }] }, code: "INVALID_JSON" }
    ];
    for (const testCase of invalidUpdateCases) {
      assertNonReflectingError(
        applyStrategicMemoryUpdate(testCase.bank, testCase.update),
        testCase.code,
        testCase.tokens ?? []
      );
    }

    const invalidCompactionConfigs = [
      { maxIntelSightingsBytes: MIN_INTEL_SIGHTINGS_BYTES - 1 },
      { maxIntelAnalyticalBytes: MIN_INTEL_ANALYTICAL_BYTES - 1 },
      { maxStrategicBankBytes: MIN_STRATEGIC_BANK_BYTES - 1 },
      { maxIntelBankBytes: 2_048, maxIntelSightingsBytes: 1_024, maxIntelAnalyticalBytes: 1_024 },
      { maxStrategicBankBytes: MAX_MEMORY_PAYLOAD_BYTES + 1 },
      { maxEntryTextBytes: -10 },
      { maxSightingEntries: 1.5 }
    ];
    for (const badConfig of invalidCompactionConfigs) {
      assertNonReflectingError(
        applyStrategicMemoryUpdate(baseBank, { side_id: "allies", major_power_id: "britain", turn: 3 }, badConfig),
        "INVALID_CONFIGURATION"
      );
    }
  });

  /** Verifies synthesizeFallbackStandingDirectives handles fallback templates, topology diff carry-forward, and fail-closed guards. */
  it("synthesizes fallback templates, reconciles carried-forward topology diffs, and rejects tainted or mismatched inputs", () => {
    const topology = createRoleTopology();
    const fowView = createFowView({ turn: 5 });

    const emptyBank = createStrategicMemoryBank({ active_standing_directives: null, directive_history: [], strategic_notes: [] });
    const synthesized = synthesizeFallbackStandingDirectives(emptyBank, fowView, topology, "britain", "high_command_timeout");
    assert.equal(synthesized.ok, true);
    assert.equal(synthesized.value.source, "fallback_synthesized");
    assert.equal(synthesized.value.fallback_reason, "high_command_timeout");
    assert.equal(
      synthesized.value.national_intent,
      "Maintain defensive posture and preserve force integrity under fallback policy."
    );
    assert.deepEqual(synthesized.value.theater_directives, [
      { theater_command_id: "theater_east", posture_guidance: "defensive", priority: 3, objectives_summary: "Hold current positions and defend assigned theater sector.", constraints: [] },
      { theater_command_id: "theater_west", posture_guidance: "defensive", priority: 3, objectives_summary: "Hold current positions and defend assigned theater sector.", constraints: [] }
    ]);

    // Carried-forward topology diff prunes theater_east and synthesizes default defensive for new theater_north.
    const diffTopology = createRoleTopology();
    diffTopology.major_powers.britain.command_tree.uk_high_command.children = ["theater_west", "theater_north"];
    delete diffTopology.major_powers.britain.command_tree.theater_east;
    delete diffTopology.major_powers.britain.roles.uk_east_cmd;
    diffTopology.major_powers.britain.command_tree.theater_north = { kind: "theater_branch_command", parent: "uk_high_command", children: [] };
    diffTopology.major_powers.britain.roles.uk_north_cmd = { archetype: "theater_branch_commander", command_node_id: "theater_north" };

    const carried = synthesizeFallbackStandingDirectives(createStrategicMemoryBank(), fowView, diffTopology, "britain", "provider_unavailable");
    assert.equal(carried.ok, true);
    assert.equal(carried.value.source, "carried_forward");
    assert.deepEqual(carried.value.theater_directives.map((entry) => entry.theater_command_id), ["theater_north", "theater_west"]);
    assert.equal(carried.value.theater_directives[0].posture_guidance, "defensive");
    assert.equal(carried.value.theater_directives[0].objectives_summary, "Hold current positions and defend assigned theater sector.");
    assert.equal(carried.value.theater_directives[1].objectives_summary, "WEST_DIRECTIVE_CONTEST_RIVER");

    const invalidFallbackCases = [
      { bank: emptyBank, view: { ...fowView, action_seq: 7 }, topology, reason: "timeout", code: "TAINTED_GROUND_TRUTH_FIELD" },
      { bank: emptyBank, view: fowView, topology: createRoleTopology({ staff_cycle: [] }), reason: "timeout", code: "INVALID_STAFF_STAGE" },
      { bank: createStrategicMemoryBank({ directive_history: [createStandingDirectivesSnapshot({ side_id: "axis", major_power_id: "germany" })] }), view: fowView, topology, reason: "timeout", code: "CROSS_FACTION_ISOLATION_VIOLATION" },
      { bank: emptyBank, view: fowView, topology, reason: "bad\uD800reason", code: "INVALID_JSON" }
    ];
    for (const testCase of invalidFallbackCases) {
      assertNonReflectingError(
        synthesizeFallbackStandingDirectives(testCase.bank, testCase.view, testCase.topology, "britain", testCase.reason),
        testCase.code
      );
    }
  });
});

/** Tests synchronous pure-TypeScript SHA-256 and MemoryEnvelope sealing/unsealing (G-5, INV-5). */
describe("G-5 / INV-5: computeSha256Hex, sealMemoryEnvelope, and unsealMemoryEnvelope", () => {
  /** Verifies FIPS 180-4 SHA-256 vectors, UTF-8 multi-byte parity with node:crypto, and lone-surrogate rejection. */
  it("matches FIPS 180-4 SHA-256 test vectors and node:crypto raw UTF-8 digests identically", () => {
    const vectors = [
      ["", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"],
      ["abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"],
      ["abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq", "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"],
      ["a".repeat(55), nodeSha256Hex("a".repeat(55))],
      ["a".repeat(56), nodeSha256Hex("a".repeat(56))],
      ["a".repeat(64), nodeSha256Hex("a".repeat(64))],
      ["日本語🚀⚔️—Ελλάδα", nodeSha256Hex("日本語🚀⚔️—Ελλάδα")]
    ];
    for (const [inputText, expectedHex] of vectors) {
      const result = computeSha256Hex(inputText);
      assert.equal(result.ok, true);
      assert.equal(result.value, expectedHex);
    }
    assertNonReflectingError(computeSha256Hex("invalid\uD800surrogate"), "INVALID_JSON");
  });

  /** Verifies sealMemoryEnvelope and unsealMemoryEnvelope round-trip cleanly with raw-byte SHA-256 and schema parity. */
  it("seals and unseals both intel and strategic memory banks with schema-valid SHA-256 envelopes", () => {
    const envelopeSchema = loadProtocolSchema("MemoryEnvelope.schema.json");
    const intelBank = createIntelMemoryBank();
    const strategicBank = createStrategicMemoryBank();

    const sealedIntel = sealMemoryEnvelope(intelBank, 3);
    assert.equal(sealedIntel.ok, true);
    assert.equal(sealedIntel.value.memory_schema_version, MEMORY_SCHEMA_VERSION);
    assert.equal(sealedIntel.value.payload_digest, nodeSha256Hex(sealedIntel.value.payload_utf8));
    assert.equal(validateAgainstJsonSchema(envelopeSchema, sealedIntel.value).ok, true);

    const unsealedIntel = unsealMemoryEnvelope(sealedIntel.value, {
      side_id: "allies",
      major_power_id: "britain",
      bank_kind: "intel",
      maxTurn: 3
    });
    assert.equal(unsealedIntel.ok, true);
    assert.equal(unsealedIntel.value.last_updated_turn, 3);
    assert.deepEqual(unsealedIntel.value.sightings, intelBank.sightings);

    const sealedStrategic = sealMemoryEnvelope(strategicBank, 4);
    assert.equal(sealedStrategic.ok, true);
    assert.equal(validateAgainstJsonSchema(envelopeSchema, sealedStrategic.value).ok, true);
    const unsealedStrategic = unsealMemoryEnvelope(sealedStrategic.value, {
      side_id: "allies",
      major_power_id: "britain",
      bank_kind: "strategic",
      maxTurn: 4
    });
    assert.equal(unsealedStrategic.ok, true);
    assert.equal(unsealedStrategic.value.last_updated_turn, 4);
  });

  /** Verifies sealMemoryEnvelope pre-seal turn-ordering, nested-scope, allowlist, and disjoint-layer compaction rules. */
  it("enforces pre-seal turn-ordering, nested scope, allowlist, and disjoint intel-layer compaction", () => {
    const invertedSighting = createIntelMemoryBank();
    invertedSighting.sightings[0].first_seen_turn = 5;
    invertedSighting.sightings[0].last_seen_turn = 2;

    const invalidSealCases = [
      { bank: createIntelMemoryBank({ last_updated_turn: 2, last_sightings_sync_turn: 3 }), turn: 3, code: "SCHEMA_VALIDATION_FAILED" },
      { bank: createIntelMemoryBank({ last_updated_turn: 2, analytical: { ...createIntelMemoryBank().analytical, last_analytical_turn: 3 } }), turn: 3, code: "SCHEMA_VALIDATION_FAILED" },
      { bank: invertedSighting, turn: 5, code: "SCHEMA_VALIDATION_FAILED" },
      { bank: createStrategicMemoryBank({ last_updated_turn: 2, active_standing_directives: createStandingDirectivesSnapshot({ turn: 3 }) }), turn: 3, code: "SCHEMA_VALIDATION_FAILED" },
      { bank: createStrategicMemoryBank({ last_updated_turn: 2, directive_history: [createStandingDirectivesSnapshot({ turn: 4 })] }), turn: 4, code: "SCHEMA_VALIDATION_FAILED" },
      { bank: createStrategicMemoryBank({ last_updated_turn: 2, strategic_notes: [{ ...createStrategicMemoryBank().strategic_notes[0], turn_recorded: 4 }] }), turn: 4, code: "SCHEMA_VALIDATION_FAILED" },
      { bank: createStrategicMemoryBank({ active_standing_directives: createStandingDirectivesSnapshot({ side_id: "axis", major_power_id: "germany" }) }), turn: 3, code: "MEMORY_SCOPE_MISMATCH" },
      { bank: { ...createIntelMemoryBank(), hidden_secret: "CANARY_SEAL_SECRET_902" }, turn: 3, code: "TAINTED_GROUND_TRUTH_FIELD", tokens: ["hidden_secret", "CANARY_SEAL_SECRET_902"] },
      { bank: createIntelMemoryBank({ last_updated_turn: 5 }), turn: 4, code: "SCHEMA_VALIDATION_FAILED" }
    ];
    for (const sealCase of invalidSealCases) {
      assertNonReflectingError(sealMemoryEnvelope(sealCase.bank, sealCase.turn), sealCase.code, sealCase.tokens ?? []);
    }

    const intelWithLongAnalytical = createIntelMemoryBank();
    intelWithLongAnalytical.analytical.strategic_intel_summary = "Z".repeat(2_000);
    const sealedCompacted = sealMemoryEnvelope(intelWithLongAnalytical, 3, {
      maxIntelSightingsBytes: 4_096,
      maxIntelAnalyticalBytes: 600,
      maxIntelBankBytes: 4_096 + 600 + INTEL_BANK_FRAMING_RESERVE_BYTES
    });
    assert.equal(sealedCompacted.ok, true);
    const unsealedCompacted = unsealMemoryEnvelope(sealedCompacted.value, {
      side_id: "allies",
      major_power_id: "britain",
      bank_kind: "intel"
    });
    assert.equal(unsealedCompacted.ok, true);
    assert.deepEqual(unsealedCompacted.value.sightings, intelWithLongAnalytical.sightings);
    assert.ok(utf8ByteLength(JSON.stringify(unsealedCompacted.value.analytical)) <= 600);
  });

  /** Verifies unsealMemoryEnvelope Steps 1–4 fail-closed order prior to digest checking. */
  it("enforces unsealMemoryEnvelope Steps 1–4 (version, schema, scope/maxTurn, well-formedness/size) before digest verification", () => {
    const validScope = { side_id: "allies", major_power_id: "britain", bank_kind: "intel", maxTurn: 3 };
    const sealed = sealMemoryEnvelope(createIntelMemoryBank(), 3);
    assert.equal(sealed.ok, true);
    const envelope = sealed.value;

    const preDigestCases = [
      { candidate: null, scope: validScope, code: "SCHEMA_VALIDATION_FAILED" },
      { candidate: { memory_schema_version: 1 }, scope: validScope, code: "SCHEMA_VALIDATION_FAILED" },
      { candidate: { ...envelope, memory_schema_version: "2.0", payload_utf8: "{bad", payload_digest: "0".repeat(64) }, scope: validScope, code: "INCOMPATIBLE_MEMORY_SCHEMA_VERSION" },
      { candidate: { ...envelope, unexpected_key: true }, scope: validScope, code: "SCHEMA_VALIDATION_FAILED", tokens: ["unexpected_key"] },
      { candidate: envelope, scope: { ...validScope, maxTurn: -1 }, code: "INVALID_CONFIGURATION" },
      { candidate: { ...envelope, turn_updated: 4, payload_digest: "0".repeat(64) }, scope: validScope, code: "MEMORY_SCOPE_MISMATCH" },
      { candidate: { ...envelope, side_id: "axis", payload_digest: "0".repeat(64) }, scope: validScope, code: "MEMORY_SCOPE_MISMATCH" },
      { candidate: { ...envelope, major_power_id: "france", payload_digest: "0".repeat(64) }, scope: validScope, code: "MEMORY_SCOPE_MISMATCH" },
      { candidate: { ...envelope, bank_kind: "strategic", payload_digest: "0".repeat(64) }, scope: validScope, code: "MEMORY_SCOPE_MISMATCH" },
      { candidate: { ...envelope, payload_utf8: "bad\uD800text", payload_digest: "0".repeat(64) }, scope: validScope, code: "INVALID_JSON" },
      { candidate: { ...envelope, payload_utf8: "A".repeat(MAX_MEMORY_PAYLOAD_BYTES + 1), payload_digest: "0".repeat(64) }, scope: validScope, code: "MEMORY_PAYLOAD_TOO_LARGE" }
    ];
    for (const testCase of preDigestCases) {
      assertNonReflectingError(
        unsealMemoryEnvelope(testCase.candidate, testCase.scope),
        testCase.code,
        testCase.tokens ?? []
      );
    }
  });

  /** Verifies unsealMemoryEnvelope Steps 5–6 (raw-byte SHA-256 before JSON.parse, inner schema/depth/turn/scope parity). */
  it("enforces unsealMemoryEnvelope Steps 5–6 (SHA-256 before JSON.parse, inner turn, depth, and nested scope parity)", () => {
    const intelScope = { side_id: "allies", major_power_id: "britain", bank_kind: "intel", maxTurn: 3 };
    const strategicScope = { side_id: "allies", major_power_id: "britain", bank_kind: "strategic", maxTurn: 3 };
    const buildSigned = (payloadText, bankKind = "intel") => ({
      memory_schema_version: MEMORY_SCHEMA_VERSION,
      side_id: "allies",
      major_power_id: "britain",
      turn_updated: 3,
      bank_kind: bankKind,
      payload_utf8: payloadText,
      payload_digest: nodeSha256Hex(payloadText)
    });

    // Step 5: mismatched digest on unparseable JSON MUST return MEMORY_DIGEST_MISMATCH before JSON.parse.
    assertNonReflectingError(
      unsealMemoryEnvelope(
        { ...buildSigned("{not-valid-json"), payload_digest: "0".repeat(64) },
        intelScope
      ),
      "MEMORY_DIGEST_MISMATCH"
    );

    const deeplyNestedPayload = `${"{\"a\":".repeat(MAX_JSON_DEPTH + 4)}1${"}".repeat(MAX_JSON_DEPTH + 4)}`;
    const step6Cases = [
      { envelope: buildSigned("{not-valid-json"), scope: intelScope, code: "INVALID_JSON" },
      { envelope: buildSigned(deeplyNestedPayload), scope: intelScope, code: "SCHEMA_VALIDATION_FAILED" },
      { envelope: buildSigned(JSON.stringify(createIntelMemoryBank({ last_updated_turn: 3, last_sightings_sync_turn: 4 }))), scope: intelScope, code: "SCHEMA_VALIDATION_FAILED" },
      { envelope: buildSigned(JSON.stringify(createIntelMemoryBank({ last_updated_turn: 2 }))), scope: intelScope, code: "MEMORY_SCOPE_MISMATCH" },
      { envelope: buildSigned(JSON.stringify(createIntelMemoryBank({ last_updated_turn: 3, major_power_id: "france" }))), scope: intelScope, code: "MEMORY_SCOPE_MISMATCH" },
      {
        envelope: buildSigned(
          JSON.stringify(
            createStrategicMemoryBank({
              last_updated_turn: 3,
              active_standing_directives: createStandingDirectivesSnapshot({ side_id: "axis", major_power_id: "germany" })
            })
          ),
          "strategic"
        ),
        scope: strategicScope,
        code: "MEMORY_SCOPE_MISMATCH"
      }
    ];
    for (const stepCase of step6Cases) {
      assertNonReflectingError(unsealMemoryEnvelope(stepCase.envelope, stepCase.scope), stepCase.code);
    }
  });
});

/** Tests Step 5.3 regressions for null memory containers, escaped surrogates, fallback guards, strategic compaction, and bank_kind isolation (G-5, INV-1, INV-4, INV-5; CODE-003, CODE-005, CODE-008, CODE-011, CODE-027). */
describe("Step 5.3 regressions: Null containers, escaped surrogates, fallback guards, strategic compaction, and bank_kind isolation", () => {
  /** Verifies null memory bank containers return structured errors instead of throwing TypeError. */
  it("returns structured errors without throwing TypeError on null memory bank containers (CODE-003)", () => {
    const fowView = createFowView({ turn: 3 });
    const intelligenceOutput = createIntelligenceOutput({ turn: 3 });
    const strategicUpdate = { side_id: "allies", major_power_id: "britain", turn: 3 };

    const nullContainerResults = [
      applyIntelligenceAnalyticalUpdate(createIntelMemoryBank({ analytical: null }), intelligenceOutput),
      syncIntelSightingsFromFowView(createIntelMemoryBank({ sightings: null }), fowView),
      applyStrategicMemoryUpdate(createStrategicMemoryBank({ directive_history: [null] }), strategicUpdate)
    ];
    for (const result of nullContainerResults) {
      assert.equal(result.ok, false);
      assert.equal(typeof result.error.code, "string");
      assert.ok(result.error.message.length > 0);
    }

    assert.equal(applyIntelligenceAnalyticalUpdate(createIntelMemoryBank(), intelligenceOutput).ok, true);
    assert.equal(syncIntelSightingsFromFowView(createIntelMemoryBank(), fowView).ok, true);
    assert.equal(applyStrategicMemoryUpdate(createStrategicMemoryBank(), strategicUpdate).ok, true);
  });

  /** Verifies unsealMemoryEnvelope rejects JSON-escaped lone surrogates in signed payloads while unsealing valid Unicode escapes. */
  it("rejects validly signed MemoryEnvelope payloads containing JSON-escaped lone surrogates while accepting valid escapes (CODE-005)", () => {
    const intelScope = { side_id: "allies", major_power_id: "britain", bank_kind: "intel", maxTurn: 3 };
    const templateBank = createIntelMemoryBank({
      last_updated_turn: 3,
      analytical: { ...createIntelMemoryBank().analytical, strategic_intel_summary: "SURROGATE_SLOT" }
    });
    const buildSignedEnvelope = (payloadText) => ({
      memory_schema_version: MEMORY_SCHEMA_VERSION,
      side_id: "allies",
      major_power_id: "britain",
      turn_updated: 3,
      bank_kind: "intel",
      payload_utf8: payloadText,
      payload_digest: nodeSha256Hex(payloadText)
    });

    const loneSurrogatePayload = JSON.stringify(templateBank).replace("SURROGATE_SLOT", "\\ud800");
    assertNonReflectingError(
      unsealMemoryEnvelope(buildSignedEnvelope(loneSurrogatePayload), intelScope),
      "INVALID_JSON"
    );

    const validUnicodePayload = JSON.stringify(templateBank).replace("SURROGATE_SLOT", "\\u00e9");
    const validResult = unsealMemoryEnvelope(buildSignedEnvelope(validUnicodePayload), intelScope);
    assert.equal(validResult.ok, true);
    assert.equal(validResult.value.analytical.strategic_intel_summary, "\u00e9");
  });

  /** Verifies synthesizeFallbackStandingDirectives enforces diplomacy side alignment, surrogate checks, and theater uniqueness. */
  it("rejects opposing-side or missing diplomacy power, lone surrogates, and duplicate theaters in synthesizeFallbackStandingDirectives (CODE-008)", () => {
    const topology = createRoleTopology();
    const buildFranceOnlyAlliedFow = (excludeBritain) => {
      const view = createFowView({ turn: 5 });
      view.active_power = "france";
      if (excludeBritain) {
        delete view.diplomacy.major_powers.britain;
      } else {
        view.diplomacy.major_powers.britain.side_id = "axis";
        view.diplomacy.major_powers.britain.morale_bps = null;
        view.diplomacy.major_powers.britain.mobilization_bps = null;
      }
      delete view.diplomacy.minor_nations.belgium;
      view.diplomacy.pending_decisions = { fr_mobilize: "france" };
      view.economy = {
        stockpiles: { france: view.economy.stockpiles.france },
        unlocked_tech_tier: { france: view.economy.unlocked_tech_tier.france },
        tech_progress_ic: { france: view.economy.tech_progress_ic.france },
        production_queue: { france: [] },
        convoy_interdiction_bps: { atlantic_north: 1200 }
      };
      view.hexes = [];
      view.friendly_command_nodes = {
        fr_high_command: view.friendly_command_nodes.fr_high_command,
        fr_theater_south: view.friendly_command_nodes.fr_theater_south
      };
      view.friendly_ground_units = { fr_inf_1: view.friendly_ground_units.fr_inf_1 };
      view.friendly_port_ships = {};
      view.friendly_task_forces = {};
      view.friendly_air_wings = {};
      view.friendly_fixed_attachments = {};
      return view;
    };

    const duplicatedDirective = createStandingDirectivesSnapshot().theater_directives[0];
    const invalidFallbackCases = [
      {
        bank: createStrategicMemoryBank(),
        fowView: buildFranceOnlyAlliedFow(false),
        expectedCode: "CROSS_FACTION_ISOLATION_VIOLATION"
      },
      {
        bank: createStrategicMemoryBank(),
        fowView: buildFranceOnlyAlliedFow(true),
        expectedCode: "CROSS_FACTION_ISOLATION_VIOLATION"
      },
      {
        bank: createStrategicMemoryBank({
          active_standing_directives: createStandingDirectivesSnapshot({
            national_intent: "Unpaired\uD800surrogate"
          })
        }),
        fowView: createFowView({ turn: 5 }),
        expectedCode: "INVALID_JSON"
      },
      {
        bank: createStrategicMemoryBank({
          active_standing_directives: createStandingDirectivesSnapshot({
            theater_directives: [duplicatedDirective, duplicatedDirective]
          })
        }),
        fowView: createFowView({ turn: 5 }),
        expectedCode: "SCHEMA_VALIDATION_FAILED"
      }
    ];

    for (const fallbackCase of invalidFallbackCases) {
      assertNonReflectingError(
        synthesizeFallbackStandingDirectives(
          fallbackCase.bank,
          fallbackCase.fowView,
          topology,
          "britain",
          "high_command_timeout"
        ),
        fallbackCase.expectedCode
      );
    }

    assert.equal(
      synthesizeFallbackStandingDirectives(
        createStrategicMemoryBank(),
        createFowView({ turn: 5 }),
        topology,
        "britain",
        "high_command_timeout"
      ).ok,
      true
    );
  });

  /** Verifies applyStrategicMemoryUpdate truncates synthesized default directives and trims history when active is null. */
  it("truncates synthesized default theater directives to maxEntryTextBytes and trims oversized directive_history when active is null (CODE-011)", () => {
    const emptyActiveBank = createStrategicMemoryBank({
      active_standing_directives: null,
      directive_history: [
        createStandingDirectivesSnapshot({ turn: 1, national_intent: "HISTORY_TURN_1" }),
        createStandingDirectivesSnapshot({ turn: 1, national_intent: "HISTORY_TURN_1B" }),
        createStandingDirectivesSnapshot({ turn: 2, national_intent: "HISTORY_TURN_2" }),
        createStandingDirectivesSnapshot({ turn: 2, national_intent: "HISTORY_TURN_2B" })
      ],
      strategic_notes: []
    });

    const truncatedDefaults = applyStrategicMemoryUpdate(
      emptyActiveBank,
      {
        side_id: "allies",
        major_power_id: "britain",
        turn: 3,
        roleTopology: createRoleTopology(),
        highCommandDirectives: { national_intent: "Hold all fronts.", theater_directives: [] }
      },
      { maxEntryTextBytes: 40, maxDirectiveHistoryEntries: 2 }
    );
    assert.equal(truncatedDefaults.ok, true);
    assert.equal(truncatedDefaults.value.active_standing_directives.theater_directives.length, 2);
    for (const directive of truncatedDefaults.value.active_standing_directives.theater_directives) {
      assert.ok(utf8ByteLength(directive.objectives_summary) <= 40);
      assert.equal(directive.objectives_summary.isWellFormed(), true);
    }
    assert.ok(truncatedDefaults.value.directive_history.length <= 2);

    const defaultCapResult = applyStrategicMemoryUpdate(emptyActiveBank, {
      side_id: "allies",
      major_power_id: "britain",
      turn: 3,
      roleTopology: createRoleTopology(),
      highCommandDirectives: { national_intent: "Hold all fronts.", theater_directives: [] }
    });
    assert.equal(defaultCapResult.ok, true);
    assert.equal(
      defaultCapResult.value.active_standing_directives.theater_directives[0].objectives_summary,
      "Hold current positions and defend assigned theater sector."
    );
  });

  /** Verifies sealMemoryEnvelope enforces StrategicMemoryBank entry counts, text caps, and priority-sorted note eviction. */
  it("enforces entry counts, text byte limits, and priority-sorted note eviction when sealing StrategicMemoryBank (CODE-011)", () => {
    const strategicScope = { side_id: "allies", major_power_id: "britain", bank_kind: "strategic", maxTurn: 3 };
    const oversizedBank = createStrategicMemoryBank({
      last_updated_turn: 3,
      active_standing_directives: createStandingDirectivesSnapshot({
        turn: 3,
        national_intent: "N".repeat(120)
      }),
      directive_history: [
        createStandingDirectivesSnapshot({ turn: 1, national_intent: "HIST_1" }),
        createStandingDirectivesSnapshot({ turn: 1, national_intent: "HIST_2" }),
        createStandingDirectivesSnapshot({ turn: 2, national_intent: "HIST_3" }),
        createStandingDirectivesSnapshot({ turn: 2, national_intent: "HIST_4" })
      ],
      strategic_notes: [
        {
          id: "t2_high_command_000000000001",
          turn_recorded: 2,
          author_archetype: "high_command",
          topic: "low_priority_first",
          priority: 1,
          summary: "L".repeat(120)
        },
        {
          id: "t2_high_command_000000000002",
          turn_recorded: 2,
          author_archetype: "high_command",
          topic: "medium_priority_middle",
          priority: 2,
          summary: "M".repeat(120)
        },
        {
          id: "t2_high_command_000000000003",
          turn_recorded: 2,
          author_archetype: "high_command",
          topic: "high_priority_last",
          priority: 5,
          summary: "H".repeat(120)
        }
      ]
    });

    const sealedCapped = sealMemoryEnvelope(oversizedBank, 3, {
      maxStrategicEntries: 1,
      maxDirectiveHistoryEntries: 2,
      maxEntryTextBytes: 48
    });
    assert.equal(sealedCapped.ok, true);
    const unsealedCapped = unsealMemoryEnvelope(sealedCapped.value, strategicScope);
    assert.equal(unsealedCapped.ok, true);
    assert.equal(unsealedCapped.value.directive_history.length, 2);
    assert.equal(unsealedCapped.value.strategic_notes.length, 1);
    assert.equal(unsealedCapped.value.strategic_notes[0].topic, "high_priority_last");
    assert.ok(utf8ByteLength(unsealedCapped.value.strategic_notes[0].summary) <= 48);
    assert.ok(utf8ByteLength(unsealedCapped.value.active_standing_directives.national_intent) <= 48);

    const bytePressureBank = createStrategicMemoryBank({
      last_updated_turn: 3,
      strategic_notes: Array.from({ length: 40 }, (_unused, index) => ({
        id: `t3_high_command_${String(index).padStart(12, "0")}`,
        turn_recorded: 3,
        author_archetype: "high_command",
        topic: index === 0 ? "low_priority_index_zero" : index === 39 ? "high_priority_trailing" : `mid_note_${index}`,
        priority: index === 0 ? 1 : index === 39 ? 5 : 3,
        summary: "S".repeat(300)
      }))
    });
    const sealedPressure = sealMemoryEnvelope(bytePressureBank, 3, {
      maxStrategicBankBytes: MIN_STRATEGIC_BANK_BYTES
    });
    assert.equal(sealedPressure.ok, true);
    const unsealedPressure = unsealMemoryEnvelope(sealedPressure.value, strategicScope);
    assert.equal(unsealedPressure.ok, true);
    assert.equal(
      unsealedPressure.value.strategic_notes.some((entry) => entry.topic === "high_priority_trailing"),
      true
    );
    assert.equal(
      unsealedPressure.value.strategic_notes.some((entry) => entry.topic === "low_priority_index_zero"),
      false
    );
  });

  /** Verifies mismatched bank_kind fails closed across intel and strategic memory APIs while matching kinds pass. */
  it("rejects mismatched bank_kind across intel and strategic memory functions while accepting matching kinds (CODE-027)", () => {
    const fowView = createFowView({ turn: 3 });
    const intelligenceOutput = createIntelligenceOutput({ turn: 3 });
    const topology = createRoleTopology();
    const strategicUpdate = { side_id: "allies", major_power_id: "britain", turn: 3 };

    const mismatchedKindResults = [
      syncIntelSightingsFromFowView(createIntelMemoryBank({ bank_kind: "strategic" }), fowView),
      applyIntelligenceAnalyticalUpdate(createIntelMemoryBank({ bank_kind: "strategic" }), intelligenceOutput),
      applyStrategicMemoryUpdate(createStrategicMemoryBank({ bank_kind: "intel" }), strategicUpdate),
      synthesizeFallbackStandingDirectives(
        createStrategicMemoryBank({ bank_kind: "intel" }),
        fowView,
        topology,
        "britain",
        "timeout"
      )
    ];

    for (const result of mismatchedKindResults) {
      assert.equal(result.ok, false);
      assert.ok(
        result.error.code === "CROSS_FACTION_ISOLATION_VIOLATION" ||
          result.error.code === "MEMORY_SCOPE_MISMATCH",
        `Unexpected error code ${result.error.code}`
      );
      assertNonReflectingError(result, result.error.code);
    }

    assert.equal(syncIntelSightingsFromFowView(createIntelMemoryBank(), fowView).ok, true);
    assert.equal(applyIntelligenceAnalyticalUpdate(createIntelMemoryBank(), intelligenceOutput).ok, true);
    assert.equal(applyStrategicMemoryUpdate(createStrategicMemoryBank(), strategicUpdate).ok, true);
    assert.equal(
      synthesizeFallbackStandingDirectives(createStrategicMemoryBank(), fowView, topology, "britain", "timeout").ok,
      true
    );
  });
});

/** Tests Step 5.3 Iteration 2 regressions for malformed primitive narrative/ID fields and empty strategicNotes compaction semantics (G-5, INV-1, INV-4, INV-5; CODE-003, CODE-007). */
describe("Step 5.3 Iteration 2 regressions: Malformed memory primitives and empty strategicNotes update modes", () => {
  /** Verifies null, undefined, and numeric values in required narrative/ID memory fields return structured errors without throwing TypeError or emitting NaN. */
  it("returns structured errors without TypeError or NaN scores on null, undefined, or numeric required memory fields (CODE-003)", () => {
    const fowView = createFowView({ turn: 3 });
    const topology = createRoleTopology();
    const firstBrief = createIntelligenceOutput().sector_briefs[0];
    const firstSighting = createIntelMemoryBank().sightings[0];

    const malformedCases = [
      {
        label: "null strategic_intel_summary",
        invoke: () =>
          applyIntelligenceAnalyticalUpdate(
            createIntelMemoryBank(),
            createIntelligenceOutput({ turn: 3, strategic_intel_summary: null })
          )
      },
      {
        label: "numeric sector_briefs threat_summary",
        invoke: () =>
          applyIntelligenceAnalyticalUpdate(
            createIntelMemoryBank(),
            createIntelligenceOutput({
              turn: 3,
              sector_briefs: [{ ...firstBrief, threat_summary: 42 }]
            })
          )
      },
      {
        label: "null standingDirectives national_intent",
        invoke: () =>
          applyStrategicMemoryUpdate(createStrategicMemoryBank(), {
            side_id: "allies",
            major_power_id: "britain",
            turn: 3,
            standingDirectives: createStandingDirectivesSnapshot({
              turn: 3,
              national_intent: null
            })
          })
      },
      {
        label: "undefined highCommandDirectives national_intent",
        invoke: () =>
          applyStrategicMemoryUpdate(createStrategicMemoryBank(), {
            side_id: "allies",
            major_power_id: "britain",
            turn: 3,
            roleTopology: topology,
            highCommandDirectives: {
              national_intent: undefined,
              theater_directives: []
            }
          })
      },
      {
        label: "null directive_history theater_directives",
        invoke: () =>
          applyStrategicMemoryUpdate(
            createStrategicMemoryBank({
              directive_history: [
                createStandingDirectivesSnapshot({ turn: 1, theater_directives: null })
              ]
            }),
            { side_id: "allies", major_power_id: "britain", turn: 3 }
          )
      },
      {
        label: "null sighting entity_kind",
        invoke: () =>
          syncIntelSightingsFromFowView(
            createIntelMemoryBank({
              sightings: [{ ...firstSighting, entity_kind: null }]
            }),
            fowView
          )
      }
    ];

    for (const malformedCase of malformedCases) {
      const outcome = malformedCase.invoke();
      assert.equal(outcome.ok, false, `Expected structured failure for ${malformedCase.label}`);
      assert.equal(typeof outcome.error.code, "string");
      assert.ok(outcome.error.message.length > 0);
    }

    const validAnalytical = applyIntelligenceAnalyticalUpdate(
      createIntelMemoryBank(),
      createIntelligenceOutput({ turn: 3 })
    );
    const validStrategic = applyStrategicMemoryUpdate(createStrategicMemoryBank(), {
      side_id: "allies",
      major_power_id: "britain",
      turn: 3,
      standingDirectives: createStandingDirectivesSnapshot({ turn: 3 })
    });
    const validSightings = syncIntelSightingsFromFowView(createIntelMemoryBank(), fowView);
    assert.equal(validAnalytical.ok, true);
    assert.equal(validStrategic.ok, true);
    assert.equal(validSightings.ok, true);
    assert.equal(
      validSightings.value.sightings.every((entry) => Number.isFinite(entry.priority_score)),
      true
    );
  });

  /** Verifies notes-only updates with empty strategicNotes evict strategic_notes before directive_history under a tight byte cap. */
  it("evicts strategic_notes before directive_history on notes-only updates with empty strategicNotes under byte cap (CODE-007)", () => {
    const denseNotesBank = createStrategicMemoryBank({
      directive_history: [
        createStandingDirectivesSnapshot({ turn: 1, national_intent: "KEEP_HISTORY_TURN_1" }),
        createStandingDirectivesSnapshot({ turn: 2, national_intent: "KEEP_HISTORY_TURN_2" })
      ],
      strategic_notes: Array.from({ length: 30 }, (_unused, index) => ({
        id: `t2_high_command_${String(index).padStart(12, "0")}`,
        turn_recorded: 2,
        author_archetype: "high_command",
        topic: `note_topic_${String(index).padStart(2, "0")}`,
        priority: (index % 5) + 1,
        summary: `NOTE_BODY_${index}_` + "N".repeat(280)
      }))
    });

    const emptyNotesUpdate = applyStrategicMemoryUpdate(
      denseNotesBank,
      { side_id: "allies", major_power_id: "britain", turn: 4, strategicNotes: [] },
      { maxStrategicBankBytes: MIN_STRATEGIC_BANK_BYTES }
    );
    assert.equal(emptyNotesUpdate.ok, true);
    assert.ok(utf8ByteLength(JSON.stringify(emptyNotesUpdate.value)) <= MIN_STRATEGIC_BANK_BYTES);
    assert.deepEqual(emptyNotesUpdate.value.directive_history, denseNotesBank.directive_history);
    assert.ok(emptyNotesUpdate.value.strategic_notes.length < denseNotesBank.strategic_notes.length);

    const nonEmptyNotesNeighbor = applyStrategicMemoryUpdate(
      denseNotesBank,
      {
        side_id: "allies",
        major_power_id: "britain",
        turn: 4,
        strategicNotes: [
          {
            author_archetype: "high_command",
            note: { topic: "fresh_note", priority: 5, summary: "Retain top-priority guidance." }
          }
        ]
      },
      { maxStrategicBankBytes: MIN_STRATEGIC_BANK_BYTES }
    );
    assert.equal(nonEmptyNotesNeighbor.ok, true);
    assert.deepEqual(
      nonEmptyNotesNeighbor.value.directive_history,
      denseNotesBank.directive_history
    );
  });

  /** Verifies directives-only updates passing empty strategicNotes leave pre-existing strategic_notes untouched under maxStrategicEntries. */
  it("preserves all pre-existing strategic_notes pre-compaction on directives-only updates passing empty strategicNotes (CODE-007)", () => {
    const threeNotesBank = createStrategicMemoryBank({
      strategic_notes: Array.from({ length: 3 }, (_unused, index) => ({
        id: `t2_high_command_${String(index).padStart(12, "0")}`,
        turn_recorded: 2,
        author_archetype: "high_command",
        topic: `existing_note_${index}`,
        priority: 3 + (index % 3),
        summary: `Existing note summary ${index}.`
      }))
    });
    const turnFourDirectives = createStandingDirectivesSnapshot({ turn: 4 });

    const withEmptyNotes = applyStrategicMemoryUpdate(
      threeNotesBank,
      {
        side_id: "allies",
        major_power_id: "britain",
        turn: 4,
        standingDirectives: turnFourDirectives,
        strategicNotes: []
      },
      { maxStrategicEntries: 1 }
    );
    assert.equal(withEmptyNotes.ok, true);
    assert.equal(withEmptyNotes.value.strategic_notes.length, 3);
    assert.deepEqual(withEmptyNotes.value.strategic_notes, threeNotesBank.strategic_notes);

    const withoutNotesField = applyStrategicMemoryUpdate(
      threeNotesBank,
      {
        side_id: "allies",
        major_power_id: "britain",
        turn: 4,
        standingDirectives: turnFourDirectives
      },
      { maxStrategicEntries: 1 }
    );
    assert.equal(withoutNotesField.ok, true);
    assert.deepEqual(withoutNotesField.value.strategic_notes, threeNotesBank.strategic_notes);
  });
});

/** Tests Step 5.3 Iteration 3 regressions for non-object analytical payload validation guards (G-5, INV-5; CODE-006). */
describe("Step 5.3 Iteration 3 regressions: Non-object analytical payload structure validation (CODE-006)", () => {
  /** Verifies validateAnalyticalPayloadStructure rejects non-object candidates without throwing TypeError while accepting a valid IntelligenceOfficeOutput. */
  it("returns SCHEMA_VALIDATION_FAILED without throwing TypeError on non-object analytical candidates while accepting a valid IntelligenceOfficeOutput (CODE-006)", async () => {
    const { validateAnalyticalPayloadStructure } = await import("../dist/memory_validation.js");
    const nonObjectCandidates = [
      { label: "null candidate", candidate: null },
      { label: "undefined candidate", candidate: undefined },
      { label: "string candidate", candidate: "plain-string" },
      { label: "array candidate", candidate: [] },
      { label: "number candidate", candidate: 123 }
    ];

    for (const candidateCase of nonObjectCandidates) {
      const validationResult = validateAnalyticalPayloadStructure(
        candidateCase.candidate,
        "$.output"
      );
      assertNonReflectingError(validationResult, "SCHEMA_VALIDATION_FAILED");
    }

    const validNeighborResult = validateAnalyticalPayloadStructure(
      createIntelligenceOutput(),
      "$.output"
    );
    assert.equal(validNeighborResult.ok, true);
  });
});
