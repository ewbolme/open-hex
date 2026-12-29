/**
 * Minimal Cut-1-valid land-only scenario fixture writer and ground-move actions
 * shared across launcher, ZIP packer, stdio transport, and CLI integration tests.
 */

import fs from "node:fs";
import path from "node:path";

/** Canonical 16-character lowercase hex match seed used across deterministic tests. */
export const DEFAULT_MATCH_SEED = "0000000000000001";

/** Legal Turn 1 ground move for `uk_inf_1` from `(1,1)` to adjacent `(2,1)`. */
export const LEGAL_UK_GROUND_MOVE_ACTION = {
  domain: "ground",
  action: {
    kind: "move_unit",
    unit_id: "uk_inf_1",
    path: [{ x: 2, y: 1 }]
  }
};

/** Illegal Turn 1 ground move leaping `uk_inf_1` directly to distant `(7,1)`. */
export const ILLEGAL_UK_GROUND_MOVE_ACTION = {
  domain: "ground",
  action: {
    kind: "move_unit",
    unit_id: "uk_inf_1",
    path: [{ x: 7, y: 1 }]
  }
};

/** Writes one JSON file creating parent directories automatically. */
function writeJsonFile(filePath, payload) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  fs.writeFileSync(filePath, `${JSON.stringify(payload, null, 2)}\n`, "utf8");
}

/** Builds root `scenario.json` manifest and `data/weather.json` for the minimal land pack. */
function buildManifestAndWeather() {
  const manifest = {
    scenario_id: "land_slice_mini",
    display_name: "Minimal Land Vertical Slice",
    schema_version: "1.0",
    ruleset_version: "1.0",
    canonical_hash_version: "1.0",
    license: "MIT",
    attribution: "Open Hex Cut 7 Test Fixtures",
    calendar: {
      start_year: 1939,
      start_month: 9,
      start_day: 1,
      days_per_round: 14,
      max_rounds: 12
    },
    files: {
      map: "data/map.json",
      weather: "data/weather.json",
      factions: "data/factions.json",
      unit_types: "data/unit_types.json",
      oob: "data/oob.json",
      economy: "data/economy.json",
      tech: "data/tech.json",
      events: "data/events.json",
      roles: "data/roles.json",
      assets: null
    }
  };
  const weather = {
    zones: {
      temperate: {
        name: "Temperate Plain",
        initial_weather: "clear",
        transitions: {
          spring: [10000, 0, 0, 0],
          summer: [10000, 0, 0, 0],
          autumn: [10000, 0, 0, 0],
          winter: [10000, 0, 0, 0]
        }
      }
    }
  };
  return { "scenario.json": manifest, "data/weather.json": weather };
}

/** Builds 8x4 land-only `data/map.json` and 2-power `data/factions.json` with separated capitals. */
function buildMapAndFactions() {
  const map = {
    width: 8,
    height: 4,
    default_terrain: "plains",
    default_weather_zone: "temperate",
    default_sea_zone_id: null,
    sea_zones: {},
    hex_overrides: [
      {
        coord: { x: 0, y: 1 },
        terrain: "urban",
        initial_owner: { kind: "major", id: "uk" },
        city_name: "London",
        victory_points: 10,
        civilian_factories: 2,
        military_factories: 2,
        depot_level: 1,
        rail: true,
        road: true
      },
      { coord: { x: 1, y: 1 }, initial_owner: { kind: "major", id: "uk" }, rail: true, road: true },
      { coord: { x: 2, y: 1 }, initial_owner: { kind: "major", id: "uk" }, road: true },
      { coord: { x: 5, y: 1 }, initial_owner: { kind: "major", id: "germany" }, road: true },
      { coord: { x: 6, y: 1 }, initial_owner: { kind: "major", id: "germany" }, rail: true, road: true },
      {
        coord: { x: 7, y: 1 },
        terrain: "urban",
        initial_owner: { kind: "major", id: "germany" },
        city_name: "Berlin",
        victory_points: 10,
        civilian_factories: 2,
        military_factories: 2,
        depot_level: 1,
        rail: true,
        road: true
      }
    ]
  };
  const factions = {
    sides: {
      allies: { kind: "playable", side: "allies" },
      axis: { kind: "playable", side: "axis" }
    },
    major_powers: {
      uk: {
        side_id: "allies",
        initial_belligerent: true,
        initial_morale_bps: 8000,
        initial_mobilization_bps: 6000,
        capitulation_threshold_bps: 2000,
        capital_hex: { x: 0, y: 1 }
      },
      germany: {
        side_id: "axis",
        initial_belligerent: true,
        initial_morale_bps: 8500,
        initial_mobilization_bps: 7500,
        capitulation_threshold_bps: 2000,
        capital_hex: { x: 7, y: 1 }
      }
    },
    minor_nations: {}
  };
  return { "data/map.json": map, "data/factions.json": factions };
}

/** Builds ground `data/unit_types.json` and `data/oob.json` placing `ger_arm_1` outside UK FoW. */
function buildUnitsAndOrderOfBattle() {
  const unitTypes = {
    ground: {
      infantry_div: {
        max_strength: 100,
        soft_attack: 12,
        hard_attack: 4,
        hardness_bps: 1500,
        defense: 14,
        movement_points: 3,
        sensor_range: 1,
        supply_use: 2,
        fuel_use: 0,
        ic_cost: 10,
        manpower_cost: 1000,
        material_costs: { raw_materials: 5 },
        refit_material_costs: {},
        tech_track: null
      },
      armor_div: {
        max_strength: 100,
        soft_attack: 18,
        hard_attack: 16,
        hardness_bps: 7000,
        defense: 12,
        movement_points: 5,
        sensor_range: 2,
        supply_use: 4,
        fuel_use: 5,
        ic_cost: 25,
        manpower_cost: 800,
        material_costs: { raw_materials: 15, steel: 10 },
        refit_material_costs: { steel: 2 },
        tech_track: "armor"
      }
    },
    naval: {},
    air: {}
  };
  const orderOfBattle = {
    command_nodes: {
      uk_nhc: { major_power_id: "uk", parent: null, kind: { kind: "national_high_command" } },
      uk_theater_west: {
        major_power_id: "uk",
        parent: "uk_nhc",
        kind: { kind: "theater_branch_command" }
      },
      uk_hq_1: {
        major_power_id: "uk",
        parent: "uk_theater_west",
        kind: { kind: "field_hq", hex: { x: 0, y: 1 } }
      },
      ger_nhc: { major_power_id: "germany", parent: null, kind: { kind: "national_high_command" } },
      ger_theater_west: {
        major_power_id: "germany",
        parent: "ger_nhc",
        kind: { kind: "theater_branch_command" }
      },
      ger_hq_1: {
        major_power_id: "germany",
        parent: "ger_theater_west",
        kind: { kind: "field_hq", hex: { x: 6, y: 1 } }
      }
    },
    ground_units: {
      uk_inf_1: {
        unit_type_id: "infantry_div",
        owner_nation: { kind: "major", id: "uk" },
        command_node_id: "uk_hq_1",
        hex: { x: 1, y: 1 },
        strength_bps: 10000,
        experience_bps: 2000
      },
      ger_arm_1: {
        unit_type_id: "armor_div",
        owner_nation: { kind: "major", id: "germany" },
        command_node_id: "ger_hq_1",
        hex: { x: 7, y: 1 },
        strength_bps: 10000,
        experience_bps: 3000
      }
    },
    port_ships: {},
    task_forces: {},
    air_wings: {},
    fixed_attachments: [],
    minor_mobilization_forces: {}
  };
  return { "data/unit_types.json": unitTypes, "data/oob.json": orderOfBattle };
}

/** Builds `data/economy.json`, `data/tech.json`, `data/events.json`, and 4-wave `data/roles.json`. */
function buildEconomyTechEventsAndRoles() {
  const economy = {
    initial_stockpiles: {
      uk: { materials: { raw_materials: 500, steel: 200 }, fuel: 300, manpower: 10000 },
      germany: { materials: { raw_materials: 400, steel: 300 }, fuel: 250, manpower: 12000 }
    },
    factory_rules: {
      ic_per_military_factory: 10,
      input_recipe: { raw_materials: 2 },
      conversion_ic_cost: 20,
      min_mobilization_bps_for_conversion: 5000,
      new_military_factory_ic_cost: 50,
      mine_build_ic_cost: 30,
      infra_repair_ic_cost: 15
    },
    deposits: [],
    convoy_routes: {}
  };
  const technology = {
    tracks: {
      armor: {
        max_tier: 1,
        tier_costs_ic: [100],
        tier_modifiers: [
          {
            attack_bonus_bps: 500,
            defense_bonus_bps: 300,
            movement_bonus: 1,
            range_bonus: 0,
            sensor_bonus: 0,
            ic_efficiency_bps: 0
          }
        ]
      }
    },
    national_affinities: {},
    initial_tech_tiers: {}
  };
  const roles = {
    staff_cycle: [
      { stage_id: "stage_report", phase: "report", roles: ["theater_branch_commander"] },
      {
        stage_id: "stage_strat_intel",
        phase: "strategic",
        roles: ["civilian_leadership", "intelligence_office"]
      },
      { stage_id: "stage_strat_hc", phase: "strategic", roles: ["high_command"] },
      { stage_id: "stage_ops", phase: "operational", roles: ["theater_branch_commander"] }
    ],
    power_roles: {
      uk: {
        civilian: { archetype: "civilian_leadership", command_node_id: "uk_nhc" },
        intel: { archetype: "intelligence_office", command_node_id: "uk_nhc" },
        high_cmd: { archetype: "high_command", command_node_id: "uk_nhc" },
        theater_west: { archetype: "theater_branch_commander", command_node_id: "uk_theater_west" }
      },
      germany: {
        high_cmd: { archetype: "high_command", command_node_id: "ger_nhc" },
        theater_west: { archetype: "theater_branch_commander", command_node_id: "ger_theater_west" }
      }
    }
  };
  return {
    "data/economy.json": economy,
    "data/tech.json": technology,
    "data/events.json": { events: {} },
    "data/roles.json": roles
  };
}

/** Writes a complete, Cut-1-valid minimal land scenario pack into `targetDirectory`. */
export function writeMinimalLandScenarioDirectory(targetDirectory) {
  const scenarioFiles = {
    ...buildManifestAndWeather(),
    ...buildMapAndFactions(),
    ...buildUnitsAndOrderOfBattle(),
    ...buildEconomyTechEventsAndRoles()
  };
  for (const [relativeFilePath, filePayload] of Object.entries(scenarioFiles)) {
    writeJsonFile(path.join(targetDirectory, relativeFilePath), filePayload);
  }
  return targetDirectory;
}
