/**
 * The shared restore while a staff turn is in flight (design §2.2.1, §2.9.4; G-10): one load of
 * the save, and no late change of the restored match.
 */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { InstanceDeadError } from "@open-hex/wasm-bridge";
import {
  MODEL_FAILURE,
  connectStaff,
  countCalls,
  createRestoreOf,
  envelopeOperation,
  readStateHash,
  runStaffTurn,
  startMiniMatch,
  trapOnce,
  unwrap
} from "./bridge_fixtures.js";

/** Starts a match, keeps a save of it and connects the staff with the client's shared restore. */
async function startStaffWithRestore() {
  const match = await startMiniMatch();
  const savedStateHash = readStateHash(match.instance);
  const restoreMatch = createRestoreOf(match.runtime, match.instance.saveMatch());
  const staff = await connectStaff(match.runtime, restoreMatch);
  return { ...match, staff, restoreMatch, savedStateHash };
}

/** Plays a staff turn in which the client alone traps and restores while the theater's model works. */
async function restoreDuringTheaterCall({ boundary, instance, staff, restoreMatch }) {
  return await runStaffTurn(staff, {
    async onModelCall({ schemaName }) {
      if (schemaName !== "theater_operational_output") {
        return undefined;
      }
      trapOnce(boundary, "get_match_status");
      assert.throws(() => instance.getMatchStatus(), InstanceDeadError);
      await restoreMatch();
      boundary.calls.length = 0;
      return MODEL_FAILURE;
    }
  });
}

/** Design §4.3.1, the two checks of the shared restore under a staff turn. */
describe("the shared restore under a staff turn", () => {
  /** The client hears of the trap while the transport's own recovery is under way. */
  test("loads the save once when client and transport notice one trap together", async () => {
    const { runtime, boundary, staff, restoreMatch, savedStateHash } =
      await startStaffWithRestore();
    let clientRestore;
    boundary.onCall = (call) => {
      if (envelopeOperation(call) !== "validate_action") {
        return undefined;
      }
      boundary.onCall = null;
      queueMicrotask(() => {
        clientRestore = restoreMatch();
      });
      throw new WebAssembly.RuntimeError("unreachable");
    };
    const ended = await runStaffTurn(staff);
    assert.equal((await clientRestore).state_hash, savedStateHash);
    assert.equal(ended.error?.code, "WASM_RUNTIME_RECOVERED");
    assert.equal(countCalls(boundary, "load_match"), 1);
    assert.equal(readStateHash(await runtime.initWasm()), savedStateHash);
  });

  /** The policy and the next request are both bound to the dead instance. */
  test("keeps the restored match unchanged when the staff turn in flight runs on", async (context) => {
    const match = await startStaffWithRestore();
    const askPolicy = context.mock.method(match.staff.fallbackPolicy, "resolveTheaterFallbackPlan");
    const ended = await restoreDuringTheaterCall(match);
    assert.equal(askPolicy.mock.callCount(), 1);
    assert.equal(ended.error?.code, "WASM_RUNTIME_RECOVERED");
    assert.equal(countCalls(match.boundary, "plan_theater_fallback"), 0);
    assert.equal(countCalls(match.boundary, "load_match"), 0);
    assert.equal(readStateHash(await match.runtime.initWasm()), match.savedStateHash);
  });

  /** The recovery has given the transport a handle on the restored match. */
  test("lets the staff turn run again over the same transport after it has ended", async () => {
    const match = await startStaffWithRestore();
    await restoreDuringTheaterCall(match);
    assert.equal(match.staff.transport.isPoisoned, false);
    unwrap(await runStaffTurn(match.staff));
    assert.equal((await match.runtime.initWasm()).getMatchStatus().turn_seq, 1);
  });
});
