/**
 * The long story (design §4.3.3): a whole AI game with a save at its start and at its end, its
 * replay, and the memory measures of G-8 that one JavaScript context can take.
 */

import { playToTheEnd } from "./ai_play.js";
import { stateHash } from "./envelope.js";
import { startMatchOnScenario } from "./match_start.js";
import { cyclesInOneInstance, peakWithEverythingOpen } from "./memory_cycles.js";
import { watchReplay } from "./replay_watch.js";
import { saveAndLoad } from "./save_and_load.js";

/**
 * Plays the long story in fresh instances.
 *
 * @param {Function} initWasm - `initWasm` of the package.
 * @param {Uint8Array} archive - The `.openhex` archive of the scenario.
 * @param {number} mostReplaySteps - How many turns of the replay to step through at most.
 * @param report - The report that gets the figures and the checks.
 * @returns {Promise<Uint8Array>} The save of the finished game.
 */
export async function playLongStory(initWasm, archive, mostReplaySteps, report) {
  report.section("A whole AI game");
  const instance = await initWasm({ forceFreshInstance: true });
  const localSides = startMatchOnScenario(instance, archive);
  saveAndLoad(instance, localSides, "at the start of a match", report);
  playToTheEnd(instance, report);
  const finishedSave = saveAndLoad(instance, localSides, "at the end of a whole game", report);
  const hashAtTheEnd = stateHash(instance);
  report.section("Its replay");
  const watch = { mostSteps: mostReplaySteps, sideId: localSides[0] };
  const lastTurn = watchReplay(instance, () => instance.openReplayFromMatch(), watch, report);
  report.check("the replay ends in the state of the finished match", lastTurn.state_hash === hashAtTheEnd);
  report.section("Memory");
  peakWithEverythingOpen(instance, finishedSave, localSides, report);
  cyclesInOneInstance(await initWasm({ forceFreshInstance: true }), archive, report);
  return finishedSave;
}
