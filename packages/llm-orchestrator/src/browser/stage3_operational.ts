/**
 * Stage 3 (`"operational"`) wave coordinator executing parallel theater plan
 * generation with untrusted-LLM vs. trusted-context `CINV-2` isolation, followed
 * by canonical `role_id ASC` sequential live execution via `TacticalExecutor`
 * (`design.md` §2.3.1).
 */

import {
  type PromptMemoryError,
  type ResolvedStaffSeat,
  type ResolvedStaffStage,
  type RetryErrorFeedback,
  type ScopedTheaterSectorBrief,
  type TheaterOperationalOutput,
  buildOperationalPrompt,
  parseAndValidateTheaterOperationalOutput
} from "@open-hex/agent-prompts-and-memory";
import type {
  CommandNodeId,
  FowView,
  TacticalExecuteRequest,
  TheaterFowSlice,
  TheaterPlanBundle
} from "@open-hex/protocol-types";
import {
  describeFallbackCausePlain,
  formatStage3DispatchSummary,
  hasVictoryTriggeredEvent,
  isMatchEndedError,
  scrubTheaterOperationalOutput,
  scrubTheaterPlanBundle
} from "./coordinator_helpers.js";
import {
  type SeatAccumulators,
  type SeatExecutionOutcome,
  buildAndEmitSeatRecord,
  emitTelemetrySafely,
  executeRoleSeat
} from "./seat_executor.js";
import { compareCodePoints, errorResult, okResult } from "./shared_helpers.js";
import {
  type TurnExecutionState,
  recordBypassedSeat,
  toRetryItemsFromPromptError
} from "./turn_memory.js";
import type { FallbackCause, OrchestratorResult, RoleDispatchRecord } from "./types.js";

/** Trusted engine/caller context paths whose `CROSS_FACTION_ISOLATION_VIOLATION` is fatal `CINV-2`. */
const TRUSTED_STAGE3_CONTEXT_PATH_PREFIXES = [
  "$.fowView",
  "$.theaterSlice",
  "$.theater_slice",
  "$.expectedScope"
] as const;

/** Prepared Stage 3 seat execution plan awaiting canonical sequential live execution. */
interface PreparedStage3Seat {
  readonly seat: ResolvedStaffSeat;
  readonly theaterSlice: TheaterFowSlice;
  readonly record: RoleDispatchRecord;
  readonly telemetryDeferred: boolean;
  readonly llmOutput: TheaterOperationalOutput | null;
  readonly fallbackCause: FallbackCause | null;
}

/**
 * Distinguishes trusted engine/caller context `CINV-2` errors (`fatal_cinv2`) from untrusted
 * Stage 3 LLM header hallucinations (`$` or `plan_bundle.*`, routed to semantic retries).
 */
function isTrustedStage3ContextCinv2Error(promptError: PromptMemoryError): boolean {
  if (
    promptError.code === "TAINTED_GROUND_TRUTH_FIELD" ||
    promptError.code === "MEMORY_SCOPE_MISMATCH"
  ) {
    return true;
  }
  if (promptError.code !== "CROSS_FACTION_ISOLATION_VIOLATION") {
    return false;
  }
  return promptError.details.some((detail) =>
    TRUSTED_STAGE3_CONTEXT_PATH_PREFIXES.some(
      (prefix) => detail.path === prefix || detail.path.startsWith(`${prefix}.`)
    )
  );
}

/**
 * Resolves the explicit current-turn Stage 3 intelligence sector brief for one theater.
 *
 * Returns `null` whenever `state.intelligenceOutput` has no current-turn brief so Cut 6
 * safely reads any prior-turn analytical briefs directly from `intelBank.analytical.sector_briefs`.
 */
function buildScopedBriefForTheater(
  state: TurnExecutionState,
  theaterCommandId: CommandNodeId
): ScopedTheaterSectorBrief | null {
  const fromCurrentOutput = state.intelligenceOutput?.sector_briefs.find(
    (brief) => brief.theater_command_id === theaterCommandId
  );
  if (fromCurrentOutput === undefined) {
    return null;
  }
  return {
    side_id: state.sideId,
    major_power_id: state.majorPowerId,
    turn: state.turn,
    brief: fromCurrentOutput
  };
}

/** Dispatches one Stage 3 theater operational plan generation call with deferred success telemetry. */
async function generateSingleTheaterOperationalPlan(
  state: TurnExecutionState,
  stageId: string,
  waveFow: FowView,
  seat: ResolvedStaffSeat,
  slice: TheaterFowSlice
) {
  return await executeRoleSeat<TheaterOperationalOutput>({
    matchId: state.input.matchId,
    turn: state.turn,
    sideId: state.sideId,
    majorPowerId: state.majorPowerId,
    stageId,
    phase: "operational",
    roleId: seat.roleId,
    archetype: seat.archetype,
    theaterCommandId: seat.commandNodeId,
    schemaName: "theater_operational_output",
    profile: state.profile!,
    adapter: state.adapter!,
    runtimeState: state.runtimeState,
    tokenBudget: state.tokenBudget,
    limits: state.limits,
    externalSignal: state.input.signal,
    llmBarrierSignal: state.turnTimeoutController.signal,
    scrubContext: state.scrubContext,
    jitterFn: state.input.jitterFn,
    sleepFn: state.input.sleepFn,
    onTelemetry: state.input.onTelemetry,
    deferSuccessTelemetry: true,
    buildPrompt: (retryFeedback: RetryErrorFeedback | null) =>
      buildOperationalPrompt({
        roleTopology: state.roleTopology,
        majorPowerId: state.majorPowerId,
        roleId: seat.roleId,
        stageId,
        fowView: waveFow,
        theaterSlice: slice,
        standingDirectives: state.activeStandingDirectives,
        sectorBrief: buildScopedBriefForTheater(state, seat.commandNodeId),
        intelBank: state.intelBank,
        strategicBank: state.strategicBank,
        turnEventLog: state.turnEventLog,
        combatReportLog: state.combatReports,
        retryFeedback,
        budgetConfig: state.config.promptBudget
      }),
    validateOutput: async (rawText: string) => {
      const parsed = parseAndValidateTheaterOperationalOutput(rawText, {
        roleTopology: state.roleTopology,
        expectedScope: {
          side_id: state.sideId,
          major_power_id: state.majorPowerId,
          theater_command_id: seat.commandNodeId,
          role_id: seat.roleId,
          turn: state.turn
        },
        fowView: waveFow,
        theaterSlice: slice
      });
      if (!parsed.ok) {
        if (isTrustedStage3ContextCinv2Error(parsed.error)) {
          return { kind: "fatal_cinv2", message: parsed.error.message };
        }
        const cause: FallbackCause =
          parsed.error.code === "SUBTREE_OWNERSHIP_VIOLATION"
            ? "stage3_subtree_invalid"
            : "schema_validation_failed";
        return {
          kind: "retryable_semantic",
          cause,
          feedbackItems: toRetryItemsFromPromptError(parsed.error),
          errorSummary: parsed.error.message
        };
      }
      return {
        kind: "valid",
        parsed: scrubTheaterOperationalOutput(parsed.value, state.scrubContext)
      };
    }
  });
}

/** Emits a cumulative Case 3 `"aborted"` telemetry record for a Stage 3 theater seat. */
function recordAbortedOperationalSeat(
  state: TurnExecutionState,
  stageId: string,
  seat: ResolvedStaffSeat,
  model: string,
  accumulators: SeatAccumulators
): RoleDispatchRecord {
  const record = buildAndEmitSeatRecord(
    {
      matchId: state.input.matchId,
      turn: state.turn,
      majorPowerId: state.majorPowerId,
      stageId,
      roleId: seat.roleId,
      archetype: seat.archetype,
      providerId: state.profile?.providerId ?? "fallback_policy",
      model,
      scrubContext: state.scrubContext,
      onTelemetry: state.input.onTelemetry
    },
    accumulators,
    "fallback",
    "aborted",
    "External cancellation shifted Stage 3 theater to fallback."
  );
  state.roleTelemetry.push(record);
  return record;
}

/** Records bypassed Stage 3 theater seats without invoking any LLM provider. */
function collectBypassedOperationalSeats(
  state: TurnExecutionState,
  stageId: string,
  sliceEntries: readonly { readonly seat: ResolvedStaffSeat; readonly slice: TheaterFowSlice }[],
  bypassCause: FallbackCause
): PreparedStage3Seat[] {
  const errorSummary = `Stage 3 LLM bypassed (${describeFallbackCausePlain(bypassCause)}).`;
  return sliceEntries.map(({ seat, slice }) => {
    const record = recordBypassedSeat(state, stageId, seat, bypassCause, errorSummary);
    return {
      seat,
      theaterSlice: slice,
      record,
      telemetryDeferred: false,
      llmOutput: null,
      fallbackCause: bypassCause
    };
  });
}

/** Converts one parallel Stage 3 seat generation outcome into a `PreparedStage3Seat`, victory, or fatal error. */
function classifyGeneratedOperationalSeat(
  state: TurnExecutionState,
  stageId: string,
  seat: ResolvedStaffSeat,
  slice: TheaterFowSlice,
  outcome: SeatExecutionOutcome<TheaterOperationalOutput>
): OrchestratorResult<
  { readonly kind: "prepared"; readonly entry: PreparedStage3Seat } | { readonly kind: "victory" }
> {
  if (outcome.kind === "fatal_cinv2") {
    return errorResult("CINV2_ISOLATION_VIOLATION", outcome.message, false);
  }
  if (outcome.kind === "fatal_engine") {
    return { ok: false, error: outcome.error };
  }
  if (outcome.kind === "victory") {
    state.midTurnVictory = true;
    return okResult({ kind: "victory" });
  }
  if (outcome.kind === "aborted") {
    if (state.committedMutationCount === 0) {
      return errorResult("ABORTED", "Turn externally aborted during Stage 3 generation.", false);
    }
    const record = recordAbortedOperationalSeat(
      state,
      stageId,
      seat,
      outcome.model,
      outcome.accumulators
    );
    return okResult({
      kind: "prepared",
      entry: {
        seat,
        theaterSlice: slice,
        record,
        telemetryDeferred: false,
        llmOutput: null,
        fallbackCause: "aborted"
      }
    });
  }
  if (outcome.kind === "fallback") {
    state.roleTelemetry.push(outcome.record);
    return okResult({
      kind: "prepared",
      entry: {
        seat,
        theaterSlice: slice,
        record: outcome.record,
        telemetryDeferred: false,
        llmOutput: null,
        fallbackCause: outcome.cause
      }
    });
  }
  return okResult({
    kind: "prepared",
    entry: {
      seat,
      theaterSlice: slice,
      record: outcome.record,
      telemetryDeferred: true,
      llmOutput: outcome.parsed,
      fallbackCause: null
    }
  });
}

/** Generates or bypasses Stage 3 operational theater plans for one wave in parallel. */
async function generateOperationalWavePlans(
  state: TurnExecutionState,
  stage: ResolvedStaffStage,
  waveFow: FowView,
  sliceEntries: readonly { readonly seat: ResolvedStaffSeat; readonly slice: TheaterFowSlice }[]
): Promise<OrchestratorResult<PreparedStage3Seat[]>> {
  const bypassLlms =
    state.unrecoverableStage12Cause !== null ||
    (state.input.signal?.aborted === true && state.committedMutationCount >= 1);
  if (bypassLlms) {
    const bypassCause: FallbackCause =
      state.unrecoverableStage12Cause ??
      (state.input.signal?.aborted ? "aborted" : "fallback_only_mode");
    return okResult(collectBypassedOperationalSeats(state, stage.stageId, sliceEntries, bypassCause));
  }

  const generatedResults = await Promise.all(
    sliceEntries.map(async ({ seat, slice }) => ({
      seat,
      slice,
      outcome: await generateSingleTheaterOperationalPlan(
        state,
        stage.stageId,
        waveFow,
        seat,
        slice
      )
    }))
  );

  const preparedSeats: PreparedStage3Seat[] = [];
  for (const { seat, slice, outcome } of generatedResults) {
    const classified = classifyGeneratedOperationalSeat(state, stage.stageId, seat, slice, outcome);
    if (!classified.ok) {
      return classified;
    }
    if (classified.value.kind === "victory") {
      return okResult(preparedSeats);
    }
    preparedSeats.push(classified.value.entry);
  }
  return okResult(preparedSeats);
}

/** Resolves standing directives for Stage 3 theater fallback when no active directives were synthesized yet. */
async function resolveOperationalFallbackDirectives(
  state: TurnExecutionState,
  waveFow: FowView,
  fallbackCause: FallbackCause
) {
  if (state.activeStandingDirectives !== null) {
    return okResult(state.activeStandingDirectives);
  }
  const synthesizedFallback = await state.fallbackPolicy.resolveStrategicFallback({
    sideId: state.sideId,
    majorPowerId: state.majorPowerId,
    turn: state.turn,
    roleTopology: state.roleTopology,
    fowView: waveFow,
    strategicBank: state.strategicBank,
    cause: fallbackCause,
    reasonSummary: describeFallbackCausePlain(fallbackCause)
  });
  if (!synthesizedFallback.ok) {
    return synthesizedFallback;
  }
  return okResult(synthesizedFallback.value.standingDirectives);
}

/** Builds the `TacticalExecuteRequest` and optional persisted plan for one Stage 3 seat. */
async function buildTheaterExecuteRequest(
  state: TurnExecutionState,
  waveFow: FowView,
  prepared: PreparedStage3Seat,
  effectiveLlmOutput: TheaterOperationalOutput | null,
  effectiveFallbackCause: FallbackCause | null
): Promise<
  OrchestratorResult<{
    readonly executeRequest: TacticalExecuteRequest;
    readonly planToPersist: TheaterPlanBundle | null;
  }>
> {
  const priorPlan = state.updatedPriorTheaterPlans[prepared.seat.commandNodeId] ?? null;
  if (effectiveLlmOutput !== null) {
    const scrubbedPlan = scrubTheaterPlanBundle(effectiveLlmOutput.plan_bundle, state.scrubContext);
    return okResult({
      executeRequest: {
        match_seed: state.input.matchSeed,
        major_power_id: state.majorPowerId,
        role_id: prepared.seat.roleId,
        theater_command_id: prepared.seat.commandNodeId,
        plan: scrubbedPlan,
        fallback_mode: state.fallbackPolicy.theaterFallbackMode,
        prior_plan: priorPlan
      },
      planToPersist: scrubbedPlan
    });
  }

  const fallbackCause = effectiveFallbackCause ?? "fallback_only_mode";
  const directivesResult = await resolveOperationalFallbackDirectives(state, waveFow, fallbackCause);
  if (!directivesResult.ok) {
    return directivesResult;
  }

  const resolution = await state.fallbackPolicy.resolveTheaterFallbackPlan({
    sideId: state.sideId,
    majorPowerId: state.majorPowerId,
    roleId: prepared.seat.roleId,
    theaterCommandId: prepared.seat.commandNodeId,
    turn: state.turn,
    matchSeed: state.input.matchSeed,
    roleTopology: state.roleTopology,
    fowView: waveFow,
    theaterSlice: prepared.theaterSlice,
    standingDirectives: directivesResult.value,
    priorPlan,
    cause: fallbackCause
  });
  if (!resolution.ok) {
    return resolution;
  }
  if (resolution.value.kind === "generated_plan") {
    const scrubbedGenerated = scrubTheaterPlanBundle(resolution.value.plan, state.scrubContext);
    return okResult({
      executeRequest: {
        match_seed: state.input.matchSeed,
        major_power_id: state.majorPowerId,
        role_id: prepared.seat.roleId,
        theater_command_id: prepared.seat.commandNodeId,
        plan: scrubbedGenerated,
        fallback_mode: state.fallbackPolicy.theaterFallbackMode,
        prior_plan: priorPlan
      },
      planToPersist: scrubbedGenerated
    });
  }
  return okResult({
    executeRequest: {
      match_seed: state.input.matchSeed,
      major_power_id: state.majorPowerId,
      role_id: prepared.seat.roleId,
      theater_command_id: prepared.seat.commandNodeId,
      plan: null,
      fallback_mode: resolution.value.fallbackMode,
      prior_plan: resolution.value.priorPlan
    },
    planToPersist: null
  });
}

/** Executes one prepared Stage 3 theater seat live, emitting deferred telemetry and updating turn state. */
async function executeSinglePreparedTheaterSeat(
  state: TurnExecutionState,
  waveFow: FowView,
  prepared: PreparedStage3Seat
): Promise<OrchestratorResult<void>> {
  let effectiveLlmOutput = prepared.llmOutput;
  let effectiveFallbackCause = prepared.fallbackCause;
  let finalRecord = prepared.record;

  if (state.input.signal?.aborted) {
    if (state.committedMutationCount === 0) {
      return errorResult("ABORTED", "Turn externally aborted prior to Stage 3 execution.", false);
    }
    if (effectiveFallbackCause === null) {
      finalRecord = {
        ...prepared.record,
        status: "fallback",
        fallbackCause: "aborted",
        redactedErrorSummary: "External cancellation shifted Stage 3 theater execution to fallback."
      };
    }
    effectiveLlmOutput = null;
    effectiveFallbackCause = "aborted";
  }

  if (prepared.telemetryDeferred) {
    state.roleTelemetry.push(finalRecord);
    emitTelemetrySafely(state.input.onTelemetry, finalRecord);
  }

  const requestResult = await buildTheaterExecuteRequest(
    state,
    waveFow,
    prepared,
    effectiveLlmOutput,
    effectiveFallbackCause
  );
  if (!requestResult.ok) {
    return requestResult;
  }

  const executeResult = await state.input.transport.executeTheaterPlan(
    requestResult.value.executeRequest
  );
  if (!executeResult.ok) {
    if (isMatchEndedError(executeResult.error)) {
      state.midTurnVictory = true;
      return okResult(undefined);
    }
    return executeResult;
  }

  const tacticalResponse = executeResult.value;
  state.tacticalResponses.push(tacticalResponse);
  state.committedStage3Actions.push(...tacticalResponse.applied_actions);
  state.committedMutationCount += 1;
  state.lastKnownStateHash = tacticalResponse.final_state_hash;

  if (requestResult.value.planToPersist !== null) {
    state.updatedPriorTheaterPlans[prepared.seat.commandNodeId] = requestResult.value.planToPersist;
  }

  state.staffDispatches.push({
    kind: "stage3_operational",
    correlation: finalRecord.correlation,
    theaterCommandId: prepared.seat.commandNodeId,
    status: effectiveFallbackCause === null ? "succeeded" : "fallback",
    redactedSummary: formatStage3DispatchSummary(
      prepared.seat.commandNodeId,
      effectiveLlmOutput?.commander_summary ?? null,
      effectiveFallbackCause,
      tacticalResponse.applied_actions.length,
      state.scrubContext
    ),
    appliedActionsCount: tacticalResponse.applied_actions.length
  });

  if (hasVictoryTriggeredEvent(tacticalResponse.events)) {
    state.midTurnVictory = true;
  }
  return okResult(undefined);
}

/** Executes prepared Stage 3 theater plans live in canonical `role_id ASC` order. */
async function commitOperationalWavePlans(
  state: TurnExecutionState,
  waveFow: FowView,
  preparedSeats: readonly PreparedStage3Seat[]
): Promise<OrchestratorResult<void>> {
  for (const prepared of preparedSeats) {
    if (state.midTurnVictory) {
      if (prepared.telemetryDeferred) {
        state.roleTelemetry.push(prepared.record);
        emitTelemetrySafely(state.input.onTelemetry, prepared.record);
      }
      continue;
    }
    const executionResult = await executeSinglePreparedTheaterSeat(state, waveFow, prepared);
    if (!executionResult.ok) {
      return executionResult;
    }
  }
  return okResult(undefined);
}

/**
 * Executes all `"operational"` waves with parallel LLM generation and canonical
 * `role_id ASC` sequential live execution via `TacticalExecutor`.
 *
 * @param state - Active turn execution state.
 * @param operationalStages - Ordered `"operational"` waves from `ResolvedStaffCyclePlan`.
 * @param initialStage3Fow - Post-Stage-2 `FowView` returned by `finishStage2()`.
 * @returns `okResult(undefined)` on completion or mid-turn victory, or a fatal error.
 */
export async function executeOperationalPhase(
  state: TurnExecutionState,
  operationalStages: readonly ResolvedStaffStage[],
  initialStage3Fow: FowView
): Promise<OrchestratorResult<void>> {
  let waveFow = initialStage3Fow;

  for (let waveIndex = 0; waveIndex < operationalStages.length; waveIndex += 1) {
    const stage = operationalStages[waveIndex]!;
    if (state.midTurnVictory) {
      return okResult(undefined);
    }
    if (waveIndex > 0) {
      const refreshedFow = await state.input.transport.getFowView(state.sideId);
      if (!refreshedFow.ok) {
        if (isMatchEndedError(refreshedFow.error)) {
          state.midTurnVictory = true;
          return okResult(undefined);
        }
        return refreshedFow;
      }
      waveFow = refreshedFow.value;
    }

    const sortedSeats = [...stage.seats].sort((left, right) =>
      compareCodePoints(left.roleId, right.roleId)
    );
    const sliceEntries: Array<{ readonly seat: ResolvedStaffSeat; readonly slice: TheaterFowSlice }> =
      [];
    for (const seat of sortedSeats) {
      const sliceResult = await state.input.transport.getTheaterFowSlice(
        state.majorPowerId,
        seat.commandNodeId,
        state.sideId
      );
      if (!sliceResult.ok) {
        if (isMatchEndedError(sliceResult.error)) {
          state.midTurnVictory = true;
          return okResult(undefined);
        }
        return sliceResult;
      }
      sliceEntries.push({ seat, slice: sliceResult.value });
    }

    const generated = await generateOperationalWavePlans(state, stage, waveFow, sliceEntries);
    if (!generated.ok) {
      return generated;
    }
    if (state.midTurnVictory) {
      return okResult(undefined);
    }

    const committed = await commitOperationalWavePlans(state, waveFow, generated.value);
    if (!committed.ok) {
      return committed;
    }
  }

  return okResult(undefined);
}
