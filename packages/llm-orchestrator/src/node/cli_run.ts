/**
 * Command handler for `open-hex-cli run` orchestrating multi-turn matches,
 * pre-validated scrubbed JSONL telemetry logging, atomic per-turn `CliSessionFile`
 * persistence, optional Turn-0 replay verification, and Exit `3` benchmark threshold
 * enforcement (`design.md` §2.3.5; covers `G-6`, `INV-2`).
 */

import fs from "node:fs";
import path from "node:path";
import type {
  EngineStateSummary,
  MajorPowerId,
  RoleTopology,
  ScenarioLoadSource
} from "@open-hex/protocol-types";
import {
  DEFAULT_BENCHMARK_MAX_FALLBACK_RATE,
  PROTOCOL_ABI_VERSION,
  type CliReplayStreamEntry,
  type CliSessionCheckpoint,
  type CliSessionFile,
  type EngineTransport,
  type MatchRunOutcome,
  type OrchestratorError,
  type OrchestratorResult,
  type PowerTurnMemoryState,
  type RoleDispatchRecord,
  type RuntimeOrchestratorConfig,
  type SecretScrubContext,
  type StaffDispatchEntry,
  runMatchLoop,
  scrubSecrets
} from "@open-hex/llm-orchestrator";
import { scrubJsonValueStrings } from "../../dist/browser/security.js";
import { errorResult, okResult } from "../../dist/browser/shared_helpers.js";
import {
  type ResolvedCliIo,
  emitErrorAndExitCode,
  findDominantFallbackCause,
  formatCountLabel
} from "./cli_formatters.js";
import {
  type CliExecutionMode,
  type PreparedCliRuntime,
  createCliEngineTransport,
  parseCliExecutionMode,
  parseStrictIntegerFlag,
  prepareRuntimeConfigAndProviders,
  resolveAndValidateSeed,
  resolveCliPath,
  resolveRuntimeBundle,
  resolveScenarioLoadSource
} from "./cli_runtime.js";
import {
  applyTurnOutcomeToSession,
  replaySessionOnTransport,
  writeCliSessionFileAtomic
} from "./cli_session.js";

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

/** Validated flag values resolved prior to engine launch for `executeRunCommand`. */
interface ValidatedRunInputs {
  readonly maxPowerTurns: number;
  readonly seed: string;
  readonly mode: CliExecutionMode;
  readonly explicitMaxFallbackRate: number | undefined;
  readonly scenarioSource: ScenarioLoadSource;
  readonly sessionPath: string | null;
  readonly logJsonlPath: string | null;
}

/** Validates `--scenario`, `--turns`, `--seed`, `--mode`, and `--max-fallback-rate` for `run`. */
function validateRunInputs(
  options: RunCommandOptions,
  io: ResolvedCliIo
): OrchestratorResult<ValidatedRunInputs> {
  if (!options.scenario) {
    return errorResult("INVALID_CONFIGURATION", "run requires --scenario <dir|.openhex>.", false);
  }

  const turnsResult = parseStrictIntegerFlag(
    options.turns ?? "1",
    "--turns",
    1,
    Number.MAX_SAFE_INTEGER
  );
  if (!turnsResult.ok) {
    return turnsResult;
  }

  const seedResult = resolveAndValidateSeed(options.seed);
  if (!seedResult.ok) {
    return seedResult;
  }

  const modeResult = parseCliExecutionMode(options.mode, "fallback");
  if (!modeResult.ok) {
    return modeResult;
  }

  let explicitMaxFallbackRate: number | undefined;
  if (options.maxFallbackRate !== undefined) {
    const trimmedRate = options.maxFallbackRate.trim();
    const parsedRate = trimmedRate.length === 0 ? Number.NaN : Number(trimmedRate);
    if (!Number.isFinite(parsedRate) || parsedRate < 0 || parsedRate > 1) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "--max-fallback-rate must be a finite number in 0..=1.",
        false
      );
    }
    explicitMaxFallbackRate = parsedRate;
  }

  const scenarioSourceResult = resolveScenarioLoadSource(options.scenario, io.cwd);
  if (!scenarioSourceResult.ok) {
    return scenarioSourceResult;
  }

  return okResult({
    maxPowerTurns: turnsResult.value,
    seed: seedResult.value,
    mode: modeResult.value,
    explicitMaxFallbackRate,
    scenarioSource: scenarioSourceResult.value,
    sessionPath: options.session ? resolveCliPath(io.cwd, options.session) : null,
    logJsonlPath: options.logJsonl ? resolveCliPath(io.cwd, options.logJsonl) : null
  });
}

/** Pre-validates and prepares `--log-jsonl` parent directory and target writability before engine spawn. */
function prepareJsonlLogFile(logFilePath: string): OrchestratorResult<void> {
  try {
    fs.mkdirSync(path.dirname(logFilePath), { recursive: true });
    if (fs.existsSync(logFilePath)) {
      const existingStat = fs.statSync(logFilePath);
      if (!existingStat.isFile()) {
        return errorResult(
          "STORAGE_IO_ERROR",
          `Telemetry log path "${logFilePath}" must be a regular writable file, not a directory.`,
          false
        );
      }
    }
    const fileDescriptor = fs.openSync(logFilePath, "a");
    fs.closeSync(fileDescriptor);
    return okResult(undefined);
  } catch {
    return errorResult(
      "STORAGE_IO_ERROR",
      `Unable to open telemetry log file for writing: "${logFilePath}".`,
      false
    );
  }
}

/** Appends one scrubbed `RoleDispatchRecord` JSON line catching filesystem faults as `STORAGE_IO_ERROR`. */
function appendScrubbedJsonlRecord(
  logFilePath: string,
  record: RoleDispatchRecord,
  scrubContext: SecretScrubContext
): OrchestratorResult<void> {
  try {
    const scrubbed = scrubJsonValueStrings(record, scrubContext);
    fs.appendFileSync(logFilePath, `${JSON.stringify(scrubbed)}\n`, "utf8");
    return okResult(undefined);
  } catch {
    return errorResult(
      "STORAGE_IO_ERROR",
      `Failed writing telemetry record to "${logFilePath}".`,
      false
    );
  }
}

/** Checks the Exit `3` benchmark fallback threshold strictly for `llm` and `mock` modes. */
function evaluateBenchmarkFallbackThreshold(
  mode: CliExecutionMode,
  effectiveConfig: RuntimeOrchestratorConfig,
  matchOutcome: MatchRunOutcome,
  logJsonlPath: string | null
): OrchestratorError | null {
  if (mode !== "llm" && mode !== "mock") {
    return null;
  }
  const threshold =
    effectiveConfig.limits?.benchmarkMaxFallbackRate ?? DEFAULT_BENCHMARK_MAX_FALLBACK_RATE;
  const aggregate = matchOutcome.aggregateFallbackSummary;
  const nonFallbackOnlySeats = aggregate.totalRoleSeats - aggregate.byCause.fallback_only_mode;
  if (nonFallbackOnlySeats > 0 && aggregate.fallbackRate > threshold) {
    const dominantReason = findDominantFallbackCause(aggregate.byCause);
    const logHint = logJsonlPath ? `; inspect ${logJsonlPath}` : "";
    return {
      code: "BENCHMARK_FALLBACK_THRESHOLD_EXCEEDED",
      message: `Benchmark failed: fallback rate ${aggregate.fallbackRate.toFixed(2)} exceeded threshold ${threshold.toFixed(2)} (most common failure: ${dominantReason})${logHint}`,
      retryable: false
    };
  }
  return null;
}

/** Emits final `--json` or pluralized plain-text summary for a completed `open-hex-cli run`. */
function emitRunCompletionOutput(
  options: RunCommandOptions,
  mode: CliExecutionMode,
  matchOutcome: MatchRunOutcome,
  verifiedCheckpointsCount: number,
  scrubContext: SecretScrubContext,
  io: ResolvedCliIo
): void {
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
    return;
  }

  const modeText =
    mode === "fallback"
      ? "mode=fallback (no LLM calls)"
      : `mode=${mode} (fallback rate ${(matchOutcome.aggregateFallbackSummary.fallbackRate * 100).toFixed(0)}%)`;
  const replayText = options.replayVerify
    ? `; replay verified (${formatCountLabel(verifiedCheckpointsCount, "checkpoint")})`
    : "";
  const sessionText = options.session ? `; saved ${options.session}` : "";
  const turnsLabel = formatCountLabel(matchOutcome.turnsCompleted, "power turn");
  io.stdout(
    scrubSecrets(
      `Completed ${turnsLabel} (campaign turn ${matchOutcome.finalStateSummary.turn}; Active: ${matchOutcome.finalStateSummary.active_side} / ${matchOutcome.finalStateSummary.active_power}); ${modeText}${replayText}${sessionText}`,
      scrubContext
    )
  );
}

/** Creates an effective `RuntimeOrchestratorConfig` applying an explicit `--max-fallback-rate` override. */
function applyExplicitFallbackRateOverride(
  config: RuntimeOrchestratorConfig,
  explicitMaxFallbackRate: number | undefined
): RuntimeOrchestratorConfig {
  if (explicitMaxFallbackRate === undefined) {
    return config;
  }
  return {
    ...config,
    limits: {
      ...(config.limits ?? {}),
      benchmarkMaxFallbackRate: explicitMaxFallbackRate
    }
  };
}

/** Builds the `fallbackOnlyPowers` map when `--mode fallback` disables LLM calls for all powers. */
function buildFallbackOnlyPowersMap(
  initialSummary: EngineStateSummary,
  fallbackOnlyAll: boolean
): Record<MajorPowerId, boolean> {
  const fallbackOnlyPowers: Record<MajorPowerId, boolean> = {};
  if (fallbackOnlyAll) {
    for (const powerId of Object.keys(initialSummary.role_topology.major_powers)) {
      fallbackOnlyPowers[powerId] = true;
    }
  }
  return fallbackOnlyPowers;
}

/** Mutable session accumulator capturing replay entries, checkpoints, memory, and telemetry during `run`. */
interface RunSessionAccumulator {
  readonly recordTurnOutcome: (turnOutcome: MatchRunOutcome["turnOutcomes"][number]) => void;
  readonly buildSnapshot: () => CliSessionFile;
}

/** Creates an incremental `CliSessionFile` accumulator anchored to `initialSummary`. */
function createRunSessionAccumulator(
  validated: ValidatedRunInputs,
  initialSummary: EngineStateSummary
): RunSessionAccumulator {
  const replayStream: CliReplayStreamEntry[] = [];
  const checkpoints: CliSessionCheckpoint[] = [];
  const sealedMemories: Record<MajorPowerId, PowerTurnMemoryState> = {};
  const staffDispatches: StaffDispatchEntry[] = [];
  const roleTelemetry: RoleDispatchRecord[] = [];
  return {
    recordTurnOutcome(turnOutcome) {
      applyTurnOutcomeToSession(
        replayStream,
        checkpoints,
        sealedMemories,
        staffDispatches,
        roleTelemetry,
        turnOutcome
      );
    },
    buildSnapshot(): CliSessionFile {
      return {
        session_version: "1.0",
        protocol_abi_version: PROTOCOL_ABI_VERSION,
        scenario_bundle_hash: initialSummary.scenario_bundle_hash,
        scenarioSource: validated.scenarioSource,
        matchSeed: validated.seed,
        hasUncommittedHumanActions: false,
        replayStream,
        initialStateHash: initialSummary.state_hash,
        checkpoints,
        sealedMemories,
        staffDispatches,
        roleTelemetry
      };
    }
  };
}

/** Executes `runMatchLoop` on an initialized match, persisting snapshots and delegating final checks. */
async function runLoadedMatch(
  options: RunCommandOptions,
  validated: ValidatedRunInputs,
  transport: EngineTransport,
  initialSummary: EngineStateSummary,
  preloadedRuntime: PreparedCliRuntime | null,
  initialScrubContext: SecretScrubContext,
  io: ResolvedCliIo
): Promise<number> {
  const runtimeResult = resolveRuntimeBundle(
    preloadedRuntime,
    validated.mode,
    options.config,
    io,
    () => initialSummary.role_topology
  );
  if (!runtimeResult.ok) {
    return emitErrorAndExitCode(io, runtimeResult.error, initialScrubContext);
  }

  const runtime = runtimeResult.value;
  const scrubContext = runtime.scrubContext;
  const effectiveConfig = applyExplicitFallbackRateOverride(
    runtime.config,
    validated.explicitMaxFallbackRate
  );
  const accumulator = createRunSessionAccumulator(validated, initialSummary);
  let telemetryWriteError: OrchestratorError | null = null;

  const matchOutcomeResult = await runMatchLoop({
    matchId: `cli_run_${validated.seed}`,
    matchSeed: validated.seed,
    config: effectiveConfig,
    transport,
    providers: runtime.providers,
    maxPowerTurns: validated.maxPowerTurns,
    fallbackOnlyPowers: buildFallbackOnlyPowersMap(initialSummary, runtime.fallbackOnlyAll),
    signal: io.signal,
    /** Appends one scrubbed telemetry record to `--log-jsonl`, capturing I/O faults cleanly. */
    onTelemetry(record) {
      if (validated.logJsonlPath !== null && telemetryWriteError === null) {
        const writeStatus = appendScrubbedJsonlRecord(validated.logJsonlPath, record, scrubContext);
        if (!writeStatus.ok) {
          telemetryWriteError = writeStatus.error;
        }
      }
    },
    /** Appends completed turn entries and persists the session snapshot atomically. */
    async onTurnComplete(turnOutcome) {
      accumulator.recordTurnOutcome(turnOutcome);
      if (validated.sessionPath !== null) {
        const saveResult = await writeCliSessionFileAtomic(
          validated.sessionPath,
          accumulator.buildSnapshot()
        );
        if (!saveResult.ok) {
          throw new Error(saveResult.error.message);
        }
      }
    }
  });
  if (!matchOutcomeResult.ok) {
    return emitErrorAndExitCode(io, matchOutcomeResult.error, scrubContext);
  }

  return await finalizeRunCommandOutputs(
    options,
    validated,
    transport,
    effectiveConfig,
    matchOutcomeResult.value,
    accumulator.buildSnapshot(),
    telemetryWriteError,
    scrubContext,
    io
  );
}

/** Persists final session snapshot, checks telemetry/replay/benchmark threshold, and prints output. */
async function finalizeRunCommandOutputs(
  options: RunCommandOptions,
  validated: ValidatedRunInputs,
  transport: EngineTransport,
  effectiveConfig: RuntimeOrchestratorConfig,
  matchOutcome: MatchRunOutcome,
  finalSession: CliSessionFile,
  telemetryWriteError: OrchestratorError | null,
  scrubContext: SecretScrubContext,
  io: ResolvedCliIo
): Promise<number> {
  if (validated.sessionPath !== null) {
    const saveResult = await writeCliSessionFileAtomic(validated.sessionPath, finalSession);
    if (!saveResult.ok) {
      return emitErrorAndExitCode(io, saveResult.error, scrubContext);
    }
  }
  if (telemetryWriteError !== null) {
    return emitErrorAndExitCode(io, telemetryWriteError, scrubContext);
  }

  let verifiedCheckpointsCount = 0;
  if (options.replayVerify) {
    const verifyResult = await replaySessionOnTransport(transport, finalSession);
    if (!verifyResult.ok) {
      return emitErrorAndExitCode(io, verifyResult.error, scrubContext);
    }
    verifiedCheckpointsCount = verifyResult.value.verifiedCheckpoints;
  }

  const benchmarkError = evaluateBenchmarkFallbackThreshold(
    validated.mode,
    effectiveConfig,
    matchOutcome,
    validated.logJsonlPath
  );
  if (benchmarkError !== null) {
    return emitErrorAndExitCode(io, benchmarkError, scrubContext);
  }

  emitRunCompletionOutput(
    options,
    validated.mode,
    matchOutcome,
    verifiedCheckpointsCount,
    scrubContext,
    io
  );
  return 0;
}

/**
 * Executes `open-hex-cli run`, running `N` sequential Major Power turns via `runMatchLoop`,
 * writing scrubbed JSONL telemetry (when `--log-jsonl` is specified), persisting `CliSessionFile`
 * atomically after every turn (when `--session` is specified), optionally verifying replay parity,
 * and enforcing `--max-fallback-rate` strictly on `llm`/`mock` runs (`design.md` §2.3.5).
 *
 * @param options - Parsed `run` subcommand flags (`--scenario`, `--turns`, `--mode`, `--config`, `--session`, `--log-jsonl`, etc.).
 * @param io - Resolved CLI stdout/stderr/env/cwd/signal hooks.
 * @returns Exit code `0` on success, `3` on benchmark threshold breach, `2` on invalid flags/config/scenario/ABI, or `1` on runtime/abort/I/O/replay failure.
 */
export async function executeRunCommand(
  options: RunCommandOptions,
  io: ResolvedCliIo
): Promise<number> {
  const validatedResult = validateRunInputs(options, io);
  if (!validatedResult.ok) {
    return emitErrorAndExitCode(io, validatedResult.error);
  }
  const validated = validatedResult.value;

  let liveRoleTopology: RoleTopology | null = null;
  let preloadedRuntime: PreparedCliRuntime | null = null;
  if (validated.mode === "llm" || options.config !== undefined) {
    const prepared = prepareRuntimeConfigAndProviders(
      validated.mode,
      options.config,
      io,
      () => liveRoleTopology!
    );
    if (!prepared.ok) {
      return emitErrorAndExitCode(io, prepared.error);
    }
    preloadedRuntime = prepared.value;
  }

  const initialScrubContext = preloadedRuntime?.scrubContext ?? {};
  if (io.signal?.aborted) {
    return emitErrorAndExitCode(
      io,
      { code: "ABORTED", message: "CLI run aborted before execution.", retryable: false },
      initialScrubContext
    );
  }

  if (validated.logJsonlPath !== null) {
    const logPrepResult = prepareJsonlLogFile(validated.logJsonlPath);
    if (!logPrepResult.ok) {
      return emitErrorAndExitCode(io, logPrepResult.error, initialScrubContext);
    }
  }

  const transportResult = await createCliEngineTransport(options.engine, options.engineBin, io);
  if (!transportResult.ok) {
    return emitErrorAndExitCode(io, transportResult.error, initialScrubContext);
  }
  const transport = transportResult.value;
  try {
    const initResult = await transport.initMatch(validated.scenarioSource, validated.seed);
    if (!initResult.ok) {
      return emitErrorAndExitCode(io, initResult.error, initialScrubContext);
    }
    liveRoleTopology = initResult.value.role_topology;
    return await runLoadedMatch(
      options,
      validated,
      transport,
      initResult.value,
      preloadedRuntime,
      initialScrubContext,
      io
    );
  } finally {
    await transport.shutdown();
  }
}
