/**
 * Shared `open-hex-cli` flag parsing, scenario-source resolution, transport construction,
 * and runtime configuration/provider bundle builders (`design.md` §2.3.5).
 */

import fs from "node:fs";
import path from "node:path";
import type { MajorPowerId, RoleTopology, ScenarioLoadSource } from "@open-hex/protocol-types";
import {
  CONFIG_VERSION,
  type EngineTransport,
  type LlmProviderAdapter,
  MAX_OPENHEX_BASE64_DECODED_BYTES,
  type OrchestratorResult,
  type RuntimeOrchestratorConfig,
  type SecretScrubContext,
  createHttpProviderAdapter,
  createWasmEngineTransport
} from "@open-hex/llm-orchestrator";
import { buildScrubContextFromConfig } from "../../dist/browser/security.js";
import {
  compareCodePoints,
  errorResult,
  isSafeIntegerInRange,
  isValidMatchSeedHex,
  okResult
} from "../../dist/browser/shared_helpers.js";
import { loadNodeRuntimeConfigFile } from "./cli_config.js";
import type { ResolvedCliIo } from "./cli_formatters.js";
import { createBuiltInCliMockProvider } from "./cli_mock_provider.js";
import { hasZipLocalFileSignature } from "./node_utils.js";
import { packScenarioDirToOpenHexBytes } from "./scenario_zip_packer.js";
import { createStdioEngineTransport } from "./stdio_transport.js";

/** Deterministic default match seed used when `--seed` is omitted with `--scenario`. */
export const DEFAULT_CLI_MATCH_SEED = "0000000000000001";

/** Supported execution modes for `open-hex-cli run` and `open-hex-cli step --run-llm-turn`. */
export type CliExecutionMode = "llm" | "mock" | "fallback";

/** Validated runtime configuration, provider adapter map, scrub context, and fallback flag. */
export interface PreparedCliRuntime {
  readonly config: RuntimeOrchestratorConfig;
  readonly providers: Readonly<Record<string, LlmProviderAdapter>>;
  readonly scrubContext: SecretScrubContext;
  readonly fallbackOnlyAll: boolean;
}

/**
 * Resolves and normalizes a CLI path against `cwd`, stripping trailing separators and
 * dot segments consistently before `lstat` symlink checks.
 *
 * @param cwd - Working directory supplied by `ResolvedCliIo`.
 * @param rawPath - Caller-provided relative or absolute filesystem path string.
 * @returns Normalized absolute filesystem path.
 */
export function resolveCliPath(cwd: string, rawPath: string): string {
  return path.resolve(cwd, rawPath);
}

/**
 * Parses a strict base-10 integer CLI flag value within `[minimum, maximum]`.
 *
 * @param rawValue - Raw string flag value from `parseArgs`.
 * @param flagName - Flag label included in error diagnostics (e.g. `"--turns"`).
 * @param minimum - Inclusive lower bound.
 * @param maximum - Inclusive upper bound.
 * @returns Parsed safe integer on success, or `INVALID_CONFIGURATION`.
 */
export function parseStrictIntegerFlag(
  rawValue: string,
  flagName: string,
  minimum: number,
  maximum: number
): OrchestratorResult<number> {
  const trimmedValue = rawValue.trim();
  if (!/^-?\d+$/.test(trimmedValue)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Flag ${flagName} must be an integer in ${minimum}..=${maximum}.`,
      false
    );
  }
  const parsedValue = Number(trimmedValue);
  if (!isSafeIntegerInRange(parsedValue, minimum, maximum)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Flag ${flagName} must be an integer in ${minimum}..=${maximum}.`,
      false
    );
  }
  return okResult(parsedValue);
}

/**
 * Resolves an optional `--seed` flag to a canonical 16-character lowercase hex match seed.
 *
 * @param rawSeed - Optional `--seed` flag string.
 * @returns Validated seed (defaulting to `DEFAULT_CLI_MATCH_SEED`), or `INVALID_CONFIGURATION`.
 */
export function resolveAndValidateSeed(rawSeed: string | undefined): OrchestratorResult<string> {
  const seed = rawSeed ?? DEFAULT_CLI_MATCH_SEED;
  if (!isValidMatchSeedHex(seed)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "--seed must be a 16-character lowercase hexadecimal string.",
      false
    );
  }
  return okResult(seed);
}

/**
 * Parses and validates `--mode <llm|mock|fallback>`, applying `defaultMode` when omitted.
 *
 * @param rawMode - Optional `--mode` flag value.
 * @param defaultMode - Default execution mode when `--mode` is omitted.
 * @returns Validated `CliExecutionMode`, or `INVALID_CONFIGURATION`.
 */
export function parseCliExecutionMode(
  rawMode: string | undefined,
  defaultMode: CliExecutionMode
): OrchestratorResult<CliExecutionMode> {
  const candidate = rawMode ?? defaultMode;
  if (candidate !== "llm" && candidate !== "mock" && candidate !== "fallback") {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Unsupported --mode "${candidate}"; expected llm, mock, or fallback.`,
      false
    );
  }
  return okResult(candidate);
}

/**
 * Resolves a `--scenario <dir|.openhex>` path into a Cut 5 `ScenarioLoadSource`,
 * rejecting symlinks, non-ZIP archives, and archives exceeding `MAX_OPENHEX_BASE64_DECODED_BYTES`.
 *
 * @param rawScenarioPath - Caller-provided scenario directory or `.openhex` file path.
 * @param cwd - Working directory used to resolve relative paths.
 * @returns Validated `ScenarioLoadSource`, or `SCENARIO_ARCHIVE_ERROR`.
 */
export function resolveScenarioLoadSource(
  rawScenarioPath: string,
  cwd: string
): OrchestratorResult<ScenarioLoadSource> {
  const resolvedPath = resolveCliPath(cwd, rawScenarioPath);
  let targetStat: fs.Stats;
  try {
    targetStat = fs.lstatSync(resolvedPath);
  } catch {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      `Scenario path does not exist: "${rawScenarioPath}".`,
      false
    );
  }
  if (targetStat.isSymbolicLink()) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Scenario path must not be a symbolic link.",
      false
    );
  }
  if (targetStat.isDirectory()) {
    return okResult({ kind: "directory_path", path: resolvedPath });
  }
  if (targetStat.isFile()) {
    if (targetStat.size < 4 || targetStat.size > MAX_OPENHEX_BASE64_DECODED_BYTES) {
      return errorResult(
        "SCENARIO_ARCHIVE_ERROR",
        `Scenario archive size is outside valid bounds (<= ${MAX_OPENHEX_BASE64_DECODED_BYTES} bytes).`,
        false
      );
    }
    let bytes: Buffer;
    try {
      bytes = fs.readFileSync(resolvedPath);
    } catch {
      return errorResult(
        "SCENARIO_ARCHIVE_ERROR",
        `Failed to read scenario archive "${rawScenarioPath}".`,
        false
      );
    }
    if (bytes.byteLength < 4 || bytes.byteLength > MAX_OPENHEX_BASE64_DECODED_BYTES) {
      return errorResult(
        "SCENARIO_ARCHIVE_ERROR",
        `Scenario archive size is outside valid bounds (<= ${MAX_OPENHEX_BASE64_DECODED_BYTES} bytes).`,
        false
      );
    }
    if (!hasZipLocalFileSignature(bytes)) {
      return errorResult(
        "SCENARIO_ARCHIVE_ERROR",
        `Scenario archive "${rawScenarioPath}" does not start with a valid ZIP header.`,
        false
      );
    }
    return okResult({
      kind: "open_hex_archive_base64",
      openhex_base64: bytes.toString("base64")
    });
  }
  return errorResult(
    "SCENARIO_ARCHIVE_ERROR",
    "Scenario path must be a regular .openhex archive file or unpacked directory.",
    false
  );
}

/**
 * Validates `--engine <stdio|wasm>` and constructs the corresponding `EngineTransport`.
 *
 * @param engineFlag - Optional `--engine` flag (`"stdio"` or `"wasm"`, defaulting to `"stdio"`).
 * @param engineBinFlag - Optional explicit `--engine-bin` path for stdio transport.
 * @param io - Resolved CLI I/O environment and working directory.
 * @returns Connected `EngineTransport`, or `INVALID_CONFIGURATION` / `ENGINE_TRANSPORT_ERROR`.
 */
export async function createCliEngineTransport(
  engineFlag: string | undefined,
  engineBinFlag: string | undefined,
  io: ResolvedCliIo
): Promise<OrchestratorResult<EngineTransport>> {
  const engineKind = engineFlag ?? "stdio";
  if (engineKind !== "stdio" && engineKind !== "wasm") {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Unsupported --engine "${engineKind}"; expected "stdio" or "wasm".`,
      false
    );
  }
  if (engineKind === "wasm") {
    return await createWasmEngineTransport({
      packScenarioDir: packScenarioDirToOpenHexBytes
    });
  }
  return await createStdioEngineTransport({
    engineBin: engineBinFlag ? resolveCliPath(io.cwd, engineBinFlag) : undefined,
    env: io.env,
    installSignalHandlers: false
  });
}

/** Prepares live `--mode llm` configuration and HTTP/mock provider adapters. */
function prepareLlmRuntime(
  configFlag: string | undefined,
  io: ResolvedCliIo,
  getRoleTopology: () => RoleTopology
): OrchestratorResult<PreparedCliRuntime> {
  if (!configFlag) {
    return errorResult("INVALID_CONFIGURATION", "Mode 'llm' requires --config <config.json>.", false);
  }
  const configResult = loadNodeRuntimeConfigFile(resolveCliPath(io.cwd, configFlag), io.env);
  if (!configResult.ok) {
    return configResult;
  }
  const config = configResult.value;
  const scrubContext = buildScrubContextFromConfig(config);
  const providers: Record<string, LlmProviderAdapter> = {};
  for (const [providerKey, profile] of Object.entries(config.providers)) {
    if (profile.kind === "mock") {
      providers[providerKey] = createBuiltInCliMockProvider(
        getRoleTopology,
        profile.providerId,
        profile.kind
      );
    } else {
      const adapterResult = createHttpProviderAdapter(profile, { scrubContext });
      if (!adapterResult.ok) {
        return adapterResult;
      }
      providers[providerKey] = adapterResult.value;
    }
  }
  return okResult({ config, providers, scrubContext, fallbackOnlyAll: false });
}

/** Prepares offline `--mode mock` adapters preserving each configured profile's `kind`. */
function prepareMockRuntime(
  configFlag: string | undefined,
  io: ResolvedCliIo,
  getRoleTopology: () => RoleTopology
): OrchestratorResult<PreparedCliRuntime> {
  if (configFlag) {
    const configResult = loadNodeRuntimeConfigFile(resolveCliPath(io.cwd, configFlag), io.env);
    if (!configResult.ok) {
      return configResult;
    }
    const config = configResult.value;
    const providers: Record<string, LlmProviderAdapter> = {};
    for (const [providerKey, profile] of Object.entries(config.providers)) {
      providers[providerKey] = createBuiltInCliMockProvider(
        getRoleTopology,
        profile.providerId,
        profile.kind
      );
    }
    return okResult({
      config,
      providers,
      scrubContext: buildScrubContextFromConfig(config),
      fallbackOnlyAll: false
    });
  }

  const roleTopology = getRoleTopology();
  const powerProviderMap: Record<MajorPowerId, string> = {};
  for (const powerId of Object.keys(roleTopology.major_powers).sort(compareCodePoints)) {
    powerProviderMap[powerId] = "cli_mock";
  }
  const syntheticConfig: RuntimeOrchestratorConfig = {
    config_version: CONFIG_VERSION,
    providers: {
      cli_mock: {
        providerId: "cli_mock",
        kind: "mock",
        baseUrl: "https://mock.openhex.invalid/v1",
        defaultModel: "cli-mock-model"
      }
    },
    powerProviderMap,
    fallbackMode: "hold"
  };
  return okResult({
    config: syntheticConfig,
    providers: { cli_mock: createBuiltInCliMockProvider(getRoleTopology, "cli_mock", "mock") },
    scrubContext: {},
    fallbackOnlyAll: false
  });
}

/** Prepares zero-LLM `--mode fallback` configuration while optionally validating `--config`. */
function prepareFallbackRuntime(
  configFlag: string | undefined,
  io: ResolvedCliIo
): OrchestratorResult<PreparedCliRuntime> {
  if (configFlag) {
    const configResult = loadNodeRuntimeConfigFile(resolveCliPath(io.cwd, configFlag), io.env);
    if (!configResult.ok) {
      return configResult;
    }
    return okResult({
      config: { ...configResult.value, powerProviderMap: {} },
      providers: {},
      scrubContext: buildScrubContextFromConfig(configResult.value),
      fallbackOnlyAll: true
    });
  }
  return okResult({
    config: {
      config_version: CONFIG_VERSION,
      providers: {},
      powerProviderMap: {},
      fallbackMode: "hold"
    },
    providers: {},
    scrubContext: {},
    fallbackOnlyAll: true
  });
}

/**
 * Validates and constructs runtime configuration, provider adapters, and scrub context
 * for `--mode llm`, `--mode mock`, or `--mode fallback`.
 *
 * @param mode - Selected CLI execution mode.
 * @param configFlag - Optional `--config` path string.
 * @param io - Resolved CLI environment and working directory.
 * @param getRoleTopology - Lazy accessor returning the live scenario's `RoleTopology`.
 * @returns Prepared runtime bundle, or structured configuration/security error.
 */
export function prepareRuntimeConfigAndProviders(
  mode: CliExecutionMode,
  configFlag: string | undefined,
  io: ResolvedCliIo,
  getRoleTopology: () => RoleTopology
): OrchestratorResult<PreparedCliRuntime> {
  if (mode === "llm") {
    return prepareLlmRuntime(configFlag, io, getRoleTopology);
  }
  if (mode === "mock") {
    return prepareMockRuntime(configFlag, io, getRoleTopology);
  }
  return prepareFallbackRuntime(configFlag, io);
}

/**
 * Returns `preloadedRuntime` when already validated before engine spawn, or builds
 * a fresh runtime bundle using `prepareRuntimeConfigAndProviders`.
 *
 * @param preloadedRuntime - Optional pre-validated runtime bundle.
 * @param mode - Selected CLI execution mode.
 * @param configFlag - Optional `--config` path string.
 * @param io - Resolved CLI environment and working directory.
 * @param getRoleTopology - Lazy accessor returning the live scenario's `RoleTopology`.
 * @returns Resolved `PreparedCliRuntime`, or structured configuration error.
 */
export function resolveRuntimeBundle(
  preloadedRuntime: PreparedCliRuntime | null,
  mode: CliExecutionMode,
  configFlag: string | undefined,
  io: ResolvedCliIo,
  getRoleTopology: () => RoleTopology
): OrchestratorResult<PreparedCliRuntime> {
  if (preloadedRuntime !== null) {
    return okResult(preloadedRuntime);
  }
  return prepareRuntimeConfigAndProviders(mode, configFlag, io, getRoleTopology);
}
