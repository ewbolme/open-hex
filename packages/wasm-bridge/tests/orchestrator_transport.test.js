/**
 * G-10: the orchestrator's unchanged WASM transport and staff turn over this package, a trap in
 * the middle of a match, a failed model call, and the staff's records across a save.
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { InstanceDeadError } from "@open-hex/wasm-bridge";
import { LEGAL_UK_GROUND_MOVE_ACTION } from "../../llm-orchestrator/tests/scenario_fixtures.js";
import {
  LOAD_REQUEST,
  MINI_ARCHIVE,
  MODEL_FAILURE,
  RESEARCH_ORDER,
  connectStaff,
  countCalls,
  createRestoreOf,
  readStateHash,
  runStaffTurn,
  sendRequest,
  startMiniMatch,
  trapOnce,
  unwrap
} from "./bridge_fixtures.js";

/** Returns what the planner `rawName` answered in its only call. */
function planOf(boundary, rawName) {
  const calls = boundary.calls.filter((call) => call.rawName === rawName);
  assert.equal(calls.length, 1);
  return JSON.parse(calls[0].outcome.text);
}

/** Builds the `StaffDispatchRequestDto` of one dispatch of a staff turn (design §2.7.1). */
function toDispatchRequest(outcome, { correlation, redactedSummary }) {
  const telemetry = outcome.roleTelemetry.find(
    (record) =>
      record.correlation.stage_id === correlation.stage_id &&
      record.correlation.role_id === correlation.role_id
  );
  return {
    side_id: outcome.sideId,
    major_power_id: correlation.major_power_id,
    role_id: correlation.role_id,
    stage_id: correlation.stage_id,
    summary_text: redactedSummary,
    provenance: {
      provider_id: telemetry.providerId,
      model_id: telemetry.model,
      prompt_static_hash: telemetry.promptStaticHash,
      schema_hash: telemetry.schemaHash,
      input_tokens: telemetry.usage.inputTokens,
      output_tokens: telemetry.usage.outputTokens,
      cached_input_tokens: telemetry.usage.cachedInputTokens,
      attempts: telemetry.attempts,
      fallback_used: telemetry.status === "fallback",
      fallback_cause: telemetry.fallbackCause
    }
  };
}

/** Starts a match in which Britain has given orders, and keeps a save with the open turn in it. */
async function startMatchWithKeptSave() {
  const match = await startMiniMatch();
  sendRequest(match.instance, { op: "begin_stage2" });
  sendRequest(match.instance, { op: "apply_action", action: RESEARCH_ORDER });
  sendRequest(match.instance, { op: "finish_stage2" });
  const save = match.instance.saveMatch();
  const savedStateHash = readStateHash(match.instance);
  const restoreMatch = createRestoreOf(match.runtime, save);
  const staff = await connectStaff(match.runtime, restoreMatch);
  return { ...match, ...staff, savedStateHash, restoreMatch };
}

/** G-10: a power turn with no change to the orchestrator's source. */
describe("a staff turn over the package", () => {
  /** The turn is closed in the client's own match. */
  test("plays and closes the power's turn in the client's match", async () => {
    const { runtime, instance } = await startMiniMatch();
    const outcome = unwrap(await runStaffTurn(await connectStaff(runtime)));
    assert.deepEqual(outcome.committedStage2Actions, [RESEARCH_ORDER]);
    assert.equal(outcome.fallbackSummary.fallbackRoleSeats, 0);
    assert.equal(instance.getMatchStatus().turn_seq, 1);
    assert.equal(outcome.finalStateHash, readStateHash(instance));
  });

  /** A failed High Command leaves both the strategic stage and the theater to the policy. */
  test("receives the Standard AI's orders when a model call fails", async () => {
    const { runtime, boundary } = await startMiniMatch();
    const outcome = unwrap(
      await runStaffTurn(await connectStaff(runtime), {
        onModelCall: ({ archetype }) => (archetype === "high_command" ? MODEL_FAILURE : undefined)
      })
    );
    const { actions } = planOf(boundary, "plan_strategic_fallback");
    assert.ok(actions.length > 0);
    assert.deepEqual(outcome.committedStage2Actions, [RESEARCH_ORDER, ...actions]);
    const { plan } = planOf(boundary, "plan_theater_fallback");
    assert.notEqual(plan, null);
    assert.deepEqual(outcome.updatedMemory.priorTheaterPlans.uk_theater_west, plan);
  });

  /** Design §2.2.11: the client stores every dispatch and every bank after a staff turn. */
  test("leaves dispatches and memory banks that read back equal after a save and a load", async () => {
    const { runtime, instance } = await startMiniMatch();
    const outcome = unwrap(await runStaffTurn(await connectStaff(runtime)));
    for (const dispatch of outcome.staffDispatches) {
      instance.recordStaffDispatch(toDispatchRequest(outcome, dispatch));
    }
    const { intelEnvelope, strategicEnvelope } = outcome.updatedMemory;
    instance.setMemoryEnvelope("allies", intelEnvelope);
    instance.setMemoryEnvelope("allies", strategicEnvelope);
    const recordsRequest = { source: "live", side_id: "allies" };
    const recordsBefore = instance.getStaffRecords(recordsRequest);
    assert.equal(recordsBefore.dispatches.length, outcome.staffDispatches.length);
    assert.equal(recordsBefore.memory_envelopes.length, 2);

    const save = instance.saveMatch();
    const fresh = await runtime.initWasm({ forceFreshInstance: true });
    fresh.loadScenario(MINI_ARCHIVE);
    fresh.loadMatch(save, LOAD_REQUEST);
    assert.deepEqual(fresh.getStaffRecords(recordsRequest), recordsBefore);
  });
});

/** G-10: the match after a trap has the state hash of the save kept before. */
describe("a trap in the middle of a match", () => {
  /** The transport meets the trap after several orders and recovers by itself. */
  test("met by the transport ends in the saved state on a fresh instance", async () => {
    const { runtime, boundary, transport, savedStateHash } = await startMatchWithKeptSave();
    unwrap(await transport.applyAction(LEGAL_UK_GROUND_MOVE_ACTION));
    trapOnce(boundary, "end_turn");
    const ended = await transport.endTurn();
    assert.equal(ended.error?.code, "WASM_RUNTIME_RECOVERED");
    assert.equal(unwrap(await transport.getStateSummary()).state_hash, savedStateHash);
    assert.equal((await runtime.initWasm()).generation, 2);
  });

  /** The orchestrator's recovery follows the client's and must not undo what came after it. */
  test("met and restored by the client is not restored again by the transport", async () => {
    const { runtime, boundary, instance, transport, restoreMatch } =
      await startMatchWithKeptSave();
    trapOnce(boundary, "save_match");
    assert.throws(() => instance.saveMatch(), InstanceDeadError);
    await restoreMatch();
    const restored = await runtime.initWasm();
    sendRequest(restored, { op: "apply_action", action: LEGAL_UK_GROUND_MOVE_ACTION });
    const stateHash = readStateHash(restored);

    const late = await transport.endTurn();
    assert.equal(late.error?.code, "WASM_RUNTIME_RECOVERED");
    assert.equal(countCalls(boundary, "load_match"), 1);
    assert.equal(readStateHash(restored), stateHash);
  });

  /** After that one failed request the transport holds a handle on the restored match. */
  test("leaves a transport that works on the match which the client restored", async () => {
    const { runtime, boundary, instance, transport, restoreMatch } =
      await startMatchWithKeptSave();
    trapOnce(boundary, "save_match");
    assert.throws(() => instance.saveMatch(), InstanceDeadError);
    await restoreMatch();
    await transport.getStateSummary();
    unwrap(await transport.applyAction(LEGAL_UK_GROUND_MOVE_ACTION));
    assert.equal((await runtime.initWasm()).getMatchStatus().open_turn_steps, 4);
  });
});
