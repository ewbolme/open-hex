/**
 * Stage 2 (`"strategic"`) phase coordinator managing `beginStage2()`, read-only
 * `intelligence_office` seats, two-phase pre-validated `civilian_leadership` and
 * `high_command` commits, Case 3 post-mutation cancellation, fallback directive
 * synthesis, and `finishStage2()` (`design.md` §2.3.1).
 */

import {
  type IntelligenceOfficeOutput,
  type ResolvedStaffSeat,
  type ResolvedStaffStage,
  type RetryErrorFeedback,
  type RetryErrorItem,
  type TranslatedStage2Output,
  applyIntelligenceAnalyticalUpdate,
  applyStrategicMemoryUpdate,
  buildCivilianLeadershipPrompt,
  buildHighCommandPrompt,
  buildIntelligencePrompt,
  parseAndTranslateStage2Output,
  parseIntelligenceOfficeOutput,
  synthesizeFallbackStandingDirectives
} from "@open-hex/agent-prompts-and-memory";
import type { FowView, StageId } from "@open-hex/protocol-types";
import {
  describeFallbackCausePlain,
  formatStage2DispatchSummary,
  hasVictoryTriggeredEvent,
  isMatchEndedError,
  scrubIntelligenceOfficeOutput,
  scrubStandingDirectivesSnapshot,
  scrubTranslatedStage2Output
} from "./coordinator_helpers.js";
import {
  type SeatAccumulators,
  type SeatOutputValidation,
  buildAndEmitSeatRecord,
  emitTelemetrySafely,
  executeRoleSeat
} from "./seat_executor.js";
import {
  compareCodePoints,
  errorResult,
  isCinv2PromptMemoryError,
  okResult
} from "./shared_helpers.js";
import {
  type TurnExecutionState,
  mapPromptMemoryErrorResult,
  recordBypassedWave,
  toRetryItemsFromPromptError
} from "./turn_memory.js";
import type { FallbackCause, OrchestratorResult, RoleDispatchRecord } from "./types.js";

/** Emits a cumulative Case 3 `"aborted"` telemetry record and matching Stage 2 dispatch entry. */
function recordAbortedStrategicSeat(
  state: TurnExecutionState,
  stageId: StageId,
  seat: ResolvedStaffSeat,
  archetype: "intelligence_office" | "civilian_leadership" | "high_command",
  model: string,
  accumulators: SeatAccumulators,
  errorSummary: string
): void {
  const record = buildAndEmitSeatRecord(
    {
      matchId: state.input.matchId,
      turn: state.turn,
      majorPowerId: state.majorPowerId,
      stageId,
      roleId: seat.roleId,
      archetype,
      providerId: state.profile?.providerId ?? "fallback_policy",
      model,
      scrubContext: state.scrubContext,
      onTelemetry: state.input.onTelemetry
    },
    accumulators,
    "fallback",
    "aborted",
    errorSummary
  );
  state.roleTelemetry.push(record);
  state.staffDispatches.push({
    kind: "stage2_strategic",
    correlation: record.correlation,
    archetype,
    status: "fallback",
    redactedSummary: formatStage2DispatchSummary(archetype, null, "aborted", state.scrubContext),
    committedActionsCount: 0,
    strategicNotes: []
  });
}

/** Applies a Stage 2 strategic fallback policy after discarding uncommitted analytical/strategic deltas. */
async function resolveAndApplyStrategicFallback(
  state: TurnExecutionState,
  cause: FallbackCause
): Promise<OrchestratorResult<void>> {
  // Discard uncommitted Stage 1/2 LLM deltas while preserving Layer 1 code-tracked sightings.
  state.intelBank = {
    ...state.intelBank,
    analytical: state.committedAnalyticalLayer
  };
  state.intelligenceOutput = null;
  state.strategicBank = state.committedStrategicBank;

  const fallbackResult = await state.fallbackPolicy.resolveStrategicFallback({
    sideId: state.sideId,
    majorPowerId: state.majorPowerId,
    turn: state.turn,
    roleTopology: state.roleTopology,
    fowView: state.turnStartFow,
    strategicBank: state.strategicBank,
    cause,
    reasonSummary: describeFallbackCausePlain(cause)
  });
  if (!fallbackResult.ok) {
    return fallbackResult;
  }

  for (const extraAction of fallbackResult.value.additionalStage2Actions) {
    const validation = await state.input.transport.validateAction(extraAction);
    if (!validation.ok) {
      if (isMatchEndedError(validation.error)) {
        state.midTurnVictory = true;
        return okResult(undefined);
      }
      return validation;
    }
    if (!validation.value.valid) {
      if (validation.value.validationError.code === "MATCH_ENDED") {
        state.midTurnVictory = true;
        return okResult(undefined);
      }
      continue;
    }

    const applyResult = await state.input.transport.applyAction(extraAction);
    if (!applyResult.ok) {
      if (isMatchEndedError(applyResult.error)) {
        state.midTurnVictory = true;
        return okResult(undefined);
      }
      if (applyResult.error.code === "ACTION_VALIDATION_FAILED") {
        continue;
      }
      return applyResult;
    }

    state.committedStage2Actions.push(extraAction);
    state.committedMutationCount += 1;
    state.lastKnownStateHash = applyResult.value.state_hash;
    if (hasVictoryTriggeredEvent(applyResult.value.events)) {
      state.midTurnVictory = true;
      return okResult(undefined);
    }
  }

  const scrubbedDirectives = scrubStandingDirectivesSnapshot(
    fallbackResult.value.standingDirectives,
    state.scrubContext
  );
  const updatedStrategic = applyStrategicMemoryUpdate(
    state.strategicBank,
    {
      side_id: state.sideId,
      major_power_id: state.majorPowerId,
      turn: state.turn,
      roleTopology: state.roleTopology,
      standingDirectives: scrubbedDirectives
    },
    state.config.memoryCompaction
  );
  if (!updatedStrategic.ok) {
    return mapPromptMemoryErrorResult(updatedStrategic.error);
  }
  state.strategicBank = updatedStrategic.value;
  state.activeStandingDirectives = scrubbedDirectives;
  return okResult(undefined);
}

/** Dispatches the LLM prompt and parser validation for one `intelligence_office` seat. */
async function dispatchIntelligenceSeatPrompt(
  state: TurnExecutionState,
  stageId: StageId,
  seat: ResolvedStaffSeat
) {
  return await executeRoleSeat<IntelligenceOfficeOutput>({
    matchId: state.input.matchId,
    turn: state.turn,
    sideId: state.sideId,
    majorPowerId: state.majorPowerId,
    stageId,
    phase: "strategic",
    roleId: seat.roleId,
    archetype: "intelligence_office",
    theaterCommandId: null,
    schemaName: "intelligence_office_output",
    profile: state.profile!,
    adapter: state.adapter!,
    runtimeState: state.runtimeState,
    tokenBudget: state.tokenBudget,
    limits: state.limits,
    externalSignal: state.input.signal,
    llmBarrierSignal: state.stage12TimeoutController.signal,
    scrubContext: state.scrubContext,
    jitterFn: state.input.jitterFn,
    sleepFn: state.input.sleepFn,
    onTelemetry: state.input.onTelemetry,
    buildPrompt: (retryFeedback: RetryErrorFeedback | null) =>
      buildIntelligencePrompt({
        roleTopology: state.roleTopology,
        majorPowerId: state.majorPowerId,
        roleId: seat.roleId,
        stageId,
        fowView: state.turnStartFow,
        stage1Reports: state.stage1Reports,
        intelBank: state.intelBank,
        priorStage2Delta: state.priorStage2Delta,
        turnEventLog: state.turnEventLog,
        combatReportLog: state.combatReports,
        retryFeedback,
        budgetConfig: state.config.promptBudget
      }),
    validateOutput: async (rawText: string) => {
      const parsed = parseIntelligenceOfficeOutput(
        rawText,
        {
          side_id: state.sideId,
          major_power_id: state.majorPowerId,
          role_id: seat.roleId,
          turn: state.turn
        },
        state.roleTopology
      );
      if (!parsed.ok) {
        return {
          kind: "retryable_semantic",
          cause: "schema_validation_failed",
          feedbackItems: toRetryItemsFromPromptError(parsed.error),
          errorSummary: parsed.error.message
        };
      }
      return {
        kind: "valid",
        parsed: scrubIntelligenceOfficeOutput(parsed.value, state.scrubContext)
      };
    }
  });
}

/** Runs one read-only `intelligence_office` seat and stages its analytical layer update. */
async function executeIntelligenceSeat(
  state: TurnExecutionState,
  stageId: StageId,
  seat: ResolvedStaffSeat
): Promise<OrchestratorResult<void>> {
  const outcome = await dispatchIntelligenceSeatPrompt(state, stageId, seat);

  if (outcome.kind === "aborted") {
    if (state.committedMutationCount >= 1) {
      state.intelBank = { ...state.intelBank, analytical: state.committedAnalyticalLayer };
      state.intelligenceOutput = null;
      recordAbortedStrategicSeat(
        state,
        stageId,
        seat,
        "intelligence_office",
        outcome.model,
        outcome.accumulators,
        "External cancellation shifted post-mutation intelligence seat to fallback."
      );
      state.unrecoverableStage12Cause = "aborted";
      return okResult(undefined);
    }
    return errorResult("ABORTED", "Turn externally aborted during intelligence seat.", false);
  }
  if (outcome.kind === "fatal_cinv2") {
    return errorResult("CINV2_ISOLATION_VIOLATION", outcome.message, false);
  }
  if (outcome.kind === "fatal_engine") {
    return { ok: false, error: outcome.error };
  }
  if (outcome.kind === "victory") {
    state.midTurnVictory = true;
    return okResult(undefined);
  }

  state.roleTelemetry.push(outcome.record);
  if (outcome.kind === "succeeded") {
    const updatedIntel = applyIntelligenceAnalyticalUpdate(
      state.intelBank,
      outcome.parsed,
      state.config.memoryCompaction
    );
    if (!updatedIntel.ok) {
      if (isCinv2PromptMemoryError(updatedIntel.error)) {
        return errorResult("CINV2_ISOLATION_VIOLATION", updatedIntel.error.message, false);
      }
      state.intelBank = { ...state.intelBank, analytical: state.committedAnalyticalLayer };
    } else {
      state.intelBank = updatedIntel.value;
      state.intelligenceOutput = outcome.parsed;
    }
    state.staffDispatches.push({
      kind: "stage2_strategic",
      correlation: outcome.record.correlation,
      archetype: "intelligence_office",
      status: "succeeded",
      redactedSummary: formatStage2DispatchSummary(
        "intelligence_office",
        outcome.parsed.strategic_intel_summary,
        null,
        state.scrubContext
      ),
      committedActionsCount: 0,
      strategicNotes: []
    });
    return okResult(undefined);
  }

  state.intelBank = { ...state.intelBank, analytical: state.committedAnalyticalLayer };
  state.staffDispatches.push({
    kind: "stage2_strategic",
    correlation: outcome.record.correlation,
    archetype: "intelligence_office",
    status: "fallback",
    redactedSummary: formatStage2DispatchSummary(
      "intelligence_office",
      null,
      outcome.cause,
      state.scrubContext
    ),
    committedActionsCount: 0,
    strategicNotes: []
  });
  if (outcome.turnLevelCause !== null) {
    state.unrecoverableStage12Cause = outcome.turnLevelCause;
  }
  return okResult(undefined);
}

/** Pre-validates parsed Stage 2 actions read-only before committing any engine mutation. */
async function preValidateStage2Actions(
  state: TurnExecutionState,
  seat: ResolvedStaffSeat,
  archetype: "civilian_leadership" | "high_command",
  rawText: string
): Promise<SeatOutputValidation<TranslatedStage2Output>> {
  const parsed = parseAndTranslateStage2Output(
    rawText,
    {
      side_id: state.sideId,
      major_power_id: state.majorPowerId,
      role_id: seat.roleId,
      turn: state.turn,
      archetype
    },
    state.roleTopology,
    state.config.stage2ActionPartition
  );
  if (!parsed.ok) {
    const cause: FallbackCause =
      parsed.error.code === "DISALLOWED_ACTION_FOR_ROLE"
        ? "stage2_action_illegal"
        : "schema_validation_failed";
    return {
      kind: "retryable_semantic",
      cause,
      feedbackItems: toRetryItemsFromPromptError(parsed.error),
      errorSummary: parsed.error.message
    };
  }

  const invalidItems: RetryErrorItem[] = [];
  for (let i = 0; i < parsed.value.actions.length; i += 1) {
    const candidateAction = parsed.value.actions[i]!;
    const validation = await state.input.transport.validateAction(candidateAction);
    if (!validation.ok) {
      if (isMatchEndedError(validation.error)) {
        return { kind: "victory" };
      }
      return { kind: "fatal_engine", error: validation.error };
    }
    if (!validation.value.valid) {
      if (validation.value.validationError.code === "MATCH_ENDED") {
        return { kind: "victory" };
      }
      invalidItems.push({
        code: validation.value.validationError.code,
        path: `$.strategic_actions[${i}]`,
        summary: `Strategic action failed read-only validation with ${validation.value.validationError.code}.`
      });
    }
  }
  if (invalidItems.length > 0) {
    return {
      kind: "retryable_semantic",
      cause: "stage2_action_illegal",
      feedbackItems: invalidItems,
      errorSummary: "One or more Stage 2 strategic actions failed read-only pre-validation."
    };
  }

  return {
    kind: "valid",
    parsed: scrubTranslatedStage2Output(parsed.value, state.scrubContext)
  };
}

/** Emits a succeeded Stage 2 telemetry record and dispatch entry for `archetype`. */
function recordSucceededStrategicSeat(
  state: TurnExecutionState,
  archetype: "civilian_leadership" | "high_command",
  translated: TranslatedStage2Output,
  record: RoleDispatchRecord,
  committedForSeat: number
): void {
  state.roleTelemetry.push(record);
  emitTelemetrySafely(state.input.onTelemetry, record);
  state.staffDispatches.push({
    kind: "stage2_strategic",
    correlation: record.correlation,
    archetype,
    status: "succeeded",
    redactedSummary: formatStage2DispatchSummary(
      archetype,
      translated.summary,
      null,
      state.scrubContext
    ),
    committedActionsCount: committedForSeat,
    strategicNotes: translated.strategicNotes
  });
}

/** Commits pre-validated Stage 2 actions forward-only and emits deferred seat telemetry on settlement. */
async function commitStrategicActionsForSeat(
  state: TurnExecutionState,
  archetype: "civilian_leadership" | "high_command",
  translated: TranslatedStage2Output,
  deferredRecord: RoleDispatchRecord
): Promise<OrchestratorResult<{ readonly completed: boolean; readonly committedForSeat: number }>> {
  let committedForSeat = 0;
  const emitAbortedDisposition = (summary: string): void => {
    const abortedRecord: RoleDispatchRecord = {
      ...deferredRecord,
      status: "fallback",
      fallbackCause: "aborted",
      redactedErrorSummary: summary
    };
    state.roleTelemetry.push(abortedRecord);
    emitTelemetrySafely(state.input.onTelemetry, abortedRecord);
    state.staffDispatches.push({
      kind: "stage2_strategic",
      correlation: abortedRecord.correlation,
      archetype,
      status: "fallback",
      redactedSummary: formatStage2DispatchSummary(archetype, null, "aborted", state.scrubContext),
      committedActionsCount: committedForSeat,
      strategicNotes: []
    });
    state.unrecoverableStage12Cause = "aborted";
  };

  for (const action of translated.actions) {
    if (state.input.signal?.aborted) {
      if (state.committedMutationCount >= 1) {
        emitAbortedDisposition("External cancellation shifted strategic seat to fallback.");
        return okResult({ completed: false, committedForSeat });
      }
      return errorResult(
        "ABORTED",
        "Turn externally aborted before committing Stage 2 action.",
        false
      );
    }

    const applyResult = await state.input.transport.applyAction(action);
    if (!applyResult.ok) {
      if (isMatchEndedError(applyResult.error)) {
        recordSucceededStrategicSeat(state, archetype, translated, deferredRecord, committedForSeat);
        state.midTurnVictory = true;
        return okResult({ completed: false, committedForSeat });
      }
      if (applyResult.error.code === "ACTION_VALIDATION_FAILED") {
        continue;
      }
      return applyResult;
    }

    committedForSeat += 1;
    state.committedStage2Actions.push(action);
    state.committedMutationCount += 1;
    state.lastKnownStateHash = applyResult.value.state_hash;

    if (hasVictoryTriggeredEvent(applyResult.value.events)) {
      recordSucceededStrategicSeat(state, archetype, translated, deferredRecord, committedForSeat);
      state.midTurnVictory = true;
      return okResult({ completed: false, committedForSeat });
    }
    if (state.input.signal?.aborted) {
      emitAbortedDisposition("External cancellation interrupted strategic seat action commit.");
      return okResult({ completed: false, committedForSeat });
    }
  }

  return okResult({ completed: true, committedForSeat });
}

/** Dispatches the LLM prompt and two-phase read-only pre-validation for one strategic action seat. */
async function dispatchStrategicActionSeatPrompt(
  state: TurnExecutionState,
  stageId: StageId,
  seat: ResolvedStaffSeat,
  archetype: "civilian_leadership" | "high_command"
) {
  return await executeRoleSeat<TranslatedStage2Output>({
    matchId: state.input.matchId,
    turn: state.turn,
    sideId: state.sideId,
    majorPowerId: state.majorPowerId,
    stageId,
    phase: "strategic",
    roleId: seat.roleId,
    archetype,
    theaterCommandId: null,
    schemaName:
      archetype === "civilian_leadership" ? "civilian_leadership_output" : "high_command_output",
    profile: state.profile!,
    adapter: state.adapter!,
    runtimeState: state.runtimeState,
    tokenBudget: state.tokenBudget,
    limits: state.limits,
    externalSignal: state.input.signal,
    llmBarrierSignal: state.stage12TimeoutController.signal,
    scrubContext: state.scrubContext,
    jitterFn: state.input.jitterFn,
    sleepFn: state.input.sleepFn,
    onTelemetry: state.input.onTelemetry,
    deferSuccessTelemetry: true,
    buildPrompt: (retryFeedback: RetryErrorFeedback | null) => {
      const promptInput = {
        roleTopology: state.roleTopology,
        majorPowerId: state.majorPowerId,
        roleId: seat.roleId,
        stageId,
        fowView: state.turnStartFow,
        stage1Reports: state.stage1Reports,
        intelligenceOutput: state.intelligenceOutput,
        standingDirectives: state.activeStandingDirectives,
        intelBank: state.intelBank,
        strategicBank: state.strategicBank,
        priorStage2Delta: state.priorStage2Delta,
        turnEventLog: state.turnEventLog,
        combatReportLog: state.combatReports,
        retryFeedback,
        actionPartition: state.config.stage2ActionPartition,
        budgetConfig: state.config.promptBudget
      };
      return archetype === "civilian_leadership"
        ? buildCivilianLeadershipPrompt(promptInput)
        : buildHighCommandPrompt(promptInput);
    },
    validateOutput: (rawText: string) => preValidateStage2Actions(state, seat, archetype, rawText)
  });
}

/** Updates strategic memory, emits telemetry/dispatch, and refreshes delta summary after seat commit. */
async function finalizeCommittedStrategicSeat(
  state: TurnExecutionState,
  archetype: "civilian_leadership" | "high_command",
  translated: TranslatedStage2Output,
  record: RoleDispatchRecord,
  committedForSeat: number,
  hasRemainingStrategicSeats: boolean
): Promise<OrchestratorResult<{ readonly highCommandSucceeded: boolean }>> {
  const strategicUpdate = applyStrategicMemoryUpdate(
    state.strategicBank,
    {
      side_id: state.sideId,
      major_power_id: state.majorPowerId,
      turn: state.turn,
      roleTopology: state.roleTopology,
      ...(translated.standingDirectives !== undefined
        ? { highCommandDirectives: translated.standingDirectives }
        : {}),
      ...(translated.strategicNotes.length > 0
        ? {
            strategicNotes: translated.strategicNotes.map((note) => ({
              author_archetype: archetype,
              note
            }))
          }
        : {})
    },
    state.config.memoryCompaction
  );
  if (!strategicUpdate.ok) {
    return mapPromptMemoryErrorResult(strategicUpdate.error);
  }
  state.strategicBank = strategicUpdate.value;
  if (archetype === "high_command" && strategicUpdate.value.active_standing_directives) {
    state.activeStandingDirectives = strategicUpdate.value.active_standing_directives;
  }

  recordSucceededStrategicSeat(state, archetype, translated, record, committedForSeat);

  if (hasRemainingStrategicSeats && !state.midTurnVictory) {
    const deltaResult = await state.input.transport.getStage2DeltaSummary();
    if (!deltaResult.ok) {
      if (isMatchEndedError(deltaResult.error)) {
        state.midTurnVictory = true;
        return okResult({ highCommandSucceeded: archetype === "high_command" });
      }
      return deltaResult;
    }
    state.priorStage2Delta = deltaResult.value;
  }

  return okResult({ highCommandSucceeded: archetype === "high_command" });
}

/** Runs one action-emitting Stage 2 seat (`civilian_leadership` / `high_command`) with two-phase validation. */
async function executeStrategicActionSeat(
  state: TurnExecutionState,
  stageId: StageId,
  seat: ResolvedStaffSeat,
  hasRemainingStrategicSeats: boolean
): Promise<OrchestratorResult<{ readonly highCommandSucceeded: boolean }>> {
  const archetype = seat.archetype as "civilian_leadership" | "high_command";
  const outcome = await dispatchStrategicActionSeatPrompt(state, stageId, seat, archetype);

  if (outcome.kind === "aborted") {
    if (state.committedMutationCount >= 1) {
      recordAbortedStrategicSeat(
        state,
        stageId,
        seat,
        archetype,
        outcome.model,
        outcome.accumulators,
        "External cancellation shifted strategic seat to fallback."
      );
      state.unrecoverableStage12Cause = "aborted";
      return okResult({ highCommandSucceeded: false });
    }
    return errorResult("ABORTED", "Turn externally aborted during strategic wave.", false);
  }
  if (outcome.kind === "fatal_cinv2") {
    return errorResult("CINV2_ISOLATION_VIOLATION", outcome.message, false);
  }
  if (outcome.kind === "fatal_engine") {
    return { ok: false, error: outcome.error };
  }
  if (outcome.kind === "victory") {
    state.midTurnVictory = true;
    return okResult({ highCommandSucceeded: false });
  }
  if (outcome.kind === "fallback") {
    state.roleTelemetry.push(outcome.record);
    state.staffDispatches.push({
      kind: "stage2_strategic",
      correlation: outcome.record.correlation,
      archetype,
      status: "fallback",
      redactedSummary: formatStage2DispatchSummary(
        archetype,
        null,
        outcome.cause,
        state.scrubContext
      ),
      committedActionsCount: 0,
      strategicNotes: []
    });
    state.unrecoverableStage12Cause = outcome.turnLevelCause ?? outcome.cause;
    return okResult({ highCommandSucceeded: false });
  }

  const commitOutcome = await commitStrategicActionsForSeat(
    state,
    archetype,
    outcome.parsed,
    outcome.record
  );
  if (!commitOutcome.ok) {
    return commitOutcome;
  }
  if (!commitOutcome.value.completed) {
    return okResult({ highCommandSucceeded: false });
  }

  return await finalizeCommittedStrategicSeat(
    state,
    archetype,
    outcome.parsed,
    outcome.record,
    commitOutcome.value.committedForSeat,
    hasRemainingStrategicSeats
  );
}

/** Resolves standing directives after strategic waves finish when no unrecoverable fallback tripped. */
function ensureActiveStandingDirectives(
  state: TurnExecutionState,
  highCommandSucceeded: boolean
): OrchestratorResult<void> {
  if (highCommandSucceeded) {
    return okResult(undefined);
  }
  if (state.strategicBank.active_standing_directives !== null) {
    state.activeStandingDirectives = state.strategicBank.active_standing_directives;
    return okResult(undefined);
  }
  const synthesized = synthesizeFallbackStandingDirectives(
    state.strategicBank,
    state.turnStartFow,
    state.roleTopology,
    state.majorPowerId,
    "Sparse command topology without High Command seat."
  );
  if (!synthesized.ok) {
    return mapPromptMemoryErrorResult(synthesized.error);
  }
  state.activeStandingDirectives = synthesized.value;
  return okResult(undefined);
}

/** Runs one strategic wave (read-only intelligence seats followed by sorted action seats). */
async function executeStrategicStageWave(
  state: TurnExecutionState,
  stage: ResolvedStaffStage,
  hasLaterStrategicStages: boolean
): Promise<OrchestratorResult<{ readonly highCommandSucceeded: boolean }>> {
  let highCommandSucceeded = false;
  const intelSeats = stage.seats.filter((seat) => seat.archetype === "intelligence_office");
  const actionSeats = stage.seats
    .filter(
      (seat) => seat.archetype === "civilian_leadership" || seat.archetype === "high_command"
    )
    .sort((left, right) => compareCodePoints(left.roleId, right.roleId));

  for (const intelSeat of intelSeats) {
    if (state.unrecoverableStage12Cause !== null) {
      recordBypassedWave(
        state,
        { stageId: stage.stageId, phase: "strategic", seats: [intelSeat] },
        state.unrecoverableStage12Cause
      );
      continue;
    }
    const intelResult = await executeIntelligenceSeat(state, stage.stageId, intelSeat);
    if (!intelResult.ok) {
      return intelResult;
    }
    if (state.midTurnVictory) {
      return okResult({ highCommandSucceeded });
    }
  }

  for (let actionIndex = 0; actionIndex < actionSeats.length; actionIndex += 1) {
    const actionSeat = actionSeats[actionIndex]!;
    if (state.midTurnVictory) {
      return okResult({ highCommandSucceeded });
    }
    if (state.unrecoverableStage12Cause !== null) {
      recordBypassedWave(
        state,
        { stageId: stage.stageId, phase: "strategic", seats: [actionSeat] },
        state.unrecoverableStage12Cause
      );
      continue;
    }

    const hasMoreSeats = actionIndex + 1 < actionSeats.length || hasLaterStrategicStages;
    const seatResult = await executeStrategicActionSeat(
      state,
      stage.stageId,
      actionSeat,
      hasMoreSeats
    );
    if (!seatResult.ok) {
      return seatResult;
    }
    if (seatResult.value.highCommandSucceeded) {
      highCommandSucceeded = true;
    }
  }

  return okResult({ highCommandSucceeded });
}

/**
 * Executes `beginStage2()`, all `"strategic"` waves, fallback directive synthesis, and
 * `finishStage2()`, returning the post-Stage-2 `FowView` (or `null` on mid-turn victory).
 *
 * @param state - Active turn execution state.
 * @param strategicStages - Ordered `"strategic"` waves from `ResolvedStaffCyclePlan`.
 * @returns Post-Stage-2 `FowView` (or `null` when victory halted the turn), or fatal error.
 */
export async function executeStrategicPhase(
  state: TurnExecutionState,
  strategicStages: readonly ResolvedStaffStage[]
): Promise<OrchestratorResult<FowView | null>> {
  if (state.input.signal?.aborted) {
    return errorResult("ABORTED", "Turn externally aborted prior to beginStage2.", false);
  }

  const beginResult = await state.input.transport.beginStage2();
  if (!beginResult.ok) {
    if (isMatchEndedError(beginResult.error)) {
      state.midTurnVictory = true;
      return okResult(null);
    }
    return beginResult;
  }
  state.beginStage2Called = true;
  state.lastKnownStateHash = beginResult.value.state_hash;

  if (state.input.signal?.aborted) {
    return errorResult("ABORTED", "Turn externally aborted immediately after beginStage2.", false);
  }

  let highCommandSucceeded = false;
  for (let stageIndex = 0; stageIndex < strategicStages.length; stageIndex += 1) {
    const stage = strategicStages[stageIndex]!;
    if (state.midTurnVictory) {
      return okResult(null);
    }
    if (state.unrecoverableStage12Cause !== null) {
      recordBypassedWave(state, stage, state.unrecoverableStage12Cause);
      continue;
    }

    const waveOutcome = await executeStrategicStageWave(
      state,
      stage,
      stageIndex + 1 < strategicStages.length
    );
    if (!waveOutcome.ok) {
      return waveOutcome;
    }
    if (waveOutcome.value.highCommandSucceeded) {
      highCommandSucceeded = true;
    }
  }

  if (state.midTurnVictory) {
    return okResult(null);
  }

  if (state.unrecoverableStage12Cause !== null) {
    const fallbackOutcome = await resolveAndApplyStrategicFallback(
      state,
      state.unrecoverableStage12Cause
    );
    if (!fallbackOutcome.ok) {
      return fallbackOutcome;
    }
    if (state.midTurnVictory) {
      return okResult(null);
    }
  } else {
    const directivesCheck = ensureActiveStandingDirectives(state, highCommandSucceeded);
    if (!directivesCheck.ok) {
      return directivesCheck;
    }
  }

  const finishResult = await state.input.transport.finishStage2();
  if (!finishResult.ok) {
    if (isMatchEndedError(finishResult.error)) {
      state.midTurnVictory = true;
      return okResult(null);
    }
    return finishResult;
  }
  return okResult(finishResult.value.view);
}
