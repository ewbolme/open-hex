/**
 * Shared plain-data fixture factories and assertion helpers for
 * `@open-hex/agent-prompts-and-memory` offline unit tests (`design.md` §2.2–§2.3).
 */

import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const TESTS_DIRECTORY = path.dirname(fileURLToPath(import.meta.url));
const PROTOCOL_SCHEMAS_DIRECTORY = path.resolve(
  TESTS_DIRECTORY,
  "../../protocol-types/generated/schemas"
);

/** Loads and parses one canonical JSON Schema file from `@open-hex/protocol-types`. */
export function loadProtocolSchema(schemaFileName) {
  const schemaPath = path.join(PROTOCOL_SCHEMAS_DIRECTORY, schemaFileName);
  return JSON.parse(fs.readFileSync(schemaPath, "utf8"));
}

/** Returns a deep structural clone of a plain fixture value. */
export function cloneFixture(sourceValue) {
  return structuredClone(sourceValue);
}

/** Returns the exact UTF-8 byte length of a string. */
export function utf8ByteLength(text) {
  return Buffer.byteLength(text, "utf8");
}

/** Computes lowercase FIPS 180-4 SHA-256 hex digest over raw UTF-8 bytes via Node crypto. */
export function nodeSha256Hex(text) {
  return crypto.createHash("sha256").update(Buffer.from(text, "utf8")).digest("hex");
}

/** Asserts a failed result with valid detail shapes and zero reflected forbidden tokens. */
export function assertNonReflectingError(
  result,
  expectedCode,
  forbiddenTokens = [],
  options = {}
) {
  assert.equal(result.ok, false, `Expected error ${expectedCode}, received ok result`);
  assert.equal(result.error.code, expectedCode);
  assert.equal(typeof result.error.message, "string");
  assert.ok(result.error.message.length > 0, "Expected non-empty error message");
  assert.ok(Array.isArray(result.error.details), "Expected details array on error");

  for (const detail of result.error.details) {
    assert.equal(typeof detail.path, "string");
    assert.equal(typeof detail.code, "string");
    assert.equal(typeof detail.summary, "string");
  }

  const forbiddenPathTokens = [...forbiddenTokens, ...(options.forbiddenPathTokens ?? [])];
  const forbiddenProseTokens = [...forbiddenTokens, ...(options.forbiddenProseTokens ?? [])];

  for (const token of forbiddenProseTokens) {
    assert.equal(
      result.error.message.includes(token),
      false,
      `Error message must not reflect forbidden token: ${token}`
    );
    for (const detail of result.error.details) {
      assert.equal(
        detail.summary.includes(token),
        false,
        `Error detail summary must not reflect forbidden token: ${token}`
      );
    }
  }

  for (const token of forbiddenPathTokens) {
    for (const detail of result.error.details) {
      assert.equal(
        detail.path.includes(token),
        false,
        `Error detail path must not reflect forbidden token: ${token}`
      );
    }
  }
}

/** Returns the default 8 + 6 + 0 + 0 write-disjoint Stage 2 action partition (`design.md` §2.3.2). */
export function createDefaultStage2Partition() {
  return {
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
  };
}

/** Returns a valid swapped custom Stage 2 partition moving declare_war and reassign_command across roles. */
export function createSwappedStage2Partition() {
  const baseline = createDefaultStage2Partition();
  return {
    civilian_leadership: [
      ...baseline.civilian_leadership.filter((kind) => kind !== "campaign:declare_war"),
      "ground:reassign_command"
    ],
    high_command: [
      ...baseline.high_command.filter((kind) => kind !== "ground:reassign_command"),
      "campaign:declare_war"
    ],
    intelligence_office: [],
    theater_branch_commander: []
  };
}

/** Builds a schema-valid two-side, three-power `RoleTopology` with a 4-stage staff cycle. */
export function createRoleTopology(overrides = {}) {
  return {
    staff_cycle: [
      { stage_id: "stage_1_report", phase: "report", roles: ["theater_branch_commander"] },
      { stage_id: "stage_2a_intel", phase: "strategic", roles: ["intelligence_office"] },
      {
        stage_id: "stage_2b_command",
        phase: "strategic",
        roles: ["civilian_leadership", "high_command"]
      },
      { stage_id: "stage_3_ops", phase: "operational", roles: ["theater_branch_commander"] }
    ],
    major_powers: {
      britain: {
        side_id: "allies",
        national_high_command: "uk_high_command",
        command_tree: {
          uk_high_command: {
            kind: "national_high_command",
            parent: null,
            children: ["theater_west", "theater_east"]
          },
          theater_west: {
            kind: "theater_branch_command",
            parent: "uk_high_command",
            children: []
          },
          theater_east: {
            kind: "theater_branch_command",
            parent: "uk_high_command",
            children: []
          }
        },
        roles: {
          uk_civilian: { archetype: "civilian_leadership", command_node_id: "uk_high_command" },
          uk_intel: { archetype: "intelligence_office", command_node_id: "uk_high_command" },
          uk_hc: { archetype: "high_command", command_node_id: "uk_high_command" },
          uk_west_cmd: { archetype: "theater_branch_commander", command_node_id: "theater_west" },
          uk_east_cmd: { archetype: "theater_branch_commander", command_node_id: "theater_east" }
        }
      },
      france: {
        side_id: "allies",
        national_high_command: "fr_high_command",
        command_tree: {
          fr_high_command: {
            kind: "national_high_command",
            parent: null,
            children: ["fr_theater_south"]
          },
          fr_theater_south: {
            kind: "theater_branch_command",
            parent: "fr_high_command",
            children: []
          }
        },
        roles: {
          fr_hc: { archetype: "high_command", command_node_id: "fr_high_command" },
          fr_south_cmd: {
            archetype: "theater_branch_commander",
            command_node_id: "fr_theater_south"
          }
        }
      },
      germany: {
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
      }
    },
    ...overrides
  };
}

/** Builds the Allied-perspective diplomatic state used by `createFowView` and `createTheaterFowSlice`. */
export function createDiplomacyView() {
  return {
    major_powers: {
      britain: {
        side_id: "allies",
        belligerent: true,
        capitulated: false,
        capital_hex: { x: 2, y: 2 },
        morale_bps: 8500,
        mobilization_bps: 7000
      },
      france: {
        side_id: "allies",
        belligerent: true,
        capitulated: false,
        capital_hex: { x: 3, y: 6 },
        morale_bps: 7500,
        mobilization_bps: 6500
      },
      germany: {
        side_id: "axis",
        belligerent: true,
        capitulated: false,
        capital_hex: { x: 10, y: 4 },
        morale_bps: null,
        mobilization_bps: null
      }
    },
    minor_nations: {
      belgium: {
        side_id: "allies",
        belligerent: true,
        capitulated: false,
        spawned: true,
        capital_hex: { x: 3, y: 3 },
        controlling_major_power: "britain",
        alignment: null,
        morale_bps: 6000,
        mobilization_bps: 5000,
        default_command_node_id: "theater_west"
      },
      switzerland: {
        side_id: "neutral",
        belligerent: false,
        capitulated: false,
        spawned: true,
        capital_hex: { x: 6, y: 8 },
        controlling_major_power: null,
        alignment: { side: "allies", bps: 2500 },
        morale_bps: null,
        mobilization_bps: null,
        default_command_node_id: null
      },
      hungary: {
        side_id: "axis",
        belligerent: true,
        capitulated: false,
        spawned: true,
        capital_hex: { x: 12, y: 6 },
        controlling_major_power: "germany",
        alignment: null,
        morale_bps: null,
        mobilization_bps: null,
        default_command_node_id: null
      }
    },
    pending_decisions: {
      uk_conscription: "britain",
      fr_mobilize: "france"
    }
  };
}

/** Builds a CINV-2-clean Axis-perspective diplomatic state with Allied secrets redacted. */
export function createAxisDiplomacyView() {
  return {
    major_powers: {
      britain: {
        side_id: "allies",
        belligerent: true,
        capitulated: false,
        capital_hex: { x: 2, y: 2 },
        morale_bps: null,
        mobilization_bps: null
      },
      france: {
        side_id: "allies",
        belligerent: true,
        capitulated: false,
        capital_hex: { x: 3, y: 6 },
        morale_bps: null,
        mobilization_bps: null
      },
      germany: {
        side_id: "axis",
        belligerent: true,
        capitulated: false,
        capital_hex: { x: 10, y: 4 },
        morale_bps: 8400,
        mobilization_bps: 7200
      }
    },
    minor_nations: {
      belgium: {
        side_id: "allies",
        belligerent: true,
        capitulated: false,
        spawned: true,
        capital_hex: { x: 3, y: 3 },
        controlling_major_power: "britain",
        alignment: null,
        morale_bps: null,
        mobilization_bps: null,
        default_command_node_id: null
      },
      switzerland: {
        side_id: "neutral",
        belligerent: false,
        capitulated: false,
        spawned: true,
        capital_hex: { x: 6, y: 8 },
        controlling_major_power: null,
        alignment: { side: "allies", bps: 2500 },
        morale_bps: null,
        mobilization_bps: null,
        default_command_node_id: null
      },
      hungary: {
        side_id: "axis",
        belligerent: true,
        capitulated: false,
        spawned: true,
        capital_hex: { x: 12, y: 6 },
        controlling_major_power: "germany",
        alignment: null,
        morale_bps: 6100,
        mobilization_bps: 5200,
        default_command_node_id: "ger_theater_west"
      }
    },
    pending_decisions: {
      ger_war_economy: "germany"
    }
  };
}

/** Builds a schema-valid `FowView` for `allies` / `britain` on turn 3. */
export function createFowView(overrides = {}) {
  return {
    viewing_side: "allies",
    turn: 3,
    active_side: "allies",
    active_power: "britain",
    victor: null,
    state_revision: 7,
    map_width: 20,
    map_height: 20,
    weather_zones: {
      western_europe: "clear"
    },
    diplomacy: createDiplomacyView(),
    economy: {
      stockpiles: {
        britain: {
          materials: { steel: 400, oil: 250 },
          fuel: 500,
          manpower: 1200,
          available_ic: 150,
          last_ic_headroom_bps: 8200
        },
        france: {
          materials: { steel: 220 },
          fuel: 280,
          manpower: 900,
          available_ic: 95,
          last_ic_headroom_bps: 7400
        }
      },
      unlocked_tech_tier: {
        britain: { armor: 2, infantry: 1 },
        france: { infantry: 1 }
      },
      tech_progress_ic: {
        britain: { armor: 40 },
        france: { infantry: 25 }
      },
      production_queue: {
        britain: [
          {
            unit_type_id: "infantry_div",
            target_hex: { x: 2, y: 2 },
            command_node_id: "theater_west",
            owner_nation: { kind: "major", id: "britain" },
            remaining_ic: 60,
            total_ic: 120
          }
        ],
        france: []
      },
      convoy_interdiction_bps: {
        atlantic_north: 1200
      }
    },
    combat_support: null,
    hexes: [
      {
        hex_id: 42,
        coord: { x: 2, y: 2 },
        visibility: "persistent",
        owner: { kind: "major", id: "britain" },
        supply_level: 8000,
        infra_damage: 0,
        air_interdiction: 0,
        fort_level: 2,
        civilian_factories: 4,
        military_factories: 3,
        mine_developed: true
      },
      {
        hex_id: 85,
        coord: { x: 5, y: 4 },
        visibility: "transient",
        owner: { kind: "major", id: "germany" },
        supply_level: null,
        infra_damage: 100,
        air_interdiction: 50,
        fort_level: 1,
        civilian_factories: 1,
        military_factories: 1,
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
      },
      hq_west_1: {
        major_power_id: "britain",
        kind: { kind: "field_hq", hex: { x: 3, y: 3 } },
        parent: "theater_west"
      },
      fr_high_command: {
        major_power_id: "france",
        kind: { kind: "national_high_command" },
        parent: null
      },
      fr_theater_south: {
        major_power_id: "france",
        kind: { kind: "theater_branch_command" },
        parent: "fr_high_command"
      }
    },
    friendly_ground_units: {
      uk_inf_1: {
        unit_id: "uk_inf_1",
        unit_type_id: "infantry_div",
        owner_nation: { kind: "major", id: "britain" },
        command_node_id: "theater_west",
        location: { kind: "land_hex", coord: { x: 3, y: 4 } },
        strength_bps: 9000,
        veterancy_xp: 2500,
        veterancy_tier: "regular",
        entrenchment: 1,
        movement_points_remaining: 4,
        has_acted: false,
        refit_tier: 1
      },
      uk_arm_2: {
        unit_id: "uk_arm_2",
        unit_type_id: "armor_div",
        owner_nation: { kind: "major", id: "britain" },
        command_node_id: "hq_west_1",
        location: { kind: "land_hex", coord: { x: 4, y: 4 } },
        strength_bps: 7500,
        veterancy_xp: 4500,
        veterancy_tier: "seasoned",
        entrenchment: 0,
        movement_points_remaining: 6,
        has_acted: false,
        refit_tier: 2
      },
      be_inf_1: {
        unit_id: "be_inf_1",
        unit_type_id: "infantry_div",
        owner_nation: { kind: "minor", id: "belgium" },
        command_node_id: "theater_west",
        location: { kind: "land_hex", coord: { x: 2, y: 4 } },
        strength_bps: 8000,
        veterancy_xp: 1200,
        veterancy_tier: "green",
        entrenchment: 2,
        movement_points_remaining: 4,
        has_acted: false,
        refit_tier: 1
      },
      uk_marines_1: {
        unit_id: "uk_marines_1",
        unit_type_id: "marine_div",
        owner_nation: { kind: "major", id: "britain" },
        command_node_id: "theater_west",
        location: { kind: "embarked", task_force_id: "uk_tf_1" },
        strength_bps: 10000,
        veterancy_xp: 3100,
        veterancy_tier: "regular",
        entrenchment: 0,
        movement_points_remaining: 0,
        has_acted: false,
        refit_tier: 1
      },
      fr_inf_1: {
        unit_id: "fr_inf_1",
        unit_type_id: "infantry_div",
        owner_nation: { kind: "major", id: "france" },
        command_node_id: "fr_theater_south",
        location: { kind: "land_hex", coord: { x: 3, y: 5 } },
        strength_bps: 10000,
        veterancy_xp: 2200,
        veterancy_tier: "regular",
        entrenchment: 1,
        movement_points_remaining: 4,
        has_acted: false,
        refit_tier: 1
      }
    },
    friendly_port_ships: {
      uk_dd_1: {
        ship_id: "uk_dd_1",
        unit_type_id: "destroyer",
        owner_nation: { kind: "major", id: "britain" },
        command_node_id: "theater_west",
        port_hex: { x: 1, y: 2 },
        hp_bps: 10000,
        veterancy_xp: 1000,
        veterancy_tier: "green",
        refit_tier: 1
      },
      uk_cl_2: {
        ship_id: "uk_cl_2",
        unit_type_id: "light_cruiser",
        owner_nation: { kind: "major", id: "britain" },
        command_node_id: "hq_west_1",
        port_hex: { x: 1, y: 2 },
        hp_bps: 9500,
        veterancy_xp: 2500,
        veterancy_tier: "regular",
        refit_tier: 1
      },
      uk_bb_far: {
        ship_id: "uk_bb_far",
        unit_type_id: "battleship",
        owner_nation: { kind: "major", id: "britain" },
        command_node_id: "theater_west",
        port_hex: { x: 1, y: 8 },
        hp_bps: 10000,
        veterancy_xp: 5000,
        veterancy_tier: "seasoned",
        refit_tier: 1
      }
    },
    friendly_task_forces: {
      uk_tf_1: {
        task_force_id: "uk_tf_1",
        owner_nation: { kind: "major", id: "britain" },
        command_node_id: "theater_west",
        sea_hex: { x: 0, y: 2 },
        ships: [
          {
            ship_id: "uk_ca_1",
            unit_type_id: "heavy_cruiser",
            owner_nation: { kind: "major", id: "britain" },
            hp_bps: 9800,
            veterancy_xp: 3000,
            veterancy_tier: "regular",
            refit_tier: 1
          }
        ],
        embarked_ground_units: ["uk_marines_1"],
        convoy_mission: { route_id: "atlantic_north", mission: "escort" },
        movement_points_remaining: 8,
        has_acted: false
      },
      uk_tf_2: {
        task_force_id: "uk_tf_2",
        owner_nation: { kind: "major", id: "britain" },
        command_node_id: "theater_east",
        sea_hex: { x: 15, y: 2 },
        ships: [
          {
            ship_id: "uk_dd_east",
            unit_type_id: "destroyer",
            owner_nation: { kind: "major", id: "britain" },
            hp_bps: 10000,
            veterancy_xp: 1500,
            veterancy_tier: "green",
            refit_tier: 1
          }
        ],
        embarked_ground_units: [],
        convoy_mission: null,
        movement_points_remaining: 8,
        has_acted: false
      }
    },
    friendly_air_wings: {
      uk_raf_1: {
        air_wing_id: "uk_raf_1",
        unit_type_id: "fighter_wing",
        owner_nation: { kind: "major", id: "britain" },
        command_node_id: "theater_west",
        airfield_hex: { x: 2, y: 3 },
        strength_bps: 9600,
        veterancy_xp: 3200,
        veterancy_tier: "regular",
        refit_tier: 1,
        directive: {
          directive: "air_superiority",
          target_hex: { x: 4, y: 4 },
          radius_hexes: 3
        },
        has_acted: false
      },
      uk_raf_east: {
        air_wing_id: "uk_raf_east",
        unit_type_id: "bomber_wing",
        owner_nation: { kind: "major", id: "britain" },
        command_node_id: "theater_east",
        airfield_hex: { x: 14, y: 3 },
        strength_bps: 10000,
        veterancy_xp: 2000,
        veterancy_tier: "regular",
        refit_tier: 1,
        directive: null,
        has_acted: false
      }
    },
    friendly_fixed_attachments: {
      uk_fort_1: {
        id: "uk_fort_1",
        owner_power: "britain",
        hex: { x: 3, y: 4 },
        fort_bonus: 2,
        aa_rating: 3,
        coastal_battery: 0
      }
    },
    spotted_ground_units: {
      ger_inf_1: {
        unit_id: "ger_inf_1",
        unit_type_id: "infantry_div",
        owner_nation: { kind: "major", id: "germany" },
        hex: { x: 5, y: 4 },
        strength_bps: 8800,
        entrenchment: 2
      }
    },
    spotted_port_ships: {
      ger_dd_1: {
        ship_id: "ger_dd_1",
        unit_type_id: "destroyer",
        owner_nation: { kind: "major", id: "germany" },
        port_hex: { x: 8, y: 2 },
        hp_bps: 9200
      }
    },
    spotted_task_forces: {
      ger_tf_1: {
        task_force_id: "ger_tf_1",
        owner_nation: { kind: "major", id: "germany" },
        sea_hex: { x: 7, y: 1 },
        ship_count: 1,
        ships: [
          {
            ship_id: "ger_ca_1",
            unit_type_id: "heavy_cruiser",
            owner_nation: { kind: "major", id: "germany" },
            hp_bps: 9500
          }
        ]
      }
    },
    spotted_air_wings: {
      ger_lw_1: {
        air_wing_id: "ger_lw_1",
        unit_type_id: "fighter_wing",
        owner_nation: { kind: "major", id: "germany" },
        airfield_hex: { x: 6, y: 4 },
        strength_bps: 9400
      }
    },
    spotted_field_hqs: {
      ger_hq_1: {
        command_node_id: "ger_hq_1",
        major_power_id: "germany",
        hex: { x: 6, y: 5 }
      }
    },
    spotted_fixed_attachments: {
      ger_fort_1: {
        id: "ger_fort_1",
        owner_power: "germany",
        hex: { x: 5, y: 4 },
        fort_bonus: 1,
        aa_rating: 2,
        coastal_battery: 0
      }
    },
    ...overrides
  };
}

/** Builds a CINV-2-clean schema-valid `FowView` for `axis` / `germany` on turn 3. */
export function createAxisFowView(overrides = {}) {
  return {
    viewing_side: "axis",
    turn: 3,
    active_side: "axis",
    active_power: "germany",
    victor: null,
    state_revision: 7,
    map_width: 20,
    map_height: 20,
    weather_zones: { western_europe: "clear" },
    diplomacy: createAxisDiplomacyView(),
    economy: {
      stockpiles: {
        germany: {
          materials: { steel: 360, oil: 180 },
          fuel: 410,
          manpower: 1400,
          available_ic: 165,
          last_ic_headroom_bps: 8100
        }
      },
      unlocked_tech_tier: { germany: { armor: 2 } },
      tech_progress_ic: { germany: { armor: 55 } },
      production_queue: {
        germany: [
          {
            unit_type_id: "infantry_div",
            target_hex: { x: 10, y: 4 },
            command_node_id: "ger_theater_west",
            owner_nation: { kind: "major", id: "germany" },
            remaining_ic: 50,
            total_ic: 110
          }
        ]
      },
      convoy_interdiction_bps: { baltic_ore: 800 }
    },
    combat_support: null,
    hexes: [
      {
        hex_id: 85,
        coord: { x: 5, y: 4 },
        visibility: "persistent",
        owner: { kind: "major", id: "germany" },
        supply_level: 8500,
        infra_damage: 100,
        air_interdiction: 50,
        fort_level: 1,
        civilian_factories: 1,
        military_factories: 1,
        mine_developed: false
      },
      {
        hex_id: 63,
        coord: { x: 3, y: 4 },
        visibility: "transient",
        owner: { kind: "major", id: "britain" },
        supply_level: null,
        infra_damage: 0,
        air_interdiction: 0,
        fort_level: 2,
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
        veterancy_xp: 2400,
        veterancy_tier: "regular",
        entrenchment: 2,
        movement_points_remaining: 4,
        has_acted: false,
        refit_tier: 1
      }
    },
    friendly_port_ships: {},
    friendly_task_forces: {},
    friendly_air_wings: {},
    friendly_fixed_attachments: {},
    spotted_ground_units: {
      uk_inf_1: {
        unit_id: "uk_inf_1",
        unit_type_id: "infantry_div",
        owner_nation: { kind: "major", id: "britain" },
        hex: { x: 3, y: 4 },
        strength_bps: 9000,
        entrenchment: 1
      }
    },
    spotted_port_ships: {},
    spotted_task_forces: {},
    spotted_air_wings: {},
    spotted_field_hqs: {},
    spotted_fixed_attachments: {},
    ...overrides
  };
}

/** Builds a schema-valid `TheaterFowSlice` for `britain` / `theater_west` matching `createFowView()`. */
export function createTheaterFowSlice(overrides = {}) {
  const fowView = createFowView();
  return {
    viewing_side: fowView.viewing_side,
    major_power_id: "britain",
    theater_node_id: "theater_west",
    turn: fowView.turn,
    active_side: fowView.active_side,
    active_power: fowView.active_power,
    victor: fowView.victor,
    state_revision: fowView.state_revision,
    ao_bounds: { min_x: 0, min_y: 0, max_x: 10, max_y: 10 },
    weather_zones: cloneFixture(fowView.weather_zones),
    diplomacy: cloneFixture(fowView.diplomacy),
    subtree_command_nodes: {
      theater_west: cloneFixture(fowView.friendly_command_nodes.theater_west),
      hq_west_1: cloneFixture(fowView.friendly_command_nodes.hq_west_1)
    },
    subtree_ground_units: {
      uk_inf_1: cloneFixture(fowView.friendly_ground_units.uk_inf_1),
      uk_arm_2: cloneFixture(fowView.friendly_ground_units.uk_arm_2),
      be_inf_1: cloneFixture(fowView.friendly_ground_units.be_inf_1),
      uk_marines_1: cloneFixture(fowView.friendly_ground_units.uk_marines_1)
    },
    subtree_port_ships: cloneFixture(fowView.friendly_port_ships),
    subtree_task_forces: {
      uk_tf_1: cloneFixture(fowView.friendly_task_forces.uk_tf_1)
    },
    subtree_air_wings: {
      uk_raf_1: cloneFixture(fowView.friendly_air_wings.uk_raf_1)
    },
    allied_in_ao_ground_units: {
      fr_inf_1: cloneFixture(fowView.friendly_ground_units.fr_inf_1)
    },
    friendly_fixed_attachments: cloneFixture(fowView.friendly_fixed_attachments),
    hexes: cloneFixture(fowView.hexes),
    spotted_ground_units: cloneFixture(fowView.spotted_ground_units),
    spotted_port_ships: cloneFixture(fowView.spotted_port_ships),
    spotted_task_forces: cloneFixture(fowView.spotted_task_forces),
    spotted_air_wings: cloneFixture(fowView.spotted_air_wings),
    spotted_field_hqs: cloneFixture(fowView.spotted_field_hqs),
    spotted_fixed_attachments: cloneFixture(fowView.spotted_fixed_attachments),
    ...overrides
  };
}

/** Builds a CINV-2-clean schema-valid `TheaterFowSlice` for `axis` / `germany` / `ger_theater_west`. */
export function createAxisTheaterFowSlice(overrides = {}) {
  const axisFow = createAxisFowView();
  return {
    viewing_side: axisFow.viewing_side,
    major_power_id: "germany",
    theater_node_id: "ger_theater_west",
    turn: axisFow.turn,
    active_side: axisFow.active_side,
    active_power: axisFow.active_power,
    victor: axisFow.victor,
    state_revision: axisFow.state_revision,
    ao_bounds: { min_x: 0, min_y: 0, max_x: 12, max_y: 12 },
    weather_zones: cloneFixture(axisFow.weather_zones),
    diplomacy: cloneFixture(axisFow.diplomacy),
    subtree_command_nodes: {
      ger_theater_west: cloneFixture(axisFow.friendly_command_nodes.ger_theater_west)
    },
    subtree_ground_units: cloneFixture(axisFow.friendly_ground_units),
    subtree_port_ships: {},
    subtree_task_forces: {},
    subtree_air_wings: {},
    allied_in_ao_ground_units: {},
    friendly_fixed_attachments: {},
    hexes: cloneFixture(axisFow.hexes),
    spotted_ground_units: cloneFixture(axisFow.spotted_ground_units),
    spotted_port_ships: {},
    spotted_task_forces: {},
    spotted_air_wings: {},
    spotted_field_hqs: {},
    spotted_fixed_attachments: {},
    ...overrides
  };
}

/** Builds a schema-valid `TurnEventLog` for `allies` on turn 3. */
export function createTurnEventLog(overrides = {}) {
  return {
    viewing_side: "allies",
    turn: 3,
    truncated_count: 0,
    entries: [
      {
        sequence: 0,
        event: {
          kind: "hex_captured",
          hex: { x: 4, y: 4 },
          old_owner: { kind: "major", id: "germany" },
          new_owner: { kind: "major", id: "britain" },
          has_port: false,
          has_airfield: true
        }
      },
      {
        sequence: 1,
        event: {
          kind: "minor_aligned",
          minor_nation_id: "belgium",
          controlling_major_power: "britain",
          command_node_id: "theater_west"
        }
      }
    ],
    ...overrides
  };
}

/** Builds a CINV-2-clean schema-valid `TurnEventLog` for `axis` on turn 3. */
export function createAxisTurnEventLog(overrides = {}) {
  return {
    viewing_side: "axis",
    turn: 3,
    truncated_count: 0,
    entries: [
      {
        sequence: 0,
        event: {
          kind: "minor_aligned",
          minor_nation_id: "hungary",
          controlling_major_power: "germany",
          command_node_id: "ger_theater_west"
        }
      }
    ],
    ...overrides
  };
}

/** Builds a schema-valid `CombatReportLog` for `allies` on turn 3. */
export function createCombatReportLog(overrides = {}) {
  return {
    viewing_side: "allies",
    turn: 3,
    truncated_count: 0,
    reports: [
      {
        report_seq: 0,
        turn: 3,
        domain: "ground",
        hex: { x: 5, y: 4 },
        attacker_side: "allies",
        defender_side: "axis",
        attacker_nations: [{ kind: "major", id: "britain" }],
        defender_nations: [{ kind: "major", id: "germany" }],
        attacker_participants: [{ kind: "ground_unit", id: "uk_arm_2" }],
        defender_participants: [{ kind: "ground_unit", id: "ger_inf_1" }],
        attacker_losses_bps: 400,
        defender_losses_bps: 900,
        attacker_destroyed: [],
        defender_destroyed: [],
        hex_captured: false,
        cas_applied: true,
        shore_bombardment_applied: false,
        infra_damage_delta: 50,
        own_combat_support_summary: {
          target_hex: { x: 5, y: 4 },
          attacker_side: "allies",
          cas_attack_bonus_bps: 1500,
          cas_defense_penalty_bps: -500,
          shore_bombardment_attack_bonus_bps: 0,
          shore_bombardment_defense_penalty_bps: 0,
          supporting_air_wings: ["uk_raf_1"],
          supporting_task_forces: []
        }
      }
    ],
    ...overrides
  };
}

/** Builds a CINV-2-clean schema-valid `CombatReportLog` for `axis` on turn 3. */
export function createAxisCombatReportLog(overrides = {}) {
  return {
    viewing_side: "axis",
    turn: 3,
    truncated_count: 0,
    reports: [
      {
        report_seq: 0,
        turn: 3,
        domain: "ground",
        hex: { x: 3, y: 4 },
        attacker_side: "axis",
        defender_side: "allies",
        attacker_nations: [{ kind: "major", id: "germany" }],
        defender_nations: [{ kind: "major", id: "britain" }],
        attacker_participants: [{ kind: "ground_unit", id: "ger_inf_1" }],
        defender_participants: [{ kind: "ground_unit", id: "uk_inf_1" }],
        attacker_losses_bps: 300,
        defender_losses_bps: 500,
        attacker_destroyed: [],
        defender_destroyed: [],
        hex_captured: false,
        cas_applied: false,
        shore_bombardment_applied: false,
        infra_damage_delta: 0,
        own_combat_support_summary: {
          target_hex: { x: 3, y: 4 },
          attacker_side: "axis",
          cas_attack_bonus_bps: 0,
          cas_defense_penalty_bps: 0,
          shore_bombardment_attack_bonus_bps: 0,
          shore_bombardment_defense_penalty_bps: 0,
          supporting_air_wings: [],
          supporting_task_forces: []
        }
      }
    ],
    ...overrides
  };
}

/** Builds a schema-valid `Stage2aDeltaSummary` for `britain` on turn 3. */
export function createStage2aDeltaSummary(overrides = {}) {
  return {
    major_power_id: "britain",
    turn: 3,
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
    unlocked_tech_tier_changes: { armor: 2 },
    newly_queued_production_count: 0,
    belligerent_changed_to_true: [],
    resolved_pending_decisions: ["uk_conscription"],
    ...overrides
  };
}

/** Builds a valid Stage 1 `TheaterStaffReportOutput` for `britain` / `theater_west` on turn 3. */
export function createTheaterStaffReport(overrides = {}) {
  return {
    side_id: "allies",
    major_power_id: "britain",
    theater_command_id: "theater_west",
    role_id: "uk_west_cmd",
    turn: 3,
    sector_status: "pressured",
    frontline_assessment: "Armored spearhead faces entrenched infantry at (5,4).",
    logistics_and_supply_summary: "Supply line at 8000 bps with intact rail.",
    enemy_activity_summary: "Hostile infantry and fighter cover detected east of river.",
    recommended_priorities: ["Reinforce armor division", "Maintain fighter cover"],
    resource_requests: ["One infantry division for flank security"],
    ...overrides
  };
}

/** Builds a valid Stage 2 `IntelligenceOfficeOutput` for `britain` on turn 3. */
export function createIntelligenceOutput(overrides = {}) {
  return {
    side_id: "allies",
    major_power_id: "britain",
    role_id: "uk_intel",
    turn: 3,
    strategic_intel_summary: "Axis forces concentrate in western corridor.",
    estimated_enemy_spare_resources: "Moderate steel reserves; constrained fuel.",
    inferred_enemy_priorities: ["Hold central river line", "Contest air superiority"],
    estimated_whereabouts: [
      {
        entity_label: "Axis Reserve Corps",
        estimated_region: "Ruhr approach",
        estimated_hex: { x: 8, y: 4 },
        confidence: "medium",
        rationale: "Signal traffic behind spotted HQ."
      }
    ],
    sector_assessments: [
      {
        sector_id: "western_corridor",
        threat_level: "high",
        strategic_importance: "critical",
        assessment: "Primary axis of engagement."
      }
    ],
    sector_briefs: [
      {
        theater_command_id: "theater_west",
        threat_summary: "Entrenched division supported by fighter wing.",
        priority_targets: ["ger_inf_1", "ger_hq_1"],
        suspected_enemy_intent: "Delay advance along (5,4)."
      },
      {
        theater_command_id: "theater_east",
        threat_summary: "Quiet eastern maritime approaches.",
        priority_targets: ["ger_tf_1"],
        suspected_enemy_intent: "Opportunistic commerce raiding."
      }
    ],
    ...overrides
  };
}

/** Builds a valid Stage 2 `CivilianLeadershipOutput` for `britain` on turn 3. */
export function createCivilianLeadershipOutput(overrides = {}) {
  return {
    side_id: "allies",
    major_power_id: "britain",
    role_id: "uk_civilian",
    turn: 3,
    strategic_actions: [
      {
        domain: "economy",
        action: {
          kind: "invest_research",
          tech_track_id: "armor",
          ic_spend: 30
        }
      }
    ],
    policy_summary: "Accelerate armor modernization and retain diplomatic pressure.",
    industrial_outlook: "Steady factory output with manageable convoy interdiction.",
    strategic_notes: [
      {
        topic: "armor_research",
        priority: 4,
        summary: "Fund tier-3 armor breakthroughs."
      }
    ],
    ...overrides
  };
}

/** Builds a valid Stage 2 `HighCommandOutput` for `britain` on turn 3. */
export function createHighCommandOutput(overrides = {}) {
  return {
    side_id: "allies",
    major_power_id: "britain",
    role_id: "uk_hc",
    turn: 3,
    strategic_actions: [
      {
        domain: "economy",
        action: {
          kind: "reinforce_ground_unit",
          unit_id: "uk_arm_2"
        }
      }
    ],
    standing_directives: {
      national_intent: "Pin Axis line in the west and guard maritime lanes.",
      theater_directives: [
        {
          theater_command_id: "theater_west",
          posture_guidance: "balanced",
          priority: 5,
          objectives_summary: "Probe (5,4) and hold Belgian flank.",
          constraints: ["Preserve armored reserve above 6000 bps"]
        },
        {
          theater_command_id: "theater_east",
          posture_guidance: "defensive",
          priority: 3,
          objectives_summary: "Screen eastern ports against raids.",
          constraints: []
        }
      ]
    },
    strategic_notes: [
      {
        topic: "west_offense",
        priority: 5,
        summary: "Coordinate air cover with armored push."
      }
    ],
    ...overrides
  };
}

/** Builds a valid Stage 3 `TheaterOperationalOutput` for `britain` / `theater_west` on turn 3. */
export function createTheaterOperationalOutput(overrides = {}) {
  return {
    side_id: "allies",
    major_power_id: "britain",
    theater_command_id: "theater_west",
    role_id: "uk_west_cmd",
    turn: 3,
    plan_bundle: {
      operational: {
        major_power_id: "britain",
        theater_command_id: "theater_west",
        role_id: "uk_west_cmd",
        turn: 3,
        posture: "balanced",
        objectives: [
          {
            kind: "capture_hex",
            target_hex: { x: 5, y: 4 },
            priority: 10,
            assigned_units: ["uk_arm_2"]
          },
          {
            kind: "hold_hex",
            target_hex: { x: 2, y: 4 },
            priority: 8,
            entrench: true,
            assigned_units: ["be_inf_1"]
          },
          {
            kind: "advance_axis",
            waypoints: [
              { x: 4, y: 4 },
              { x: 5, y: 4 }
            ],
            priority: 7,
            assigned_units: ["uk_inf_1"]
          },
          {
            kind: "relocate_field_hq",
            command_node_id: "hq_west_1",
            target_hex: { x: 3, y: 4 }
          }
        ],
        notes: "Combined arms push on western corridor."
      },
      air: {
        major_power_id: "britain",
        theater_command_id: "theater_west",
        role_id: "uk_west_cmd",
        turn: 3,
        directives: [
          {
            air_wing_id: "uk_raf_1",
            directive: "close_air_support",
            target_hex: { x: 5, y: 4 },
            radius_hexes: 2,
            rebase_to_airfield: null
          }
        ],
        notes: "Support armored spearhead."
      },
      naval: {
        major_power_id: "britain",
        theater_command_id: "theater_west",
        role_id: "uk_west_cmd",
        turn: 3,
        missions: [
          {
            kind: "patrol_or_move",
            task_force_id: "uk_tf_1",
            target_hex: { x: 0, y: 3 }
          },
          {
            kind: "assemble_fleet",
            port_hex: { x: 1, y: 2 },
            ship_ids: ["uk_dd_1", "uk_cl_2"],
            sea_hex: { x: 0, y: 2 },
            owner_nation: { kind: "major", id: "britain" }
          }
        ],
        notes: "Keep Channel sea lanes clear."
      }
    },
    commander_summary: "Executing balanced western corridor advance with air-naval support.",
    ...overrides
  };
}

/** Builds a valid `StandingDirectivesSnapshot` for `britain` on turn 2. */
export function createStandingDirectivesSnapshot(overrides = {}) {
  return {
    side_id: "allies",
    major_power_id: "britain",
    turn: 2,
    source: "high_command",
    fallback_reason: null,
    national_intent: "Consolidate western line and protect convoys.",
    theater_directives: [
      {
        theater_command_id: "theater_east",
        posture_guidance: "defensive",
        priority: 2,
        objectives_summary: "EAST_DIRECTIVE_HOLD_GUARD",
        constraints: ["EAST_CONSTRAINT_LOW_RISK"]
      },
      {
        theater_command_id: "theater_west",
        posture_guidance: "balanced",
        priority: 5,
        objectives_summary: "WEST_DIRECTIVE_CONTEST_RIVER",
        constraints: ["WEST_CONSTRAINT_PROTECT_HQ"]
      }
    ],
    ...overrides
  };
}

/** Builds a populated `IntelMemoryBank` for `britain` at turn 2. */
export function createIntelMemoryBank(overrides = {}) {
  return {
    bank_kind: "intel",
    side_id: "allies",
    major_power_id: "britain",
    last_updated_turn: 2,
    last_sightings_sync_turn: 2,
    sightings: [
      {
        entity_kind: "ground_unit",
        entity_id: "ger_inf_1",
        owner_nation: { kind: "major", id: "germany" },
        unit_type_id: "infantry_div",
        ship_count: null,
        last_seen_hex: { x: 5, y: 4 },
        first_seen_turn: 1,
        last_seen_turn: 2,
        strength_bps: 8800,
        entrenchment: 2,
        priority_score: 848
      }
    ],
    analytical: {
      last_analytical_turn: 2,
      strategic_intel_summary: "INTEL_BANK_SUMMARY_TURN_2",
      estimated_enemy_spare_resources: "Limited fuel reserves.",
      inferred_enemy_priorities: ["Hold central river"],
      estimated_whereabouts: [
        {
          entity_label: "Reserve Panzer Group",
          estimated_region: "Rhineland",
          estimated_hex: { x: 9, y: 4 },
          confidence: "medium",
          rationale: "Recon sightings on turn 2."
        }
      ],
      sector_assessments: [
        {
          sector_id: "western_corridor",
          threat_level: "high",
          strategic_importance: "critical",
          assessment: "Primary contested front."
        }
      ],
      sector_briefs: [
        {
          theater_command_id: "theater_west",
          threat_summary: "WEST_BANK_BRIEF_THREAT",
          priority_targets: ["ger_inf_1"],
          suspected_enemy_intent: "Defend western river crossings."
        },
        {
          theater_command_id: "theater_east",
          threat_summary: "EAST_BANK_BRIEF_THREAT",
          priority_targets: ["ger_tf_1"],
          suspected_enemy_intent: "Screen eastern approaches."
        }
      ]
    },
    ...overrides
  };
}

/** Builds a populated `StrategicMemoryBank` for `britain` at turn 2. */
export function createStrategicMemoryBank(overrides = {}) {
  return {
    bank_kind: "strategic",
    side_id: "allies",
    major_power_id: "britain",
    last_updated_turn: 2,
    active_standing_directives: createStandingDirectivesSnapshot(),
    directive_history: [
      createStandingDirectivesSnapshot({
        turn: 1,
        national_intent: "STRATEGIC_HISTORY_TURN_1_INTENT"
      })
    ],
    strategic_notes: [
      {
        id: "t2_high_command_0123456789ab",
        turn_recorded: 2,
        author_archetype: "high_command",
        topic: "western_supply",
        priority: 4,
        summary: "STRATEGIC_NOTE_WESTERN_SUPPLY_SECRET"
      }
    ],
    ...overrides
  };
}

/** Builds a valid seat-scoped `RetryErrorFeedback` for `britain` / `uk_west_cmd` operational stage. */
export function createRetryFeedback(overrides = {}) {
  return {
    side_id: "allies",
    major_power_id: "britain",
    role_id: "uk_west_cmd",
    turn: 3,
    phase: "operational",
    theater_command_id: "theater_west",
    errors: [
      {
        code: "SUBTREE_OWNERSHIP_VIOLATION",
        path: "plan_bundle.operational.objectives[0].assigned_units[0]",
        summary: "Assigned unit is outside the target theater command subtree."
      }
    ],
    ...overrides
  };
}
