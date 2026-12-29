/**
 * Browser-safe `StaffCycleCoordinator` orchestrating topology-generic
 * `runMajorPowerTurn` across Stage 1 (`stage1_report.ts`), Stage 2
 * (`stage2_strategic.ts`), Stage 3 (`stage3_operational.ts`), and Step 5
 * finalization (`turn_memory.ts`), and re-exporting `runMatchLoop`
 * (`design.md` §2.3.1; covers `G-2`, `INV-1`, `INV-3`, `INV-4`).
 */

import {
  type ResolvedStaffCyclePlan,
  resolveStaffCyclePlan,
  syncIntelSightingsFromFowView
} from "@open-hex/agent-prompts-and-memory";
import type { EngineStateSummary, MajorPowerId } from "@open-hex/protocol-types";
import { PROTOCOL_ABI_VERSION, STAGE3_MIN_RESERVE_MS } from "./constants.js";
import {
  type ResolvedOrchestratorLimits,
  computeFallbackTelemetrySummary,
  resolveEffectiveLimits,
  validateExecutionBaseInputs
} from "./coordinator_helpers.js";
import { createDefaultFallbackPolicy } from "./fallback_policy.js";
import { TurnTokenBudgetTracker, resolveInternalProviderRuntimeState } from "./runtime_state.js";
import { buildScrubContextFromConfig, scrubSecrets } from "./security.js";
import { createOrchestratorError, errorResult, okResult } from "./shared_helpers.js";
import { executeReportWaves } from "./stage1_report.js";
import { executeStrategicPhase } from "./stage2_strategic.js";
import { executeOperationalPhase } from "./stage3_operational.js";
import {
  type TurnExecutionState,
  failTurn,
  finalizeAndSealTurn,
  mapPromptMemoryErrorResult,
  unsealOrCreateMemoryBanks
} from "./turn_memory.js";
import type {
  FallbackCause,
  LlmProviderAdapter,
  OrchestratorResult,
  PowerTurnOutcome,
  ProviderProfileConfig,
  RunMajorPowerTurnInput,
  RuntimeOrchestratorConfig,
  SecretScrubContext
} from "./types.js";

export { runMatchLoop } from "./match_loop.js";

/** Result of Step 1 turn pre-flight before running Stages 1–5. */
type TurnPreflightResult =
  | { readonly kind: "already_ended"; readonly outcome: PowerTurnOutcome }
  | {
      readonly kind: "ready";
      readonly state: TurnExecutionState;
      readonly immediateFallbackCause: FallbackCause | null;
      readonly effectiveTurnMs: number;
    };

/** Builds a short-circuited `PowerTurnOutcome` when the match already has a victor before turn start. */
function buildAlreadyEndedTurnOutcome(
  input: RunMajorPowerTurnInput,
  stateSummary: EngineStateSummary,
  limits: ResolvedOrchestratorLimits
): PowerTurnOutcome {
  return {
    matchId: input.matchId,
    turn: stateSummary.turn,
    sideId: stateSummary.active_side_id,
    majorPowerId: stateSummary.active_power,
    matchEnded: true,
    finalStateHash: stateSummary.state_hash,
    committedStage2Actions: [],
    committedStage3Actions: [],
    tacticalResponses: [],
    roleTelemetry: [],
    staffDispatches: [],
    fallbackSummary: computeFallbackTelemetrySummary([], limits.benchmarkMaxFallbackRate),
    updatedMemory: input.memoryState ?? {
      intelEnvelope: null,
      strategicEnvelope: null,
      priorTheaterPlans: {}
    },
    endTurnResult: null
  };
}

/** Validates active power topology limits and resolves the active provider profile and adapter. */
function resolvePowerPlanAndProvider(
  input: RunMajorPowerTurnInput,
  config: RuntimeOrchestratorConfig,
  limits: ResolvedOrchestratorLimits,
  stateSummary: EngineStateSummary,
  bypassProviderValidation: boolean
): OrchestratorResult<{
  readonly plan: ResolvedStaffCyclePlan;
  readonly profile: ProviderProfileConfig | null;
  readonly adapter: LlmProviderAdapter | null;
}> {
  const majorPowerId = stateSummary.active_power;
  const planResult = resolveStaffCyclePlan(
    stateSummary.role_topology,
    majorPowerId,
    config.stage2ActionPartition
  );
  if (!planResult.ok) {
    return errorResult("INVALID_CONFIGURATION", planResult.error.message, false);
  }
  const plan = planResult.value;
  const powerTopology = stateSummary.role_topology.major_powers[majorPowerId];
  const theaterCount = powerTopology
    ? Object.values(powerTopology.command_tree).filter(
        (node) => node.kind === "theater_branch_command"
      ).length
    : 0;
  if (theaterCount > limits.maxTheatersPerPower) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Active power "${majorPowerId}" declares ${theaterCount} theaters exceeding maxTheatersPerPower (${limits.maxTheatersPerPower}).`,
      false
    );
  }
  if (plan.stages.length > limits.maxStaffStages) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `RoleTopology declares ${plan.stages.length} staff stages exceeding maxStaffStages (${limits.maxStaffStages}).`,
      false
    );
  }

  if (bypassProviderValidation) {
    return okResult({ plan, profile: null, adapter: null });
  }

  const providerId = config.powerProviderMap[majorPowerId];
  if (!providerId) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Active power "${majorPowerId}" is not mapped in config.powerProviderMap.`,
      false
    );
  }
  const profile = config.providers[providerId] ?? null;
  const adapter = input.providers[providerId] ?? null;
  if (!profile || !adapter) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Missing configured provider adapter "${providerId}" for power "${majorPowerId}".`,
      false
    );
  }
  return okResult({ plan, profile, adapter });
}

/** Initializes `TurnExecutionState` and turn-level budget timers after Step 1 pre-flight. */
function createInitialTurnState(
  input: RunMajorPowerTurnInput,
  config: RuntimeOrchestratorConfig,
  limits: ResolvedOrchestratorLimits,
  scrubContext: SecretScrubContext,
  stateSummary: EngineStateSummary,
  resolved: {
    readonly plan: ResolvedStaffCyclePlan;
    readonly profile: ProviderProfileConfig | null;
    readonly adapter: LlmProviderAdapter | null;
  },
  turnStartFow: TurnExecutionState["turnStartFow"],
  turnLogs: {
    readonly turn_event_log: TurnExecutionState["turnEventLog"];
    readonly combat_reports: TurnExecutionState["combatReports"];
  },
  intelBank: TurnExecutionState["intelBank"],
  strategicBank: TurnExecutionState["strategicBank"]
): TurnPreflightResult {
  const effectiveTurnMs = Math.max(
    0,
    Math.min(input.roundRemainingMs ?? limits.powerTurnTimeoutMs, limits.powerTurnTimeoutMs)
  );
  const immediateFallbackCause: FallbackCause | null =
    input.fallbackOnly === true
      ? "fallback_only_mode"
      : effectiveTurnMs === 0
        ? "timeout"
        : input.roundRemainingTokens !== undefined && input.roundRemainingTokens <= 0
          ? "budget_exceeded"
          : null;

  const fallbackPolicy =
    input.fallbackPolicy ?? createDefaultFallbackPolicy(config.fallbackMode ?? "hold");
  const tokenBudget = new TurnTokenBudgetTracker(
    limits.powerTokenBudget,
    input.roundRemainingTokens ?? limits.roundTokenBudget
  );

  const state: TurnExecutionState = {
    input,
    config,
    limits,
    runtimeState: resolveInternalProviderRuntimeState(input.providerRuntimeState),
    fallbackPolicy,
    scrubContext,
    profile: resolved.profile,
    adapter: resolved.adapter,
    plan: resolved.plan,
    roleTopology: stateSummary.role_topology,
    sideId: stateSummary.active_side_id,
    majorPowerId: stateSummary.active_power,
    turn: stateSummary.turn,
    turnStartFow,
    turnEventLog: turnLogs.turn_event_log,
    combatReports: turnLogs.combat_reports,
    tokenBudget,
    stage12TimeoutController: new AbortController(),
    turnTimeoutController: new AbortController(),
    intelBank,
    strategicBank,
    committedAnalyticalLayer: intelBank.analytical,
    committedStrategicBank: strategicBank,
    updatedPriorTheaterPlans: { ...(input.memoryState?.priorTheaterPlans ?? {}) },
    stage1Reports: [],
    intelligenceOutput: null,
    priorStage2Delta: null,
    activeStandingDirectives: strategicBank.active_standing_directives,
    beginStage2Called: false,
    committedMutationCount: 0,
    midTurnVictory: false,
    lastKnownStateHash: stateSummary.state_hash,
    unrecoverableStage12Cause: immediateFallbackCause,
    committedStage2Actions: [],
    committedStage3Actions: [],
    tacticalResponses: [],
    roleTelemetry: [],
    staffDispatches: []
  };

  return { kind: "ready", state, immediateFallbackCause, effectiveTurnMs };
}

/** Runs Step 1 ABI verification, topology resolution, turn-start snapshots, and memory unsealing. */
async function preflightMajorPowerTurn(
  input: RunMajorPowerTurnInput,
  config: RuntimeOrchestratorConfig,
  limits: ResolvedOrchestratorLimits,
  scrubContext: SecretScrubContext,
  bypassProviderValidation: boolean
): Promise<OrchestratorResult<TurnPreflightResult>> {
  const abiResult = await input.transport.abiVersion();
  if (!abiResult.ok) {
    return abiResult;
  }
  if (abiResult.value !== PROTOCOL_ABI_VERSION) {
    return errorResult(
      "ABI_VERSION_MISMATCH",
      `Engine transport ABI "${abiResult.value}" does not match expected "${PROTOCOL_ABI_VERSION}".`,
      false
    );
  }

  const stateSummaryResult = await input.transport.getStateSummary();
  if (!stateSummaryResult.ok) {
    return stateSummaryResult;
  }
  const stateSummary = stateSummaryResult.value;
  if (stateSummary.victor !== null) {
    return okResult({
      kind: "already_ended",
      outcome: buildAlreadyEndedTurnOutcome(input, stateSummary, limits)
    });
  }

  const resolved = resolvePowerPlanAndProvider(
    input,
    config,
    limits,
    stateSummary,
    bypassProviderValidation
  );
  if (!resolved.ok) {
    return resolved;
  }

  const sideId = stateSummary.active_side_id;
  const majorPowerId = stateSummary.active_power;
  const turnStartFowResult = await input.transport.getFowView(sideId);
  if (!turnStartFowResult.ok) {
    return turnStartFowResult;
  }
  const turnLogsResult = await input.transport.getTurnLogs(sideId);
  if (!turnLogsResult.ok) {
    return turnLogsResult;
  }

  const banksResult = unsealOrCreateMemoryBanks(sideId, majorPowerId, input.memoryState);
  if (!banksResult.ok) {
    return banksResult;
  }
  const syncedIntel = syncIntelSightingsFromFowView(
    banksResult.value.intelBank,
    turnStartFowResult.value,
    config.memoryCompaction
  );
  if (!syncedIntel.ok) {
    return mapPromptMemoryErrorResult(syncedIntel.error);
  }

  return okResult(
    createInitialTurnState(
      input,
      config,
      limits,
      scrubContext,
      stateSummary,
      resolved.value,
      turnStartFowResult.value,
      turnLogsResult.value,
      syncedIntel.value,
      banksResult.value.strategicBank
    )
  );
}

/** Converts an unexpected uncaught runtime exception into a scrubbed `OrchestratorError`. */
function createUnexpectedTurnError(
  caughtError: unknown,
  scrubContext: SecretScrubContext
): ReturnType<typeof createOrchestratorError> {
  const rawDetail =
    caughtError instanceof Error
      ? caughtError.message
      : "Unexpected runtime exception during major power turn execution.";
  return createOrchestratorError(
    "ENGINE_TRANSPORT_ERROR",
    scrubSecrets(`Unexpected error during turn execution: ${rawDetail}`, scrubContext),
    false
  );
}

/**
 * Executes one topology-generic `MajorPower` turn while optionally skipping adapter
 * pre-flight checks for powers explicitly marked `fallbackOnly` by `runMatchLoop`.
 *
 * @param input - Turn configuration, transport, providers, optional memory state, and cancellation hooks.
 * @param fallbackOnlyPowers - Optional per-power map whose `true` entries skip adapter checks.
 * @returns `PowerTurnOutcome` on turn completion, or structured `OrchestratorError` on failure.
 */
export async function executeMajorPowerTurn(
  input: RunMajorPowerTurnInput,
  fallbackOnlyPowers?: Readonly<Record<MajorPowerId, boolean>>
): Promise<OrchestratorResult<PowerTurnOutcome>> {
  const bypassProviderValidation = input.fallbackOnly === true;
  const validatedConfigResult = validateExecutionBaseInputs(
    input,
    bypassProviderValidation,
    fallbackOnlyPowers
  );
  if (!validatedConfigResult.ok) {
    return validatedConfigResult;
  }
  const config = validatedConfigResult.value;
  const limits = resolveEffectiveLimits(config);
  const scrubContext = buildScrubContextFromConfig(config);

  if (input.signal?.aborted) {
    return errorResult("ABORTED", "Turn externally aborted prior to pre-flight.", false);
  }

  let preflightResult: OrchestratorResult<TurnPreflightResult>;
  try {
    preflightResult = await preflightMajorPowerTurn(
      input,
      config,
      limits,
      scrubContext,
      bypassProviderValidation
    );
  } catch (caughtError) {
    return { ok: false, error: createUnexpectedTurnError(caughtError, scrubContext) };
  }
  if (!preflightResult.ok) {
    return preflightResult;
  }
  if (preflightResult.value.kind === "already_ended") {
    return okResult(preflightResult.value.outcome);
  }

  const { state, immediateFallbackCause, effectiveTurnMs } = preflightResult.value;
  const stage3ReserveMs = Math.min(STAGE3_MIN_RESERVE_MS, Math.floor(effectiveTurnMs * 0.25));
  const stage12BudgetMs = Math.max(0, effectiveTurnMs - stage3ReserveMs);

  let stage12Timer: ReturnType<typeof setTimeout> | undefined;
  let turnTimer: ReturnType<typeof setTimeout> | undefined;
  if (immediateFallbackCause === null) {
    stage12Timer = setTimeout(() => {
      state.stage12TimeoutController.abort();
    }, stage12BudgetMs);
    turnTimer = setTimeout(() => {
      state.stage12TimeoutController.abort();
      state.turnTimeoutController.abort();
    }, effectiveTurnMs);
  }

  try {
    const reportStages = state.plan.stages.filter((stage) => stage.phase === "report");
    const strategicStages = state.plan.stages.filter((stage) => stage.phase === "strategic");
    const operationalStages = state.plan.stages.filter((stage) => stage.phase === "operational");

    const reportResult = await executeReportWaves(state, reportStages);
    if (!reportResult.ok) {
      return failTurn(state, reportResult.error);
    }

    if (!state.midTurnVictory) {
      const strategicResult = await executeStrategicPhase(state, strategicStages);
      if (!strategicResult.ok) {
        return failTurn(state, strategicResult.error);
      }

      if (!state.midTurnVictory && strategicResult.value !== null) {
        const operationalResult = await executeOperationalPhase(
          state,
          operationalStages,
          strategicResult.value
        );
        if (!operationalResult.ok) {
          return failTurn(state, operationalResult.error);
        }
      }
    }

    const finalResult = await finalizeAndSealTurn(state);
    if (!finalResult.ok) {
      return failTurn(state, finalResult.error);
    }
    return finalResult;
  } catch (caughtError) {
    return failTurn(state, createUnexpectedTurnError(caughtError, scrubContext));
  } finally {
    if (stage12Timer !== undefined) {
      clearTimeout(stage12Timer);
    }
    if (turnTimer !== undefined) {
      clearTimeout(turnTimer);
    }
  }
}

/**
 * Executes one topology-generic `MajorPower` turn across report, strategic, and operational
 * waves, enforcing forward-only Stage 2 commits, barriered Stage 3 execution, `CINV-2`/`CINV-3`
 * isolation, uncaught-exception transport poisoning, and deterministic fallback recovery
 * (`design.md` §2.3.1).
 *
 * @param input - Turn configuration, transport, providers, optional memory state, and cancellation hooks.
 * @returns `PowerTurnOutcome` on turn completion, or structured `OrchestratorError` on failure.
 */
export async function runMajorPowerTurn(
  input: RunMajorPowerTurnInput
): Promise<OrchestratorResult<PowerTurnOutcome>> {
  return await executeMajorPowerTurn(input);
}
