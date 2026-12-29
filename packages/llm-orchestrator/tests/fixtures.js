/**
 * Shared fixtures, minimal land scenario writer, mock provider payloads, and
 * transport/WASM test doubles for `@open-hex/llm-orchestrator` tests.
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { PROTOCOL_ABI_VERSION } from "../../protocol-types/dist/index.js";

const TESTS_DIRECTORY = path.dirname(fileURLToPath(import.meta.url));

/** Absolute root path of `packages/llm-orchestrator`. */
export const PACKAGE_ROOT = path.resolve(TESTS_DIRECTORY, "..");

/** Absolute root path of the Open-Hex monorepo workspace. */
export const WORKSPACE_ROOT = path.resolve(PACKAGE_ROOT, "..", "..");

/** Canonical 16-character lowercase hex match seed used across deterministic tests. */
export const DEFAULT_MATCH_SEED = "0000000000000001";

/** Canonical 64-character lowercase hex SHA-256 digest placeholder for mock state hashes. */
export const SAMPLE_STATE_HASH =
  "1111111111111111111111111111111111111111111111111111111111111111";

/** Second distinct 64-character hex digest for post-mutation state hash assertions. */
export const UPDATED_STATE_HASH =
  "2222222222222222222222222222222222222222222222222222222222222222";

/** Third distinct 64-character hex digest for terminal victory state hash assertions. */
export const VICTORY_STATE_HASH =
  "3333333333333333333333333333333333333333333333333333333333333333";

/** Legal Turn 1 ground move for `uk_inf_1` from `(1,1)` to adjacent `(2,1)` in the minimal land scenario. */
export const LEGAL_UK_GROUND_MOVE_ACTION = {
  domain: "ground",
  action: {
    kind: "move_unit",
    unit_id: "uk_inf_1",
    path: [{ x: 2, y: 1 }]
  }
};

/** Illegal Turn 1 ground move attempting to leap `uk_inf_1` directly to distant `(7,1)`. */
export const ILLEGAL_UK_GROUND_MOVE_ACTION = {
  domain: "ground",
  action: {
    kind: "move_unit",
    unit_id: "uk_inf_1",
    path: [{ x: 7, y: 1 }]
  }
};

/** Allocates a fresh temporary directory under the OS temp folder with an idempotent cleanup hook. */
export function createTemporaryDirectory(label) {
  const directoryPath = fs.mkdtempSync(path.join(os.tmpdir(), `open-hex-orch-${label}-`));
  return {
    directoryPath,
    cleanup() {
      fs.rmSync(directoryPath, { recursive: true, force: true });
    }
  };
}

/** Attempts to create a directory link (junction on Windows, symlink on POSIX); returns false if OS policy forbids links. */
export function tryCreateDirectoryLink(targetPath, linkPath) {
  try {
    fs.symlinkSync(targetPath, linkPath, process.platform === "win32" ? "junction" : "dir");
    return true;
  } catch (caughtError) {
    if (caughtError && (caughtError.code === "EPERM" || caughtError.code === "EACCES")) {
      return false;
    }
    throw caughtError;
  }
}

/** Reserves and releases an ephemeral loopback TCP port in `1024..=65535`. */
export function allocateLoopbackPort() {
  return new Promise((resolve, reject) => {
    const probeServer = net.createServer();
    probeServer.unref();
    probeServer.once("error", reject);
    probeServer.listen(0, "127.0.0.1", () => {
      const address = probeServer.address();
      if (!address || typeof address === "string") {
        probeServer.close(() => reject(new Error("Failed to allocate numeric loopback port")));
        return;
      }
      const allocatedPort = address.port;
      probeServer.close((closeError) => {
        if (closeError) {
          reject(closeError);
          return;
        }
        resolve(allocatedPort);
      });
    });
  });
}

/** Locates the compiled `open-hex-stdio-host` binary in workspace `target/release` or `target/debug`. */
export function resolveBuiltStdioHostBinary() {
  const executableSuffix = process.platform === "win32" ? ".exe" : "";
  const candidatePaths = [
    path.join(WORKSPACE_ROOT, "target", "release", `open-hex-stdio-host${executableSuffix}`),
    path.join(WORKSPACE_ROOT, "target", "debug", `open-hex-stdio-host${executableSuffix}`)
  ];
  for (const candidatePath of candidatePaths) {
    if (fs.existsSync(candidatePath)) {
      return candidatePath;
    }
  }
  throw new Error(
    `Missing open-hex-stdio-host binary; checked: ${candidatePaths.join(", ")}`
  );
}

/** Writes one JSON file creating parent directories automatically. */
function writeJsonFile(filePath, payload) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  fs.writeFileSync(filePath, `${JSON.stringify(payload, null, 2)}\n`, "utf8");
}

/** Builds the minimal land-only Cut 1 scenario pack file map loadable by `open-hex-stdio-host`. */
function buildMinimalLandScenarioFiles() {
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
      {
        coord: { x: 1, y: 1 },
        initial_owner: { kind: "major", id: "uk" },
        rail: true,
        road: true
      },
      {
        coord: { x: 2, y: 1 },
        initial_owner: { kind: "major", id: "uk" },
        road: true
      },
      {
        coord: { x: 5, y: 1 },
        initial_owner: { kind: "major", id: "germany" },
        road: true
      },
      {
        coord: { x: 6, y: 1 },
        initial_owner: { kind: "major", id: "germany" },
        rail: true,
        road: true
      },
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
      uk_nhc: {
        major_power_id: "uk",
        parent: null,
        kind: { kind: "national_high_command" }
      },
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
      ger_nhc: {
        major_power_id: "germany",
        parent: null,
        kind: { kind: "national_high_command" }
      },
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

  const economy = {
    initial_stockpiles: {
      uk: {
        materials: { raw_materials: 500, steel: 200 },
        fuel: 300,
        manpower: 10000
      },
      germany: {
        materials: { raw_materials: 400, steel: 300 },
        fuel: 250,
        manpower: 12000
      }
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

  const events = { events: {} };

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
        theater_west: {
          archetype: "theater_branch_commander",
          command_node_id: "uk_theater_west"
        }
      },
      germany: {
        high_cmd: { archetype: "high_command", command_node_id: "ger_nhc" },
        theater_west: {
          archetype: "theater_branch_commander",
          command_node_id: "ger_theater_west"
        }
      }
    }
  };

  return {
    "scenario.json": manifest,
    "data/map.json": map,
    "data/weather.json": weather,
    "data/factions.json": factions,
    "data/unit_types.json": unitTypes,
    "data/oob.json": orderOfBattle,
    "data/economy.json": economy,
    "data/tech.json": technology,
    "data/events.json": events,
    "data/roles.json": roles
  };
}

/** Writes a complete, Cut-1-valid minimal land scenario pack into `targetDirectory`. */
export function writeMinimalLandScenarioDirectory(targetDirectory) {
  const scenarioFiles = buildMinimalLandScenarioFiles();
  for (const [relativeFilePath, filePayload] of Object.entries(scenarioFiles)) {
    writeJsonFile(path.join(targetDirectory, relativeFilePath), filePayload);
  }
  return targetDirectory;
}

/** Creates a valid `ProviderProfileConfig` fixture for the specified provider kind. */
export function createProviderProfile(kind = "mock", overrides = {}) {
  if (kind === "openai_compatible") {
    return {
      providerId: "openai_primary",
      kind: "openai_compatible",
      baseUrl: "https://api.openai.com/v1",
      defaultModel: "gpt-4o",
      apiKey: "sk-test-openai-canary-987654321",
      ...overrides
    };
  }
  if (kind === "anthropic") {
    return {
      providerId: "anthropic_primary",
      kind: "anthropic",
      baseUrl: "https://api.anthropic.com/v1",
      defaultModel: "claude-sonnet-5-6",
      apiKey: "sk-ant-test-canary-987654321",
      ...overrides
    };
  }
  if (kind === "gemini") {
    return {
      providerId: "gemini_primary",
      kind: "gemini",
      baseUrl: "https://generativelanguage.googleapis.com/v1beta",
      defaultModel: "gemini-2.5-flash",
      apiKey: "gemini-test-canary-987654321",
      ...overrides
    };
  }
  return {
    providerId: "mock_primary",
    kind: "mock",
    baseUrl: "http://127.0.0.1:11434/v1",
    defaultModel: "mock-staff-model",
    ...overrides
  };
}

/** Creates a valid `RuntimeOrchestratorConfig` fixture matching `CONFIG_VERSION = "1.0"`. */
export function createRuntimeConfig(overrides = {}) {
  return {
    config_version: "1.0",
    providers: {
      mock_primary: createProviderProfile("mock")
    },
    powerProviderMap: {
      britain: "mock_primary"
    },
    fallbackMode: "hold",
    ...overrides
  };
}

/** Creates a valid non-secret `LocalLauncherConfig` fixture. */
export function createLocalLauncherConfig(overrides = {}) {
  return {
    config_version: "1.0",
    port: 41731,
    callTimeoutMs: 30_000,
    proxyMaxRequestBytes: 2_097_152,
    proxyMaxResponseBytes: 2_097_152,
    ...overrides
  };
}

/** Creates a valid non-secret `CorrelationContext` tuple. */
export function createCorrelationContext(overrides = {}) {
  return {
    match_id: "match_alpha",
    turn_seq: 1,
    major_power_id: "britain",
    stage_id: "stage_1_report",
    role_id: "uk_west_cmd",
    attempt: 1,
    ...overrides
  };
}

/** Builds a valid `RoleTopology` fixture for default, sparse, 0-strategic, or multi-wave tests. */
export function createRoleTopologyFixture(variant = "default") {
  const britainBase = {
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
  };

  const germanyBase = {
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

  if (variant === "sparse") {
    return {
      staff_cycle: [
        { stage_id: "stage_1_report", phase: "report", roles: ["theater_branch_commander"] },
        { stage_id: "stage_2_hc", phase: "strategic", roles: ["high_command"] },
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
              children: ["theater_west"]
            },
            theater_west: {
              kind: "theater_branch_command",
              parent: "uk_high_command",
              children: []
            }
          },
          roles: {
            uk_west_cmd: {
              archetype: "theater_branch_commander",
              command_node_id: "theater_west"
            }
          }
        },
        germany: germanyBase
      }
    };
  }

  if (variant === "zero_strategic") {
    return {
      staff_cycle: [
        { stage_id: "stage_1_report", phase: "report", roles: ["theater_branch_commander"] },
        { stage_id: "stage_3_ops", phase: "operational", roles: ["theater_branch_commander"] }
      ],
      major_powers: {
        britain: britainBase,
        germany: germanyBase
      }
    };
  }

  if (variant === "multi_wave_strategic") {
    return {
      staff_cycle: [
        { stage_id: "stage_1_report", phase: "report", roles: ["theater_branch_commander"] },
        { stage_id: "stage_2a_intel", phase: "strategic", roles: ["intelligence_office"] },
        { stage_id: "stage_2b_civilian", phase: "strategic", roles: ["civilian_leadership"] },
        { stage_id: "stage_2c_hc", phase: "strategic", roles: ["high_command"] },
        { stage_id: "stage_3_ops", phase: "operational", roles: ["theater_branch_commander"] }
      ],
      major_powers: {
        britain: britainBase,
        germany: germanyBase
      }
    };
  }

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
      britain: britainBase,
      germany: germanyBase
    }
  };
}

/** Builds a Cut-6-valid `FowView` fixture for `allies` / `britain`. */
export function createFowViewFixture(overrides = {}) {
  return {
    viewing_side: "allies",
    turn: 1,
    active_side: "allies",
    active_power: "britain",
    victor: null,
    state_revision: 1,
    map_width: 12,
    map_height: 12,
    weather_zones: { western_europe: "clear" },
    diplomacy: {
      major_powers: {
        britain: {
          side_id: "allies",
          belligerent: true,
          capitulated: false,
          capital_hex: { x: 1, y: 1 },
          morale_bps: 8500,
          mobilization_bps: 7000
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
      minor_nations: {},
      pending_decisions: {}
    },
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
    combat_support: null,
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
    friendly_port_ships: {},
    friendly_task_forces: {},
    friendly_air_wings: {},
    friendly_fixed_attachments: {},
    spotted_ground_units: {
      ger_inf_1: {
        unit_id: "ger_inf_1",
        unit_type_id: "infantry_div",
        owner_nation: { kind: "major", id: "germany" },
        hex: { x: 5, y: 4 },
        strength_bps: 8800,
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

/** Builds a Cut-6-valid `TheaterFowSlice` fixture matching `createFowViewFixture`. */
export function createTheaterFowSliceFixture(theaterCommandId = "theater_west", overrides = {}) {
  const fowView = createFowViewFixture();
  const unitKey = theaterCommandId === "theater_east" ? "uk_inf_east" : "uk_inf_1";
  const subtreeUnits =
    fowView.friendly_ground_units[unitKey] !== undefined
      ? { [unitKey]: structuredClone(fowView.friendly_ground_units[unitKey]) }
      : {};
  const theaterNode =
    fowView.friendly_command_nodes[theaterCommandId] ?? {
      major_power_id: "britain",
      kind: { kind: "theater_branch_command" },
      parent: "uk_high_command"
    };
  return {
    viewing_side: fowView.viewing_side,
    major_power_id: "britain",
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

/** Builds a Cut-6-valid `TurnEventLog` fixture. */
export function createTurnEventLogFixture(overrides = {}) {
  return {
    viewing_side: "allies",
    turn: 1,
    truncated_count: 0,
    entries: [],
    ...overrides
  };
}

/** Builds a Cut-6-valid `CombatReportLog` fixture. */
export function createCombatReportLogFixture(overrides = {}) {
  return {
    viewing_side: "allies",
    turn: 1,
    truncated_count: 0,
    reports: [],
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

/** Builds a schema-valid `EngineStateSummary` fixture. */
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
export function createStage1ReportJson(overrides = {}) {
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
export function createIntelligenceOutputJson(overrides = {}) {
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
export function createCivilianLeadershipOutputJson(overrides = {}) {
  return JSON.stringify({
    side_id: "allies",
    major_power_id: "britain",
    role_id: "uk_civilian",
    turn: 1,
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
    policy_summary: "Prioritize armor research and steady mobilization.",
    industrial_outlook: "Factory capacity steady.",
    strategic_notes: [
      {
        topic: "armor_research",
        priority: 4,
        summary: "Fund tier-2 armor research."
      }
    ],
    ...overrides
  });
}

/** Serializes a Cut-6-valid Stage 2 `HighCommandOutput` JSON string. */
export function createHighCommandOutputJson(overrides = {}) {
  return JSON.stringify({
    side_id: "allies",
    major_power_id: "britain",
    role_id: "uk_hc",
    turn: 1,
    strategic_actions: [
      {
        domain: "economy",
        action: {
          kind: "reinforce_ground_unit",
          unit_id: "uk_inf_1"
        }
      }
    ],
    standing_directives: {
      national_intent: "Hold western approaches and conserve reserves.",
      theater_directives: [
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
    strategic_notes: [
      {
        topic: "western_defense",
        priority: 5,
        summary: "Keep theater_west supplied."
      }
    ],
    ...overrides
  });
}

/** Serializes a Cut-6-valid Stage 3 `TheaterOperationalOutput` JSON string. */
export function createTheaterOperationalOutputJson(overrides = {}) {
  const theaterCommandId = overrides.theater_command_id ?? "theater_west";
  const roleId = overrides.role_id ?? (theaterCommandId === "theater_east" ? "uk_east_cmd" : "uk_west_cmd");
  const unitId = theaterCommandId === "theater_east" ? "uk_inf_east" : "uk_inf_1";
  const targetHex = theaterCommandId === "theater_east" ? { x: 3, y: 8 } : { x: 2, y: 2 };
  const turn = overrides.turn ?? 1;
  return JSON.stringify({
    side_id: "allies",
    major_power_id: "britain",
    theater_command_id: theaterCommandId,
    role_id: roleId,
    turn,
    plan_bundle: {
      operational: {
        major_power_id: "britain",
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
    usage: {
      inputTokens: 400,
      outputTokens: 120,
      cachedInputTokens: 200
    },
    latencyMs: 15,
    modelUsed: "mock-staff-model",
    ...overrides
  };
}

/** Creates an in-memory `EngineTransport` test double recording RPCs and supporting fault injection. */
export function createMockEngineTransport(options = {}) {
  const calls = [];
  let poisonedReason = null;
  const topology = options.roleTopology ?? createRoleTopologyFixture("default");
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

  /** Returns a poison failure immediately if the transport has been poisoned. */
  function checkPoisoned() {
    if (poisonedReason !== null) {
      return { ok: false, error: poisonedReason };
    }
    return null;
  }

  /** Resolves an optional hook or falls back to a default ok value. */
  async function invokeOrDefault(methodName, argumentPayload, defaultProducer) {
    calls.push({ method: methodName, payload: argumentPayload });
    const poisoned = checkPoisoned();
    if (poisoned !== null) {
      return poisoned;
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

  const transport = {
    runtimeKind: options.runtimeKind ?? "custom",
    get isPoisoned() {
      return poisonedReason !== null;
    },
    get calls() {
      return calls;
    },
    get poisonedReason() {
      return poisonedReason;
    },
    poison(reason) {
      calls.push({ method: "poison", payload: reason });
      if (poisonedReason === null) {
        poisonedReason = reason;
      }
    },
    async abiVersion() {
      return invokeOrDefault("abiVersion", undefined, () => options.abiVersion ?? PROTOCOL_ABI_VERSION);
    },
    async initMatch(source, matchSeed) {
      return invokeOrDefault("initMatch", { source, matchSeed }, () =>
        createEngineStateSummaryFixture({
          turn: currentTurn,
          active_side: activeSide,
          active_side_id: activeSide,
          active_power: activePower,
          victor,
          state_hash: currentStateHash,
          role_topology: topology
        })
      );
    },
    async getStateSummary() {
      return invokeOrDefault("getStateSummary", undefined, () =>
        createEngineStateSummaryFixture({
          turn: currentTurn,
          active_side: activeSide,
          active_side_id: activeSide,
          active_power: activePower,
          victor,
          state_hash: currentStateHash,
          role_topology: topology
        })
      );
    },
    async getFowView(sideId = null) {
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
    async getTheaterFowSlice(majorPowerId, theaterCommandId, sideId = null, aoMarginHexes = null) {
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
    async getTurnLogs(sideId = null) {
      return invokeOrDefault("getTurnLogs", { sideId }, () => ({
        turn_event_log: createTurnEventLogFixture({
          viewing_side: sideId ?? activeSide,
          turn: currentTurn
        }),
        combat_reports: createCombatReportLogFixture({
          viewing_side: sideId ?? activeSide,
          turn: currentTurn
        })
      }));
    },
    async beginStage2() {
      return invokeOrDefault("beginStage2", undefined, () =>
        createEngineStateSummaryFixture({
          turn: currentTurn,
          active_side: activeSide,
          active_side_id: activeSide,
          active_power: activePower,
          victor,
          stage: "stage2_strategic",
          state_hash: currentStateHash,
          role_topology: topology
        })
      );
    },
    async getStage2DeltaSummary() {
      return invokeOrDefault("getStage2DeltaSummary", undefined, () =>
        createStage2aDeltaSummaryFixture({
          major_power_id: activePower,
          turn: currentTurn
        })
      );
    },
    async finishStage2() {
      return invokeOrDefault("finishStage2", undefined, () => ({
        view: createFowViewFixture({
          viewing_side: activeSide,
          turn: currentTurn,
          active_side: activeSide,
          active_power: activePower,
          victor
        }),
        delta: createStage2aDeltaSummaryFixture({
          major_power_id: activePower,
          turn: currentTurn
        })
      }));
    },
    async validateAction(action) {
      return invokeOrDefault("validateAction", action, () => ({ valid: true }));
    },
    async applyAction(action) {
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
    async executeTheaterPlan(request) {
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
    async endTurn() {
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
          turn_event_log: createTurnEventLogFixture({
            viewing_side: completedSide,
            turn: completedTurn
          }),
          combat_reports: createCombatReportLogFixture({
            viewing_side: completedSide,
            turn: completedTurn
          }),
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

  return transport;
}

/** Creates a mock Cut 14 `WasmBridgeModule` tracking instance lifecycles and trap injection. */
export function createMockWasmBridgeModule(options = {}) {
  const initCalls = [];
  const createdInstances = [];

  const wasmModule = {
    async initWasm(initOptions) {
      const instanceIndex = createdInstances.length;
      initCalls.push(initOptions ?? {});
      const instanceRecord = {
        index: instanceIndex,
        freeCount: 0,
        requests: [],
        abiVersion() {
          const overrideAbi =
            typeof options.abiVersionForInstance === "function"
              ? options.abiVersionForInstance(instanceIndex)
              : options.abiVersion;
          return overrideAbi ?? PROTOCOL_ABI_VERSION;
        },
        handleRequest(requestJson) {
          const parsedRequest = JSON.parse(requestJson);
          instanceRecord.requests.push(parsedRequest);
          if (typeof options.onRequest === "function") {
            return options.onRequest(parsedRequest, instanceIndex, instanceRecord);
          }
          if (parsedRequest.op === "abi_version") {
            return JSON.stringify({ kind: "abi_version", abi_version: instanceRecord.abiVersion() });
          }
          if (parsedRequest.op === "init_match" || parsedRequest.op === "get_state_summary") {
            return JSON.stringify({
              kind: "state_summary",
              summary: createEngineStateSummaryFixture()
            });
          }
          if (parsedRequest.op === "shutdown") {
            return JSON.stringify({ kind: "shutdown_ack" });
          }
          return JSON.stringify({
            kind: "error",
            error: {
              code: "UNSUPPORTED_OPERATION",
              validation_error: null,
              fow_error_code: null,
              message: "Unsupported mock WASM request."
            }
          });
        },
        free() {
          instanceRecord.freeCount += 1;
        }
      };
      createdInstances.push(instanceRecord);
      return instanceRecord;
    }
  };

  return { wasmModule, initCalls, createdInstances };
}

/** Asserts that none of the forbidden canary substrings appear in `text`. */
export function assertNoSecretLeaked(label, text, forbiddenCanaries) {
  for (const canary of forbiddenCanaries) {
    assert.equal(
      text.includes(canary),
      false,
      `Expected zero leakage of "${canary}" in ${label}`
    );
  }
}
