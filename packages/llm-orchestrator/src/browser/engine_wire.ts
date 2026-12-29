/**
 * Shared Cut 5 `EngineTransportRequest` / `EngineTransportResponse` wire marshaling
 * and typed error translation used identically by `WasmEngineTransport` and
 * `StdioEngineTransport` (`design.md` §2.2.4, §2.3.4).
 */

import type {
  ApplyActionWireResult,
  CombatReportLog,
  CommandNodeId,
  EndTurnWireResult,
  EngineStateSummary,
  EngineTransportError,
  EngineTransportRequest,
  EngineTransportResponse,
  FowView,
  MajorPowerId,
  MatchSeedHex,
  ScenarioLoadSource,
  SideId,
  Stage2aDeltaSummary,
  TacticalExecuteRequest,
  TacticalExecuteResponse,
  TheaterFowSlice,
  TurnAction,
  TurnEventLog,
  ValidationError
} from "@open-hex/protocol-types";
import { PROTOCOL_ABI_VERSION } from "./constants.js";
import { errorResult, isPlainObject, okResult } from "./shared_helpers.js";
import type { EngineTransport, OrchestratorError, OrchestratorResult } from "./types.js";

/** Low-level transport callback executing one typed Cut 5 `EngineTransportRequest`. */
export type WireRequestDispatcher = (
  request: EngineTransportRequest
) => Promise<OrchestratorResult<EngineTransportResponse>>;

/**
 * Maps a validated Cut 5 wire `EngineTransportError` to a structured `OrchestratorError`.
 *
 * Maps `ABI_MISMATCH` to `ABI_VERSION_MISMATCH`, `VALIDATION_FAILED` to
 * `ACTION_VALIDATION_FAILED`, `SCENARIO_LOAD_FAILED` to `SCENARIO_ARCHIVE_ERROR`, and all
 * other wire codes to `ENGINE_TRANSPORT_ERROR`, preserving optional `validationError` and
 * `fowErrorCode` metadata when present.
 *
 * @param wireError - Structured Cut 5 wire error payload from an engine error envelope.
 * @returns Non-retryable `OrchestratorError` with `causeCode` set to `wireError.code`.
 */
export function mapWireEngineError(wireError: EngineTransportError): OrchestratorError {
  const message =
    typeof wireError.message === "string" && wireError.message.length > 0
      ? wireError.message
      : `Engine transport returned error code ${wireError.code}.`;
  const extras = {
    causeCode: wireError.code,
    ...(wireError.validation_error !== null && wireError.validation_error !== undefined
      ? { validationError: wireError.validation_error }
      : {}),
    ...(wireError.fow_error_code !== null && wireError.fow_error_code !== undefined
      ? { fowErrorCode: wireError.fow_error_code }
      : {})
  };

  if (wireError.code === "ABI_MISMATCH") {
    return { code: "ABI_VERSION_MISMATCH", message, retryable: false, ...extras };
  }
  if (wireError.code === "VALIDATION_FAILED") {
    return { code: "ACTION_VALIDATION_FAILED", message, retryable: false, ...extras };
  }
  if (wireError.code === "SCENARIO_LOAD_FAILED") {
    return { code: "SCENARIO_ARCHIVE_ERROR", message, retryable: false, ...extras };
  }
  return { code: "ENGINE_TRANSPORT_ERROR", message, retryable: false, ...extras };
}

/**
 * Validates that a parsed JSON value is a structurally sound `EngineTransportResponse`
 * envelope, including verifying that `kind: "error"` envelopes carry a plain `error`
 * object with a string `code`.
 *
 * @param rawResponse - Untrusted parsed JSON response from a WASM or stdio engine host.
 * @returns Validated `EngineTransportResponse`, or `ENGINE_TRANSPORT_ERROR` if malformed.
 */
export function validateWireResponseEnvelope(
  rawResponse: unknown
): OrchestratorResult<EngineTransportResponse> {
  if (!isPlainObject(rawResponse) || typeof rawResponse.kind !== "string") {
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      "Engine returned a malformed response envelope without a string kind.",
      false
    );
  }
  if (
    rawResponse.kind === "error" &&
    (!isPlainObject(rawResponse.error) || typeof rawResponse.error.code !== "string")
  ) {
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      "Engine returned a malformed error response envelope without a structured error code.",
      false
    );
  }
  return okResult(rawResponse as unknown as EngineTransportResponse);
}

/** Asserts that `response.kind === expectedKind` or maps wire errors cleanly. */
function expectResponseKind<Kind extends EngineTransportResponse["kind"]>(
  result: OrchestratorResult<EngineTransportResponse>,
  expectedKind: Kind
): OrchestratorResult<Extract<EngineTransportResponse, { readonly kind: Kind }>> {
  if (!result.ok) {
    return result;
  }
  if (result.value.kind === "error") {
    return { ok: false, error: mapWireEngineError(result.value.error) };
  }
  if (result.value.kind !== expectedKind) {
    return errorResult(
      "ENGINE_TRANSPORT_ERROR",
      `Unexpected engine response kind "${result.value.kind}"; expected "${expectedKind}".`,
      false
    );
  }
  return okResult(result.value as Extract<EngineTransportResponse, { readonly kind: Kind }>);
}

/**
 * Binds all 13 Cut 5 typed RPC methods onto a low-level `WireRequestDispatcher`,
 * sharing identical marshaling and `validateAction` error unwrapping across transports.
 *
 * @param dispatch - Low-level request dispatcher returning parsed `EngineTransportResponse`.
 * @returns Partial `EngineTransport` containing the 13 typed RPC methods (excluding lifecycle).
 */
export function buildEngineTransportRpcMethods(
  dispatch: WireRequestDispatcher
): Omit<EngineTransport, "runtimeKind" | "isPoisoned" | "poison" | "shutdown"> {
  return {
    async abiVersion(): Promise<OrchestratorResult<string>> {
      const response = expectResponseKind(await dispatch({ op: "abi_version" }), "abi_version");
      return response.ok ? okResult(response.value.abi_version) : response;
    },

    async initMatch(
      source: ScenarioLoadSource,
      matchSeed: MatchSeedHex
    ): Promise<OrchestratorResult<EngineStateSummary>> {
      const response = expectResponseKind(
        await dispatch({
          op: "init_match",
          abi_version: PROTOCOL_ABI_VERSION,
          source,
          match_seed: matchSeed
        }),
        "state_summary"
      );
      return response.ok ? okResult(response.value.summary) : response;
    },

    async getStateSummary(): Promise<OrchestratorResult<EngineStateSummary>> {
      const response = expectResponseKind(
        await dispatch({ op: "get_state_summary" }),
        "state_summary"
      );
      return response.ok ? okResult(response.value.summary) : response;
    },

    async getFowView(sideId?: SideId | null): Promise<OrchestratorResult<FowView>> {
      const response = expectResponseKind(
        await dispatch({ op: "get_fow_view", side_id: sideId ?? null }),
        "fow_view"
      );
      return response.ok ? okResult(response.value.view) : response;
    },

    async getTheaterFowSlice(
      majorPowerId: MajorPowerId,
      theaterCommandId: CommandNodeId,
      sideId?: SideId | null,
      aoMarginHexes?: number | null
    ): Promise<OrchestratorResult<TheaterFowSlice>> {
      const response = expectResponseKind(
        await dispatch({
          op: "get_theater_fow_slice",
          side_id: sideId ?? null,
          major_power_id: majorPowerId,
          theater_command_id: theaterCommandId,
          ao_margin_hexes: aoMarginHexes ?? null
        }),
        "theater_fow_slice"
      );
      return response.ok ? okResult(response.value.slice) : response;
    },

    async getTurnLogs(sideId?: SideId | null): Promise<
      OrchestratorResult<{
        readonly turn_event_log: TurnEventLog;
        readonly combat_reports: CombatReportLog;
      }>
    > {
      const response = expectResponseKind(
        await dispatch({ op: "get_turn_logs", side_id: sideId ?? null }),
        "turn_logs"
      );
      return response.ok
        ? okResult({
            turn_event_log: response.value.turn_event_log,
            combat_reports: response.value.combat_reports
          })
        : response;
    },

    async beginStage2(): Promise<OrchestratorResult<EngineStateSummary>> {
      const response = expectResponseKind(
        await dispatch({ op: "begin_stage2" }),
        "stage2_started"
      );
      return response.ok ? okResult(response.value.summary) : response;
    },

    async getStage2DeltaSummary(): Promise<OrchestratorResult<Stage2aDeltaSummary>> {
      const response = expectResponseKind(
        await dispatch({ op: "get_stage2_delta_summary" }),
        "stage2_delta"
      );
      return response.ok ? okResult(response.value.delta) : response;
    },

    async finishStage2(): Promise<
      OrchestratorResult<{ readonly view: FowView; readonly delta: Stage2aDeltaSummary }>
    > {
      const response = expectResponseKind(
        await dispatch({ op: "finish_stage2" }),
        "stage2_finished"
      );
      return response.ok
        ? okResult({ view: response.value.view, delta: response.value.delta })
        : response;
    },

    async validateAction(
      action: TurnAction
    ): Promise<
      OrchestratorResult<
        { readonly valid: true } | { readonly valid: false; readonly validationError: ValidationError }
      >
    > {
      const dispatched = await dispatch({ op: "validate_action", action });
      if (!dispatched.ok) {
        return dispatched;
      }
      if (dispatched.value.kind === "validation_ok") {
        return okResult({ valid: true });
      }
      if (
        dispatched.value.kind === "error" &&
        dispatched.value.error.code === "VALIDATION_FAILED" &&
        dispatched.value.error.validation_error !== null &&
        dispatched.value.error.validation_error !== undefined
      ) {
        return okResult({
          valid: false,
          validationError: dispatched.value.error.validation_error
        });
      }
      if (dispatched.value.kind === "error") {
        return { ok: false, error: mapWireEngineError(dispatched.value.error) };
      }
      return errorResult(
        "ENGINE_TRANSPORT_ERROR",
        `Unexpected response kind "${dispatched.value.kind}" for validate_action.`,
        false
      );
    },

    async applyAction(action: TurnAction): Promise<OrchestratorResult<ApplyActionWireResult>> {
      const response = expectResponseKind(
        await dispatch({ op: "apply_action", action }),
        "action_applied"
      );
      return response.ok ? okResult(response.value.result) : response;
    },

    async executeTheaterPlan(
      request: TacticalExecuteRequest
    ): Promise<OrchestratorResult<TacticalExecuteResponse>> {
      const response = expectResponseKind(
        await dispatch({ op: "execute_theater_plan", request }),
        "theater_plan_executed"
      );
      return response.ok ? okResult(response.value.result) : response;
    },

    async endTurn(): Promise<OrchestratorResult<EndTurnWireResult>> {
      const response = expectResponseKind(await dispatch({ op: "end_turn" }), "turn_ended");
      return response.ok ? okResult(response.value.result) : response;
    }
  };
}
