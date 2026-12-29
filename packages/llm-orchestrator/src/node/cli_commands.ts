/**
 * Modular command handlers, scenario/transport builders, JSONL telemetry logging,
 * human-readable plain-text formatters, and deterministic exit-code mapping for
 * `open-hex-cli` (`run`, `inspect`, `step`, `replay`, `serve`) (`design.md` §2.3.5).
 */

import fs from "node:fs";
import path from "node:path";
import type {
  EngineStateSummary,
  FowView,
  MajorPowerId,
  RoleTopology,
  ScenarioLoadSource,
  TurnAction
} from "@open-hex/protocol-types";
import {
  CONFIG_VERSION,
  DEFAULT_BENCHMARK_MAX_FALLBACK_RATE,
  DEFAULT_LAUNCHER_HOST,
  DEFAULT_LAUNCHER_PORT,
  MAX_OPENHEX_BASE64_DECODED_BYTES,
  PROTOCOL_ABI_VERSION,
  type CliReplayStreamEntry,
  type CliRuntimeIo,
  type CliSessionCheckpoint,
  type CliSessionFile,
  type EngineTransport,
  type FallbackCause,
  type LlmProviderAdapter,
  type LocalLauncherConfig,
  type OrchestratorError,
  type OrchestratorErrorCode,
  type OrchestratorResult,
  type PowerTurnMemoryState,
  type PowerTurnOutcome,
  type RoleDispatchRecord,
  type RuntimeOrchestratorConfig,
  type SecretScrubContext,
  type StaffDispatchEntry,
  createHttpProviderAdapter,
  createWasmEngineTransport,
  runMajorPowerTurn,
  runMatchLoop,
  scrubSecrets
} from "@open-hex/llm-orchestrator";
import { describeFallbackCausePlain } from "../../dist/browser/coordinator_helpers.js";
import { buildScrubContextFromConfig, scrubJsonValueStrings } from "../../dist/browser/security.js";
import {
  compareCodePoints,
  errorResult,
  isPlainObject,
  isSafeIntegerInRange,
  isValidMatchSeedHex,
  okResult,
  parseJsonSafely
} from "../../dist/browser/shared_helpers.js";
import {
  createBuiltInCliMockProvider,
  loadLocalLauncherConfigFile,
  loadNodeRuntimeConfigFile
} from "./cli_config.js";
import {
  readAndValidateCliSessionFile,
  replaySessionOnTransport,
  writeCliSessionFileAtomic
} from "./cli_session.js";
import { startLocalLauncherServer } from "./launcher_server.js";
import { packScenarioDirToOpenHexBytes } from "./scenario_zip_packer.js";
import { createStdioEngineTransport } from "./stdio_transport.js";
import {
  resolveDefaultScenarioDirectory,
  resolveDefaultWebDistDirectory
} from "./workspace_paths.js";

/** Deterministic default match seed used when `--seed` is omitted with `--scenario`. */
export const DEFAULT_CLI_MATCH_SEED = "0000000000000001";

/** Normalized I/O sink wrapper used by all CLI subcommands. */
export interface ResolvedCliIo {
  readonly stdout: (line: string) => void;
  readonly stderr: (line: string) => void;
  readonly env: Readonly<Record<string, string | undefined>>;
  readonly cwd: string;
  readonly signal?: AbortSignal;
}

/** Parsed options for `open-hex-cli run`. */
export interface RunCommandOptions {
  readonly scenario?: string;
  readonly seed?: string;
  readonly turns?: string;
  readonly mode?: string;
  readonly config?: string;
  readonly session?: string;
  readonly logJsonl?: string;
  readonly replayVerify: boolean;
  readonly maxFallbackRate?: string;
  readonly engine?: string;
  readonly engineBin?: string;
  readonly json: boolean;
}

/** Parsed options for `open-hex-cli inspect`. */
export interface InspectCommandOptions {
  readonly scenario?: string;
  readonly session?: string;
  readonly seed?: string;
  readonly side?: string;
  readonly engine?: string;
  readonly engineBin?: string;
  readonly json: boolean;
}

/** Parsed options for `open-hex-cli step`. */
export interface StepCommandOptions {
  readonly session?: string;
  readonly scenario?: string;
  readonly seed?: string;
  readonly actionJson?: string;
  readonly actionFile?: string;
  readonly runLlmTurn: boolean;
  readonly mode?: string;
  readonly config?: string;
  readonly endTurn: boolean;
  readonly engine?: string;
  readonly engineBin?: string;
  readonly json: boolean;
}

/** Parsed options for `open-hex-cli replay`. */
export interface ReplayCommandOptions {
  readonly session?: string;
  readonly engine?: string;
  readonly engineBin?: string;
  readonly json: boolean;
}

/** Parsed options for `open-hex-cli serve`. */
export interface ServeCommandOptions {
  readonly port?: string;
  readonly webDist?: string;
  readonly scenarioDir?: string;
  readonly scenarioArchive?: string;
  readonly config?: string;
  readonly callTimeoutMs?: string;
}

/** Exit-2 error codes per `design.md` §2.3.5. */
const EXIT_TWO_ERROR_CODES: ReadonlySet<OrchestratorErrorCode> = new Set([
  "INCOMPATIBLE_CONFIG_VERSION",
  "INVALID_CONFIGURATION",
  "ABI_VERSION_MISMATCH",
  "TRANSPORT_SECURITY_VIOLATION",
  "ACTION_VALIDATION_FAILED",
  "SESSION_INTEGRITY_ERROR",
  "SCENARIO_ARCHIVE_ERROR"
]);

/** Maps an `OrchestratorErrorCode` to its deterministic `open-hex-cli` exit code (`0`–`4`). */
export function mapErrorCodeToExitCode(code: OrchestratorErrorCode): number {
  if (code === "LAUNCHER_BIND_FAILED") {
    return 4;
  }
  if (code === "BENCHMARK_FALLBACK_THRESHOLD_EXCEEDED") {
    return 3;
  }
  if (EXIT_TWO_ERROR_CODES.has(code)) {
    return 2;
  }
  return 1;
}

/** Formats an operator-facing error message scrubbed of any configured secrets. */
function formatOperatorErrorLine(
  error: OrchestratorError,
  scrubContext: SecretScrubContext
): string {
  const safeMessage = scrubSecrets(error.message, scrubContext);
  if (error.code === "LAUNCHER_BIND_FAILED") {
    return `${safeMessage} — retry with --port <1024..=65535>`;
  }
  if (error.code === "SESSION_INTEGRITY_ERROR") {
    return `Session error: ${safeMessage}`;
  }
  if (
    error.code === "INVALID_CONFIGURATION" ||
    error.code === "INCOMPATIBLE_CONFIG_VERSION" ||
    error.code === "TRANSPORT_SECURITY_VIOLATION"
  ) {
    return `Config error: ${safeMessage}`;
  }
  if (error.code === "ENGINE_PROCESS_CRASHED" || error.code === "ENGINE_TRANSPORT_ERROR") {
    return `Engine error: ${safeMessage} — verify --engine-bin or rebuild target/release/open-hex-stdio-host`;
  }
  return `Error (${error.code}): ${safeMessage}`;
}

/** Writes a scrubbed operator error line to stderr and returns its mapped exit code. */
function emitErrorAndExitCode(
  io: ResolvedCliIo,
  error: OrchestratorError,
  scrubContext: SecretScrubContext = {}
): number {
  io.stderr(formatOperatorErrorLine(error, scrubContext));
  return mapErrorCodeToExitCode(error.code);
}

/** Resolves a CLI path against `io.cwd`. */
function resolveCliPath(cwd: string, rawPath: string): string {
  return path.isAbsolute(rawPath) ? rawPath : path.resolve(cwd, rawPath);
}

/** Parses a strict non-negative base-10 integer CLI flag value. */
function parseStrictIntegerFlag(
  rawValue: string,
  flagName: string,
  minimum: number,
  maximum: number
): OrchestratorResult<number> {
  if (!/^-?\d+$/.test(rawValue.trim())) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Flag ${flagName} must be an integer in ${minimum}..=${maximum}.`,
      false
    );
  }
  const parsed = Number(rawValue.trim());
  if (!isSafeIntegerInRange(parsed, minimum, maximum)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Flag ${flagName} must be an integer in ${minimum}..=${maximum}.`,
      false
    );
  }
  return okResult(parsed);
}

/** Resolves a `--scenario <dir|.openhex>` path into a Cut 5 `ScenarioLoadSource`. */
function resolveScenarioLoadSource(
  rawScenarioPath: string,
  cwd: string
): OrchestratorResult<ScenarioLoadSource> {
  const resolvedPath = resolveCliPath(cwd, rawScenarioPath);
  let stat: fs.Stats;
  try {
    stat = fs.lstatSync(resolvedPath);
  } catch {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      `Scenario path does not exist: "${rawScenarioPath}".`,
      false
    );
  }
  if (stat.isSymbolicLink()) {
    return errorResult(
      "SCENARIO_ARCHIVE_ERROR",
      "Scenario path must not be a symbolic link.",
      false
    );
  }
  if (stat.isDirectory()) {
    return okResult({ kind: "directory_path", path: resolvedPath });
  }
  if (stat.isFile()) {
    if (stat.size < 4 || stat.size > MAX_OPENHEX_BASE64_DECODED_BYTES) {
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
    if (
      bytes[0] !== 0x50 ||
      bytes[1] !== 0x4b ||
      bytes[2] !== 0x03 ||
      bytes[3] !== 0x04
    ) {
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

/** Validates `--engine <stdio|wasm>` and creates the requested `EngineTransport`. */
async function createCliEngineTransport(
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

/** Validates and constructs runtime config + provider adapters for `--mode llm|mock|fallback`. */
function prepareRuntimeConfigAndProviders(
  mode: "llm" | "mock" | "fallback",
  configFlag: string | undefined,
  io: ResolvedCliIo,
  getRoleTopology: () => RoleTopology
): OrchestratorResult<{
  readonly config: RuntimeOrchestratorConfig;
  readonly providers: Readonly<Record<string, LlmProviderAdapter>>;
  readonly scrubContext: SecretScrubContext;
  readonly fallbackOnlyAll: boolean;
}> {
  if (mode === "llm") {
    if (!configFlag) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "Mode 'llm' requires --config <config.json>.",
        false
      );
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
        providers[providerKey] = createBuiltInCliMockProvider(getRoleTopology, profile.providerId);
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

  if (mode === "mock") {
    if (configFlag) {
      const configResult = loadNodeRuntimeConfigFile(resolveCliPath(io.cwd, configFlag), io.env);
      if (!configResult.ok) {
        return configResult;
      }
      const config = configResult.value;
      const providers: Record<string, LlmProviderAdapter> = {};
      for (const [providerKey, profile] of Object.entries(config.providers)) {
        providers[providerKey] = createBuiltInCliMockProvider(getRoleTopology, profile.providerId);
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
      providers: { cli_mock: createBuiltInCliMockProvider(getRoleTopology, "cli_mock") },
      scrubContext: {},
      fallbackOnlyAll: false
    });
  }

  // mode === "fallback"
  if (configFlag) {
    const configResult = loadNodeRuntimeConfigFile(resolveCliPath(io.cwd, configFlag), io.env);
    if (!configResult.ok) {
      return configResult;
    }
    const fallbackConfig: RuntimeOrchestratorConfig = {
      ...configResult.value,
      powerProviderMap: {}
    };
    return okResult({
      config: fallbackConfig,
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

/** Appends a single scrubbed `RoleDispatchRecord` JSON line to `logFilePath`. */
function appendScrubbedJsonlRecord(
  logFilePath: string,
  record: RoleDispatchRecord,
  scrubContext: SecretScrubContext
): void {
  fs.mkdirSync(path.dirname(logFilePath), { recursive: true });
  const scrubbed = scrubJsonValueStrings(record, scrubContext);
  fs.appendFileSync(logFilePath, `${JSON.stringify(scrubbed)}\n`, "utf8");
}

/** Appends turn actions, optional `end_turn`, checkpoint, dispatches, and memory to a session builder. */
function applyTurnOutcomeToSession(
  replayStream: CliReplayStreamEntry[],
  checkpoints: CliSessionCheckpoint[],
  sealedMemories: Record<MajorPowerId, PowerTurnMemoryState>,
  staffDispatches: StaffDispatchEntry[],
  roleTelemetry: RoleDispatchRecord[],
  outcome: PowerTurnOutcome
): void {
  for (const action of outcome.committedStage2Actions) {
    replayStream.push({ kind: "action", action });
  }
  for (const action of outcome.committedStage3Actions) {
    replayStream.push({ kind: "action", action });
  }
  if (outcome.endTurnResult !== null) {
    replayStream.push({ kind: "end_turn" });
  }
  if (replayStream.length > 0) {
    checkpoints.push({
      afterStreamIndex: replayStream.length - 1,
      stateHash: outcome.finalStateHash
    });
  }
  sealedMemories[outcome.majorPowerId] = outcome.updatedMemory;
  staffDispatches.push(...outcome.staffDispatches);
  roleTelemetry.push(...outcome.roleTelemetry);
}

/** Formats plain-language player-visible `inspect` output without leaking hidden enemies. */
function formatInspectPlainText(summary: EngineStateSummary, view: FowView): string {
  const friendlyUnits = Object.values(view.friendly_ground_units)
    .sort((left, right) => compareCodePoints(left.unit_id, right.unit_id))
    .map((unit) => {
      const locationText =
        unit.location.kind === "land_hex"
          ? `@(${unit.location.coord.x},${unit.location.coord.y})`
          : `(embarked:${unit.location.task_force_id})`;
      return `${unit.unit_id} ${locationText}`;
    });
  const spottedContacts = Object.values(view.spotted_ground_units)
    .sort((left, right) => compareCodePoints(left.unit_id, right.unit_id))
    .map((contact) => `contact: ${contact.unit_type_id} @(${contact.hex.x},${contact.hex.y})`);

  const parts = [
    `Turn ${view.turn} [${view.viewing_side}/${view.active_power}] state_hash=${summary.state_hash} visible hexes=${view.hexes.length}`,
    ...friendlyUnits,
    ...spottedContacts
  ];
  return parts.join(" | ");
}

/** Identifies the most frequent unplanned `FallbackCause` in `byCause` for Exit 3 messages. */
function findDominantFallbackCause(byCause: Readonly<Record<FallbackCause, number>>): string {
  let dominantCause: FallbackCause | null = null;
  let maxCount = 0;
  for (const [cause, count] of Object.entries(byCause) as [FallbackCause, number][]) {
    if (cause === "fallback_only_mode") {
      continue;
    }
    if (count > maxCount) {
      maxCount = count;
      dominantCause = cause;
    }
  }
  return dominantCause ? describeFallbackCausePlain(dominantCause) : "provider fallback";
}

/** Executes `open-hex-cli inspect` (`design.md` §2.3.5). */
export async function executeInspectCommand(
  options: InspectCommandOptions,
  io: ResolvedCliIo
): Promise<number> {
  if (options.scenario && options.session) {
    return emitErrorAndExitCode(
      io,
      {
        code: "INVALID_CONFIGURATION",
        message: "inspect accepts either --scenario or --session, not both.",
        retryable: false
      }
    );
  }
  if (!options.scenario && !options.session) {
    return emitErrorAndExitCode(
      io,
      {
        code: "INVALID_CONFIGURATION",
        message: "inspect requires --scenario <dir|.openhex> or --session <path>.",
        retryable: false
      }
    );
  }
  if (options.session && options.seed) {
    return emitErrorAndExitCode(
      io,
      {
        code: "INVALID_CONFIGURATION",
        message: "--seed cannot be combined with an existing --session.",
        retryable: false
      }
    );
  }
  const seed = options.seed ?? DEFAULT_CLI_MATCH_SEED;
  if (!isValidMatchSeedHex(seed)) {
    return emitErrorAndExitCode(
      io,
      {
        code: "INVALID_CONFIGURATION",
        message: "--seed must be a 16-character lowercase hexadecimal string.",
        retryable: false
      }
    );
  }

  let loadedSession: CliSessionFile | null = null;
  let scenarioSource: ScenarioLoadSource | null = null;
  if (options.session) {
    const sessionResult = readAndValidateCliSessionFile(resolveCliPath(io.cwd, options.session));
    if (!sessionResult.ok) {
      return emitErrorAndExitCode(io, sessionResult.error);
    }
    loadedSession = sessionResult.value;
  } else {
    const sourceResult = resolveScenarioLoadSource(options.scenario!, io.cwd);
    if (!sourceResult.ok) {
      return emitErrorAndExitCode(io, sourceResult.error);
    }
    scenarioSource = sourceResult.value;
  }

  const transportResult = await createCliEngineTransport(options.engine, options.engineBin, io);
  if (!transportResult.ok) {
    return emitErrorAndExitCode(io, transportResult.error);
  }
  const transport = transportResult.value;
  try {
    let summary: EngineStateSummary;
    if (loadedSession !== null) {
      const replayResult = await replaySessionOnTransport(transport, loadedSession);
      if (!replayResult.ok) {
        return emitErrorAndExitCode(io, replayResult.error);
      }
      summary = replayResult.value.finalSummary;
    } else {
      const initResult = await transport.initMatch(scenarioSource!, seed);
      if (!initResult.ok) {
        return emitErrorAndExitCode(io, initResult.error);
      }
      summary = initResult.value;
    }

    const fowResult = await transport.getFowView(options.side ?? null);
    if (!fowResult.ok) {
      return emitErrorAndExitCode(io, fowResult.error);
    }

    if (options.json) {
      io.stdout(JSON.stringify({ state_hash: summary.state_hash, view: fowResult.value }));
    } else {
      io.stdout(formatInspectPlainText(summary, fowResult.value));
    }
    return 0;
  } finally {
    await transport.shutdown();
  }
}

/** Executes `open-hex-cli replay` (`design.md` §2.3.5). */
export async function executeReplayCommand(
  options: ReplayCommandOptions,
  io: ResolvedCliIo
): Promise<number> {
  if (!options.session) {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: "replay requires --session <path>.",
      retryable: false
    });
  }
  const sessionPath = resolveCliPath(io.cwd, options.session);
  const sessionResult = readAndValidateCliSessionFile(sessionPath);
  if (!sessionResult.ok) {
    return emitErrorAndExitCode(io, sessionResult.error);
  }

  const transportResult = await createCliEngineTransport(options.engine, options.engineBin, io);
  if (!transportResult.ok) {
    return emitErrorAndExitCode(io, transportResult.error);
  }
  const transport = transportResult.value;
  try {
    const replayResult = await replaySessionOnTransport(transport, sessionResult.value);
    if (!replayResult.ok) {
      return emitErrorAndExitCode(io, replayResult.error);
    }
    const report = replayResult.value;
    if (options.json) {
      io.stdout(
        JSON.stringify({
          verified: true,
          checkpointsVerified: report.verifiedCheckpoints,
          state_hash: report.finalSummary.state_hash,
          turn: report.finalSummary.turn,
          active_power: report.finalSummary.active_power
        })
      );
    } else {
      io.stdout(
        `Replay verified (${report.verifiedCheckpoints} checkpoints; turn ${report.finalSummary.turn}; state_hash=${report.finalSummary.state_hash})`
      );
    }
    return 0;
  } finally {
    await transport.shutdown();
  }
}

/** Executes `open-hex-cli step` (`design.md` §2.3.5). */
export async function executeStepCommand(
  options: StepCommandOptions,
  io: ResolvedCliIo
): Promise<number> {
  if (!options.session) {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: "step requires --session <path>.",
      retryable: false
    });
  }

  const exclusiveCount =
    Number(options.actionJson !== undefined) +
    Number(options.actionFile !== undefined) +
    Number(options.runLlmTurn);
  if (exclusiveCount > 1) {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: "--action-json, --action-file, and --run-llm-turn are mutually exclusive.",
      retryable: false
    });
  }
  if (options.runLlmTurn && options.endTurn) {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: "--run-llm-turn conflicts with --end-turn.",
      retryable: false
    });
  }
  if (exclusiveCount === 0 && !options.endTurn) {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: "step requires --action-json, --action-file, --run-llm-turn, or --end-turn.",
      retryable: false
    });
  }

  const sessionPath = resolveCliPath(io.cwd, options.session);
  const sessionExists = fs.existsSync(sessionPath);
  if (sessionExists && options.scenario) {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: "step --scenario is permitted only when creating a new --session file.",
      retryable: false
    });
  }
  if (sessionExists && options.seed) {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: "--seed cannot be supplied with an existing --session.",
      retryable: false
    });
  }
  if (!sessionExists && !options.scenario) {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: "Creating a new session with step requires --scenario <dir|.openhex>.",
      retryable: false
    });
  }

  const seed = options.seed ?? DEFAULT_CLI_MATCH_SEED;
  if (!isValidMatchSeedHex(seed)) {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: "--seed must be a 16-character lowercase hexadecimal string.",
      retryable: false
    });
  }

  const modeRaw = options.mode ?? (options.config ? "llm" : "fallback");
  if (modeRaw !== "llm" && modeRaw !== "mock" && modeRaw !== "fallback") {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: `Unsupported --mode "${modeRaw}"; expected llm, mock, or fallback.`,
      retryable: false
    });
  }

  let parsedAction: TurnAction | null = null;
  if (options.actionJson !== undefined || options.actionFile !== undefined) {
    let rawActionText: string;
    if (options.actionFile !== undefined) {
      try {
        rawActionText = fs.readFileSync(resolveCliPath(io.cwd, options.actionFile), "utf8");
      } catch {
        return emitErrorAndExitCode(io, {
          code: "INVALID_CONFIGURATION",
          message: `Action file could not be read: "${options.actionFile}".`,
          retryable: false
        });
      }
    } else {
      rawActionText = options.actionJson!;
    }
    const parsed = parseJsonSafely(rawActionText);
    if (!parsed.ok || !isPlainObject(parsed.value)) {
      return emitErrorAndExitCode(io, {
        code: "INVALID_CONFIGURATION",
        message: "Submitted action payload is not a valid JSON object.",
        retryable: false
      });
    }
    parsedAction = parsed.value as unknown as TurnAction;
  }

  let existingSession: CliSessionFile | null = null;
  let newScenarioSource: ScenarioLoadSource | null = null;
  if (sessionExists) {
    const readResult = readAndValidateCliSessionFile(sessionPath);
    if (!readResult.ok) {
      return emitErrorAndExitCode(io, readResult.error);
    }
    existingSession = readResult.value;
  } else {
    const sourceResult = resolveScenarioLoadSource(options.scenario!, io.cwd);
    if (!sourceResult.ok) {
      return emitErrorAndExitCode(io, sourceResult.error);
    }
    newScenarioSource = sourceResult.value;
  }

  if (options.runLlmTurn && existingSession?.hasUncommittedHumanActions === true) {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message:
        "Cannot run --run-llm-turn while session has uncommitted human actions; commit with --end-turn first.",
      retryable: false
    });
  }

  // Validate LLM config before spawning or mutating if --run-llm-turn is requested.
  let liveRoleTopology: RoleTopology | null = null;
  let preloadedRuntime:
    | {
        readonly config: RuntimeOrchestratorConfig;
        readonly providers: Readonly<Record<string, LlmProviderAdapter>>;
        readonly scrubContext: SecretScrubContext;
        readonly fallbackOnlyAll: boolean;
      }
    | null = null;
  if (options.runLlmTurn && modeRaw === "llm") {
    const configCheck = prepareRuntimeConfigAndProviders(
      modeRaw,
      options.config,
      io,
      () => liveRoleTopology!
    );
    if (!configCheck.ok) {
      return emitErrorAndExitCode(io, configCheck.error);
    }
    preloadedRuntime = configCheck.value;
  }

  const transportResult = await createCliEngineTransport(options.engine, options.engineBin, io);
  if (!transportResult.ok) {
    return emitErrorAndExitCode(io, transportResult.error);
  }
  const transport = transportResult.value;
  const scrubContext = preloadedRuntime?.scrubContext ?? {};

  try {
    let sessionSummary: EngineStateSummary;
    let replayStream: CliReplayStreamEntry[];
    let checkpoints: CliSessionCheckpoint[];
    let sealedMemories: Record<MajorPowerId, PowerTurnMemoryState>;
    let staffDispatches: StaffDispatchEntry[];
    let roleTelemetry: RoleDispatchRecord[];
    let scenarioSource: ScenarioLoadSource;
    let matchSeed: string;
    let initialStateHash: string;
    let scenarioBundleHash: string;
    let hasUncommittedHumanActions: boolean;

    if (existingSession !== null) {
      const verified = await replaySessionOnTransport(transport, existingSession);
      if (!verified.ok) {
        return emitErrorAndExitCode(io, verified.error, scrubContext);
      }
      sessionSummary = verified.value.finalSummary;
      replayStream = [...existingSession.replayStream];
      checkpoints = [...existingSession.checkpoints];
      sealedMemories = { ...existingSession.sealedMemories };
      staffDispatches = [...existingSession.staffDispatches];
      roleTelemetry = [...existingSession.roleTelemetry];
      scenarioSource = existingSession.scenarioSource;
      matchSeed = existingSession.matchSeed;
      initialStateHash = existingSession.initialStateHash;
      scenarioBundleHash = existingSession.scenario_bundle_hash;
      hasUncommittedHumanActions = existingSession.hasUncommittedHumanActions;
    } else {
      const initResult = await transport.initMatch(newScenarioSource!, seed);
      if (!initResult.ok) {
        return emitErrorAndExitCode(io, initResult.error, scrubContext);
      }
      sessionSummary = initResult.value;
      replayStream = [];
      checkpoints = [];
      sealedMemories = {};
      staffDispatches = [];
      roleTelemetry = [];
      scenarioSource = newScenarioSource!;
      matchSeed = seed;
      initialStateHash = sessionSummary.state_hash;
      scenarioBundleHash = sessionSummary.scenario_bundle_hash;
      hasUncommittedHumanActions = false;
    }

    liveRoleTopology = sessionSummary.role_topology;
    let latestStateHash = sessionSummary.state_hash;
    let stepSummaryLine = "";

    if (parsedAction !== null) {
      const validationResult = await transport.validateAction(parsedAction);
      if (!validationResult.ok) {
        return emitErrorAndExitCode(io, validationResult.error, scrubContext);
      }
      if (!validationResult.value.valid) {
        return emitErrorAndExitCode(
          io,
          {
            code: "ACTION_VALIDATION_FAILED",
            message: `Action rejected (${validationResult.value.validationError.code}): ${validationResult.value.validationError.message}`,
            retryable: false,
            validationError: validationResult.value.validationError
          },
          scrubContext
        );
      }

      const applied = await transport.applyAction(parsedAction);
      if (!applied.ok) {
        return emitErrorAndExitCode(io, applied.error, scrubContext);
      }
      replayStream.push({ kind: "action", action: parsedAction });
      latestStateHash = applied.value.state_hash;
      hasUncommittedHumanActions = true;
      stepSummaryLine = `Applied ${parsedAction.domain} action; state_hash=${latestStateHash}; run --end-turn or next --action-json`;

      if (options.endTurn) {
        const ended = await transport.endTurn();
        if (!ended.ok) {
          return emitErrorAndExitCode(io, ended.error, scrubContext);
        }
        replayStream.push({ kind: "end_turn" });
        latestStateHash = ended.value.state_hash;
        hasUncommittedHumanActions = false;
        stepSummaryLine = `Applied ${parsedAction.domain} action and ended turn; state_hash=${latestStateHash}; next active: ${ended.value.next_active_side} / ${ended.value.next_active_power}`;
      }
      checkpoints.push({ afterStreamIndex: replayStream.length - 1, stateHash: latestStateHash });
    } else if (options.endTurn) {
      const ended = await transport.endTurn();
      if (!ended.ok) {
        return emitErrorAndExitCode(io, ended.error, scrubContext);
      }
      replayStream.push({ kind: "end_turn" });
      latestStateHash = ended.value.state_hash;
      hasUncommittedHumanActions = false;
      checkpoints.push({ afterStreamIndex: replayStream.length - 1, stateHash: latestStateHash });
      stepSummaryLine = `Ended turn (${ended.value.completed_side_id} / ${ended.value.completed_power}); state_hash=${latestStateHash}; next active: ${ended.value.next_active_side} / ${ended.value.next_active_power}`;
    } else if (options.runLlmTurn) {
      const runtime =
        preloadedRuntime ??
        (() => {
          const prepared = prepareRuntimeConfigAndProviders(
            modeRaw,
            options.config,
            io,
            () => liveRoleTopology!
          );
          if (!prepared.ok) {
            return prepared;
          }
          return prepared.value;
        })();
      if ("ok" in runtime) {
        return emitErrorAndExitCode(io, runtime.error, scrubContext);
      }

      const activePower = sessionSummary.active_power;
      const isMapped = Object.hasOwn(runtime.config.powerProviderMap, activePower);
      const turnResult = await runMajorPowerTurn({
        matchId: `cli_step_${matchSeed}`,
        matchSeed,
        config: runtime.config,
        transport,
        providers: runtime.providers,
        memoryState: sealedMemories[activePower],
        fallbackOnly: runtime.fallbackOnlyAll || !isMapped,
        signal: io.signal
      });
      if (!turnResult.ok) {
        return emitErrorAndExitCode(io, turnResult.error, runtime.scrubContext);
      }

      applyTurnOutcomeToSession(
        replayStream,
        checkpoints,
        sealedMemories,
        staffDispatches,
        roleTelemetry,
        turnResult.value
      );
      latestStateHash = turnResult.value.finalStateHash;
      hasUncommittedHumanActions = false;
      const nextCursor = turnResult.value.endTurnResult
        ? `next active: ${turnResult.value.endTurnResult.next_active_side} / ${turnResult.value.endTurnResult.next_active_power}`
        : "match ended";
      stepSummaryLine = `Completed LLM turn (${turnResult.value.sideId} / ${turnResult.value.majorPowerId}); state_hash=${latestStateHash}; ${nextCursor}`;
    }

    const updatedSession: CliSessionFile = {
      session_version: "1.0",
      protocol_abi_version: PROTOCOL_ABI_VERSION,
      scenario_bundle_hash: scenarioBundleHash,
      scenarioSource,
      matchSeed,
      hasUncommittedHumanActions,
      replayStream,
      initialStateHash,
      checkpoints,
      sealedMemories,
      staffDispatches,
      roleTelemetry
    };
    const writeResult = await writeCliSessionFileAtomic(sessionPath, updatedSession);
    if (!writeResult.ok) {
      return emitErrorAndExitCode(io, writeResult.error, scrubContext);
    }

    const postSummary = await transport.getStateSummary();
    if (!postSummary.ok) {
      return emitErrorAndExitCode(io, postSummary.error, scrubContext);
    }
    if (options.json) {
      io.stdout(
        JSON.stringify({
          turn: postSummary.value.turn,
          active_side: postSummary.value.active_side,
          active_power: postSummary.value.active_power,
          state_hash: latestStateHash,
          hasUncommittedHumanActions
        })
      );
    } else {
      io.stdout(stepSummaryLine);
    }
    return 0;
  } finally {
    await transport.shutdown();
  }
}

/** Executes `open-hex-cli run` (`design.md` §2.3.5). */
export async function executeRunCommand(
  options: RunCommandOptions,
  io: ResolvedCliIo
): Promise<number> {
  if (!options.scenario) {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: "run requires --scenario <dir|.openhex>.",
      retryable: false
    });
  }

  const turnsResult = parseStrictIntegerFlag(
    options.turns ?? "1",
    "--turns",
    1,
    Number.MAX_SAFE_INTEGER
  );
  if (!turnsResult.ok) {
    return emitErrorAndExitCode(io, turnsResult.error);
  }
  const maxPowerTurns = turnsResult.value;

  const seed = options.seed ?? DEFAULT_CLI_MATCH_SEED;
  if (!isValidMatchSeedHex(seed)) {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: "--seed must be a 16-character lowercase hexadecimal string.",
      retryable: false
    });
  }

  const modeRaw = options.mode ?? "fallback";
  if (modeRaw !== "llm" && modeRaw !== "mock" && modeRaw !== "fallback") {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: `Unsupported --mode "${modeRaw}"; expected llm, mock, or fallback.`,
      retryable: false
    });
  }

  let explicitMaxFallbackRate: number | undefined;
  if (options.maxFallbackRate !== undefined) {
    const parsedRate = Number(options.maxFallbackRate);
    if (!Number.isFinite(parsedRate) || parsedRate < 0 || parsedRate > 1) {
      return emitErrorAndExitCode(io, {
        code: "INVALID_CONFIGURATION",
        message: "--max-fallback-rate must be a finite number in 0..=1.",
        retryable: false
      });
    }
    explicitMaxFallbackRate = parsedRate;
  }

  const scenarioSourceResult = resolveScenarioLoadSource(options.scenario, io.cwd);
  if (!scenarioSourceResult.ok) {
    return emitErrorAndExitCode(io, scenarioSourceResult.error);
  }
  const scenarioSource = scenarioSourceResult.value;

  // Pre-validate --config before launching engine subprocess so config errors always exit 2.
  let liveRoleTopology: RoleTopology | null = null;
  let preloadedRuntime:
    | {
        readonly config: RuntimeOrchestratorConfig;
        readonly providers: Readonly<Record<string, LlmProviderAdapter>>;
        readonly scrubContext: SecretScrubContext;
        readonly fallbackOnlyAll: boolean;
      }
    | null = null;
  if (modeRaw === "llm" || options.config !== undefined) {
    const prepared = prepareRuntimeConfigAndProviders(
      modeRaw,
      options.config,
      io,
      () => liveRoleTopology!
    );
    if (!prepared.ok) {
      return emitErrorAndExitCode(io, prepared.error);
    }
    preloadedRuntime = prepared.value;
  }

  if (io.signal?.aborted) {
    return emitErrorAndExitCode(
      io,
      { code: "ABORTED", message: "CLI run aborted before execution.", retryable: false },
      preloadedRuntime?.scrubContext ?? {}
    );
  }

  const transportResult = await createCliEngineTransport(options.engine, options.engineBin, io);
  if (!transportResult.ok) {
    return emitErrorAndExitCode(io, transportResult.error, preloadedRuntime?.scrubContext ?? {});
  }
  const transport = transportResult.value;
  const sessionPath = options.session ? resolveCliPath(io.cwd, options.session) : null;
  const logJsonlPath = options.logJsonl ? resolveCliPath(io.cwd, options.logJsonl) : null;

  try {
    const initResult = await transport.initMatch(scenarioSource, seed);
    if (!initResult.ok) {
      return emitErrorAndExitCode(io, initResult.error, preloadedRuntime?.scrubContext ?? {});
    }
    const initialSummary = initResult.value;
    liveRoleTopology = initialSummary.role_topology;

    const runtime =
      preloadedRuntime ??
      (() => {
        const prepared = prepareRuntimeConfigAndProviders(
          modeRaw,
          options.config,
          io,
          () => liveRoleTopology!
        );
        if (!prepared.ok) {
          return prepared;
        }
        return prepared.value;
      })();
    if ("ok" in runtime) {
      return emitErrorAndExitCode(io, runtime.error);
    }

    const scrubContext = runtime.scrubContext;
    const replayStream: CliReplayStreamEntry[] = [];
    const checkpoints: CliSessionCheckpoint[] = [];
    const sealedMemories: Record<MajorPowerId, PowerTurnMemoryState> = {};
    const staffDispatches: StaffDispatchEntry[] = [];
    const roleTelemetry: RoleDispatchRecord[] = [];

    const buildSessionSnapshot = (): CliSessionFile => ({
      session_version: "1.0",
      protocol_abi_version: PROTOCOL_ABI_VERSION,
      scenario_bundle_hash: initialSummary.scenario_bundle_hash,
      scenarioSource,
      matchSeed: seed,
      hasUncommittedHumanActions: false,
      replayStream,
      initialStateHash: initialSummary.state_hash,
      checkpoints,
      sealedMemories,
      staffDispatches,
      roleTelemetry
    });

    const fallbackOnlyPowers: Record<MajorPowerId, boolean> = {};
    if (runtime.fallbackOnlyAll) {
      for (const powerId of Object.keys(initialSummary.role_topology.major_powers)) {
        fallbackOnlyPowers[powerId] = true;
      }
    }

    const matchOutcomeResult = await runMatchLoop({
      matchId: `cli_run_${seed}`,
      matchSeed: seed,
      config: runtime.config,
      transport,
      providers: runtime.providers,
      maxPowerTurns,
      fallbackOnlyPowers,
      signal: io.signal,
      onTelemetry(record) {
        if (logJsonlPath !== null) {
          appendScrubbedJsonlRecord(logJsonlPath, record, scrubContext);
        }
      },
      async onTurnComplete(turnOutcome) {
        applyTurnOutcomeToSession(
          replayStream,
          checkpoints,
          sealedMemories,
          staffDispatches,
          roleTelemetry,
          turnOutcome
        );
        if (sessionPath !== null) {
          const saveResult = await writeCliSessionFileAtomic(sessionPath, buildSessionSnapshot());
          if (!saveResult.ok) {
            throw new Error(saveResult.error.message);
          }
        }
      }
    });

    if (!matchOutcomeResult.ok) {
      return emitErrorAndExitCode(io, matchOutcomeResult.error, scrubContext);
    }

    const matchOutcome = matchOutcomeResult.value;
    const finalSession = buildSessionSnapshot();
    if (sessionPath !== null) {
      const saveResult = await writeCliSessionFileAtomic(sessionPath, finalSession);
      if (!saveResult.ok) {
        return emitErrorAndExitCode(io, saveResult.error, scrubContext);
      }
    }

    let verifiedCheckpointsCount = 0;
    if (options.replayVerify) {
      const verifyResult = await replaySessionOnTransport(transport, finalSession);
      if (!verifyResult.ok) {
        return emitErrorAndExitCode(io, verifyResult.error, scrubContext);
      }
      verifiedCheckpointsCount = verifyResult.value.verifiedCheckpoints;
    }

    // Benchmark fallback check applies strictly to llm and mock modes (never fallback mode).
    if (modeRaw === "llm" || modeRaw === "mock") {
      const threshold =
        explicitMaxFallbackRate ??
        runtime.config.limits?.benchmarkMaxFallbackRate ??
        DEFAULT_BENCHMARK_MAX_FALLBACK_RATE;
      const aggregate = matchOutcome.aggregateFallbackSummary;
      const nonFallbackOnlySeats =
        aggregate.totalRoleSeats - aggregate.byCause.fallback_only_mode;
      if (nonFallbackOnlySeats > 0 && aggregate.fallbackRate > threshold) {
        const dominantReason = findDominantFallbackCause(aggregate.byCause);
        const logHint = logJsonlPath ? `; inspect ${logJsonlPath}` : "";
        return emitErrorAndExitCode(
          io,
          {
            code: "BENCHMARK_FALLBACK_THRESHOLD_EXCEEDED",
            message: `Benchmark failed: fallback rate ${aggregate.fallbackRate.toFixed(2)} exceeded threshold ${threshold.toFixed(2)} (most common failure: ${dominantReason})${logHint}`,
            retryable: false
          },
          scrubContext
        );
      }
    }

    if (options.json) {
      const jsonSummary = scrubJsonValueStrings(
        {
          matchId: matchOutcome.matchId,
          turnsCompleted: matchOutcome.turnsCompleted,
          victor: matchOutcome.victor,
          finalStateHash: matchOutcome.finalStateSummary.state_hash,
          fallbackSummary: matchOutcome.aggregateFallbackSummary,
          replayVerified: options.replayVerify
        },
        scrubContext
      );
      io.stdout(JSON.stringify(jsonSummary));
    } else {
      const modeText =
        modeRaw === "fallback"
          ? "mode=fallback (no LLM calls)"
          : `mode=${modeRaw} (fallback rate ${(matchOutcome.aggregateFallbackSummary.fallbackRate * 100).toFixed(0)}%)`;
      const replayText = options.replayVerify
        ? `; replay verified (${verifiedCheckpointsCount} checkpoints)`
        : "";
      const sessionText = options.session ? `; saved ${options.session}` : "";
      io.stdout(
        scrubSecrets(
          `Power turn ${matchOutcome.turnsCompleted} complete (campaign turn ${matchOutcome.finalStateSummary.turn}; Active: ${matchOutcome.finalStateSummary.active_side} / ${matchOutcome.finalStateSummary.active_power}); ${modeText}${replayText}${sessionText}`,
          scrubContext
        )
      );
    }
    return 0;
  } finally {
    await transport.shutdown();
  }
}

/** Executes `open-hex-cli serve` (`design.md` §2.3.5). */
export async function executeServeCommand(
  options: ServeCommandOptions,
  io: ResolvedCliIo
): Promise<number> {
  if (options.scenarioDir && options.scenarioArchive) {
    return emitErrorAndExitCode(io, {
      code: "INVALID_CONFIGURATION",
      message: "serve accepts either --scenario-dir or --scenario-archive, not both.",
      retryable: false
    });
  }

  let fileConfig: LocalLauncherConfig = { config_version: "1.0" };
  if (options.config) {
    const configResult = loadLocalLauncherConfigFile(resolveCliPath(io.cwd, options.config));
    if (!configResult.ok) {
      return emitErrorAndExitCode(io, configResult.error);
    }
    fileConfig = configResult.value;
  }

  let port = fileConfig.port ?? DEFAULT_LAUNCHER_PORT;
  if (options.port !== undefined) {
    const portResult = parseStrictIntegerFlag(options.port, "--port", 1024, 65535);
    if (!portResult.ok) {
      return emitErrorAndExitCode(io, portResult.error);
    }
    port = portResult.value;
  }

  let callTimeoutMs = fileConfig.callTimeoutMs;
  if (options.callTimeoutMs !== undefined) {
    const timeoutResult = parseStrictIntegerFlag(
      options.callTimeoutMs,
      "--call-timeout-ms",
      1,
      290_000
    );
    if (!timeoutResult.ok) {
      return emitErrorAndExitCode(io, timeoutResult.error);
    }
    callTimeoutMs = timeoutResult.value;
  }

  const webDistDir = options.webDist ? resolveCliPath(io.cwd, options.webDist) : undefined;
  const scenarioDir = options.scenarioDir ? resolveCliPath(io.cwd, options.scenarioDir) : undefined;
  const scenarioArchivePath = options.scenarioArchive
    ? resolveCliPath(io.cwd, options.scenarioArchive)
    : undefined;

  const launcherResult = await startLocalLauncherServer({
    host: DEFAULT_LAUNCHER_HOST,
    port,
    webDistDir,
    scenarioDir,
    scenarioArchivePath,
    callTimeoutMs,
    proxyMaxRequestBytes: fileConfig.proxyMaxRequestBytes,
    proxyMaxResponseBytes: fileConfig.proxyMaxResponseBytes
  });
  if (!launcherResult.ok) {
    return emitErrorAndExitCode(io, launcherResult.error);
  }
  const handle = launcherResult.value;

  const effectiveWebDist = webDistDir ?? resolveDefaultWebDistDirectory();
  const uiStatusText = fs.existsSync(effectiveWebDist)
    ? `UI assets: ${effectiveWebDist}`
    : "UI assets not found — API/scenario mode only";
  const scenarioLabel =
    scenarioArchivePath ?? scenarioDir ?? resolveDefaultScenarioDirectory();

  let stopWait: () => void = () => {};
  const waitUntilAborted = new Promise<void>((resolve) => {
    stopWait = resolve;
  });

  const externalSignal = io.signal;
  if (externalSignal) {
    if (externalSignal.aborted) {
      stopWait();
    } else {
      externalSignal.addEventListener("abort", stopWait, { once: true });
    }
  }

  // Emit bound URL after registering abort listener so synchronous observers abort cleanly.
  io.stdout(
    `Serving ${handle.url} (scenario: ${scenarioLabel}; ${uiStatusText}); Ctrl-C to stop`
  );

  if (externalSignal?.aborted) {
    stopWait();
  }

  try {
    await waitUntilAborted;
  } finally {
    if (externalSignal) {
      externalSignal.removeEventListener("abort", stopWait);
    }
    await handle.close();
  }
  return 0;
}
