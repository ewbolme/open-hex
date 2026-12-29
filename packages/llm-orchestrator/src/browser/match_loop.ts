/**
 * Sequential multi-turn `runMatchLoop` coordinator managing round-boundary budget
 * resets, `fallbackOnlyPowers` routing, scrubbed `onTurnComplete` error reporting,
 * and cooperative external cancellation (`design.md` §2.3.1).
 */

import type { EngineStateSummary, MajorPowerId } from "@open-hex/protocol-types";
import { executeMajorPowerTurn } from "./coordinator.js";
import {
  type ResolvedOrchestratorLimits,
  aggregateFallbackTelemetrySummaries,
  resolveEffectiveLimits,
  validateExecutionBaseInputs
} from "./coordinator_helpers.js";
import { createProviderRuntimeState } from "./runtime_state.js";
import { buildScrubContextFromConfig, scrubSecrets } from "./security.js";
import {
  createOrchestratorError,
  errorResult,
  isSafeIntegerInRange,
  okResult
} from "./shared_helpers.js";
import type {
  MatchRunOutcome,
  OrchestratorResult,
  PowerTurnMemoryState,
  PowerTurnOutcome,
  ProviderRuntimeState,
  RunMatchLoopInput,
  RuntimeOrchestratorConfig,
  SecretScrubContext
} from "./types.js";

/** Invokes `onTurnComplete` fail-closed, scrubbing secrets from any thrown observer error. */
async function invokeTurnCompleteHook(
  onTurnComplete: RunMatchLoopInput["onTurnComplete"],
  turnOutcome: PowerTurnOutcome,
  scrubContext: SecretScrubContext
): Promise<OrchestratorResult<void>> {
  if (onTurnComplete === undefined) {
    return okResult(undefined);
  }
  try {
    await onTurnComplete(turnOutcome);
    return okResult(undefined);
  } catch (caughtError) {
    const rawReason =
      caughtError instanceof Error ? caughtError.message : "onTurnComplete callback failed.";
    const scrubbedReason = scrubSecrets(rawReason, scrubContext);
    return {
      ok: false,
      error: createOrchestratorError(
        "STORAGE_IO_ERROR",
        `Match loop halted because onTurnComplete failed: ${scrubbedReason}`,
        false
      )
    };
  }
}

/** Mutable round-budget and persistence state tracked across iterations of `runMatchLoop`. */
interface MatchLoopCursor {
  currentRoundTurnNumber: number | null;
  roundRemainingMs: number;
  roundRemainingTokens: number;
}

/** Executes one active-power turn within `runMatchLoop`, updating round budgets and persistence. */
async function executeMatchLoopTurn(
  input: RunMatchLoopInput,
  config: RuntimeOrchestratorConfig,
  limits: ResolvedOrchestratorLimits,
  scrubContext: SecretScrubContext,
  sharedRuntimeState: ProviderRuntimeState,
  memoryByPower: Record<MajorPowerId, PowerTurnMemoryState>,
  turnOutcomes: PowerTurnOutcome[],
  cursor: MatchLoopCursor
): Promise<OrchestratorResult<"continue" | "stop">> {
  if (input.signal?.aborted) {
    return errorResult("ABORTED", "Match loop aborted before starting next turn.", false);
  }

  const summaryResult = await input.transport.getStateSummary();
  if (!summaryResult.ok) {
    return summaryResult;
  }
  const stateSummary: EngineStateSummary = summaryResult.value;
  if (stateSummary.victor !== null) {
    return okResult("stop");
  }

  if (
    cursor.currentRoundTurnNumber === null ||
    stateSummary.turn !== cursor.currentRoundTurnNumber
  ) {
    cursor.currentRoundTurnNumber = stateSummary.turn;
    cursor.roundRemainingMs = limits.roundTimeoutMs;
    cursor.roundRemainingTokens = limits.roundTokenBudget;
  }

  const activePower = stateSummary.active_power;
  const isPowerMapped = Object.hasOwn(config.powerProviderMap, activePower);
  const useFallbackOnly = !isPowerMapped || input.fallbackOnlyPowers?.[activePower] === true;

  const turnStartedAtMs = Date.now();
  const turnResult = await executeMajorPowerTurn(
    {
      matchId: input.matchId,
      matchSeed: input.matchSeed,
      config,
      transport: input.transport,
      providers: input.providers,
      providerRuntimeState: sharedRuntimeState,
      fallbackPolicy: input.fallbackPolicy,
      signal: input.signal,
      jitterFn: input.jitterFn,
      sleepFn: input.sleepFn,
      onTelemetry: input.onTelemetry,
      memoryState: memoryByPower[activePower],
      fallbackOnly: useFallbackOnly,
      roundRemainingMs: cursor.roundRemainingMs,
      roundRemainingTokens: cursor.roundRemainingTokens
    },
    input.fallbackOnlyPowers
  );
  if (!turnResult.ok) {
    return turnResult;
  }

  const turnOutcome = turnResult.value;
  const elapsedTurnMs = Math.max(0, Date.now() - turnStartedAtMs);
  const spentTurnTokens = turnOutcome.roleTelemetry.reduce(
    (sum, record) => sum + record.usage.inputTokens + record.usage.outputTokens,
    0
  );
  cursor.roundRemainingMs = Math.max(0, cursor.roundRemainingMs - elapsedTurnMs);
  cursor.roundRemainingTokens = Math.max(0, cursor.roundRemainingTokens - spentTurnTokens);

  memoryByPower[activePower] = turnOutcome.updatedMemory;
  turnOutcomes.push(turnOutcome);

  const hookResult = await invokeTurnCompleteHook(input.onTurnComplete, turnOutcome, scrubContext);
  if (!hookResult.ok) {
    return hookResult;
  }
  if (input.signal?.aborted) {
    return errorResult(
      "ABORTED",
      "Match loop halted after persisting externally canceled turn.",
      false
    );
  }
  return okResult(turnOutcome.matchEnded ? "stop" : "continue");
}

/**
 * Executes a sequential multi-turn match loop across rounds up to `input.maxPowerTurns`,
 * resetting round time/token budgets on campaign turn boundaries, routing unmapped or
 * `fallbackOnlyPowers` powers through non-LLM fallback mode, and terminating cleanly on
 * victory, `onTurnComplete` error, or external `AbortSignal` cancellation (`design.md` §2.3.1).
 *
 * @param input - Match loop configuration, transport, providers, turn ceiling, and hooks.
 * @returns `MatchRunOutcome` on clean completion, or structured `OrchestratorError` on failure.
 */
export async function runMatchLoop(
  input: RunMatchLoopInput
): Promise<OrchestratorResult<MatchRunOutcome>> {
  if (!isSafeIntegerInRange(input.maxPowerTurns, 1, Number.MAX_SAFE_INTEGER)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "maxPowerTurns must be a positive integer >= 1.",
      false
    );
  }
  const validatedConfigResult = validateExecutionBaseInputs(
    input,
    false,
    input.fallbackOnlyPowers
  );
  if (!validatedConfigResult.ok) {
    return validatedConfigResult;
  }
  const config = validatedConfigResult.value;
  const limits = resolveEffectiveLimits(config);
  const scrubContext = buildScrubContextFromConfig(config);
  const sharedRuntimeState = input.providerRuntimeState ?? createProviderRuntimeState();

  const memoryByPower: Record<MajorPowerId, PowerTurnMemoryState> = {
    ...(input.initialMemoryByPower ?? {})
  };
  const turnOutcomes: PowerTurnOutcome[] = [];
  const cursor: MatchLoopCursor = {
    currentRoundTurnNumber: null,
    roundRemainingMs: limits.roundTimeoutMs,
    roundRemainingTokens: limits.roundTokenBudget
  };

  for (let powerTurnIndex = 0; powerTurnIndex < input.maxPowerTurns; powerTurnIndex += 1) {
    const stepResult = await executeMatchLoopTurn(
      input,
      config,
      limits,
      scrubContext,
      sharedRuntimeState,
      memoryByPower,
      turnOutcomes,
      cursor
    );
    if (!stepResult.ok) {
      return stepResult;
    }
    if (stepResult.value === "stop") {
      break;
    }
  }

  const finalSummaryResult = await input.transport.getStateSummary();
  if (!finalSummaryResult.ok) {
    return finalSummaryResult;
  }
  const finalStateSummary = finalSummaryResult.value;

  return okResult({
    matchId: input.matchId,
    turnsCompleted: turnOutcomes.length,
    victor: finalStateSummary.victor,
    finalStateSummary,
    turnOutcomes,
    memoryByPower,
    aggregateFallbackSummary: aggregateFallbackTelemetrySummaries(
      turnOutcomes.map((outcome) => outcome.fallbackSummary),
      limits.benchmarkMaxFallbackRate
    )
  });
}
