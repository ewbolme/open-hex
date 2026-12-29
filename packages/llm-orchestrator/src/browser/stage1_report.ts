/**
 * Stage 1 (`"report"`) wave coordinator executing theater staff report seats in
 * parallel per wave with fail-closed `getTheaterFowSlice` transport handling and
 * field-targeted `CINV-3` prose scrubbing (`design.md` §2.3.1).
 */

import {
  type ResolvedStaffSeat,
  type ResolvedStaffStage,
  type RetryErrorFeedback,
  type TheaterStaffReportOutput,
  buildReportPrompt,
  parseTheaterStaffReport
} from "@open-hex/agent-prompts-and-memory";
import {
  formatStage1DispatchSummary,
  isMatchEndedError,
  scrubTheaterStaffReportOutput
} from "./coordinator_helpers.js";
import { type SeatExecutionOutcome, executeRoleSeat } from "./seat_executor.js";
import { errorResult, okResult } from "./shared_helpers.js";
import {
  type TurnExecutionState,
  recordBypassedWave,
  toRetryItemsFromPromptError
} from "./turn_memory.js";
import type { OrchestratorResult } from "./types.js";

/** Dispatches one Stage 1 theater staff report seat after fetching its scoped FOW slice. */
async function executeReportSeat(
  state: TurnExecutionState,
  stageId: string,
  seat: ResolvedStaffSeat
): Promise<SeatExecutionOutcome<TheaterStaffReportOutput>> {
  const sliceResult = await state.input.transport.getTheaterFowSlice(
    state.majorPowerId,
    seat.commandNodeId,
    state.sideId
  );
  if (!sliceResult.ok) {
    if (isMatchEndedError(sliceResult.error)) {
      return { kind: "victory" };
    }
    return { kind: "fatal_engine", error: sliceResult.error };
  }

  const theaterSlice = sliceResult.value;
  return await executeRoleSeat<TheaterStaffReportOutput>({
    matchId: state.input.matchId,
    turn: state.turn,
    sideId: state.sideId,
    majorPowerId: state.majorPowerId,
    stageId,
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
        stageId,
        theaterSlice,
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
        parsed: scrubTheaterStaffReportOutput(parsed.value, state.scrubContext)
      };
    }
  });
}

/**
 * Executes all `"report"` waves sequentially, dispatching theater seats concurrently per wave.
 *
 * Fails closed when `getTheaterFowSlice` returns a transport error (mapping `MATCH_ENDED` to
 * mid-turn victory and propagating all other errors as fatal engine failures) rather than
 * widening prompts to full `turnStartFow`.
 *
 * @param state - Active turn execution state.
 * @param reportStages - Ordered `"report"` waves from `ResolvedStaffCyclePlan`.
 * @returns `okResult(undefined)` on wave completion or mid-turn victory, or a fatal error.
 */
export async function executeReportWaves(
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
      stage.seats.map(async (seat) => ({
        seat,
        outcome: await executeReportSeat(state, stage.stageId, seat)
      }))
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
