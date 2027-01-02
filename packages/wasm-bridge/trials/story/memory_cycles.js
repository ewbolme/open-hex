/** The three memory measures of G-8. */

import { playOneRound } from "./ai_play.js";
import { MEBIBYTE, linearMemoryMebibytes } from "./measures.js";
import { startMatchOnScenario } from "./match_start.js";

/** One cycle of G-8 in one instance: load scenario, start, one AI round, save, load, close. */
function runCycle(instance, archive) {
  const localSides = startMatchOnScenario(instance, archive);
  playOneRound(instance);
  instance.loadMatch(instance.saveMatch(), { local_sides: localSides });
  instance.closeMatch();
}

/**
 * First measure: ten cycles in one instance. Linear memory after cycle 10 may be at most 5 %
 * above its size after cycle 3, and at most 1 GiB.
 *
 * @param instance - A fresh `WasmBridgeInstance`.
 * @param {Uint8Array} archive - The `.openhex` archive of the scenario.
 * @param report - The report that gets the figures.
 */
export function cyclesInOneInstance(instance, archive, report) {
  const memoryAfterCycle = [];
  for (let cycle = 1; cycle <= 10; cycle += 1) {
    runCycle(instance, archive);
    memoryAfterCycle.push(linearMemoryMebibytes(instance));
  }
  const [afterThird, afterTenth] = [memoryAfterCycle[2], memoryAfterCycle[9]];
  report.note("linear memory after each of ten cycles, MiB", memoryAfterCycle.map(Math.round).join(" "));
  report.figure("G-8", "growth from cycle 3 to cycle 10", (afterTenth / afterThird - 1) * 100, 5, "%");
  report.figure("G-8", "linear memory after cycle 10", afterTenth, 1024, "MiB");
}

/**
 * Second measure: twenty cycles, each in a fresh instance that retires the former one. The
 * resident memory of the process after cycle 20 may be at most 256 MiB above its value after
 * cycle 5.
 *
 * @param {Function} initWasm - `initWasm` of the package.
 * @param {Uint8Array} archive - The `.openhex` archive of the scenario.
 * @param {() => number} residentBytes - Collects garbage and returns the resident memory of the
 *   process in bytes.
 * @param report - The report that gets the figure.
 */
export async function cyclesOfFreshInstances(initWasm, archive, residentBytes, report) {
  const residentAfterCycle = [];
  for (let cycle = 1; cycle <= 20; cycle += 1) {
    const instance = await initWasm({ forceFreshInstance: true });
    startMatchOnScenario(instance, archive);
    playOneRound(instance);
    residentAfterCycle.push(residentBytes() / MEBIBYTE);
  }
  const growth = residentAfterCycle[19] - residentAfterCycle[4];
  report.note("resident memory after each of twenty instances, MiB", residentAfterCycle.map(Math.round).join(" "));
  report.figure("G-8", "resident growth from instance 5 to instance 20", growth, 256, "MiB");
}

/**
 * Third measure: a whole-game match, its open replay and a load of the whole-game save at the
 * same time. Linear memory never shrinks, so its size afterward is its peak; at most 2 GiB.
 *
 * @param instance - A `WasmBridgeInstance` that holds a finished whole game and its open replay.
 * @param {Uint8Array} finishedSave - The save of that game.
 * @param {string[]} localSides - The local sides of the match.
 * @param report - The report that gets the figure.
 */
export function peakWithEverythingOpen(instance, finishedSave, localSides, report) {
  instance.loadMatch(finishedSave, { local_sides: localSides });
  const replayIsStillOpen = instance.getReplayStatus().latest_turn_seq > 0;
  report.check("the replay stayed open while the whole game was loaded", replayIsStillOpen);
  report.figure("G-8", "peak linear memory with everything open", linearMemoryMebibytes(instance), 2048, "MiB");
}
