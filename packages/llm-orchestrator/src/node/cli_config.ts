/**
 * Node CLI configuration file loaders (`RuntimeOrchestratorConfig` with in-memory
 * `apiKeyEnv` resolution and non-secret `LocalLauncherConfig` validation)
 * (`design.md` §2.2.3, §2.3.5).
 */

import {
  CONFIG_VERSION,
  CREDENTIAL_CONFIG_KEYS,
  type LocalLauncherConfig,
  MAX_CALL_TIMEOUT_MS,
  type OrchestratorResult,
  type RuntimeOrchestratorConfig,
  validateRuntimeConfig
} from "@open-hex/llm-orchestrator";
import { API_KEY_ENV_PATTERN } from "../../dist/browser/config.js";
import {
  errorResult,
  findUnknownObjectKey,
  formatUntrustedPrimitiveSafely,
  isPlainObject,
  isSafeIntegerInRange,
  okResult,
  parseJsonSafely
} from "../../dist/browser/shared_helpers.js";
import { readBoundedRegularUtf8File } from "./node_utils.js";

/** Maximum permitted size in bytes for operator JSON configuration files (1 MiB). */
const MAX_CONFIG_FILE_BYTES = 1_048_576;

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

/** Reads and parses a bounded regular JSON configuration file without reflecting syntax excerpts. */
function readJsonConfigFile(filePath: string): OrchestratorResult<Record<string, unknown>> {
  const fileTextResult = readBoundedRegularUtf8File(
    filePath,
    MAX_CONFIG_FILE_BYTES,
    "INVALID_CONFIGURATION",
    "Configuration file"
  );
  if (!fileTextResult.ok) {
    return fileTextResult;
  }
  const parsed = parseJsonSafely(fileTextResult.value);
  if (!parsed.ok || !isPlainObject(parsed.value)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Configuration file "${filePath}" does not contain a valid JSON object.`,
      false
    );
  }
  return okResult(parsed.value);
}

/** Resolves and strips `apiKeyEnv` strictly in memory for every declared provider profile. */
function resolveProviderApiKeyEnvEntries(
  rawProviders: Record<string, unknown>,
  environment: Readonly<Record<string, string | undefined>>
): OrchestratorResult<Record<string, Record<string, unknown>>> {
  const resolvedProviders: Record<string, Record<string, unknown>> = {};
  for (const [providerKey, rawProfile] of Object.entries(rawProviders)) {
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
  return okResult(resolvedProviders);
}

/**
 * Loads a Node CLI `RuntimeOrchestratorConfig` file, rejects `proxyUrl`, resolves
 * and strips `apiKeyEnv` strictly in memory against `environment` (failing closed
 * on unset, empty, or syntactically invalid `apiKeyEnv` even on loopback profiles),
 * and delegates to browser-safe `validateRuntimeConfig`.
 *
 * @param configPath - Filesystem path to the runtime configuration JSON file.
 * @param environment - Environment variable map supplying `apiKeyEnv` values.
 * @returns Validated `RuntimeOrchestratorConfig` with resolved `apiKey`s, or
 * `INCOMPATIBLE_CONFIG_VERSION` / `INVALID_CONFIGURATION` / `TRANSPORT_SECURITY_VIOLATION`.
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
      `Unsupported config_version "${formatUntrustedPrimitiveSafely(rawConfig.config_version)}" in "${configPath}"; expected "${CONFIG_VERSION}".`,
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

  const resolvedProvidersResult = resolveProviderApiKeyEnvEntries(rawConfig.providers, environment);
  if (!resolvedProvidersResult.ok) {
    return resolvedProvidersResult;
  }

  return validateRuntimeConfig({
    ...rawConfig,
    providers: resolvedProvidersResult.value
  });
}

/** Validates numeric field bounds on a parsed `LocalLauncherConfig` record. */
function validateLauncherConfigBounds(rawConfig: Record<string, unknown>): OrchestratorResult<void> {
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
  return okResult(undefined);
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
      `Unsupported launcher config_version "${formatUntrustedPrimitiveSafely(rawConfig.config_version)}"; expected "${CONFIG_VERSION}".`,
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
  const boundsCheck = validateLauncherConfigBounds(rawConfig);
  if (!boundsCheck.ok) {
    return boundsCheck;
  }

  return okResult(rawConfig as unknown as LocalLauncherConfig);
}
