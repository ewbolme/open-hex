/**
 * Command handlers for `open-hex-cli inspect` and `open-hex-cli replay`
 * (`design.md` §2.3.5; covers `G-6`, `INV-1`, `INV-2`).
 */

import type { EngineStateSummary, ScenarioLoadSource } from "@open-hex/protocol-types";
import type { CliSessionFile, OrchestratorResult } from "@open-hex/llm-orchestrator";
import { errorResult, okResult } from "../../dist/browser/shared_helpers.js";
import {
  type ResolvedCliIo,
  emitErrorAndExitCode,
  formatCountLabel,
  formatInspectPlainLines
} from "./cli_formatters.js";
import {
  createCliEngineTransport,
  resolveAndValidateSeed,
  resolveCliPath,
  resolveScenarioLoadSource
} from "./cli_runtime.js";
import { readAndValidateCliSessionFile, replaySessionOnTransport } from "./cli_session.js";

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

/** Parsed options for `open-hex-cli replay`. */
export interface ReplayCommandOptions {
  readonly session?: string;
  readonly engine?: string;
  readonly engineBin?: string;
  readonly json: boolean;
}

/** Validated source inputs resolved for `executeInspectCommand`. */
interface ResolvedInspectTarget {
  readonly loadedSession: CliSessionFile | null;
  readonly scenarioSource: ScenarioLoadSource | null;
  readonly seed: string;
}

/** Validates mutual-exclusion, seed, and session/scenario inputs for `open-hex-cli inspect`. */
function resolveInspectTarget(
  options: InspectCommandOptions,
  io: ResolvedCliIo
): OrchestratorResult<ResolvedInspectTarget> {
  if (options.scenario && options.session) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "inspect accepts either --scenario or --session, not both.",
      false
    );
  }
  if (!options.scenario && !options.session) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "inspect requires --scenario <dir|.openhex> or --session <path>.",
      false
    );
  }
  if (options.session && options.seed) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "--seed cannot be combined with an existing --session.",
      false
    );
  }

  const seedResult = resolveAndValidateSeed(options.seed);
  if (!seedResult.ok) {
    return seedResult;
  }

  if (options.session) {
    const sessionResult = readAndValidateCliSessionFile(resolveCliPath(io.cwd, options.session));
    if (!sessionResult.ok) {
      return sessionResult;
    }
    return okResult({
      loadedSession: sessionResult.value,
      scenarioSource: null,
      seed: seedResult.value
    });
  }

  const sourceResult = resolveScenarioLoadSource(options.scenario!, io.cwd);
  if (!sourceResult.ok) {
    return sourceResult;
  }
  return okResult({
    loadedSession: null,
    scenarioSource: sourceResult.value,
    seed: seedResult.value
  });
}

/**
 * Executes `open-hex-cli inspect`, loading either `--scenario` or replaying `--session`
 * read-only and printing strictly player-visible `FowView` state (`design.md` §2.3.5).
 *
 * Performs zero filesystem mutations and always shuts down the engine transport before returning.
 *
 * @param options - Parsed `inspect` subcommand flags (`--scenario` | `--session`, `--seed`, `--side`, `--engine`, `--json`).
 * @param io - Resolved CLI stdout/stderr/env/cwd/signal hooks.
 * @returns Exit code `0` on success, `2` on invalid flags/session/scenario/ABI, or `1` on engine/replay failure.
 */
export async function executeInspectCommand(
  options: InspectCommandOptions,
  io: ResolvedCliIo
): Promise<number> {
  const targetResult = resolveInspectTarget(options, io);
  if (!targetResult.ok) {
    return emitErrorAndExitCode(io, targetResult.error);
  }
  const target = targetResult.value;

  const transportResult = await createCliEngineTransport(options.engine, options.engineBin, io);
  if (!transportResult.ok) {
    return emitErrorAndExitCode(io, transportResult.error);
  }
  const transport = transportResult.value;
  try {
    let summary: EngineStateSummary;
    if (target.loadedSession !== null) {
      const replayResult = await replaySessionOnTransport(transport, target.loadedSession);
      if (!replayResult.ok) {
        return emitErrorAndExitCode(io, replayResult.error);
      }
      summary = replayResult.value.finalSummary;
    } else {
      const initResult = await transport.initMatch(target.scenarioSource!, target.seed);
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
      for (const line of formatInspectPlainLines(summary, fowResult.value)) {
        io.stdout(line);
      }
    }
    return 0;
  } finally {
    await transport.shutdown();
  }
}

/**
 * Executes `open-hex-cli replay`, validating `--session` fail-closed and replaying every
 * persisted action and `end_turn` from Turn 0 with zero AI calls to verify checkpoint hashes
 * (`design.md` §2.3.5).
 *
 * Performs zero filesystem mutations and always shuts down the engine transport before returning.
 *
 * @param options - Parsed `replay` subcommand flags (`--session`, `--engine`, `--engine-bin`, `--json`).
 * @param io - Resolved CLI stdout/stderr/env/cwd/signal hooks.
 * @returns Exit code `0` on verified parity, `2` on invalid flags or session integrity errors, or `1` on hash mismatch/engine failure.
 */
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
      const checkpointLabel = formatCountLabel(report.verifiedCheckpoints, "checkpoint");
      io.stdout(
        `Replay verified (${checkpointLabel}; turn ${report.finalSummary.turn}; state_hash=${report.finalSummary.state_hash})`
      );
    }
    return 0;
  } finally {
    await transport.shutdown();
  }
}
