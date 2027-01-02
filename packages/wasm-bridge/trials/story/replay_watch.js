/** Watching the replay of a finished match (G-7). */

import { measure } from "./measures.js";

/** Steps forward through the replay, at most `mostSteps` times, and returns the slowest step. */
function stepForward(instance, opened, mostSteps) {
  let slowestStep = 0;
  let position = opened;
  while (position.turn_seq < opened.latest_turn_seq && position.turn_seq < mostSteps) {
    const stepped = measure(() => instance.moveReplay({ kind: "step_forward" }));
    slowestStep = Math.max(slowestStep, stepped.milliseconds);
    position = stepped.result;
  }
  return { slowestStep, position };
}

/** Reads what a watcher sees at the replay's position: the observer, one side and the map. */
function readWatcherViews(instance, sideId) {
  const observerView = instance.getObserverView("replay");
  const sideView = instance.getReplayFowView(sideId);
  const map = instance.getRenderData({ source: "replay", viewer: { kind: "observer" }, held_chunks: [] });
  return sideView.viewing_side === sideId && map.is_observer && observerView.turn === sideView.turn;
}

/**
 * Opens a replay, steps through it and reads its views. The replay stays open.
 *
 * @param instance - A `WasmBridgeInstance` with a loaded scenario.
 * @param {() => object} openReplay - Opens the replay and returns its `ReplayStatusDto`.
 * @param {{ mostSteps: number, sideId: string }} watch - How many steps to take at most, and the
 *   side whose view to read.
 * @param report - The report that gets the figures of G-7 and the checks.
 * @returns The `ReplayStatusDto` of the last turn of the match.
 */
export function watchReplay(instance, openReplay, watch, report) {
  const opened = measure(openReplay);
  report.figure("G-7", "opening the replay", opened.milliseconds, 3000, "ms");
  const { slowestStep, position } = stepForward(instance, opened.result, watch.mostSteps);
  report.figure("G-7", "slowest step forward", slowestStep, 1000, "ms");
  report.note("replay", `${position.turn_seq} steps taken of ${opened.result.latest_turn_seq} turns`);
  report.check("the replay moved forward", position.turn_seq > opened.result.turn_seq);
  report.check("the replay shows the observer, a side and the map", readWatcherViews(instance, watch.sideId));
  return instance.moveReplay({ kind: "to_turn", turn_seq: opened.result.latest_turn_seq });
}
