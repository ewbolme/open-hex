/**
 * Turn-scoped execution state, memory bank unsealing/sealing, `CINV-2`/memory
 * error mapping, bypassed-seat recording, and Step 5 turn finalization for
 * `StaffCycleCoordinator` (`design.md` §2.3.1).
 */

import {
  type IntelAnalyticalLayer,
  type IntelMemoryBank,
  type IntelligenceOfficeOutput,
  type PromptMemoryError,
  type ResolvedStaffCyclePlan,
  type ResolvedStaffSeat,
  type ResolvedStaffStage,
  type RetryErrorItem,
  type StandingDirectivesSnapshot,
  type StrategicMemoryBank,
  type TheaterStaffReportOutput,
  createEmptyIntelMemoryBank,
  createEmptyStrategicMemoryBank,
  sealMemoryEnvelope,
  syncIntelSightingsFromFowView,
  unsealMemoryEnvelope
} from "@open-hex/agent-prompts-and-memory";
import type {
  CombatReportLog,
  CommandNodeId,
  DigestHex,
  FowView,
  MajorPowerId,
  RoleTopology,
  SideId,
  Stage2aDeltaSummary,
  StageId,
  TacticalExecuteResponse,
  TheaterPlanBundle,
  TurnAction,
  TurnEventLog
} from "@open-hex/protocol-types";
import {
  type ResolvedOrchestratorLimits,
  computeFallbackTelemetrySummary,
  describeFallbackCausePlain,
  formatStage1DispatchSummary,
  formatStage2DispatchSummary,
  isMatchEndedError,
  resolveSeatModel
} from "./coordinator_helpers.js";
import type { InternalProviderRuntimeState, TurnTokenBudgetTracker } from "./runtime_state.js";
import { emitBypassedSeatRecord } from "./seat_executor.js";
import { errorResult, isCinv2PromptMemoryError, okResult } from "./shared_helpers.js";
import type {
  FallbackCause,
  FallbackPolicy,
  LlmProviderAdapter,
  OrchestratorError,
  OrchestratorResult,
  PowerTurnMemoryState,
  PowerTurnOutcome,
  ProviderProfileConfig,
  RoleDispatchRecord,
  RunMajorPowerTurnInput,
  RuntimeOrchestratorConfig,
  SecretScrubContext,
  StaffDispatchEntry
} from "./types.js";

/** Mutable state carried across Steps 1–5 of a single `runMajorPowerTurn` execution. */
export interface TurnExecutionState {
  readonly input: RunMajorPowerTurnInput;
  readonly config: RuntimeOrchestratorConfig;
  readonly limits: ResolvedOrchestratorLimits;
  readonly runtimeState: InternalProviderRuntimeState;
  readonly fallbackPolicy: FallbackPolicy;
  readonly scrubContext: SecretScrubContext;
  readonly profile: ProviderProfileConfig | null;
  readonly adapter: LlmProviderAdapter | null;
  readonly plan: ResolvedStaffCyclePlan;
  readonly roleTopology: RoleTopology;
  readonly sideId: SideId;
  readonly majorPowerId: MajorPowerId;
  readonly turn: number;
  readonly turnStartFow: FowView;
  readonly turnEventLog: TurnEventLog;
  readonly combatReports: CombatReportLog;
  readonly tokenBudget: TurnTokenBudgetTracker;
  readonly stage12TimeoutController: AbortController;
  readonly turnTimeoutController: AbortController;
  intelBank: IntelMemoryBank;
  strategicBank: StrategicMemoryBank;
  readonly committedAnalyticalLayer: IntelAnalyticalLayer;
  readonly committedStrategicBank: StrategicMemoryBank;
  readonly updatedPriorTheaterPlans: Record<CommandNodeId, TheaterPlanBundle>;
  readonly stage1Reports: TheaterStaffReportOutput[];
  intelligenceOutput: IntelligenceOfficeOutput | null;
  priorStage2Delta: Stage2aDeltaSummary | null;
  activeStandingDirectives: StandingDirectivesSnapshot | null;
  beginStage2Called: boolean;
  committedMutationCount: number;
  midTurnVictory: boolean;
  lastKnownStateHash: DigestHex;
  unrecoverableStage12Cause: FallbackCause | null;
  readonly committedStage2Actions: TurnAction[];
  readonly committedStage3Actions: TurnAction[];
  readonly tacticalResponses: TacticalExecuteResponse[];
  readonly roleTelemetry: RoleDispatchRecord[];
  readonly staffDispatches: StaffDispatchEntry[];
}

/**
 * Records a fatal turn error, poisoning `transport` post-`beginStage2()` unless the
 * failure is a cleanly recovered `WASM_RUNTIME_RECOVERED` trap.
 *
 * @param state - Turn execution state tracking whether `beginStage2()` ran.
 * @param error - Fatal `OrchestratorError` halting the turn.
 * @returns Failed `OrchestratorResult<PowerTurnOutcome>`.
 */
export function failTurn(
  state: Pick<TurnExecutionState, "input" | "beginStage2Called">,
  error: OrchestratorError
): OrchestratorResult<PowerTurnOutcome> {
  if (state.beginStage2Called && error.code !== "WASM_RUNTIME_RECOVERED") {
    state.input.transport.poison(error);
  }
  return { ok: false, error };
}

/**
 * Maps a Cut 6 `PromptMemoryError` to a failed `OrchestratorResult`, distinguishing
 * `CINV2_ISOLATION_VIOLATION` from `MEMORY_ENVELOPE_ERROR`.
 *
 * @param promptError - Error returned by `@open-hex/agent-prompts-and-memory`.
 * @returns Failed `OrchestratorResult` with `CINV2_ISOLATION_VIOLATION` or `MEMORY_ENVELOPE_ERROR`.
 */
export function mapPromptMemoryErrorResult<Value = never>(
  promptError: PromptMemoryError
): OrchestratorResult<Value> {
  return errorResult(
    isCinv2PromptMemoryError(promptError)
      ? "CINV2_ISOLATION_VIOLATION"
      : "MEMORY_ENVELOPE_ERROR",
    promptError.message,
    false
  );
}

/**
 * Converts Cut 6 parser or memory error details into non-reflecting `RetryErrorItem` entries
 * safe to embed inside `RetryErrorFeedback`.
 *
 * @param promptError - Structured error carrying optional field-level diagnostics.
 * @returns Non-empty array of `RetryErrorItem` entries.
 */
export function toRetryItemsFromPromptError(
  promptError: Pick<PromptMemoryError, "code" | "details">
): RetryErrorItem[] {
  if (promptError.details.length === 0) {
    return [
      {
        code: promptError.code as RetryErrorItem["code"],
        path: "$",
        summary: "Output failed schema or scope validation."
      }
    ];
  }
  return promptError.details.map((detail) => ({
    code: promptError.code as RetryErrorItem["code"],
    path: detail.path,
    summary: detail.summary
  }));
}

/** Unseals one persisted memory envelope fail-closed or creates an empty Turn-0 bank. */
function unsealOrCreateBank<Kind extends "intel" | "strategic">(
  sideId: SideId,
  majorPowerId: MajorPowerId,
  bankKind: Kind,
  envelope: PowerTurnMemoryState["intelEnvelope"] | PowerTurnMemoryState["strategicEnvelope"]
): OrchestratorResult<Kind extends "intel" ? IntelMemoryBank : StrategicMemoryBank> {
  if (envelope) {
    const unsealed = unsealMemoryEnvelope(envelope, {
      side_id: sideId,
      major_power_id: majorPowerId,
      bank_kind: bankKind
    });
    if (!unsealed.ok) {
      return mapPromptMemoryErrorResult(unsealed.error);
    }
    return okResult(
      unsealed.value as Kind extends "intel" ? IntelMemoryBank : StrategicMemoryBank
    );
  }
  const emptyBank =
    bankKind === "intel"
      ? createEmptyIntelMemoryBank(sideId, majorPowerId, 0)
      : createEmptyStrategicMemoryBank(sideId, majorPowerId, 0);
  if (!emptyBank.ok) {
    return mapPromptMemoryErrorResult(emptyBank.error);
  }
  return okResult(emptyBank.value as Kind extends "intel" ? IntelMemoryBank : StrategicMemoryBank);
}

/**
 * Unseals prior `PowerTurnMemoryState` envelopes fail-closed or creates empty initial banks.
 *
 * @param sideId - Active faction side identifier.
 * @param majorPowerId - Active major power identifier.
 * @param memoryState - Optional prior sealed memory envelopes for this major power.
 * @returns Unsealed or freshly initialized `intelBank` and `strategicBank`, or
 * `CINV2_ISOLATION_VIOLATION` / `MEMORY_ENVELOPE_ERROR` on integrity or scope failure.
 */
export function unsealOrCreateMemoryBanks(
  sideId: SideId,
  majorPowerId: MajorPowerId,
  memoryState?: PowerTurnMemoryState
): OrchestratorResult<{
  readonly intelBank: IntelMemoryBank;
  readonly strategicBank: StrategicMemoryBank;
}> {
  const intelBankResult = unsealOrCreateBank(
    sideId,
    majorPowerId,
    "intel",
    memoryState?.intelEnvelope ?? null
  );
  if (!intelBankResult.ok) {
    return intelBankResult;
  }
  const strategicBankResult = unsealOrCreateBank(
    sideId,
    majorPowerId,
    "strategic",
    memoryState?.strategicEnvelope ?? null
  );
  if (!strategicBankResult.ok) {
    return strategicBankResult;
  }
  return okResult({
    intelBank: intelBankResult.value,
    strategicBank: strategicBankResult.value
  });
}

/**
 * Emits and records one zero-attempt bypassed `RoleDispatchRecord` for `seat`.
 *
 * @param state - Active turn execution state.
 * @param stageId - Staff stage identifier owning `seat`.
 * @param seat - Bypassed staff seat definition.
 * @param cause - Machine-readable fallback cause explaining why the seat was bypassed.
 * @param errorSummary - Non-secret diagnostic summary stored on the dispatch record.
 * @returns Emitted `RoleDispatchRecord` already appended to `state.roleTelemetry`.
 */
export function recordBypassedSeat(
  state: TurnExecutionState,
  stageId: StageId,
  seat: ResolvedStaffSeat,
  cause: FallbackCause,
  errorSummary: string
): RoleDispatchRecord {
  const providerId = state.profile?.providerId ?? "fallback_policy";
  const model = state.profile ? resolveSeatModel(state.profile, seat.archetype) : "fallback_policy";
  const record = emitBypassedSeatRecord({
    matchId: state.input.matchId,
    turn: state.turn,
    majorPowerId: state.majorPowerId,
    stageId,
    roleId: seat.roleId,
    archetype: seat.archetype,
    providerId,
    model,
    cause,
    errorSummary,
    scrubContext: state.scrubContext,
    onTelemetry: state.input.onTelemetry
  });
  state.roleTelemetry.push(record);
  return record;
}

/**
 * Emits bypassed telemetry and `StaffDispatchEntry` records for every seat in a skipped
 * `"report"` or `"strategic"` stage wave.
 *
 * @param state - Active turn execution state.
 * @param stage - Skipped stage wave definition.
 * @param cause - Turn-level or mode fallback cause driving the bypass.
 */
export function recordBypassedWave(
  state: TurnExecutionState,
  stage: ResolvedStaffStage,
  cause: FallbackCause
): void {
  const errorSummary = `Seat resolved via fallback (${describeFallbackCausePlain(cause)}).`;
  for (const seat of stage.seats) {
    const record = recordBypassedSeat(state, stage.stageId, seat, cause, errorSummary);
    if (stage.phase === "report") {
      state.staffDispatches.push({
        kind: "stage1_report",
        correlation: record.correlation,
        theaterCommandId: seat.commandNodeId,
        status: "fallback",
        report: null,
        redactedSummary: formatStage1DispatchSummary(
          seat.commandNodeId,
          null,
          cause,
          state.scrubContext
        )
      });
    } else if (stage.phase === "strategic") {
      const archetype = seat.archetype as
        | "intelligence_office"
        | "civilian_leadership"
        | "high_command";
      state.staffDispatches.push({
        kind: "stage2_strategic",
        correlation: record.correlation,
        archetype,
        status: "fallback",
        redactedSummary: formatStage2DispatchSummary(archetype, null, cause, state.scrubContext),
        committedActionsCount: 0,
        strategicNotes: []
      });
    }
  }
}

/**
 * Runs Step 5 post-turn sightings sync, memory sealing, and `endTurn` (skipping `endTurn`
 * when a mid-turn victory already terminated the match).
 *
 * @param state - Turn execution state after Stages 1–3 complete or short-circuit.
 * @returns Completed `PowerTurnOutcome`, or a transport / memory / `CINV-2` error.
 */
export async function finalizeAndSealTurn(
  state: TurnExecutionState
): Promise<OrchestratorResult<PowerTurnOutcome>> {
  const postStage3Fow = await state.input.transport.getFowView(state.sideId);
  if (!postStage3Fow.ok) {
    if (!isMatchEndedError(postStage3Fow.error)) {
      return postStage3Fow;
    }
  } else {
    const syncedPost = syncIntelSightingsFromFowView(
      state.intelBank,
      postStage3Fow.value,
      state.config.memoryCompaction
    );
    if (!syncedPost.ok) {
      return mapPromptMemoryErrorResult(syncedPost.error);
    }
    state.intelBank = syncedPost.value;
  }

  const sealedIntel = sealMemoryEnvelope(
    state.intelBank,
    state.turn,
    state.config.memoryCompaction
  );
  if (!sealedIntel.ok) {
    return mapPromptMemoryErrorResult(sealedIntel.error);
  }
  const sealedStrategic = sealMemoryEnvelope(
    state.strategicBank,
    state.turn,
    state.config.memoryCompaction
  );
  if (!sealedStrategic.ok) {
    return mapPromptMemoryErrorResult(sealedStrategic.error);
  }

  const updatedMemory: PowerTurnMemoryState = {
    intelEnvelope: sealedIntel.value,
    strategicEnvelope: sealedStrategic.value,
    priorTheaterPlans: state.updatedPriorTheaterPlans
  };
  const fallbackSummary = computeFallbackTelemetrySummary(
    state.roleTelemetry,
    state.limits.benchmarkMaxFallbackRate
  );

  if (state.midTurnVictory) {
    return okResult({
      matchId: state.input.matchId,
      turn: state.turn,
      sideId: state.sideId,
      majorPowerId: state.majorPowerId,
      matchEnded: true,
      finalStateHash: state.lastKnownStateHash,
      committedStage2Actions: state.committedStage2Actions,
      committedStage3Actions: state.committedStage3Actions,
      tacticalResponses: state.tacticalResponses,
      roleTelemetry: state.roleTelemetry,
      staffDispatches: state.staffDispatches,
      fallbackSummary,
      updatedMemory,
      endTurnResult: null
    });
  }

  const endTurnResponse = await state.input.transport.endTurn();
  if (!endTurnResponse.ok) {
    return endTurnResponse;
  }
  const postEndSummary = await state.input.transport.getStateSummary();
  if (!postEndSummary.ok) {
    return postEndSummary;
  }

  return okResult({
    matchId: state.input.matchId,
    turn: state.turn,
    sideId: state.sideId,
    majorPowerId: state.majorPowerId,
    matchEnded: postEndSummary.value.victor !== null,
    finalStateHash: endTurnResponse.value.state_hash,
    committedStage2Actions: state.committedStage2Actions,
    committedStage3Actions: state.committedStage3Actions,
    tacticalResponses: state.tacticalResponses,
    roleTelemetry: state.roleTelemetry,
    staffDispatches: state.staffDispatches,
    fallbackSummary,
    updatedMemory,
    endTurnResult: endTurnResponse.value
  });
}
