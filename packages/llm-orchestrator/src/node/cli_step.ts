/**
 * Command handler for `open-hex-cli step` supporting explicit human actions
 * (`--action-json` / `--action-file`), `--end-turn`, and orchestrated `--run-llm-turn`
 * with zero-write validation guards and atomic session persistence (`design.md` §2.3.5;
 * covers `G-6`, `INV-1`, `INV-2`).
 */

import fs from "node:fs";
import {
  type JsonSchemaObject,
  validateAgainstJsonSchema
} from "@open-hex/agent-prompts-and-memory";
import type {
  EngineStateSummary,
  MajorPowerId,
  RoleTopology,
  ScenarioLoadSource,
  TurnAction
} from "@open-hex/protocol-types";
import turnActionSchemaRaw from "@open-hex/protocol-types/schemas/TurnAction.schema.json" with { type: "json" };
import {
  PROTOCOL_ABI_VERSION,
  type CliReplayStreamEntry,
  type CliSessionCheckpoint,
  type CliSessionFile,
  type EngineTransport,
  type OrchestratorResult,
  type PowerTurnMemoryState,
  type RoleDispatchRecord,
  type SecretScrubContext,
  type StaffDispatchEntry,
  runMajorPowerTurn
} from "@open-hex/llm-orchestrator";
import {
  errorResult,
  isPlainObject,
  okResult,
  parseJsonSafely
} from "../../dist/browser/shared_helpers.js";
import { type ResolvedCliIo, emitErrorAndExitCode } from "./cli_formatters.js";
import {
  type CliExecutionMode,
  type PreparedCliRuntime,
  createCliEngineTransport,
  parseCliExecutionMode,
  prepareRuntimeConfigAndProviders,
  resolveAndValidateSeed,
  resolveCliPath,
  resolveRuntimeBundle,
  resolveScenarioLoadSource
} from "./cli_runtime.js";
import {
  applyTurnOutcomeToSession,
  readAndValidateCliSessionFile,
  replaySessionOnTransport,
  writeCliSessionFileAtomic
} from "./cli_session.js";
import { readBoundedRegularUtf8File } from "./node_utils.js";

/** Maximum permitted size in bytes for `--action-file` JSON payloads (1 MiB). */
const MAX_ACTION_FILE_BYTES = 1_048_576;

/** Canonical Draft 2020-12 schema validating caller-submitted `TurnAction` JSON payloads. */
const TURN_ACTION_SCHEMA = turnActionSchemaRaw as unknown as JsonSchemaObject;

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

/** Pre-validated inputs loaded prior to launching the engine subprocess for `step`. */
interface ValidatedStepInputs {
  readonly sessionPath: string;
  readonly seed: string;
  readonly mode: CliExecutionMode;
  readonly parsedAction: TurnAction | null;
  readonly existingSession: CliSessionFile | null;
  readonly newScenarioSource: ScenarioLoadSource | null;
}

/** Mutable in-memory session state mutated during one `step` invocation before atomic write. */
interface MutableStepSession {
  readonly scenarioSource: ScenarioLoadSource;
  readonly matchSeed: string;
  readonly initialStateHash: string;
  readonly scenarioBundleHash: string;
  readonly replayStream: CliReplayStreamEntry[];
  readonly checkpoints: CliSessionCheckpoint[];
  readonly sealedMemories: Record<MajorPowerId, PowerTurnMemoryState>;
  readonly staffDispatches: StaffDispatchEntry[];
  readonly roleTelemetry: RoleDispatchRecord[];
  hasUncommittedHumanActions: boolean;
  latestStateHash: string;
}

/** Validates `--action-json` or `--action-file` locally against `TURN_ACTION_SCHEMA` (Exit 2 on failure). */
function loadAndValidateStepAction(
  options: StepCommandOptions,
  io: ResolvedCliIo
): OrchestratorResult<TurnAction | null> {
  if (options.actionJson === undefined && options.actionFile === undefined) {
    return okResult(null);
  }
  let rawActionText: string;
  if (options.actionFile !== undefined) {
    const fileResult = readBoundedRegularUtf8File(
      resolveCliPath(io.cwd, options.actionFile),
      MAX_ACTION_FILE_BYTES,
      "INVALID_CONFIGURATION",
      "Action file"
    );
    if (!fileResult.ok) {
      return fileResult;
    }
    rawActionText = fileResult.value;
  } else {
    rawActionText = options.actionJson!;
  }

  const parsed = parseJsonSafely(rawActionText);
  if (!parsed.ok || !isPlainObject(parsed.value)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Submitted action payload is not a valid JSON object.",
      false
    );
  }
  const schemaCheck = validateAgainstJsonSchema(TURN_ACTION_SCHEMA, parsed.value);
  if (!schemaCheck.ok) {
    return errorResult(
      "ACTION_VALIDATION_FAILED",
      "Submitted action payload failed TurnAction schema validation.",
      false
    );
  }
  return okResult(parsed.value as unknown as TurnAction);
}

/** Validates mutually exclusive `step` subcommand flags and session-vs-scenario pairing. */
function validateStepFlagCombinations(
  options: StepCommandOptions,
  io: ResolvedCliIo
): OrchestratorResult<{ readonly sessionPath: string; readonly sessionExists: boolean }> {
  if (!options.session) {
    return errorResult("INVALID_CONFIGURATION", "step requires --session <path>.", false);
  }
  const exclusiveCount =
    Number(options.actionJson !== undefined) +
    Number(options.actionFile !== undefined) +
    Number(options.runLlmTurn);
  if (exclusiveCount > 1) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "--action-json, --action-file, and --run-llm-turn are mutually exclusive.",
      false
    );
  }
  if (options.runLlmTurn && options.endTurn) {
    return errorResult("INVALID_CONFIGURATION", "--run-llm-turn conflicts with --end-turn.", false);
  }
  if (exclusiveCount === 0 && !options.endTurn) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "step requires --action-json, --action-file, --run-llm-turn, or --end-turn.",
      false
    );
  }

  const sessionPath = resolveCliPath(io.cwd, options.session);
  const sessionExists = fs.existsSync(sessionPath);
  if (sessionExists && options.scenario) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "step --scenario is permitted only when creating a new --session file.",
      false
    );
  }
  if (sessionExists && options.seed) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "--seed cannot be supplied with an existing --session.",
      false
    );
  }
  if (!sessionExists && !options.scenario) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Creating a new session with step requires --scenario <dir|.openhex>.",
      false
    );
  }
  return okResult({ sessionPath, sessionExists });
}

/** Validates mutual-exclusion rules, seed, mode, session/scenario existence, and action payload for `step`. */
function validateStepInputs(
  options: StepCommandOptions,
  io: ResolvedCliIo
): OrchestratorResult<ValidatedStepInputs> {
  const flagCheck = validateStepFlagCombinations(options, io);
  if (!flagCheck.ok) {
    return flagCheck;
  }
  const { sessionPath, sessionExists } = flagCheck.value;

  const seedResult = resolveAndValidateSeed(options.seed);
  if (!seedResult.ok) {
    return seedResult;
  }
  const modeResult = parseCliExecutionMode(options.mode, options.config ? "llm" : "fallback");
  if (!modeResult.ok) {
    return modeResult;
  }
  const actionResult = loadAndValidateStepAction(options, io);
  if (!actionResult.ok) {
    return actionResult;
  }

  let existingSession: CliSessionFile | null = null;
  let newScenarioSource: ScenarioLoadSource | null = null;
  if (sessionExists) {
    const readResult = readAndValidateCliSessionFile(sessionPath);
    if (!readResult.ok) {
      return readResult;
    }
    existingSession = readResult.value;
  } else {
    const sourceResult = resolveScenarioLoadSource(options.scenario!, io.cwd);
    if (!sourceResult.ok) {
      return sourceResult;
    }
    newScenarioSource = sourceResult.value;
  }

  if (options.runLlmTurn && existingSession?.hasUncommittedHumanActions === true) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Cannot run --run-llm-turn while session has uncommitted human actions; commit with --end-turn first.",
      false
    );
  }

  return okResult({
    sessionPath,
    seed: seedResult.value,
    mode: modeResult.value,
    parsedAction: actionResult.value,
    existingSession,
    newScenarioSource
  });
}

/** Loads an existing session via Turn-0 replay or initializes a new match on `transport`. */
async function loadOrInitializeStepSession(
  transport: EngineTransport,
  validated: ValidatedStepInputs
): Promise<OrchestratorResult<{ readonly summary: EngineStateSummary; readonly state: MutableStepSession }>> {
  if (validated.existingSession !== null) {
    const verified = await replaySessionOnTransport(transport, validated.existingSession);
    if (!verified.ok) {
      return verified;
    }
    return okResult({
      summary: verified.value.finalSummary,
      state: {
        scenarioSource: validated.existingSession.scenarioSource,
        matchSeed: validated.existingSession.matchSeed,
        initialStateHash: validated.existingSession.initialStateHash,
        scenarioBundleHash: validated.existingSession.scenario_bundle_hash,
        replayStream: [...validated.existingSession.replayStream],
        checkpoints: [...validated.existingSession.checkpoints],
        sealedMemories: { ...validated.existingSession.sealedMemories },
        staffDispatches: [...validated.existingSession.staffDispatches],
        roleTelemetry: [...validated.existingSession.roleTelemetry],
        hasUncommittedHumanActions: validated.existingSession.hasUncommittedHumanActions,
        latestStateHash: verified.value.finalSummary.state_hash
      }
    });
  }

  const initResult = await transport.initMatch(validated.newScenarioSource!, validated.seed);
  if (!initResult.ok) {
    return initResult;
  }
  return okResult({
    summary: initResult.value,
    state: {
      scenarioSource: validated.newScenarioSource!,
      matchSeed: validated.seed,
      initialStateHash: initResult.value.state_hash,
      scenarioBundleHash: initResult.value.scenario_bundle_hash,
      replayStream: [],
      checkpoints: [],
      sealedMemories: {},
      staffDispatches: [],
      roleTelemetry: [],
      hasUncommittedHumanActions: false,
      latestStateHash: initResult.value.state_hash
    }
  });
}

/** Validates and applies an explicit human `TurnAction` plus optional paired `--end-turn`. */
async function applyHumanActionStep(
  transport: EngineTransport,
  action: TurnAction,
  endTurn: boolean,
  state: MutableStepSession
): Promise<OrchestratorResult<string>> {
  const validationResult = await transport.validateAction(action);
  if (!validationResult.ok) {
    if (validationResult.error.causeCode === "INVALID_REQUEST") {
      return errorResult(
        "ACTION_VALIDATION_FAILED",
        `Action schema rejected by engine: ${validationResult.error.message}`,
        false
      );
    }
    return validationResult;
  }
  if (!validationResult.value.valid) {
    return errorResult(
      "ACTION_VALIDATION_FAILED",
      `Action rejected (${validationResult.value.validationError.code}): ${validationResult.value.validationError.message}`,
      false,
      { validationError: validationResult.value.validationError }
    );
  }

  const applied = await transport.applyAction(action);
  if (!applied.ok) {
    return applied;
  }
  state.replayStream.push({ kind: "action", action });
  state.latestStateHash = applied.value.state_hash;
  state.hasUncommittedHumanActions = true;
  let summaryLine = `Applied ${action.domain} action; state_hash=${state.latestStateHash}; run --end-turn or next --action-json`;

  if (endTurn) {
    const ended = await transport.endTurn();
    if (!ended.ok) {
      return ended;
    }
    state.replayStream.push({ kind: "end_turn" });
    state.latestStateHash = ended.value.state_hash;
    state.hasUncommittedHumanActions = false;
    summaryLine = `Applied ${action.domain} action and ended turn; state_hash=${state.latestStateHash}; next active: ${ended.value.next_active_side} / ${ended.value.next_active_power}`;
  }
  state.checkpoints.push({
    afterStreamIndex: state.replayStream.length - 1,
    stateHash: state.latestStateHash
  });
  return okResult(summaryLine);
}

/** Runs one orchestrated `--run-llm-turn` step, formatting mode-accurate plain-text output. */
async function executeOrchestratedTurnStep(
  transport: EngineTransport,
  summary: EngineStateSummary,
  state: MutableStepSession,
  validated: ValidatedStepInputs,
  options: StepCommandOptions,
  preloadedRuntime: PreparedCliRuntime | null,
  io: ResolvedCliIo
): Promise<OrchestratorResult<{ readonly summaryLine: string; readonly scrubContext: SecretScrubContext }>> {
  const runtimeResult = resolveRuntimeBundle(
    preloadedRuntime,
    validated.mode,
    options.config,
    io,
    () => summary.role_topology
  );
  if (!runtimeResult.ok) {
    return runtimeResult;
  }
  const runtime = runtimeResult.value;
  const activePower = summary.active_power;
  const isFallbackOnly =
    runtime.fallbackOnlyAll || !Object.hasOwn(runtime.config.powerProviderMap, activePower);

  const turnResult = await runMajorPowerTurn({
    matchId: `cli_step_${state.matchSeed}`,
    matchSeed: state.matchSeed,
    config: runtime.config,
    transport,
    providers: runtime.providers,
    memoryState: state.sealedMemories[activePower],
    fallbackOnly: isFallbackOnly,
    signal: io.signal
  });
  if (!turnResult.ok) {
    return turnResult;
  }

  applyTurnOutcomeToSession(
    state.replayStream,
    state.checkpoints,
    state.sealedMemories,
    state.staffDispatches,
    state.roleTelemetry,
    turnResult.value
  );
  state.latestStateHash = turnResult.value.finalStateHash;
  state.hasUncommittedHumanActions = false;

  const nextCursor = turnResult.value.endTurnResult
    ? `next active: ${turnResult.value.endTurnResult.next_active_side} / ${turnResult.value.endTurnResult.next_active_power}`
    : "match ended";
  const turnHeading = isFallbackOnly
    ? `Completed fallback turn (${turnResult.value.sideId} / ${turnResult.value.majorPowerId}; mode=fallback)`
    : validated.mode === "mock"
      ? `Completed mock turn (${turnResult.value.sideId} / ${turnResult.value.majorPowerId}; mode=mock)`
      : `Completed LLM turn (${turnResult.value.sideId} / ${turnResult.value.majorPowerId})`;
  return okResult({
    summaryLine: `${turnHeading}; state_hash=${state.latestStateHash}; ${nextCursor}`,
    scrubContext: runtime.scrubContext
  });
}

/** Dispatches the selected human action, `--end-turn`, or `--run-llm-turn` step operation. */
async function executeSelectedStepOperation(
  transport: EngineTransport,
  summary: EngineStateSummary,
  state: MutableStepSession,
  validated: ValidatedStepInputs,
  options: StepCommandOptions,
  preloadedRuntime: PreparedCliRuntime | null,
  activeScrubContext: SecretScrubContext,
  io: ResolvedCliIo
): Promise<
  OrchestratorResult<{ readonly summaryLine: string; readonly scrubContext: SecretScrubContext }>
> {
  if (validated.parsedAction !== null) {
    const actionStep = await applyHumanActionStep(
      transport,
      validated.parsedAction,
      options.endTurn,
      state
    );
    if (!actionStep.ok) {
      return actionStep;
    }
    return okResult({ summaryLine: actionStep.value, scrubContext: activeScrubContext });
  }

  if (options.endTurn) {
    const ended = await transport.endTurn();
    if (!ended.ok) {
      return ended;
    }
    state.replayStream.push({ kind: "end_turn" });
    state.latestStateHash = ended.value.state_hash;
    state.hasUncommittedHumanActions = false;
    state.checkpoints.push({
      afterStreamIndex: state.replayStream.length - 1,
      stateHash: state.latestStateHash
    });
    return okResult({
      summaryLine: `Ended turn (${ended.value.completed_side_id} / ${ended.value.completed_power}); state_hash=${state.latestStateHash}; next active: ${ended.value.next_active_side} / ${ended.value.next_active_power}`,
      scrubContext: activeScrubContext
    });
  }

  return await executeOrchestratedTurnStep(
    transport,
    summary,
    state,
    validated,
    options,
    preloadedRuntime,
    io
  );
}

/** Persists the mutated session atomically, enforces post-save Case 3 abort Exit 1, and prints output. */
async function persistAndEmitStepOutcome(
  transport: EngineTransport,
  validated: ValidatedStepInputs,
  options: StepCommandOptions,
  state: MutableStepSession,
  stepSummaryLine: string,
  scrubContext: SecretScrubContext,
  io: ResolvedCliIo
): Promise<number> {
  const updatedSession: CliSessionFile = {
    session_version: "1.0",
    protocol_abi_version: PROTOCOL_ABI_VERSION,
    scenario_bundle_hash: state.scenarioBundleHash,
    scenarioSource: state.scenarioSource,
    matchSeed: state.matchSeed,
    hasUncommittedHumanActions: state.hasUncommittedHumanActions,
    replayStream: state.replayStream,
    initialStateHash: state.initialStateHash,
    checkpoints: state.checkpoints,
    sealedMemories: state.sealedMemories,
    staffDispatches: state.staffDispatches,
    roleTelemetry: state.roleTelemetry
  };
  const writeResult = await writeCliSessionFileAtomic(validated.sessionPath, updatedSession);
  if (!writeResult.ok) {
    return emitErrorAndExitCode(io, writeResult.error, scrubContext);
  }

  if (options.runLlmTurn && io.signal?.aborted) {
    return emitErrorAndExitCode(
      io,
      {
        code: "ABORTED",
        message: "CLI step canceled after saving completed turn atomically.",
        retryable: false
      },
      scrubContext
    );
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
        state_hash: state.latestStateHash,
        hasUncommittedHumanActions: state.hasUncommittedHumanActions
      })
    );
  } else {
    io.stdout(stepSummaryLine);
  }
  return 0;
}

/**
 * Executes `open-hex-cli step`, verifying existing sessions prior to mutation with zero disk
 * writes on validation or replay errors, applying explicit actions / `--end-turn` / `--run-llm-turn`,
 * and persisting the updated `CliSessionFile` atomically (`design.md` §2.3.5).
 *
 * Rejects pre-aborted `io.signal` before spawning or writing (Exit `1`), and returns Exit `1`
 * after atomic persistence when cooperative Case 3 cancellation occurred during `--run-llm-turn`.
 *
 * @param options - Parsed `step` subcommand flags (`--session`, `--scenario`, `--action-json`, `--action-file`, `--run-llm-turn`, `--end-turn`, etc.).
 * @param io - Resolved CLI stdout/stderr/env/cwd/signal hooks.
 * @returns Exit code `0` on success, `2` on invalid flags/action/config/session errors, or `1` on engine/abort/storage failure.
 */
export async function executeStepCommand(
  options: StepCommandOptions,
  io: ResolvedCliIo
): Promise<number> {
  const validatedResult = validateStepInputs(options, io);
  if (!validatedResult.ok) {
    return emitErrorAndExitCode(io, validatedResult.error);
  }
  const validated = validatedResult.value;

  let liveRoleTopology: RoleTopology | null = null;
  let preloadedRuntime: PreparedCliRuntime | null = null;
  if (options.runLlmTurn && (validated.mode === "llm" || options.config !== undefined)) {
    const configCheck = prepareRuntimeConfigAndProviders(
      validated.mode,
      options.config,
      io,
      () => liveRoleTopology!
    );
    if (!configCheck.ok) {
      return emitErrorAndExitCode(io, configCheck.error);
    }
    preloadedRuntime = configCheck.value;
  }

  const initialScrubContext: SecretScrubContext = preloadedRuntime?.scrubContext ?? {};
  if (io.signal?.aborted) {
    return emitErrorAndExitCode(
      io,
      { code: "ABORTED", message: "CLI step aborted before execution.", retryable: false },
      initialScrubContext
    );
  }

  const transportResult = await createCliEngineTransport(options.engine, options.engineBin, io);
  if (!transportResult.ok) {
    return emitErrorAndExitCode(io, transportResult.error, initialScrubContext);
  }
  const transport = transportResult.value;

  try {
    const sessionLoad = await loadOrInitializeStepSession(transport, validated);
    if (!sessionLoad.ok) {
      return emitErrorAndExitCode(io, sessionLoad.error, initialScrubContext);
    }
    liveRoleTopology = sessionLoad.value.summary.role_topology;

    const operationResult = await executeSelectedStepOperation(
      transport,
      sessionLoad.value.summary,
      sessionLoad.value.state,
      validated,
      options,
      preloadedRuntime,
      initialScrubContext,
      io
    );
    if (!operationResult.ok) {
      return emitErrorAndExitCode(io, operationResult.error, initialScrubContext);
    }

    return await persistAndEmitStepOutcome(
      transport,
      validated,
      options,
      sessionLoad.value.state,
      operationResult.value.summaryLine,
      operationResult.value.scrubContext,
      io
    );
  } finally {
    await transport.shutdown();
  }
}
