/**
 * Browser-safe `StaffCycleCoordinator` implementing topology-generic `runMajorPowerTurn`
 * and multi-turn `runMatchLoop` with forward-only Stage 2 commits, barriered Stage 3
 * execution, 3-case external cancellation, mid-turn victory short-circuits, and
 * `CINV-2`/`CINV-3` isolation (`design.md` §2.3.1; covers `G-2`, `INV-1`, `INV-3`, `INV-4`).
 */

import {
  type IntelAnalyticalLayer,
  type IntelMemoryBank,
  type IntelligenceOfficeOutput,
  type ResolvedStaffCyclePlan,
  type ResolvedStaffSeat,
  type ResolvedStaffStage,
  type RetryErrorFeedback,
  type RetryErrorItem,
  type ScopedTheaterSectorBrief,
  type StandingDirectivesSnapshot,
  type StrategicMemoryBank,
  type TheaterOperationalOutput,
  type TheaterStaffReportOutput,
  type TranslatedStage2Output,
  applyIntelligenceAnalyticalUpdate,
  applyStrategicMemoryUpdate,
  buildCivilianLeadershipPrompt,
  buildHighCommandPrompt,
  buildIntelligencePrompt,
  buildOperationalPrompt,
  buildReportPrompt,
  createEmptyIntelMemoryBank,
  createEmptyStrategicMemoryBank,
  parseAndTranslateStage2Output,
  parseAndValidateTheaterOperationalOutput,
  parseIntelligenceOfficeOutput,
  parseTheaterStaffReport,
  resolveStaffCyclePlan,
  sealMemoryEnvelope,
  syncIntelSightingsFromFowView,
  synthesizeFallbackStandingDirectives,
  unsealMemoryEnvelope
} from "@open-hex/agent-prompts-and-memory";
import type {
  CombatReportLog,
  CommandNodeId,
  DigestHex,
  EngineStateSummary,
  FowView,
  MajorPowerId,
  RoleTopology,
  SideId,
  Stage2aDeltaSummary,
  TacticalExecuteRequest,
  TacticalExecuteResponse,
  TheaterFowSlice,
  TheaterPlanBundle,
  TurnAction,
  TurnEventLog
} from "@open-hex/protocol-types";
import { PROTOCOL_ABI_VERSION, STAGE3_MIN_RESERVE_MS } from "./constants.js";
import {
  type ResolvedOrchestratorLimits,
  aggregateFallbackTelemetrySummaries,
  computeFallbackTelemetrySummary,
  describeFallbackCausePlain,
  formatStage1DispatchSummary,
  formatStage2DispatchSummary,
  formatStage3DispatchSummary,
  hasVictoryTriggeredEvent,
  isCinv2PromptMemoryError,
  isMatchEndedError,
  resolveEffectiveLimits,
  resolveSeatModel,
  scrubTheaterPlanBundle,
  scrubTranslatedStage2Output,
  validateExecutionBaseInputs
} from "./coordinator_helpers.js";
import { createDefaultFallbackPolicy } from "./fallback_policy.js";
import {
  type InternalProviderRuntimeState,
  TurnTokenBudgetTracker,
  createProviderRuntimeState,
  resolveInternalProviderRuntimeState
} from "./runtime_state.js";
import { buildScrubContextFromConfig, scrubJsonValueStrings } from "./security.js";
import {
  compareCodePoints,
  createOrchestratorError,
  errorResult,
  isSafeIntegerInRange,
  okResult
} from "./shared_helpers.js";
import {
  type SeatOutputValidation,
  emitBypassedSeatRecord,
  executeRoleSeat
} from "./seat_executor.js";
import type {
  FallbackCause,
  FallbackPolicy,
  LlmProviderAdapter,
  MatchRunOutcome,
  OrchestratorError,
  OrchestratorResult,
  PowerTurnMemoryState,
  PowerTurnOutcome,
  ProviderProfileConfig,
  RoleDispatchRecord,
  RunMajorPowerTurnInput,
  RunMatchLoopInput,
  RuntimeOrchestratorConfig,
  SecretScrubContext,
  StaffDispatchEntry
} from "./types.js";

/** Mutable state carried across Steps 1–5 of a single `runMajorPowerTurn` execution. */
interface TurnExecutionState {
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
  finishStage2Called: boolean;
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

/** Records a fatal turn error, poisoning `transport` post-`beginStage2()` unless WASM recovered. */
function failTurn(
  state: Pick<TurnExecutionState, "input" | "beginStage2Called">,
  error: OrchestratorError
): OrchestratorResult<PowerTurnOutcome> {
  if (state.beginStage2Called && error.code !== "WASM_RUNTIME_RECOVERED") {
    state.input.transport.poison(error);
  }
  return { ok: false, error };
}

/** Converts Cut 6 parser/memory error details into non-reflecting `RetryErrorItem` entries. */
function toRetryItemsFromPromptError(
  error: { readonly code: string; readonly details: readonly { readonly path: string; readonly code: string; readonly summary: string }[] }
): RetryErrorItem[] {
  if (error.details.length === 0) {
    return [
      {
        code: error.code as RetryErrorItem["code"],
        path: "$",
        summary: "Output failed schema or scope validation."
      }
    ];
  }
  return error.details.map((detail) => ({
    code: error.code as RetryErrorItem["code"],
    path: detail.path,
    summary: detail.summary
  }));
}

/** Unseals prior `PowerTurnMemoryState` envelopes fail-closed or creates empty initial banks. */
function unsealOrCreateMemoryBanks(
  sideId: SideId,
  majorPowerId: MajorPowerId,
  memoryState?: PowerTurnMemoryState
): OrchestratorResult<{
  readonly intelBank: IntelMemoryBank;
  readonly strategicBank: StrategicMemoryBank;
}> {
  let intelBank: IntelMemoryBank;
  if (memoryState?.intelEnvelope) {
    const unsealedIntel = unsealMemoryEnvelope(memoryState.intelEnvelope, {
      side_id: sideId,
      major_power_id: majorPowerId,
      bank_kind: "intel"
    });
    if (!unsealedIntel.ok) {
      const code = isCinv2PromptMemoryError(unsealedIntel.error)
        ? "CINV2_ISOLATION_VIOLATION"
        : "MEMORY_ENVELOPE_ERROR";
      return errorResult(code, unsealedIntel.error.message, false);
    }
    intelBank = unsealedIntel.value;
  } else {
    const emptyIntel = createEmptyIntelMemoryBank(sideId, majorPowerId, 0);
    if (!emptyIntel.ok) {
      return errorResult("MEMORY_ENVELOPE_ERROR", emptyIntel.error.message, false);
    }
    intelBank = emptyIntel.value;
  }

  let strategicBank: StrategicMemoryBank;
  if (memoryState?.strategicEnvelope) {
    const unsealedStrategic = unsealMemoryEnvelope(memoryState.strategicEnvelope, {
      side_id: sideId,
      major_power_id: majorPowerId,
      bank_kind: "strategic"
    });
    if (!unsealedStrategic.ok) {
      const code = isCinv2PromptMemoryError(unsealedStrategic.error)
        ? "CINV2_ISOLATION_VIOLATION"
        : "MEMORY_ENVELOPE_ERROR";
      return errorResult(code, unsealedStrategic.error.message, false);
    }
    strategicBank = unsealedStrategic.value;
  } else {
    const emptyStrategic = createEmptyStrategicMemoryBank(sideId, majorPowerId, 0);
    if (!emptyStrategic.ok) {
      return errorResult("MEMORY_ENVELOPE_ERROR", emptyStrategic.error.message, false);
    }
    strategicBank = emptyStrategic.value;
  }

  return okResult({ intelBank, strategicBank });
}

/** Emits bypassed telemetry & dispatch entries for a skipped stage wave. */
function recordBypassedWave(
  state: TurnExecutionState,
  stage: ResolvedStaffStage,
  cause: FallbackCause
): void {
  const providerId = state.profile?.providerId ?? "fallback_policy";
  for (const seat of stage.seats) {
    const model = state.profile ? resolveSeatModel(state.profile, seat.archetype) : "fallback_policy";
    const record = emitBypassedSeatRecord({
      matchId: state.input.matchId,
      turn: state.turn,
      majorPowerId: state.majorPowerId,
      stageId: stage.stageId,
      roleId: seat.roleId,
      archetype: seat.archetype,
      providerId,
      model,
      cause,
      errorSummary: `Seat resolved via fallback (${describeFallbackCausePlain(cause)}).`,
      scrubContext: state.scrubContext,
      onTelemetry: state.input.onTelemetry
    });
    state.roleTelemetry.push(record);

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
      state.staffDispatches.push({
        kind: "stage2_strategic",
        correlation: record.correlation,
        archetype: seat.archetype as "intelligence_office" | "civilian_leadership" | "high_command",
        status: "fallback",
        redactedSummary: formatStage2DispatchSummary(
          seat.archetype as "intelligence_office" | "civilian_leadership" | "high_command",
          null,
          cause,
          state.scrubContext
        ),
        committedActionsCount: 0,
        strategicNotes: []
      });
    }
  }
}

/** Executes all `"report"` waves sequentially, dispatching theater seats concurrently per wave. */
async function executeReportWaves(
  state: TurnExecutionState,
  reportStages: readonly ResolvedStaffStage[]
): Promise<OrchestratorResult<void>> {
  for (const stage of reportStages) {
    if (state.input.signal?.aborted) {
      return errorResult("ABORTED", "Turn aborted before report wave.", false);
    }
    if (state.unrecoverableStage12Cause !== null) {
      recordBypassedWave(state, stage, state.unrecoverableStage12Cause);
      continue;
    }

    const seatResults = await Promise.all(
      stage.seats.map(async (seat) => {
        const sliceResult = await state.input.transport.getTheaterFowSlice(
          state.majorPowerId,
          seat.commandNodeId,
          state.sideId
        );
        const theaterSlice = sliceResult.ok ? sliceResult.value : undefined;
        const outcome = await executeRoleSeat<TheaterStaffReportOutput>({
          matchId: state.input.matchId,
          turn: state.turn,
          sideId: state.sideId,
          majorPowerId: state.majorPowerId,
          stageId: stage.stageId,
          phase: "report",
          roleId: seat.roleId,
          archetype: seat.archetype,
          theaterCommandId: seat.commandNodeId,
          schemaName: "theater_staff_report",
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
            buildReportPrompt({
              roleTopology: state.roleTopology,
              majorPowerId: state.majorPowerId,
              roleId: seat.roleId,
              stageId: stage.stageId,
              ...(theaterSlice !== undefined
                ? { theaterSlice }
                : { fowView: state.turnStartFow }),
              strategicBank: state.strategicBank,
              turnEventLog: state.turnEventLog,
              combatReportLog: state.combatReports,
              retryFeedback,
              budgetConfig: state.config.promptBudget
            }),
          validateOutput: async (rawText: string) => {
            const parsed = parseTheaterStaffReport(
              rawText,
              {
                side_id: state.sideId,
                major_power_id: state.majorPowerId,
                theater_command_id: seat.commandNodeId,
                role_id: seat.roleId,
                turn: state.turn
              },
              state.config.promptBudget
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
              parsed: scrubJsonValueStrings(parsed.value, state.scrubContext)
            };
          }
        });
        return { seat, outcome };
      })
    );

    for (const { seat, outcome } of seatResults) {
      if (outcome.kind === "aborted") {
        return errorResult("ABORTED", "Turn externally aborted during report wave.", false);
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
        state.stage1Reports.push(outcome.parsed);
        state.staffDispatches.push({
          kind: "stage1_report",
          correlation: outcome.record.correlation,
          theaterCommandId: seat.commandNodeId,
          status: "succeeded",
          report: outcome.parsed,
          redactedSummary: formatStage1DispatchSummary(
            seat.commandNodeId,
            outcome.parsed,
            null,
            state.scrubContext
          )
        });
      } else {
        state.staffDispatches.push({
          kind: "stage1_report",
          correlation: outcome.record.correlation,
          theaterCommandId: seat.commandNodeId,
          status: "fallback",
          report: null,
          redactedSummary: formatStage1DispatchSummary(
            seat.commandNodeId,
            null,
            outcome.cause,
            state.scrubContext
          )
        });
        if (outcome.turnLevelCause !== null && state.unrecoverableStage12Cause === null) {
          state.unrecoverableStage12Cause = outcome.turnLevelCause;
        }
      }
    }
  }
  return okResult(undefined);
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

  const reasonSummary = describeFallbackCausePlain(cause);
  const fallbackResult = await state.fallbackPolicy.resolveStrategicFallback({
    sideId: state.sideId,
    majorPowerId: state.majorPowerId,
    turn: state.turn,
    roleTopology: state.roleTopology,
    fowView: state.turnStartFow,
    strategicBank: state.strategicBank,
    cause,
    reasonSummary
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

  const scrubbedDirectives = scrubJsonValueStrings(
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
    return errorResult(
      isCinv2PromptMemoryError(updatedStrategic.error)
        ? "CINV2_ISOLATION_VIOLATION"
        : "MEMORY_ENVELOPE_ERROR",
      updatedStrategic.error.message,
      false
    );
  }
  state.strategicBank = updatedStrategic.value;
  state.activeStandingDirectives = scrubbedDirectives;
  return okResult(undefined);
}

/** Runs one read-only `intelligence_office` seat and stages its analytical layer update. */
async function executeIntelligenceSeat(
  state: TurnExecutionState,
  stageId: string,
  seat: ResolvedStaffSeat
): Promise<OrchestratorResult<void>> {
  const outcome = await executeRoleSeat<IntelligenceOfficeOutput>({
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
        parsed: scrubJsonValueStrings(parsed.value, state.scrubContext)
      };
    }
  });

  if (outcome.kind === "aborted") {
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

  // Non-fatal analytical degradation unless a turn-level failure tripped.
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

/** Runs one action-emitting Stage 2 seat (`civilian_leadership` / `high_command`) with two-phase validation. */
async function executeStrategicActionSeat(
  state: TurnExecutionState,
  stageId: string,
  seat: ResolvedStaffSeat,
  hasRemainingStrategicSeats: boolean
): Promise<OrchestratorResult<{ readonly highCommandSucceeded: boolean }>> {
  const archetype = seat.archetype as "civilian_leadership" | "high_command";

  const outcome = await executeRoleSeat<TranslatedStage2Output>({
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
      archetype === "civilian_leadership"
        ? "civilian_leadership_output"
        : "high_command_output",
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
    validateOutput: async (
      rawText: string
    ): Promise<SeatOutputValidation<TranslatedStage2Output>> => {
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

      // Two-Phase Read-Only Batch Pre-Validation before committing any applyAction mutation.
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
  });

  if (outcome.kind === "aborted") {
    if (state.committedMutationCount >= 1) {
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

  state.roleTelemetry.push(outcome.record);
  if (outcome.kind === "fallback") {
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
    // Action-emitting strategic exhaustion triggers unrecoverable Stage 1/2 fallback.
    state.unrecoverableStage12Cause = outcome.turnLevelCause ?? outcome.cause;
    return okResult({ highCommandSucceeded: false });
  }

  const translated = outcome.parsed;
  let committedForSeat = 0;
  for (const action of translated.actions) {
    if (state.input.signal?.aborted) {
      if (state.committedMutationCount >= 1) {
        state.unrecoverableStage12Cause = "aborted";
        return okResult({ highCommandSucceeded: false });
      }
      return errorResult("ABORTED", "Turn externally aborted before committing Stage 2 action.", false);
    }

    const applyResult = await state.input.transport.applyAction(action);
    if (!applyResult.ok) {
      if (isMatchEndedError(applyResult.error)) {
        state.midTurnVictory = true;
        return okResult({ highCommandSucceeded: false });
      }
      if (applyResult.error.code === "ACTION_VALIDATION_FAILED") {
        // Degrade trailing inter-action conflict forward-only without re-prompting or reflecting raw text.
        continue;
      }
      return applyResult;
    }

    committedForSeat += 1;
    state.committedStage2Actions.push(action);
    state.committedMutationCount += 1;
    state.lastKnownStateHash = applyResult.value.state_hash;

    if (hasVictoryTriggeredEvent(applyResult.value.events)) {
      state.midTurnVictory = true;
      return okResult({ highCommandSucceeded: false });
    }
    if (state.input.signal?.aborted) {
      state.unrecoverableStage12Cause = "aborted";
      return okResult({ highCommandSucceeded: false });
    }
  }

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
    return errorResult(
      isCinv2PromptMemoryError(strategicUpdate.error)
        ? "CINV2_ISOLATION_VIOLATION"
        : "MEMORY_ENVELOPE_ERROR",
      strategicUpdate.error.message,
      false
    );
  }
  state.strategicBank = strategicUpdate.value;
  if (archetype === "high_command" && strategicUpdate.value.active_standing_directives) {
    state.activeStandingDirectives = strategicUpdate.value.active_standing_directives;
  }

  state.staffDispatches.push({
    kind: "stage2_strategic",
    correlation: outcome.record.correlation,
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

/** Executes `beginStage2()`, all `"strategic"` waves, fallback synthesis, and `finishStage2()`. */
async function executeStrategicPhase(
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

    const intelSeats = stage.seats.filter((seat) => seat.archetype === "intelligence_office");
    const actionSeats = stage.seats
      .filter(
        (seat) =>
          seat.archetype === "civilian_leadership" || seat.archetype === "high_command"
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
        return okResult(null);
      }
    }

    for (let actionIndex = 0; actionIndex < actionSeats.length; actionIndex += 1) {
      const actionSeat = actionSeats[actionIndex]!;
      if (state.midTurnVictory) {
        return okResult(null);
      }
      if (state.unrecoverableStage12Cause !== null) {
        recordBypassedWave(
          state,
          { stageId: stage.stageId, phase: "strategic", seats: [actionSeat] },
          state.unrecoverableStage12Cause
        );
        continue;
      }

      const hasMoreActionSeatsInStage = actionIndex + 1 < actionSeats.length;
      const hasLaterStrategicStages = stageIndex + 1 < strategicStages.length;
      const seatResult = await executeStrategicActionSeat(
        state,
        stage.stageId,
        actionSeat,
        hasMoreActionSeatsInStage || hasLaterStrategicStages
      );
      if (!seatResult.ok) {
        return seatResult;
      }
      if (seatResult.value.highCommandSucceeded) {
        highCommandSucceeded = true;
      }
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
  } else if (!highCommandSucceeded) {
    // Sparse REV-092 or zero-strategic topology: carry forward prior directives or synthesize Turn-1 defaults.
    if (state.strategicBank.active_standing_directives !== null) {
      state.activeStandingDirectives = state.strategicBank.active_standing_directives;
    } else {
      const synthesized = synthesizeFallbackStandingDirectives(
        state.strategicBank,
        state.turnStartFow,
        state.roleTopology,
        state.majorPowerId,
        "Sparse command topology without High Command seat."
      );
      if (!synthesized.ok) {
        return errorResult(
          isCinv2PromptMemoryError(synthesized.error)
            ? "CINV2_ISOLATION_VIOLATION"
            : "MEMORY_ENVELOPE_ERROR",
          synthesized.error.message,
          false
        );
      }
      state.activeStandingDirectives = synthesized.value;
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
  state.finishStage2Called = true;
  return okResult(finishResult.value.view);
}

/** Resolves the scoped Stage 3 intelligence sector brief for one theater command node. */
function buildScopedBriefForTheater(
  state: TurnExecutionState,
  theaterCommandId: CommandNodeId
): ScopedTheaterSectorBrief | null {
  const fromCurrentOutput = state.intelligenceOutput?.sector_briefs.find(
    (brief) => brief.theater_command_id === theaterCommandId
  );
  if (fromCurrentOutput !== undefined) {
    return {
      side_id: state.sideId,
      major_power_id: state.majorPowerId,
      turn: state.turn,
      brief: fromCurrentOutput
    };
  }
  const fromBank = state.intelBank.analytical.sector_briefs.find(
    (brief) => brief.theater_command_id === theaterCommandId
  );
  if (fromBank !== undefined) {
    return {
      side_id: state.sideId,
      major_power_id: state.majorPowerId,
      turn: state.intelBank.analytical.last_analytical_turn,
      brief: fromBank
    };
  }
  return null;
}

/** Prepared Stage 3 seat execution plan awaiting canonical sequential live execution. */
interface PreparedStage3Seat {
  readonly seat: ResolvedStaffSeat;
  readonly theaterSlice: TheaterFowSlice;
  readonly record: RoleDispatchRecord;
  readonly llmOutput: TheaterOperationalOutput | null;
  readonly fallbackCause: FallbackCause | null;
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
  const bypassCause: FallbackCause =
    state.unrecoverableStage12Cause ??
    (state.input.signal?.aborted ? "aborted" : "fallback_only_mode");

  const preparedSeats: PreparedStage3Seat[] = [];
  if (bypassLlms) {
    const providerId = state.profile?.providerId ?? "fallback_policy";
    for (const { seat, slice } of sliceEntries) {
      const model = state.profile
        ? resolveSeatModel(state.profile, seat.archetype)
        : "fallback_policy";
      const record = emitBypassedSeatRecord({
        matchId: state.input.matchId,
        turn: state.turn,
        majorPowerId: state.majorPowerId,
        stageId: stage.stageId,
        roleId: seat.roleId,
        archetype: seat.archetype,
        providerId,
        model,
        cause: bypassCause,
        errorSummary: `Stage 3 LLM bypassed (${describeFallbackCausePlain(bypassCause)}).`,
        scrubContext: state.scrubContext,
        onTelemetry: state.input.onTelemetry
      });
      state.roleTelemetry.push(record);
      preparedSeats.push({
        seat,
        theaterSlice: slice,
        record,
        llmOutput: null,
        fallbackCause: bypassCause
      });
    }
    return okResult(preparedSeats);
  }

  const generatedResults = await Promise.all(
    sliceEntries.map(async ({ seat, slice }) => {
      const outcome = await executeRoleSeat<TheaterOperationalOutput>({
        matchId: state.input.matchId,
        turn: state.turn,
        sideId: state.sideId,
        majorPowerId: state.majorPowerId,
        stageId: stage.stageId,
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
        buildPrompt: (retryFeedback: RetryErrorFeedback | null) =>
          buildOperationalPrompt({
            roleTopology: state.roleTopology,
            majorPowerId: state.majorPowerId,
            roleId: seat.roleId,
            stageId: stage.stageId,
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
            if (isCinv2PromptMemoryError(parsed.error)) {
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
            parsed: scrubJsonValueStrings(parsed.value, state.scrubContext)
          };
        }
      });
      return { seat, slice, outcome };
    })
  );

  for (const { seat, slice, outcome } of generatedResults) {
    if (outcome.kind === "fatal_cinv2") {
      return errorResult("CINV2_ISOLATION_VIOLATION", outcome.message, false);
    }
    if (outcome.kind === "fatal_engine") {
      return { ok: false, error: outcome.error };
    }
    if (outcome.kind === "aborted") {
      if (state.committedMutationCount === 0) {
        return errorResult("ABORTED", "Turn externally aborted during Stage 3 generation.", false);
      }
      const providerId = state.profile?.providerId ?? "fallback_policy";
      const model = state.profile
        ? resolveSeatModel(state.profile, seat.archetype)
        : "fallback_policy";
      const record = emitBypassedSeatRecord({
        matchId: state.input.matchId,
        turn: state.turn,
        majorPowerId: state.majorPowerId,
        stageId: stage.stageId,
        roleId: seat.roleId,
        archetype: seat.archetype,
        providerId,
        model,
        cause: "aborted",
        errorSummary: "External cancellation shifted Stage 3 theater to fallback.",
        scrubContext: state.scrubContext,
        onTelemetry: state.input.onTelemetry
      });
      state.roleTelemetry.push(record);
      preparedSeats.push({
        seat,
        theaterSlice: slice,
        record,
        llmOutput: null,
        fallbackCause: "aborted"
      });
      continue;
    }
    if (outcome.kind === "victory") {
      state.midTurnVictory = true;
      return okResult(preparedSeats);
    }
    state.roleTelemetry.push(outcome.record);
    preparedSeats.push({
      seat,
      theaterSlice: slice,
      record: outcome.record,
      llmOutput: outcome.kind === "succeeded" ? outcome.parsed : null,
      fallbackCause: outcome.kind === "succeeded" ? null : outcome.cause
    });
  }
  return okResult(preparedSeats);
}

/** Executes prepared Stage 3 theater plans live in canonical `role_id ASC` order. */
async function commitOperationalWavePlans(
  state: TurnExecutionState,
  waveFow: FowView,
  preparedSeats: readonly PreparedStage3Seat[]
): Promise<OrchestratorResult<void>> {
  for (const prepared of preparedSeats) {
    if (state.midTurnVictory) {
      break;
    }

    let effectiveLlmOutput = prepared.llmOutput;
    let effectiveFallbackCause = prepared.fallbackCause;

    if (state.input.signal?.aborted) {
      if (state.committedMutationCount === 0) {
        return errorResult("ABORTED", "Turn externally aborted prior to Stage 3 execution.", false);
      }
      if (effectiveFallbackCause === null) {
        const telemetryIndex = state.roleTelemetry.indexOf(prepared.record);
        const abortedRecord: RoleDispatchRecord = {
          ...prepared.record,
          status: "fallback",
          fallbackCause: "aborted",
          redactedErrorSummary: "External cancellation shifted Stage 3 theater execution to fallback."
        };
        if (telemetryIndex >= 0) {
          state.roleTelemetry[telemetryIndex] = abortedRecord;
        }
      }
      effectiveLlmOutput = null;
      effectiveFallbackCause = "aborted";
    }

    const priorPlan = state.updatedPriorTheaterPlans[prepared.seat.commandNodeId] ?? null;
    let executeRequest: TacticalExecuteRequest;
    let planToPersist: TheaterPlanBundle | null = null;

    if (effectiveLlmOutput !== null) {
      const scrubbedPlan = scrubTheaterPlanBundle(
        effectiveLlmOutput.plan_bundle,
        state.scrubContext
      );
      executeRequest = {
        match_seed: state.input.matchSeed,
        major_power_id: state.majorPowerId,
        role_id: prepared.seat.roleId,
        theater_command_id: prepared.seat.commandNodeId,
        plan: scrubbedPlan,
        fallback_mode: state.fallbackPolicy.theaterFallbackMode,
        prior_plan: priorPlan
      };
      planToPersist = scrubbedPlan;
    } else {
      const fallbackCause = effectiveFallbackCause ?? "fallback_only_mode";
      let directivesForFallback = state.activeStandingDirectives;
      if (directivesForFallback === null) {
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
        directivesForFallback = synthesizedFallback.value.standingDirectives;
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
        standingDirectives: directivesForFallback,
        priorPlan,
        cause: fallbackCause
      });
      if (!resolution.ok) {
        return resolution;
      }
      if (resolution.value.kind === "generated_plan") {
        const scrubbedGenerated = scrubTheaterPlanBundle(
          resolution.value.plan,
          state.scrubContext
        );
        executeRequest = {
          match_seed: state.input.matchSeed,
          major_power_id: state.majorPowerId,
          role_id: prepared.seat.roleId,
          theater_command_id: prepared.seat.commandNodeId,
          plan: scrubbedGenerated,
          fallback_mode: state.fallbackPolicy.theaterFallbackMode,
          prior_plan: priorPlan
        };
        planToPersist = scrubbedGenerated;
      } else {
        executeRequest = {
          match_seed: state.input.matchSeed,
          major_power_id: state.majorPowerId,
          role_id: prepared.seat.roleId,
          theater_command_id: prepared.seat.commandNodeId,
          plan: null,
          fallback_mode: resolution.value.fallbackMode,
          prior_plan: resolution.value.priorPlan
        };
      }
    }

    const executeResult = await state.input.transport.executeTheaterPlan(executeRequest);
    if (!executeResult.ok) {
      if (isMatchEndedError(executeResult.error)) {
        state.midTurnVictory = true;
        break;
      }
      return executeResult;
    }

    const tacticalResponse = executeResult.value;
    state.tacticalResponses.push(tacticalResponse);
    state.committedStage3Actions.push(...tacticalResponse.applied_actions);
    state.committedMutationCount += 1;
    state.lastKnownStateHash = tacticalResponse.final_state_hash;

    if (planToPersist !== null) {
      state.updatedPriorTheaterPlans[prepared.seat.commandNodeId] = planToPersist;
    }

    state.staffDispatches.push({
      kind: "stage3_operational",
      correlation: prepared.record.correlation,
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
      break;
    }
  }
  return okResult(undefined);
}

/** Executes all `"operational"` waves with parallel LLM generation and canonical sequential live execution. */
async function executeOperationalPhase(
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

/** Runs Step 5 post-turn sightings sync, memory sealing, and `endTurn` (skipped on mid-turn victory). */
async function finalizeAndSealTurn(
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
      return errorResult(
        isCinv2PromptMemoryError(syncedPost.error)
          ? "CINV2_ISOLATION_VIOLATION"
          : "MEMORY_ENVELOPE_ERROR",
        syncedPost.error.message,
        false
      );
    }
    state.intelBank = syncedPost.value;
  }

  const sealedIntel = sealMemoryEnvelope(
    state.intelBank,
    state.turn,
    state.config.memoryCompaction
  );
  if (!sealedIntel.ok) {
    return errorResult(
      isCinv2PromptMemoryError(sealedIntel.error)
        ? "CINV2_ISOLATION_VIOLATION"
        : "MEMORY_ENVELOPE_ERROR",
      sealedIntel.error.message,
      false
    );
  }
  const sealedStrategic = sealMemoryEnvelope(
    state.strategicBank,
    state.turn,
    state.config.memoryCompaction
  );
  if (!sealedStrategic.ok) {
    return errorResult(
      isCinv2PromptMemoryError(sealedStrategic.error)
        ? "CINV2_ISOLATION_VIOLATION"
        : "MEMORY_ENVELOPE_ERROR",
      sealedStrategic.error.message,
      false
    );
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

/**
 * Executes one topology-generic `MajorPower` turn across report, strategic, and operational
 * waves, enforcing forward-only Stage 2 commits, barriered Stage 3 execution, `CINV-2`/`CINV-3`
 * isolation, and deterministic fallback recovery (`design.md` §2.3.1).
 *
 * @param input - Turn configuration, transport, providers, optional memory state, and cancellation hooks.
 * @returns `PowerTurnOutcome` on turn completion, or structured `OrchestratorError` on failure.
 */
export async function runMajorPowerTurn(
  input: RunMajorPowerTurnInput
): Promise<OrchestratorResult<PowerTurnOutcome>> {
  const bypassProviderValidation = input.fallbackOnly === true;
  const validatedConfigResult = validateExecutionBaseInputs(input, bypassProviderValidation);
  if (!validatedConfigResult.ok) {
    return validatedConfigResult;
  }
  const config = validatedConfigResult.value;
  const limits = resolveEffectiveLimits(config);

  if (input.signal?.aborted) {
    return errorResult("ABORTED", "Turn externally aborted prior to pre-flight.", false);
  }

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
  const sideId = stateSummary.active_side_id;
  const majorPowerId = stateSummary.active_power;
  const turn = stateSummary.turn;

  // Step 1 short-circuit: match already ended before turn started.
  if (stateSummary.victor !== null) {
    return okResult({
      matchId: input.matchId,
      turn,
      sideId,
      majorPowerId,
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
    });
  }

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

  let profile: ProviderProfileConfig | null = null;
  let adapter: LlmProviderAdapter | null = null;
  if (!bypassProviderValidation) {
    const providerId = config.powerProviderMap[majorPowerId];
    if (!providerId) {
      return errorResult(
        "INVALID_CONFIGURATION",
        `Active power "${majorPowerId}" is not mapped in config.powerProviderMap.`,
        false
      );
    }
    profile = config.providers[providerId] ?? null;
    adapter = input.providers[providerId] ?? null;
    if (!profile || !adapter) {
      return errorResult(
        "INVALID_CONFIGURATION",
        `Missing configured provider adapter "${providerId}" for power "${majorPowerId}".`,
        false
      );
    }
  }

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
    return errorResult(
      isCinv2PromptMemoryError(syncedIntel.error)
        ? "CINV2_ISOLATION_VIOLATION"
        : "MEMORY_ENVELOPE_ERROR",
      syncedIntel.error.message,
      false
    );
  }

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

  const stage3ReserveMs = Math.min(STAGE3_MIN_RESERVE_MS, Math.floor(effectiveTurnMs * 0.25));
  const stage12BudgetMs = Math.max(0, effectiveTurnMs - stage3ReserveMs);
  const stage12TimeoutController = new AbortController();
  const turnTimeoutController = new AbortController();

  let stage12Timer: ReturnType<typeof setTimeout> | undefined;
  let turnTimer: ReturnType<typeof setTimeout> | undefined;
  if (immediateFallbackCause === null) {
    stage12Timer = setTimeout(() => {
      stage12TimeoutController.abort();
    }, stage12BudgetMs);
    turnTimer = setTimeout(() => {
      stage12TimeoutController.abort();
      turnTimeoutController.abort();
    }, effectiveTurnMs);
  }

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
    scrubContext: buildScrubContextFromConfig(config),
    profile,
    adapter,
    plan,
    roleTopology: stateSummary.role_topology,
    sideId,
    majorPowerId,
    turn,
    turnStartFow: turnStartFowResult.value,
    turnEventLog: turnLogsResult.value.turn_event_log,
    combatReports: turnLogsResult.value.combat_reports,
    tokenBudget,
    stage12TimeoutController,
    turnTimeoutController,
    intelBank: syncedIntel.value,
    strategicBank: banksResult.value.strategicBank,
    committedAnalyticalLayer: syncedIntel.value.analytical,
    committedStrategicBank: banksResult.value.strategicBank,
    updatedPriorTheaterPlans: { ...(input.memoryState?.priorTheaterPlans ?? {}) },
    stage1Reports: [],
    intelligenceOutput: null,
    priorStage2Delta: null,
    activeStandingDirectives: banksResult.value.strategicBank.active_standing_directives,
    beginStage2Called: false,
    finishStage2Called: false,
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

  try {
    const reportStages = plan.stages.filter((stage) => stage.phase === "report");
    const strategicStages = plan.stages.filter((stage) => stage.phase === "strategic");
    const operationalStages = plan.stages.filter((stage) => stage.phase === "operational");

    const reportResult = await executeReportWaves(state, reportStages);
    if (!reportResult.ok) {
      return failTurn(state, reportResult.error);
    }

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

    const finalResult = await finalizeAndSealTurn(state);
    if (!finalResult.ok) {
      return failTurn(state, finalResult.error);
    }
    return finalResult;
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
  const validatedConfigResult = validateExecutionBaseInputs(input, false);
  if (!validatedConfigResult.ok) {
    return validatedConfigResult;
  }
  const config = validatedConfigResult.value;
  const limits = resolveEffectiveLimits(config);
  const sharedRuntimeState = input.providerRuntimeState ?? createProviderRuntimeState();

  const memoryByPower: Record<MajorPowerId, PowerTurnMemoryState> = {
    ...(input.initialMemoryByPower ?? {})
  };
  const turnOutcomes: PowerTurnOutcome[] = [];

  let currentRoundTurnNumber: number | null = null;
  let roundRemainingMs = limits.roundTimeoutMs;
  let roundRemainingTokens = limits.roundTokenBudget;
  let lastStateSummary: EngineStateSummary | null = null;

  for (let powerTurnIndex = 0; powerTurnIndex < input.maxPowerTurns; powerTurnIndex += 1) {
    if (input.signal?.aborted) {
      return errorResult("ABORTED", "Match loop aborted before starting next turn.", false);
    }

    const summaryResult = await input.transport.getStateSummary();
    if (!summaryResult.ok) {
      return summaryResult;
    }
    lastStateSummary = summaryResult.value;
    if (lastStateSummary.victor !== null) {
      break;
    }

    if (currentRoundTurnNumber === null || lastStateSummary.turn !== currentRoundTurnNumber) {
      currentRoundTurnNumber = lastStateSummary.turn;
      roundRemainingMs = limits.roundTimeoutMs;
      roundRemainingTokens = limits.roundTokenBudget;
    }

    const activePower = lastStateSummary.active_power;
    const isPowerMapped = Object.hasOwn(config.powerProviderMap, activePower);
    const useFallbackOnly =
      !isPowerMapped || input.fallbackOnlyPowers?.[activePower] === true;

    const turnStartedAtMs = Date.now();
    const turnResult = await runMajorPowerTurn({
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
      roundRemainingMs,
      roundRemainingTokens
    });

    if (!turnResult.ok) {
      return turnResult;
    }

    const turnOutcome = turnResult.value;
    const elapsedTurnMs = Math.max(0, Date.now() - turnStartedAtMs);
    const spentTurnTokens = turnOutcome.roleTelemetry.reduce(
      (sum, record) => sum + record.usage.inputTokens + record.usage.outputTokens,
      0
    );
    roundRemainingMs = Math.max(0, roundRemainingMs - elapsedTurnMs);
    roundRemainingTokens = Math.max(0, roundRemainingTokens - spentTurnTokens);

    memoryByPower[activePower] = turnOutcome.updatedMemory;
    turnOutcomes.push(turnOutcome);

    if (input.onTurnComplete !== undefined) {
      try {
        await input.onTurnComplete(turnOutcome);
      } catch (caughtError) {
        const reason =
          caughtError instanceof Error ? caughtError.message : "onTurnComplete callback failed.";
        return {
          ok: false,
          error: createOrchestratorError(
            "STORAGE_IO_ERROR",
            `Match loop halted because onTurnComplete failed: ${reason}`,
            false
          )
        };
      }
    }

    if (input.signal?.aborted) {
      return errorResult(
        "ABORTED",
        "Match loop halted after persisting externally canceled turn.",
        false
      );
    }

    if (turnOutcome.matchEnded) {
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
