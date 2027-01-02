/**
 * Design §2.5.1: a staff turn that was stopped or failed, and the client that decides from the
 * state of the match what is left to finish (G-10).
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import {
  envelopeOperation,
  rawOutcome,
  readStateHash,
  startMiniMatch,
  unwrap
} from "./bridge_fixtures.js";
import { connectStaff, runStaffTurn } from "./staff_fixtures.js";

/** Starts a match, notes Britain's turn as a client does, and connects the staff. */
async function startNotedTurn() {
  const match = await startMiniMatch();
  const { turn_seq: closedTurns, active_power: activePower } = match.instance.getMatchStatus();
  const staff = await connectStaff(match.runtime);
  return { ...match, staff, notedTurn: { turnSeq: closedTurns + 1, activePower } };
}

/** Finishes the noted turn with the Standard AI when the match shows that it is still open. */
function finishIfOpen(instance, notedTurn) {
  const status = instance.getMatchStatus();
  const isOpen = status.victor === null && status.turn_seq < notedTurn.turnSeq;
  if (isOpen) {
    assert.equal(status.active_power, notedTurn.activePower);
    instance.playStandardAiTurn({});
  }
  return isOpen;
}

/** Checks that Britain's turn is closed and that nothing has happened in Germany's yet. */
function assertNextTurnIsUntouched(instance) {
  const status = instance.getMatchStatus();
  assert.equal(status.turn_seq, 1);
  assert.equal(status.active_power, "germany");
  assert.equal(status.stage, "turn_start");
  assert.equal(status.open_turn_steps, 0);
}

/** Runs a staff turn that is aborted while the first strategic model call is out. */
async function stopAfterBeginStage2(staff) {
  const abortController = new AbortController();
  return await runStaffTurn(staff, {
    signal: abortController.signal,
    onModelCall({ schemaName }) {
      if (schemaName !== "theater_staff_report") {
        abortController.abort();
      }
    }
  });
}

/** Design §2.5.1 (G-10): the turn is open, and the client has to finish it. */
describe("a staff turn stopped after begin_stage2", () => {
  /** This is the state that the table of §2.5.1 finds in its fourth and fifth row. */
  test("leaves the turn open in the strategic stage and the transport poisoned", async () => {
    const { instance, staff } = await startNotedTurn();
    const stopped = await stopAfterBeginStage2(staff);
    assert.equal(stopped.error?.code, "ABORTED");
    assert.equal(instance.getMatchStatus().stage, "stage2_strategic");
    assert.equal(staff.transport.isPoisoned, true);
  });

  /** The Standard AI plays from any stage and closes the turn. */
  test("is finished by the client and followed by a staff turn over a new transport", async () => {
    const { runtime, instance, staff, notedTurn } = await startNotedTurn();
    await stopAfterBeginStage2(staff);
    assert.equal(finishIfOpen(instance, notedTurn), true);
    assertNextTurnIsUntouched(instance);

    const germanTurn = unwrap(await runStaffTurn(await connectStaff(runtime)));
    assert.equal(germanTurn.majorPowerId, "germany");
    assert.equal(instance.getMatchStatus().turn_seq, 2);
  });
});

/** Design §2.5.1 (G-10): the turn is closed already, whatever the staff turn reports. */
describe("a staff turn that closed its turn before it was given up", () => {
  /** With an order committed, the orchestrator runs an aborted turn on to its end. */
  test("is not finished again after an abort that followed the first committed action", async () => {
    const { boundary, instance, staff, notedTurn } = await startNotedTurn();
    const abortController = new AbortController();
    boundary.onCall = (call) => {
      if (envelopeOperation(call) === "apply_action") {
        abortController.abort();
      }
    };
    await runStaffTurn(staff, { signal: abortController.signal });
    assert.equal(abortController.signal.aborted, true);
    assert.equal(finishIfOpen(instance, notedTurn), false);
    assertNextTurnIsUntouched(instance);
  });

  /** The state is read after `end_turn`, and that read fails. */
  test("is not finished again after a failure reported behind its end_turn", async () => {
    const { boundary, instance, staff, notedTurn } = await startNotedTurn();
    let turnEnded = false;
    boundary.onCall = (call) => {
      const operation = envelopeOperation(call);
      turnEnded ||= operation === "end_turn";
      return turnEnded && operation === "get_state_summary"
        ? rawOutcome({
            text: JSON.stringify({
              kind: "error",
              error: {
                code: "ENGINE_ERROR",
                message: "The engine failed.",
                validation_error: null,
                fow_error_code: null
              }
            })
          })
        : undefined;
    };
    const failed = await runStaffTurn(staff);
    boundary.onCall = null;
    assert.equal(failed.ok, false);
    const stateHash = readStateHash(instance);
    assert.equal(finishIfOpen(instance, notedTurn), false);
    assertNextTurnIsUntouched(instance);
    assert.equal(readStateHash(instance), stateHash);
  });
});
