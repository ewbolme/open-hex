/**
 * Node CLI configuration loaders (`RuntimeOrchestratorConfig` with in-memory
 * `apiKeyEnv` resolution and `LocalLauncherConfig` non-secret validation) plus
 * the built-in CLI `--mode mock` deterministic schema-valid responder
 * (`design.md` §2.2.3, §2.3.5).
 */

import fs from "node:fs";
import type { RoleTopology } from "@open-hex/protocol-types";
import {
  CONFIG_VERSION,
  CREDENTIAL_CONFIG_KEYS,
  type LlmCallRequest,
  type LlmProviderAdapter,
  type LocalLauncherConfig,
  MAX_CALL_TIMEOUT_MS,
  type OrchestratorResult,
  type RuntimeOrchestratorConfig,
  createMockProviderAdapter,
  validateRuntimeConfig
} from "@open-hex/llm-orchestrator";
import { API_KEY_ENV_PATTERN } from "../../dist/browser/config.js";
import {
  compareCodePoints,
  errorResult,
  findUnknownObjectKey,
  isPlainObject,
  isSafeIntegerInRange,
  okResult,
  parseJsonSafely
} from "../../dist/browser/shared_helpers.js";

/** Allowed keys on `LocalLauncherConfig` (`open-hex-cli serve --config`). */
const LOCAL_LAUNCHER_CONFIG_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "config_version",
  "port",
  "callTimeoutMs",
  "proxyMaxRequestBytes",
  "proxyMaxResponseBytes"
]);

/** Set of credential/endpoint keys explicitly forbidden in launcher configs. */
const CREDENTIAL_KEY_SET: ReadonlySet<string> = new Set(CREDENTIAL_CONFIG_KEYS);

/** Reads and parses a JSON configuration file without reflecting raw syntax excerpts. */
function readJsonConfigFile(filePath: string): OrchestratorResult<Record<string, unknown>> {
  let rawText: string;
  try {
    rawText = fs.readFileSync(filePath, "utf8");
  } catch {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Configuration file could not be read: "${filePath}".`,
      false
    );
  }
  const parsed = parseJsonSafely(rawText);
  if (!parsed.ok || !isPlainObject(parsed.value)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Configuration file "${filePath}" does not contain a valid JSON object.`,
      false
    );
  }
  return okResult(parsed.value);
}

/**
 * Loads a Node CLI `RuntimeOrchestratorConfig` file, rejects `proxyUrl`, resolves
 * and strips `apiKeyEnv` strictly in memory against `environment` (failing closed
 * on unset, empty, or syntactically invalid `apiKeyEnv` even on loopback profiles),
 * and delegates to browser-safe `validateRuntimeConfig`.
 *
 * @param configPath - Filesystem path to the runtime configuration JSON file.
 * @param environment - Environment variable map supplying `apiKeyEnv` values.
 * @returns Validated `RuntimeOrchestratorConfig` with resolved `apiKey`s, or structured error.
 */
export function loadNodeRuntimeConfigFile(
  configPath: string,
  environment: Readonly<Record<string, string | undefined>>
): OrchestratorResult<RuntimeOrchestratorConfig> {
  const fileResult = readJsonConfigFile(configPath);
  if (!fileResult.ok) {
    return fileResult;
  }
  const rawConfig = fileResult.value;
  if (rawConfig.config_version !== CONFIG_VERSION) {
    return errorResult(
      "INCOMPATIBLE_CONFIG_VERSION",
      `Unsupported config_version "${String(rawConfig.config_version)}" in "${configPath}"; expected "${CONFIG_VERSION}".`,
      false
    );
  }
  if (rawConfig.proxyUrl !== undefined) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Node CLI runtime configuration forbids browser-only proxyUrl.",
      false
    );
  }
  if (!isPlainObject(rawConfig.providers)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Runtime configuration requires a providers object.",
      false
    );
  }

  const resolvedProviders: Record<string, Record<string, unknown>> = {};
  for (const [providerKey, rawProfile] of Object.entries(rawConfig.providers)) {
    if (!isPlainObject(rawProfile)) {
      return errorResult(
        "INVALID_CONFIGURATION",
        `Provider entry "${providerKey}" must be a plain object.`,
        false
      );
    }
    const nextProfile: Record<string, unknown> = { ...rawProfile };
    if (nextProfile.apiKeyEnv !== undefined) {
      if (
        typeof nextProfile.apiKeyEnv !== "string" ||
        !API_KEY_ENV_PATTERN.test(nextProfile.apiKeyEnv)
      ) {
        return errorResult(
          "INVALID_CONFIGURATION",
          `Provider "${providerKey}" declares invalid apiKeyEnv identifier syntax.`,
          false
        );
      }
      const environmentVariableName = nextProfile.apiKeyEnv;
      const environmentValue = environment[environmentVariableName];
      if (typeof environmentValue !== "string" || environmentValue.trim().length === 0) {
        return errorResult(
          "INVALID_CONFIGURATION",
          `Environment variable "${environmentVariableName}" required by provider "${providerKey}" is unset or empty.`,
          false
        );
      }
      nextProfile.apiKey = environmentValue;
      delete nextProfile.apiKeyEnv;
    }
    resolvedProviders[providerKey] = nextProfile;
  }

  return validateRuntimeConfig({
    ...rawConfig,
    providers: resolvedProviders
  });
}

/**
 * Loads and validates a fail-closed non-secret `LocalLauncherConfig` for `open-hex-cli serve --config`.
 *
 * Rejects `"providers"`, all `CREDENTIAL_CONFIG_KEYS`, unknown keys, incompatible
 * `config_version`, and out-of-range numeric bounds.
 *
 * @param configPath - Filesystem path to the launcher config JSON file.
 * @returns Validated `LocalLauncherConfig` on success, or `INCOMPATIBLE_CONFIG_VERSION` / `INVALID_CONFIGURATION`.
 */
export function loadLocalLauncherConfigFile(
  configPath: string
): OrchestratorResult<LocalLauncherConfig> {
  const fileResult = readJsonConfigFile(configPath);
  if (!fileResult.ok) {
    return fileResult;
  }
  const rawConfig = fileResult.value;
  if (rawConfig.config_version !== CONFIG_VERSION) {
    return errorResult(
      "INCOMPATIBLE_CONFIG_VERSION",
      `Unsupported launcher config_version "${String(rawConfig.config_version)}"; expected "${CONFIG_VERSION}".`,
      false
    );
  }
  if (Object.hasOwn(rawConfig, "providers")) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Launcher config forbids provider definitions; supply credentials only in browser or run --config.",
      false
    );
  }
  for (const key of Object.keys(rawConfig)) {
    if (CREDENTIAL_KEY_SET.has(key)) {
      return errorResult(
        "INVALID_CONFIGURATION",
        `Launcher config forbids credential key "${key}".`,
        false
      );
    }
  }
  const unknownKey = findUnknownObjectKey(rawConfig, LOCAL_LAUNCHER_CONFIG_ALLOWED_KEYS);
  if (unknownKey !== null) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Unknown key "${unknownKey}" in launcher config.`,
      false
    );
  }
  if (rawConfig.port !== undefined && !isSafeIntegerInRange(rawConfig.port, 1024, 65535)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Launcher config port must be an integer in 1024..=65535.",
      false
    );
  }
  if (
    rawConfig.callTimeoutMs !== undefined &&
    !isSafeIntegerInRange(rawConfig.callTimeoutMs, 1, MAX_CALL_TIMEOUT_MS)
  ) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Launcher config callTimeoutMs must be an integer in 1..=${MAX_CALL_TIMEOUT_MS}.`,
      false
    );
  }
  if (
    rawConfig.proxyMaxRequestBytes !== undefined &&
    !isSafeIntegerInRange(rawConfig.proxyMaxRequestBytes, 1, Number.MAX_SAFE_INTEGER)
  ) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Launcher config proxyMaxRequestBytes must be a positive integer.",
      false
    );
  }
  if (
    rawConfig.proxyMaxResponseBytes !== undefined &&
    !isSafeIntegerInRange(rawConfig.proxyMaxResponseBytes, 1, Number.MAX_SAFE_INTEGER)
  ) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Launcher config proxyMaxResponseBytes must be a positive integer.",
      false
    );
  }

  return okResult(rawConfig as unknown as LocalLauncherConfig);
}

/** Extracts Bucket 1 `header` fields from an assembled Cut 6 `dynamicContext` string. */
function extractBucketOneHeader(dynamicContext: string): Record<string, unknown> {
  const lines = dynamicContext.split("\n");
  if (lines.length >= 2) {
    const parsed = parseJsonSafely(lines[1]!);
    if (parsed.ok && isPlainObject(parsed.value) && isPlainObject(parsed.value.header)) {
      return parsed.value.header;
    }
  }
  return {};
}

/** Lists sorted active `theater_branch_command` IDs for `majorPowerId` from `roleTopology`. */
function listActiveTheaterIds(roleTopology: RoleTopology, majorPowerId: string): string[] {
  const powerTopology = roleTopology.major_powers[majorPowerId];
  if (!powerTopology) {
    return [];
  }
  return Object.entries(powerTopology.command_tree)
    .filter(([, node]) => node.kind === "theater_branch_command")
    .map(([nodeId]) => nodeId)
    .sort(compareCodePoints);
}

/**
 * Creates the built-in deterministic schema-valid no-op/hold mock provider used by
 * `open-hex-cli run --mode mock` and `open-hex-cli step --run-llm-turn --mode mock`.
 *
 * @param getRoleTopology - Accessor returning the live scenario's `RoleTopology`.
 * @param providerId - Provider identifier bound in the synthetic runtime config.
 * @returns Zero-network `LlmProviderAdapter` producing Cut-6-valid Stage 1–3 outputs.
 */
export function createBuiltInCliMockProvider(
  getRoleTopology: () => RoleTopology,
  providerId = "cli_mock"
): LlmProviderAdapter {
  return createMockProviderAdapter(
    (request: LlmCallRequest) => {
      const header = extractBucketOneHeader(request.dynamicContext);
      const roleTopology = getRoleTopology();
      const majorPowerId = request.correlation.major_power_id;
      const roleId = request.correlation.role_id;
      const turn = request.correlation.turn_seq;
      const powerTopology = roleTopology.major_powers[majorPowerId];
      const sideId =
        typeof header.side_id === "string"
          ? header.side_id
          : powerTopology?.side_id ?? "allies";
      const phase = typeof header.phase === "string" ? header.phase : "report";
      const theaterCommandId =
        typeof header.theater_command_id === "string"
          ? header.theater_command_id
          : powerTopology?.roles[roleId]?.command_node_id ?? "";
      const activeTheaters = listActiveTheaterIds(roleTopology, majorPowerId);

      let payload: Record<string, unknown>;
      if (request.archetype === "intelligence_office") {
        payload = {
          side_id: sideId,
          major_power_id: majorPowerId,
          role_id: roleId,
          turn,
          strategic_intel_summary: "Mock intelligence summary: maintaining baseline observation.",
          estimated_enemy_spare_resources: "Unknown reserves.",
          inferred_enemy_priorities: ["Maintain defensive posture"],
          estimated_whereabouts: [],
          sector_assessments: [],
          sector_briefs: activeTheaters.map((theaterId) => ({
            theater_command_id: theaterId,
            threat_summary: "No immediate confirmed assault detected.",
            priority_targets: [],
            suspected_enemy_intent: "Holding current lines."
          }))
        };
      } else if (request.archetype === "civilian_leadership") {
        payload = {
          side_id: sideId,
          major_power_id: majorPowerId,
          role_id: roleId,
          turn,
          strategic_actions: [],
          policy_summary: "Conserving industrial capacity.",
          industrial_outlook: "Production steady.",
          strategic_notes: []
        };
      } else if (request.archetype === "high_command") {
        payload = {
          side_id: sideId,
          major_power_id: majorPowerId,
          role_id: roleId,
          turn,
          strategic_actions: [],
          standing_directives: {
            national_intent: "Maintain defensive cohesion across all active theaters.",
            theater_directives: activeTheaters.map((theaterId) => ({
              theater_command_id: theaterId,
              posture_guidance: "defensive",
              priority: 5,
              objectives_summary: "Hold assigned positions.",
              constraints: []
            }))
          },
          strategic_notes: []
        };
      } else if (phase === "operational") {
        payload = {
          side_id: sideId,
          major_power_id: majorPowerId,
          theater_command_id: theaterCommandId,
          role_id: roleId,
          turn,
          plan_bundle: {
            operational: {
              major_power_id: majorPowerId,
              theater_command_id: theaterCommandId,
              role_id: roleId,
              turn,
              posture: "defensive",
              objectives: [],
              notes: "Mock hold plan."
            },
            air: null,
            naval: null
          },
          commander_summary: "Holding assigned defensive positions."
        };
      } else {
        payload = {
          side_id: sideId,
          major_power_id: majorPowerId,
          theater_command_id: theaterCommandId,
          role_id: roleId,
          turn,
          sector_status: "holding",
          frontline_assessment: "Mock report: defensive positions steady.",
          logistics_and_supply_summary: "Supply lines intact.",
          enemy_activity_summary: "No major hostile movement observed.",
          recommended_priorities: ["Hold sector lines"],
          resource_requests: []
        };
      }

      return {
        ok: true,
        value: {
          rawText: JSON.stringify(payload),
          finishReason: "stop",
          usage: { inputTokens: 120, outputTokens: 80, cachedInputTokens: 0 },
          latencyMs: 1,
          modelUsed: "cli-mock-model"
        }
      };
    },
    { providerId, kind: "mock" }
  );
}
