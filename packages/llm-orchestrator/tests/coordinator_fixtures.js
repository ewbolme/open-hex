/**
 * Shared side- and power-aware coordinator fixtures, Stage 1–3 mock LLM JSON
 * factories, and mock `EngineTransport` test double for coordinator and WASM suites.
 */

import { PROTOCOL_ABI_VERSION } from "../../protocol-types/dist/index.js";
import { createMockProviderAdapter } from "../dist/browser/index.js";

/** Baseline 64-character hex digest for initial mock engine state hashes. */
export const SAMPLE_STATE_HASH = "1".repeat(64);

/** Distinct 64-character hex digest for post-mutation state transitions. */
const UPDATED_STATE_HASH = "2".repeat(64);

/** Distinct 64-character hex digest for terminal victory state assertions. */
export const VICTORY_STATE_HASH = "3".repeat(64);

/** Builds the default Britain power topology subtree with 2 theaters and all 4 archetypes. */
function buildBritainTopology(sparse = false) {
  if (sparse) {
    return {
      side_id: "allies",
      national_high_command: "uk_high_command",
      command_tree: {
        uk_high_command: { kind: "national_high_command", parent: null, children: ["theater_west"] },
        theater_west: { kind: "theater_branch_command", parent: "uk_high_command", children: [] }
      },
      roles: {
        uk_west_cmd: { archetype: "theater_branch_commander", command_node_id: "theater_west" }
      }
    };
  }
  return {
    side_id: "allies",
    national_high_command: "uk_high_command",
    command_tree: {
      uk_high_command: {
        kind: "national_high_command",
        parent: null,
        children: ["theater_west", "theater_east"]
      },
      theater_west: { kind: "theater_branch_command", parent: "uk_high_command", children: [] },
      theater_east: { kind: "theater_branch_command", parent: "uk_high_command", children: [] }
    },
    roles: {
      uk_civilian: { archetype: "civilian_leadership", command_node_id: "uk_high_command" },
      uk_intel: { archetype: "intelligence_office", command_node_id: "uk_high_command" },
      uk_hc: { archetype: "high_command", command_node_id: "uk_high_command" },
      uk_west_cmd: { archetype: "theater_branch_commander", command_node_id: "theater_west" },
      uk_east_cmd: { archetype: "theater_branch_commander", command_node_id: "theater_east" }
    }
  };
}

/** Builds the Germany power topology subtree for multi-turn Axis turns. */
function buildGermanyTopology() {
  return {
    side_id: "axis",
    national_high_command: "ger_high_command",
    command_tree: {
      ger_high_command: {
        kind: "national_high_command",
        parent: null,
        children: ["ger_theater_west"]
      },
      ger_theater_west: {
        kind: "theater_branch_command",
        parent: "ger_high_command",
        children: []
      }
    },
    roles: {
      ger_hc: { archetype: "high_command", command_node_id: "ger_high_command" },
      ger_west_cmd: {
        archetype: "theater_branch_commander",
        command_node_id: "ger_theater_west"
      }
    }
  };
}

/** Builds a valid `RoleTopology` fixture for default, sparse, zero-strategic, or multi-wave tests. */
function createRoleTopologyFixture(variant = "default") {
  const cycles = {
    sparse: [
      { stage_id: "stage_1_report", phase: "report", roles: ["theater_branch_commander"] },
      { stage_id: "stage_2_hc", phase: "strategic", roles: ["high_command"] },
      { stage_id: "stage_3_ops", phase: "operational", roles: ["theater_branch_commander"] }
    ],
    zero_strategic: [
      { stage_id: "stage_1_report", phase: "report", roles: ["theater_branch_commander"] },
      { stage_id: "stage_3_ops", phase: "operational", roles: ["theater_branch_commander"] }
    ],
    multi_wave_strategic: [
      { stage_id: "stage_1_report", phase: "report", roles: ["theater_branch_commander"] },
      { stage_id: "stage_2a_intel", phase: "strategic", roles: ["intelligence_office"] },
      { stage_id: "stage_2b_civilian", phase: "strategic", roles: ["civilian_leadership"] },
      { stage_id: "stage_2c_hc", phase: "strategic", roles: ["high_command"] },
      { stage_id: "stage_3_ops", phase: "operational", roles: ["theater_branch_commander"] }
    ],
    same_wave_strategic: [
      { stage_id: "stage_1_report", phase: "report", roles: ["theater_branch_commander"] },
      {
        stage_id: "stage_2_combined",
        phase: "strategic",
        roles: ["civilian_leadership", "high_command", "intelligence_office"]
      },
      { stage_id: "stage_3_ops", phase: "operational", roles: ["theater_branch_commander"] }
    ],
    default: [
      { stage_id: "stage_1_report", phase: "report", roles: ["theater_branch_commander"] },
      { stage_id: "stage_2a_intel", phase: "strategic", roles: ["intelligence_office"] },
      {
        stage_id: "stage_2b_command",
        phase: "strategic",
        roles: ["civilian_leadership", "high_command"]
      },
      { stage_id: "stage_3_ops", phase: "operational", roles: ["theater_branch_commander"] }
    ]
  };
  return {
    staff_cycle: cycles[variant] ?? cycles.default,
    major_powers: {
      britain: buildBritainTopology(variant === "sparse"),
      germany: buildGermanyTopology()
    }
  };
}

/** Builds side-scoped diplomacy with opposing-side morale and mobilization redacted to `null`. */
function buildSideScopedDiplomacy(viewingSide) {
  const isAllies = viewingSide === "allies";
  return {
    major_powers: {
      britain: {
        side_id: "allies",
        belligerent: true,
        capitulated: false,
        capital_hex: { x: 1, y: 1 },
        morale_bps: isAllies ? 8500 : null,
        mobilization_bps: isAllies ? 7000 : null
      },
      germany: {
        side_id: "axis",
        belligerent: true,
        capitulated: false,
        capital_hex: { x: 10, y: 4 },
        morale_bps: isAllies ? null : 8400,
        mobilization_bps: isAllies ? null : 7200
      }
    },
    minor_nations: {},
    pending_decisions: {}
  };
}

/** Builds side-scoped economy, hexes, friendly nodes/units, and spotted enemy contacts (`CINV-2`). */
function buildSideScopedEntities(viewingSide) {
  if (viewingSide === "axis") {
    return {
      economy: {
        stockpiles: {
          germany: {
            materials: { steel: 360, raw_materials: 420 },
            fuel: 410,
            manpower: 1400,
            available_ic: 165,
            last_ic_headroom_bps: 8100
          }
        },
        unlocked_tech_tier: { germany: { armor: 1 } },
        tech_progress_ic: { germany: { armor: 20 } },
        production_queue: { germany: [] },
        convoy_interdiction_bps: {}
      },
      hexes: [
        {
          hex_id: 58,
          coord: { x: 10, y: 4 },
          visibility: "persistent",
          owner: { kind: "major", id: "germany" },
          supply_level: 8500,
          infra_damage: 0,
          air_interdiction: 0,
          fort_level: 1,
          civilian_factories: 2,
          military_factories: 2,
          mine_developed: false
        },
        {
          hex_id: 26,
          coord: { x: 2, y: 2 },
          visibility: "transient",
          owner: { kind: "major", id: "britain" },
          supply_level: null,
          infra_damage: 0,
          air_interdiction: 0,
          fort_level: 0,
          civilian_factories: 0,
          military_factories: 0,
          mine_developed: false
        }
      ],
      friendly_command_nodes: {
        ger_high_command: {
          major_power_id: "germany",
          kind: { kind: "national_high_command" },
          parent: null
        },
        ger_theater_west: {
          major_power_id: "germany",
          kind: { kind: "theater_branch_command" },
          parent: "ger_high_command"
        }
      },
      friendly_ground_units: {
        ger_inf_1: {
          unit_id: "ger_inf_1",
          unit_type_id: "infantry_div",
          owner_nation: { kind: "major", id: "germany" },
          command_node_id: "ger_theater_west",
          location: { kind: "land_hex", coord: { x: 5, y: 4 } },
          strength_bps: 8800,
          veterancy_xp: 2200,
          veterancy_tier: "regular",
          entrenchment: 1,
          movement_points_remaining: 4,
          has_acted: false,
          refit_tier: 1
        }
      },
      spotted_ground_units: {
        uk_inf_1: {
          unit_id: "uk_inf_1",
          unit_type_id: "infantry_div",
          owner_nation: { kind: "major", id: "britain" },
          hex: { x: 2, y: 2 },
          strength_bps: 9000,
          entrenchment: 1
        }
      }
    };
  }
  return {
    economy: {
      stockpiles: {
        britain: {
          materials: { steel: 400, raw_materials: 500 },
          fuel: 500,
          manpower: 1200,
          available_ic: 150,
          last_ic_headroom_bps: 8200
        }
      },
      unlocked_tech_tier: { britain: { armor: 1 } },
      tech_progress_ic: { britain: { armor: 20 } },
      production_queue: { britain: [] },
      convoy_interdiction_bps: {}
    },
    hexes: [
      {
        hex_id: 13,
        coord: { x: 1, y: 1 },
        visibility: "persistent",
        owner: { kind: "major", id: "britain" },
        supply_level: 8000,
        infra_damage: 0,
        air_interdiction: 0,
        fort_level: 1,
        civilian_factories: 2,
        military_factories: 2,
        mine_developed: false
      },
      {
        hex_id: 53,
        coord: { x: 5, y: 4 },
        visibility: "transient",
        owner: { kind: "major", id: "germany" },
        supply_level: null,
        infra_damage: 0,
        air_interdiction: 0,
        fort_level: 0,
        civilian_factories: 0,
        military_factories: 0,
        mine_developed: false
      }
    ],
    friendly_command_nodes: {
      uk_high_command: {
        major_power_id: "britain",
        kind: { kind: "national_high_command" },
        parent: null
      },
      theater_west: {
        major_power_id: "britain",
        kind: { kind: "theater_branch_command" },
        parent: "uk_high_command"
      },
      theater_east: {
        major_power_id: "britain",
        kind: { kind: "theater_branch_command" },
        parent: "uk_high_command"
      }
    },
    friendly_ground_units: {
      uk_inf_1: {
        unit_id: "uk_inf_1",
        unit_type_id: "infantry_div",
        owner_nation: { kind: "major", id: "britain" },
        command_node_id: "theater_west",
        location: { kind: "land_hex", coord: { x: 2, y: 2 } },
        strength_bps: 9000,
        veterancy_xp: 2000,
        veterancy_tier: "regular",
        entrenchment: 1,
        movement_points_remaining: 4,
        has_acted: false,
        refit_tier: 1
      },
      uk_inf_east: {
        unit_id: "uk_inf_east",
        unit_type_id: "infantry_div",
        owner_nation: { kind: "major", id: "britain" },
        command_node_id: "theater_east",
        location: { kind: "land_hex", coord: { x: 3, y: 8 } },
        strength_bps: 9500,
        veterancy_xp: 1800,
        veterancy_tier: "regular",
        entrenchment: 1,
        movement_points_remaining: 4,
        has_acted: false,
        refit_tier: 1
      }
    },
    spotted_ground_units: {
      ger_inf_1: {
        unit_id: "ger_inf_1",
        unit_type_id: "infantry_div",
        owner_nation: { kind: "major", id: "germany" },
        hex: { x: 5, y: 4 },
        strength_bps: 8800,
        entrenchment: 1
      }
    }
  };
}

/** Builds a CINV-2-clean side- and power-aware `FowView` fixture passing Cut 6 `auditFowView`. */
export function createFowViewFixture(overrides = {}) {
  const viewingSide = overrides.viewing_side ?? overrides.active_side ?? "allies";
  const defaultPower = viewingSide === "axis" ? "germany" : "britain";
  const scopedEntities = buildSideScopedEntities(viewingSide);
  return {
    viewing_side: viewingSide,
    turn: 1,
    active_side: viewingSide,
    active_power: defaultPower,
    victor: null,
    state_revision: 1,
    map_width: 12,
    map_height: 12,
    weather_zones: { western_europe: "clear" },
    diplomacy: buildSideScopedDiplomacy(viewingSide),
    economy: scopedEntities.economy,
    combat_support: null,
    hexes: scopedEntities.hexes,
    friendly_command_nodes: scopedEntities.friendly_command_nodes,
    friendly_ground_units: scopedEntities.friendly_ground_units,
    friendly_port_ships: {},
    friendly_task_forces: {},
    friendly_air_wings: {},
    friendly_fixed_attachments: {},
    spotted_ground_units: scopedEntities.spotted_ground_units,
    spotted_port_ships: {},
    spotted_task_forces: {},
    spotted_air_wings: {},
    spotted_field_hqs: {},
    spotted_fixed_attachments: {},
    ...overrides
  };
}

/** Builds a CINV-2-clean side- and power-aware `TheaterFowSlice` passing Cut 6 `auditTheaterFowSlice`. */
function createTheaterFowSliceFixture(theaterCommandId, overrides = {}) {
  const isGermany =
    overrides.major_power_id === "germany" ||
    overrides.viewing_side === "axis" ||
    theaterCommandId.startsWith("ger_");
  const viewingSide = isGermany ? "axis" : "allies";
  const majorPowerId = isGermany ? "germany" : "britain";
  const fowView = createFowViewFixture({
    viewing_side: viewingSide,
    active_side: overrides.active_side ?? viewingSide,
    active_power: overrides.active_power ?? majorPowerId,
    turn: overrides.turn ?? 1,
    victor: overrides.victor ?? null
  });
  const unitKey = isGermany
    ? "ger_inf_1"
    : theaterCommandId === "theater_east"
      ? "uk_inf_east"
      : "uk_inf_1";
  const subtreeUnits =
    fowView.friendly_ground_units[unitKey] !== undefined
      ? { [unitKey]: structuredClone(fowView.friendly_ground_units[unitKey]) }
      : {};
  const theaterNode = fowView.friendly_command_nodes[theaterCommandId];
  return {
    viewing_side: viewingSide,
    major_power_id: majorPowerId,
    theater_node_id: theaterCommandId,
    turn: fowView.turn,
    active_side: fowView.active_side,
    active_power: fowView.active_power,
    victor: fowView.victor,
    state_revision: fowView.state_revision,
    ao_bounds: { min_x: 0, min_y: 0, max_x: 11, max_y: 11 },
    weather_zones: structuredClone(fowView.weather_zones),
    diplomacy: structuredClone(fowView.diplomacy),
    subtree_command_nodes: { [theaterCommandId]: structuredClone(theaterNode) },
    subtree_ground_units: subtreeUnits,
    subtree_port_ships: {},
    subtree_task_forces: {},
    subtree_air_wings: {},
    allied_in_ao_ground_units: {},
    friendly_fixed_attachments: {},
    hexes: structuredClone(fowView.hexes),
    spotted_ground_units: structuredClone(fowView.spotted_ground_units),
    spotted_port_ships: {},
    spotted_task_forces: {},
    spotted_air_wings: {},
    spotted_field_hqs: {},
    spotted_fixed_attachments: {},
    ...overrides
  };
}

/** Builds a Cut-6-valid `Stage2aDeltaSummary` fixture. */
export function createStage2aDeltaSummaryFixture(overrides = {}) {
  return {
    major_power_id: "britain",
    turn: 1,
    committed_action_count: 1,
    economy_before: {
      materials: { steel: 400 },
      fuel: 500,
      manpower: 1200,
      available_ic: 150,
      last_ic_headroom_bps: 8200
    },
    economy_after: {
      materials: { steel: 380 },
      fuel: 500,
      manpower: 1200,
      available_ic: 120,
      last_ic_headroom_bps: 8200
    },
    fuel_delta: 0,
    manpower_delta: 0,
    available_ic_delta: -30,
    material_deltas: { steel: -20 },
    unlocked_tech_tier_changes: {},
    newly_queued_production_count: 0,
    belligerent_changed_to_true: [],
    resolved_pending_decisions: [],
    ...overrides
  };
}

/** Builds a schema-valid `EngineStateSummary` fixture with Cut 5 `turn_start` default stage. */
export function createEngineStateSummaryFixture(overrides = {}) {
  return {
    turn: 1,
    active_side: "allies",
    active_side_id: "allies",
    active_power: "britain",
    victor: null,
    stage: "turn_start",
    scenario_bundle_hash: SAMPLE_STATE_HASH,
    state_hash: SAMPLE_STATE_HASH,
    role_topology: createRoleTopologyFixture("default"),
    ...overrides
  };
}

/** Serializes a Cut-6-valid Stage 1 `TheaterStaffReportOutput` JSON string. */
function createStage1ReportJson(overrides = {}) {
  return JSON.stringify({
    side_id: "allies",
    major_power_id: "britain",
    theater_command_id: "theater_west",
    role_id: "uk_west_cmd",
    turn: 1,
    sector_status: "holding",
    frontline_assessment: "Forward line steady across western approaches.",
    logistics_and_supply_summary: "Supply line intact at 8000 bps.",
    enemy_activity_summary: "Hostile infantry contact observed at (5,4).",
    recommended_priorities: ["Maintain defensive cohesion"],
    resource_requests: ["Spare infantry replacements"],
    ...overrides
  });
}

/** Serializes a Cut-6-valid Stage 2 `IntelligenceOfficeOutput` JSON string. */
function createIntelligenceOutputJson(overrides = {}) {
  return JSON.stringify({
    side_id: "allies",
    major_power_id: "britain",
    role_id: "uk_intel",
    turn: 1,
    strategic_intel_summary: "Enemy forces hold eastern river crossings.",
    estimated_enemy_spare_resources: "Moderate reserves.",
    inferred_enemy_priorities: ["Defend eastern approach"],
    estimated_whereabouts: [
      {
        entity_label: "Enemy Reserve Infantry",
        estimated_region: "Eastern ridge",
        estimated_hex: { x: 6, y: 4 },
        confidence: "medium",
        rationale: "Reconnaissance sightings near (5,4)."
      }
    ],
    sector_assessments: [
      {
        sector_id: "western_corridor",
        threat_level: "moderate",
        strategic_importance: "high",
        assessment: "Primary contested corridor."
      }
    ],
    sector_briefs: [
      {
        theater_command_id: "theater_west",
        threat_summary: "Infantry division dug in at (5,4).",
        priority_targets: ["ger_inf_1"],
        suspected_enemy_intent: "Screen forward line."
      },
      {
        theater_command_id: "theater_east",
        threat_summary: "Quiet eastern perimeter.",
        priority_targets: [],
        suspected_enemy_intent: "Hold rear reserves."
      }
    ],
    ...overrides
  });
}

/** Serializes a Cut-6-valid Stage 2 `CivilianLeadershipOutput` JSON string. */
function createCivilianLeadershipOutputJson(overrides = {}) {
  return JSON.stringify({
    side_id: "allies",
    major_power_id: "britain",
    role_id: "uk_civilian",
    turn: 1,
    strategic_actions: [
      {
        domain: "economy",
        action: { kind: "invest_research", tech_track_id: "armor", ic_spend: 30 }
      }
    ],
    policy_summary: "Prioritize armor research and steady mobilization.",
    industrial_outlook: "Factory capacity steady.",
    strategic_notes: [{ topic: "armor_research", priority: 4, summary: "Fund tier-2 armor research." }],
    ...overrides
  });
}

/** Serializes a Cut-6-valid Stage 2 `HighCommandOutput` JSON string. */
function createHighCommandOutputJson(overrides = {}) {
  const isGermany = overrides.major_power_id === "germany";
  return JSON.stringify({
    side_id: isGermany ? "axis" : "allies",
    major_power_id: isGermany ? "germany" : "britain",
    role_id: isGermany ? "ger_hc" : "uk_hc",
    turn: 1,
    strategic_actions: [
      {
        domain: "economy",
        action: { kind: "reinforce_ground_unit", unit_id: isGermany ? "ger_inf_1" : "uk_inf_1" }
      }
    ],
    standing_directives: {
      national_intent: "Hold forward approaches and conserve reserves.",
      theater_directives: isGermany
        ? [
            {
              theater_command_id: "ger_theater_west",
              posture_guidance: "balanced",
              priority: 5,
              objectives_summary: "Hold western corridor.",
              constraints: []
            }
          ]
        : [
            {
              theater_command_id: "theater_west",
              posture_guidance: "balanced",
              priority: 5,
              objectives_summary: "Hold western corridor and watch (5,4).",
              constraints: ["Preserve infantry cohesion"]
            },
            {
              theater_command_id: "theater_east",
              posture_guidance: "defensive",
              priority: 3,
              objectives_summary: "Guard eastern flank.",
              constraints: []
            }
          ]
    },
    strategic_notes: [{ topic: "western_defense", priority: 5, summary: "Keep frontline supplied." }],
    ...overrides
  });
}

/** Serializes a Cut-6-valid Stage 3 `TheaterOperationalOutput` JSON string. */
function createTheaterOperationalOutputJson(overrides = {}) {
  const isGermany = overrides.major_power_id === "germany";
  const theaterCommandId =
    overrides.theater_command_id ?? (isGermany ? "ger_theater_west" : "theater_west");
  const roleId =
    overrides.role_id ??
    (isGermany ? "ger_west_cmd" : theaterCommandId === "theater_east" ? "uk_east_cmd" : "uk_west_cmd");
  const unitId = isGermany ? "ger_inf_1" : theaterCommandId === "theater_east" ? "uk_inf_east" : "uk_inf_1";
  const targetHex = isGermany
    ? { x: 5, y: 4 }
    : theaterCommandId === "theater_east"
      ? { x: 3, y: 8 }
      : { x: 2, y: 2 };
  const turn = overrides.turn ?? 1;
  return JSON.stringify({
    side_id: isGermany ? "axis" : "allies",
    major_power_id: isGermany ? "germany" : "britain",
    theater_command_id: theaterCommandId,
    role_id: roleId,
    turn,
    plan_bundle: {
      operational: {
        major_power_id: isGermany ? "germany" : "britain",
        theater_command_id: theaterCommandId,
        role_id: roleId,
        turn,
        posture: "balanced",
        objectives: [
          {
            kind: "hold_hex",
            target_hex: targetHex,
            priority: 8,
            entrench: true,
            assigned_units: [unitId]
          }
        ],
        notes: "Hold assigned sector positions."
      },
      air: null,
      naval: null
    },
    commander_summary: "Executing defensive sector plan.",
    ...overrides
  });
}

/** Builds a deterministic `LlmCallResponse` payload from serialized JSON text. */
export function createLlmResponse(rawText, overrides = {}) {
  return {
    rawText,
    finishReason: "stop",
    usage: { inputTokens: 400, outputTokens: 120, cachedInputTokens: 200 },
    latencyMs: 15,
    modelUsed: "mock-staff-model",
    ...overrides
  };
}

/** Builds a schema-valid JSON string for a named Stage 1–3 role kind or an `LlmCallRequest`. */
export function createRoleJsonPayload(kindOrRequest, overrides = {}) {
  if (typeof kindOrRequest === "object" && kindOrRequest !== null) {
    return buildValidJsonForRequest(kindOrRequest);
  }
  if (kindOrRequest === "civilian_leadership") {
    return createCivilianLeadershipOutputJson(overrides);
  }
  if (kindOrRequest === "high_command") {
    return createHighCommandOutputJson(overrides);
  }
  if (kindOrRequest === "theater_operational") {
    return createTheaterOperationalOutputJson(overrides);
  }
  if (kindOrRequest === "intelligence_office") {
    return createIntelligenceOutputJson(overrides);
  }
  return createStage1ReportJson(overrides);
}

/** Builds a schema-valid response text for any Stage 1–3 coordinator role request. */
function buildValidJsonForRequest(request) {
  const turn = request.correlation.turn_seq;
  const roleId = request.correlation.role_id;
  const majorPowerId = request.correlation.major_power_id;
  const isGermany = majorPowerId === "germany";
  const sideId = isGermany ? "axis" : "allies";
  const theaterCommandId = isGermany
    ? "ger_theater_west"
    : roleId === "uk_east_cmd"
      ? "theater_east"
      : "theater_west";

  if (request.archetype === "intelligence_office") {
    return createIntelligenceOutputJson({ turn, role_id: roleId, side_id: sideId, major_power_id: majorPowerId });
  }
  if (request.archetype === "civilian_leadership") {
    return createCivilianLeadershipOutputJson({ turn, role_id: roleId, side_id: sideId, major_power_id: majorPowerId });
  }
  if (request.archetype === "high_command") {
    return createHighCommandOutputJson({ turn, role_id: roleId, side_id: sideId, major_power_id: majorPowerId });
  }
  if (request.correlation.stage_id.includes("ops")) {
    return createTheaterOperationalOutputJson({
      turn,
      role_id: roleId,
      side_id: sideId,
      major_power_id: majorPowerId,
      theater_command_id: theaterCommandId
    });
  }
  return createStage1ReportJson({
    turn,
    role_id: roleId,
    side_id: sideId,
    major_power_id: majorPowerId,
    theater_command_id: theaterCommandId
  });
}

/** Builds a schema-valid mock provider responding for every Stage 1–3 role seat. */
export function createHappyPathMockProvider(overrides = {}) {
  const seenRequests = [];
  const adapter = createMockProviderAdapter(async (request) => {
    seenRequests.push(request);
    if (typeof overrides.onRequest === "function") {
      const overrideResult = await overrides.onRequest(request, seenRequests);
      if (overrideResult !== undefined) {
        return overrideResult;
      }
    }
    return { ok: true, value: createLlmResponse(buildValidJsonForRequest(request)) };
  });
  return { adapter, seenRequests };
}

/** Creates a side-aware in-memory `EngineTransport` double recording RPCs and supporting faults. */
export function createMockEngineTransport(options = {}) {
  const calls = [];
  let poisonedReason = null;
  const topology =
    options.roleTopology ?? createRoleTopologyFixture(options.topologyVariant ?? "default");
  let currentTurn = options.initialTurn ?? 1;
  let activeSide = options.initialSide ?? "allies";
  let activePower = options.initialPower ?? "britain";
  let victor = options.initialVictor ?? null;
  let currentStateHash = options.initialStateHash ?? SAMPLE_STATE_HASH;
  const powerCycle = options.powerCycle ?? [
    { side: "allies", power: "britain" },
    { side: "axis", power: "germany" }
  ];
  let powerCycleIndex = 0;

  /** Builds a snapshot summary matching the transport's current turn cursor. */
  function buildSummary(stage = "turn_start") {
    return createEngineStateSummaryFixture({
      turn: currentTurn,
      active_side: activeSide,
      active_side_id: activeSide,
      active_power: activePower,
      victor,
      stage,
      state_hash: currentStateHash,
      role_topology: topology
    });
  }

  /** Executes a custom handler override or falls back to the default response producer. */
  async function invokeOrDefault(methodName, argumentPayload, defaultProducer) {
    calls.push({ method: methodName, payload: argumentPayload });
    if (poisonedReason !== null) {
      return { ok: false, error: poisonedReason };
    }
    const customHandler = options.handlers?.[methodName];
    if (typeof customHandler === "function") {
      return await customHandler(argumentPayload, {
        currentTurn,
        activeSide,
        activePower,
        victor,
        setStateHash(nextHash) {
          currentStateHash = nextHash;
        },
        setVictor(nextVictor) {
          victor = nextVictor;
        }
      });
    }
    return { ok: true, value: defaultProducer() };
  }

  return {
    runtimeKind: options.runtimeKind ?? "custom",
    get isPoisoned() {
      return poisonedReason !== null;
    },
    get calls() {
      return calls;
    },
    poison(reason) {
      calls.push({ method: "poison", payload: reason });
      if (poisonedReason === null) {
        poisonedReason = reason;
      }
    },
    abiVersion() {
      return invokeOrDefault("abiVersion", undefined, () => options.abiVersion ?? PROTOCOL_ABI_VERSION);
    },
    initMatch(source, matchSeed) {
      return invokeOrDefault("initMatch", { source, matchSeed }, () => buildSummary("turn_start"));
    },
    getStateSummary() {
      return invokeOrDefault("getStateSummary", undefined, () => buildSummary("turn_start"));
    },
    getFowView(sideId = null) {
      return invokeOrDefault("getFowView", { sideId }, () =>
        createFowViewFixture({
          viewing_side: sideId ?? activeSide,
          turn: currentTurn,
          active_side: activeSide,
          active_power: activePower,
          victor
        })
      );
    },
    getTheaterFowSlice(majorPowerId, theaterCommandId, sideId = null, aoMarginHexes = null) {
      return invokeOrDefault(
        "getTheaterFowSlice",
        { majorPowerId, theaterCommandId, sideId, aoMarginHexes },
        () =>
          createTheaterFowSliceFixture(theaterCommandId, {
            viewing_side: sideId ?? activeSide,
            major_power_id: majorPowerId,
            turn: currentTurn,
            active_side: activeSide,
            active_power: activePower,
            victor
          })
      );
    },
    getTurnLogs(sideId = null) {
      return invokeOrDefault("getTurnLogs", { sideId }, () => ({
        turn_event_log: {
          viewing_side: sideId ?? activeSide,
          turn: currentTurn,
          truncated_count: 0,
          entries: []
        },
        combat_reports: {
          viewing_side: sideId ?? activeSide,
          turn: currentTurn,
          truncated_count: 0,
          reports: []
        }
      }));
    },
    beginStage2() {
      return invokeOrDefault("beginStage2", undefined, () => buildSummary("stage2_strategic"));
    },
    getStage2DeltaSummary() {
      return invokeOrDefault("getStage2DeltaSummary", undefined, () =>
        createStage2aDeltaSummaryFixture({ major_power_id: activePower, turn: currentTurn })
      );
    },
    finishStage2() {
      return invokeOrDefault("finishStage2", undefined, () => ({
        view: createFowViewFixture({
          viewing_side: activeSide,
          turn: currentTurn,
          active_side: activeSide,
          active_power: activePower,
          victor
        }),
        delta: createStage2aDeltaSummaryFixture({ major_power_id: activePower, turn: currentTurn })
      }));
    },
    validateAction(action) {
      return invokeOrDefault("validateAction", action, () => ({ valid: true }));
    },
    applyAction(action) {
      return invokeOrDefault("applyAction", action, () => {
        currentStateHash = UPDATED_STATE_HASH;
        return {
          events: [],
          combat_reports: [],
          visibility_expanded: false,
          state_hash: currentStateHash
        };
      });
    },
    executeTheaterPlan(request) {
      return invokeOrDefault("executeTheaterPlan", request, () => ({
        applied_actions: [],
        events: [],
        combat_reports: [],
        fallback_used: request.plan === null,
        degraded_objectives: [],
        visibility_expanded: false,
        ai_steps_executed: 1,
        final_state_hash: currentStateHash,
        halted_error: null
      }));
    },
    endTurn() {
      return invokeOrDefault("endTurn", undefined, () => {
        const completedTurn = currentTurn;
        const completedPower = activePower;
        const completedSide = activeSide;
        powerCycleIndex = (powerCycleIndex + 1) % powerCycle.length;
        if (powerCycleIndex === 0) {
          currentTurn += 1;
        }
        activeSide = powerCycle[powerCycleIndex].side;
        activePower = powerCycle[powerCycleIndex].power;
        currentStateHash = UPDATED_STATE_HASH;
        return {
          completed_turn: completedTurn,
          completed_power: completedPower,
          completed_side_id: completedSide,
          transient_reveals_cleared: powerCycleIndex === 0,
          turn_event_log: {
            viewing_side: completedSide,
            turn: completedTurn,
            truncated_count: 0,
            entries: []
          },
          combat_reports: {
            viewing_side: completedSide,
            turn: completedTurn,
            truncated_count: 0,
            reports: []
          },
          next_turn: currentTurn,
          next_active_side: activeSide,
          next_active_power: activePower,
          state_hash: currentStateHash
        };
      });
    },
    async shutdown() {
      calls.push({ method: "shutdown", payload: undefined });
      return { ok: true, value: undefined };
    }
  };
}
