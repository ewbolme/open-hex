/**
 * The short story of the browser trial (design §4.3.3), also run in Node: a person's turn with a
 * save inside it, one AI turn, a step of a finished game's replay, and a fresh instance.
 */

import { sendAccepted } from "./envelope.js";
import { startMatchOnScenario } from "./match_start.js";
import { measure } from "./measures.js";
import { playPersonOrders } from "./person_turn.js";
import { watchReplay } from "./replay_watch.js";
import { saveAndLoad } from "./save_and_load.js";

/** Closes the person's turn and lets the Standard AI play the next power. */
function letTheAiAnswer(instance, report) {
  sendAccepted(instance, { op: "end_turn" }, "turn_ended");
  const played = measure(() => instance.playStandardAiTurn({}));
  report.figure("G-5", "the AI turn after the person's", played.milliseconds, 3000, "ms");
  report.check("the AI turn reported no error", played.result.ai_error === null);
}

/** Frees the instance and checks that the next one is new and works. */
async function freeAndStartAnew(initWasm, instance, archive, report) {
  instance.free();
  const freshInstance = await initWasm();
  const localSides = startMatchOnScenario(freshInstance, archive);
  report.check(
    "after free() initWasm gives a fresh instance that works",
    freshInstance.generation === instance.generation + 1 && localSides.length > 0
  );
}

/**
 * Plays the short story.
 *
 * @param {Function} initWasm - `initWasm` of the package.
 * @param {{ archive: Uint8Array, finishedSave: Uint8Array }} files - The scenario archive and
 *   the save of a finished game on it.
 * @param report - The report that gets the figures and the checks.
 */
export async function playShortStory(initWasm, files, report) {
  report.section("A person's turn");
  const instance = await initWasm();
  const localSides = startMatchOnScenario(instance, files.archive, report);
  if (playPersonOrders(instance, report)) {
    saveAndLoad(instance, localSides, "inside the person's turn", report);
  }
  letTheAiAnswer(instance, report);
  report.section("One step of a finished game's replay");
  const watch = { mostSteps: 1, sideId: localSides[0] };
  watchReplay(instance, () => instance.openReplayFromSave(files.finishedSave), watch, report);
  await freeAndStartAnew(initWasm, instance, files.archive, report);
}
