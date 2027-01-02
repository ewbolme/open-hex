/** `createSharedRestore` (design §2.9.4): one restore for each dead instance. */

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { InstanceDeadError } from "@open-hex/wasm-bridge";
import {
  countCalls,
  createObservedRuntime,
  createRestoreOf,
  startMiniMatch,
  trapOnce
} from "./bridge_fixtures.js";

/** Starts a match, keeps a save of it outside the instance and lets the instance trap. */
async function trapAfterSave() {
  const match = await startMiniMatch();
  const save = match.instance.saveMatch();
  trapOnce(match.boundary, "get_match_status");
  assert.throws(() => match.instance.getMatchStatus(), InstanceDeadError);
  return { ...match, restore: createRestoreOf(match.runtime, save) };
}

/** Design §2.9.4, whoever notices the trap first and however the two overlap. */
describe("the function of createSharedRestore", () => {
  /** The match comes back in an instance that the restore made itself. */
  test("restores the kept save in a fresh instance and returns the client's report", async () => {
    const { runtime, restore } = await trapAfterSave();
    const report = await restore();
    assert.equal(report.state_hash_matches, true);
    assert.deepEqual((await runtime.initWasm()).getMatchStatus(), report.status);
  });

  /** The client and the orchestrator notice one trap at overlapping times. */
  test("gives overlapping calls the result of one restore", async () => {
    const { boundary, restore } = await trapAfterSave();
    const [first, second] = await Promise.all([restore(), restore()]);
    assert.equal(first, second);
    assert.equal(countCalls(boundary, "load_match"), 1);
  });

  /** A later call must not take the match back to the save again. */
  test("gives a later call the result of the finished restore", async () => {
    const { boundary, restore } = await trapAfterSave();
    const report = await restore();
    assert.equal(await restore(), report);
    assert.equal(countCalls(boundary, "load_match"), 1);
  });

  /** Another trap is another generation. */
  test("restores again after the restored instance has died too", async () => {
    const { runtime, boundary, restore } = await trapAfterSave();
    await restore();
    const restored = await runtime.initWasm();
    trapOnce(boundary, "save_match");
    assert.throws(() => restored.saveMatch(), InstanceDeadError);
    await restore();
    assert.equal(countCalls(boundary, "load_match"), 2);
    assert.equal((await runtime.initWasm()).generation, 3);
  });

  /** A generation whose restore failed is not restored, so the next call may try once more. */
  test("passes a failed restore on and runs again at the next call", async () => {
    const { runtime } = createObservedRuntime();
    const failure = new Error("the save could not be read");
    let restoresStarted = 0;
    const restore = runtime.createSharedRestore(async () => {
      restoresStarted += 1;
      if (restoresStarted === 1) {
        throw failure;
      }
      return "restored";
    });
    await assert.rejects(restore(), failure);
    assert.equal(await restore(), "restored");
  });
});
